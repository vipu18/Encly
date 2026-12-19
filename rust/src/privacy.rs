use super::*;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
pub struct Guard {
    events: Arc<AtomicBool>,
    children: Vec<Child>,
    copy: Option<(Instant, [u8; 32])>,
    lost: Option<Instant>,
    clock: (Instant, u64),
}
impl Default for Guard {
    fn default() -> Self {
        let events = Arc::new(AtomicBool::new(false));
        let mut children = Vec::new();
        for (bus,filters) in [
 ("--system",vec!["type='signal',interface='org.freedesktop.login1.Session',member='Lock'","type='signal',interface='org.freedesktop.login1.Manager',member='PrepareForSleep'"]),
 ("--session",vec!["type='signal',member='ActiveChanged',interface='org.freedesktop.ScreenSaver'","type='signal',member='ActiveChanged',interface='org.gnome.ScreenSaver'","type='signal',member='ActiveChanged',interface='org.kde.screensaver'"])]{
 if let Ok(mut p)=Command::new("/usr/bin/dbus-monitor").arg(bus).args(filters).stdout(Stdio::piped()).spawn(){
 let stream=p.stdout.take().unwrap();let flag=events.clone();
 std::thread::spawn(move||{for line in BufReader::new(stream).lines().map_while(Result::ok){
 if line.contains("member=Lock")||line.trim()=="boolean true"{flag.store(true,Ordering::Release);}
 }});
 children.push(p);
 }}
        Self {
            events,
            children,
            copy: None,
            lost: None,
            clock: (Instant::now(), now()),
        }
    }
}
impl Guard {
    pub fn clear(&mut self) {
        if let Some((_, digest)) = self.copy.take() {
            if let Ok(mut clip) = arboard::Clipboard::new() {
                if let Ok(mut text) = clip.get_text() {
                    if <[u8; 32]>::from(Sha256::digest(text.as_bytes())) == digest {
                        let _ = clip.clear();
                    }
                    text.zeroize();
                }
            }
        }
    }
    pub fn tick(&mut self, ctx: &egui::Context, delay: u64) -> bool {
        if self
            .copy
            .is_some_and(|(at, _)| at.elapsed().as_secs() >= 60)
        {
            self.clear()
        }
        let sleep =
            now().saturating_sub(self.clock.1) > self.clock.0.elapsed().as_millis() as u64 + 2000;
        self.clock = (Instant::now(), now());
        if ctx.input(|i| i.focused) {
            self.lost = None
        } else {
            self.lost.get_or_insert_with(Instant::now);
        }
        self.events.swap(false, Ordering::AcqRel)
            || sleep
            || self.lost.is_some_and(|at| at.elapsed().as_secs() >= delay)
    }
    pub fn watch(&mut self, ctx: &egui::Context) {
        ctx.output(|o| {
            for command in &o.commands {
                if let egui::OutputCommand::CopyText(s) = command {
                    self.copy = Some((Instant::now(), Sha256::digest(s.as_bytes()).into()))
                }
            }
        });
    }
    pub fn stop(&mut self) {
        self.clear();
        for mut p in self.children.drain(..) {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        self.stop()
    }
}
