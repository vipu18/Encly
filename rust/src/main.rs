mod blocks;
mod features;
mod privacy;
mod transfer;
use features::{tr, Extras};
mod vault;
use eframe::egui::{self, Color32, RichText, TextEdit};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use serde_json::{json, Value};
use std::{
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::PathBuf,
    time::{Duration, Instant},
};
use vault::{now, Vault};
use zeroize::Zeroize;

fn main() -> eframe::Result<()> {
    if std::env::var_os("WGPU_POWER_PREF").is_none() {
        std::env::set_var("WGPU_POWER_PREF", "low");
    }
    let dir = dirs::data_local_dir()
        .expect("Home directory required")
        .join("encly-rust");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    let lock = std::fs::File::create(dir.join(".lock")).unwrap();
    fs2::FileExt::try_lock_exclusive(&lock).expect("Another Encly Rust window is open");
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1090., 720.])
            .with_min_inner_size([780., 520.]),
        ..Default::default()
    };
    eframe::run_native(
        "Encly Rust",
        opts,
        Box::new(move |cc| {
            cc.egui_ctx.set_zoom_factor(1.1);
            Ok(Box::new(App::new(dir.join("vault.bin"))))
        }),
    )
}
const PAGES: [&str; 7] = [
    "Notes", "Tasks", "Archive", "Trash", "Backup", "Tags", "Settings",
];
struct App {
    path: PathBuf,
    v: Option<Vault>,
    pass: String,
    repeat: String,
    query: String,
    page: usize,
    selected: Option<usize>,
    msg: String,
    last: Instant,
    preview: bool,
    cache: CommonMarkCache,
    words: String,
    file: String,
    dirty: bool,
    confirm: bool,
    extra: Extras,
}
fn entry(task: bool, pos: usize) -> Value {
    let id = uuid::Uuid::new_v4().to_string();
    if task {
        json!({"uid":id,"title":"","description":"","isCompleted":false,"createdDate":now(),"completedDate":null,"priority":0,"categoryTagUid":null,"position":pos,"subtasks":[]})
    } else {
        json!({"uid":id,"title":"","description":"","value":"","date":now(),"dateCreate":now(),"tagUids":[],"isTrash":false,"isPinned":false,"isArchived":false,"color":"none","textSize":null,"lineSpacing":null})
    }
}
fn field(
    ui: &mut egui::Ui,
    v: &mut Value,
    multi: bool,
    size: f32,
    spacing: f32,
    find: &str,
) -> bool {
    let mut s = v.as_str().unwrap_or_default().to_string();
    let mut layout = |ui: &egui::Ui, text: &str, width: f32| {
        let mut job = egui::text::LayoutJob::default();
        job.wrap.max_width = width;
        let format = egui::TextFormat {
            font_id: egui::FontId::proportional(size),
            color: ui.visuals().text_color(),
            line_height: Some(size * (1.25 + spacing * 0.25)),
            ..Default::default()
        };
        let mut cursor = 0;
        if !find.is_empty() {
            for (pos, m) in text.match_indices(find).take(500) {
                job.append(&text[cursor..pos], 0., format.clone());
                job.append(
                    m,
                    0.,
                    egui::TextFormat {
                        background: Color32::from_rgb(173, 123, 33),
                        color: Color32::WHITE,
                        ..format.clone()
                    },
                );
                cursor = pos + m.len();
            }
        }
        job.append(&text[cursor..], 0., format);
        ui.fonts(|f| f.layout_job(job))
    };
    let edit = if multi {
        TextEdit::multiline(&mut s)
            .layouter(&mut layout)
            .desired_rows(22)
            .hint_text("Write in Markdown…")
    } else {
        TextEdit::singleline(&mut s)
            .font(egui::TextStyle::Heading)
            .hint_text("Untitled")
    };
    if ui
        .add(edit.desired_width(f32::INFINITY).frame(false))
        .changed()
    {
        *v = json!(s);
        true
    } else {
        false
    }
}
impl App {
    fn new(path: PathBuf) -> Self {
        let file = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap()
            .join(format!("Encly-{}.enclybak", now()))
            .display()
            .to_string();
        Self {
            path,
            v: None,
            pass: String::new(),
            repeat: String::new(),
            query: String::new(),
            page: 0,
            selected: None,
            msg: String::new(),
            last: Instant::now(),
            preview: false,
            cache: Default::default(),
            words: String::new(),
            file,
            dirty: false,
            confirm: false,
            extra: Extras::default(),
        }
    }
    fn login(&mut self, ui: &mut egui::Ui) {
        if self.extra.recovery {
            self.recovery(ui);
            return;
        }
        let create = !self.path.exists();
        if !create && !self.extra.migrate {
            use std::io::Read;
            let mut header = [0u8; 8];
            if std::fs::File::open(&self.path)
                .and_then(|mut f| f.read_exact(&mut header))
                .is_ok()
                && &header == b"ENCLYRS1"
            {
                ui.label("This is a previous Rust vault. Back up your notes with the old app before continuing. Conversion to SQLCipher is one-way.");
                ui.checkbox(
                    &mut self.extra.migrate,
                    "Convert my vault on successful unlock",
                );
                return;
            }
        }
        if !create && ui.button("Recover with 12 words").clicked() {
            self.extra.recovery = true;
            self.pass.zeroize();
            return;
        }
        let wait = std::fs::read_to_string(self.path.with_extension("pause"))
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        if wait > now() {
            ui.label("Please wait a moment before retrying.");
            return;
        }

        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.22);
            ui.heading(RichText::new("Encly").size(38.).strong());
            ui.label(if create {
                "Create your local vault"
            } else {
                "Unlock your local vault"
            });
            ui.add_space(18.);
            let a = ui.add(
                TextEdit::singleline(&mut self.pass)
                    .password(true)
                    .hint_text("Passphrase")
                    .desired_width(340.),
            );
            if create {
                ui.label("12–128 characters · 5 distinct characters minimum");
                ui.add(
                    TextEdit::singleline(&mut self.repeat)
                        .password(true)
                        .hint_text("Repeat passphrase")
                        .desired_width(340.),
                );
                ui.label("A working Secret Service keyring is required.");
                ui.label(
                    "Keep encrypted backups. Losing the keyring or passphrase locks this vault.",
                );
            }
            ui.add_space(12.);
            if ui
                .add_sized(
                    [340., 36.],
                    egui::Button::new(if create { "Create vault" } else { "Unlock" }),
                )
                .clicked()
                || ((a.lost_focus() || create) && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                if create && self.pass != self.repeat {
                    self.msg = "Passphrases differ".into();
                    return;
                }
                match Vault::unlock(&self.path, &self.pass, create) {
                    Ok(mut v) => {
                        let notes = v.data["notes"].as_array_mut().unwrap();
                        let old = notes.len();
                        notes.retain(|n| {
                            n["isTrash"] != true
                                || n["_trashed"]
                                    .as_u64()
                                    .is_none_or(|t| now().saturating_sub(t) < 28 * 86400000)
                        });
                        self.dirty = old != notes.len();
                        self.v = Some(v);
                        self.last = Instant::now();
                        self.msg.clear()
                    }
                    Err(e) => {
                        self.msg = e.into();
                        let _ = std::fs::write(
                            self.path.with_extension("pause"),
                            (now() + 2500).to_string(),
                        );
                    }
                }
                self.pass.zeroize();
                self.repeat.zeroize();
            }
        });
    }
    fn backup(&mut self, ui: &mut egui::Ui) {
        ui.heading("Encrypted backups");
        ui.label("Encly schema 6 · experimental Android interchange");
        ui.label("Use a new filename for each export. Keep the 12 words separately.");
        ui.add_space(16.);
        ui.label("Absolute file path");
        ui.add(TextEdit::singleline(&mut self.file).desired_width(f32::INFINITY));
        ui.label("Recovery phrase");
        ui.add(
            TextEdit::singleline(&mut self.words)
                .password(!self.confirm)
                .desired_width(f32::INFINITY),
        );
        ui.checkbox(&mut self.confirm, "Show recovery words");
        if ui.button("Generate new export phrase").clicked() {
            self.words.zeroize();
            self.words = bip39::Mnemonic::generate(12).unwrap().to_string();
            self.confirm = true;
            self.msg = "Write down these words before exporting.".into();
        }
        let v = self.v.as_mut().unwrap();
        let p = PathBuf::from(&self.file);
        if !p.is_absolute() {
            ui.label("Enter an absolute path.");
            return;
        }
        ui.add_space(12.);
        if ui.button("Export encrypted copy").clicked() {
            v.data["exportedAt"] = json!(now());
            self.msg = match vault::export(&p, &self.words, &transfer::portable(&v.data)) {
                Ok(_) => "Encrypted backup saved. Keep the recovery words.",
                Err(e) => e,
            }
            .into();
        }
        ui.separator();
        let empty = ["notes", "tasks", "tags"]
            .iter()
            .all(|k| v.data[*k].as_array().unwrap().is_empty());
        if ui
            .add_enabled(empty, egui::Button::new("Restore into empty vault"))
            .clicked()
        {
            match vault::import(&p, &self.words) {
                Ok(data) => {
                    let mut data = data;
                    blocks::restore(&mut data);
                    data["_ui"] = v.data["_ui"].clone();
                    v.data = data;
                    self.dirty = true;
                    self.words.zeroize();
                    self.msg = "Backup restored.".into()
                }
                Err(e) => self.msg = e.into(),
            }
        }
        ui.label(
            "Restore is available only for an empty vault. This never changes the original backup.",
        );
    }
    fn edit(&mut self, ui: &mut egui::Ui) {
        let task = self.page == 1;
        let tags = self.v.as_ref().unwrap().data["tags"].clone();
        let list = self.v.as_mut().unwrap().data[if task { "tasks" } else { "notes" }]
            .as_array_mut()
            .unwrap();
        let body = if task { "description" } else { "value" };
        let q = self.query.to_lowercase();
        let mut ids: Vec<usize> = (0..list.len())
            .filter(|&i| {
                let r = &list[i];
                let page = if task {
                    1
                } else if r["isTrash"] == true {
                    3
                } else if r["isArchived"] == true {
                    2
                } else {
                    0
                };
                page == self.page
                    && (self.extra.filter.is_empty()
                        || r["categoryTagUid"] == self.extra.filter
                        || r["tagUids"]
                            .as_array()
                            .is_some_and(|a| a.iter().any(|id| id == &self.extra.filter)))
                    && ["title", body]
                        .iter()
                        .any(|k| r[*k].as_str().unwrap_or("").to_lowercase().contains(&q))
            })
            .collect();
        ids.sort_by_key(|&i| {
            (
                if task {
                    list[i]["isCompleted"] == true
                } else {
                    list[i]["isPinned"] != true
                },
                std::cmp::Reverse(list[i]["priority"].as_u64().unwrap_or(0)),
                std::cmp::Reverse(i),
            )
        });
        if !self.selected.is_some_and(|i| ids.contains(&i)) {
            self.confirm = false;
            self.selected = ids.first().copied()
        }
        egui::SidePanel::left("entries")
            .default_width(230.)
            .show_inside(ui, |ui| {
                ui.add_space(12.);
                ui.heading(format!(
                    "{}   {}",
                    tr(self.extra.lang, PAGES[self.page]),
                    ids.len()
                ));
                ui.add_space(10.);
                ui.add(TextEdit::singleline(&mut self.query).hint_text("Search…"));
                ui.add_space(8.);
                egui::ComboBox::from_id_salt("tag-filter")
                    .selected_text(if self.extra.filter.is_empty() {
                        "All tags"
                    } else {
                        "Filtered by tag"
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.extra.filter, String::new(), "All tags");
                        for t in tags.as_array().unwrap() {
                            ui.selectable_value(
                                &mut self.extra.filter,
                                t["uid"].as_str().unwrap_or("").to_owned(),
                                t["name"].as_str().unwrap_or(""),
                            );
                        }
                    });
                if self.page < 2
                    && ui
                        .add_sized(
                            [ui.available_width(), 32.],
                            egui::Button::new(if task { "+  New task" } else { "+  New note" }),
                        )
                        .clicked()
                {
                    self.query.clear();
                    self.extra.filter.clear();
                    self.extra.find.clear();
                    self.confirm = false;
                    self.selected = Some(list.len());
                    list.push(entry(task, list.len()));
                    self.dirty = true;
                    self.preview = false;
                }
                ui.add_space(8.);
                egui::ScrollArea::vertical()
                    .id_salt("results")
                    .show(ui, |ui| {
                        for i in ids {
                            let r = &list[i];
                            let s = r["title"].as_str().unwrap_or("");
                            let prefix = if r["isCompleted"] == true {
                                "✓  "
                            } else if r["isPinned"] == true {
                                "★  "
                            } else {
                                ""
                            };
                            let label =
                                format!("{}{}", prefix, if s.is_empty() { "Untitled" } else { s });
                            if ui
                                .add_sized(
                                    [ui.available_width(), 38.],
                                    egui::SelectableLabel::new(
                                        self.selected == Some(i),
                                        RichText::new(label).color(
                                            features::tint(r).unwrap_or(ui.visuals().text_color()),
                                        ),
                                    ),
                                )
                                .clicked()
                            {
                                self.selected = Some(i);
                                self.preview = false;
                                self.confirm = false
                            }
                        }
                    });
            });
        ui.add_space(14.);
        let Some(i) = self.selected else {
            ui.centered_and_justified(|ui| ui.label("Nothing here yet"));
            return;
        };
        let r = &mut list[i];
        let mut remove = false;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.preview, false, tr(self.extra.lang, "Edit"));
            ui.selectable_value(&mut self.preview, true, tr(self.extra.lang, "Preview"));
            ui.separator();
            if task {
                let mut done = r["isCompleted"] == true;
                if ui
                    .checkbox(&mut done, tr(self.extra.lang, "Done"))
                    .changed()
                {
                    r["isCompleted"] = json!(done);
                    r["completedDate"] = if done { json!(now()) } else { Value::Null };
                    self.dirty = true
                }
            } else {
                for (k, a, b) in [
                    ("isPinned", "Pin", "Unpin"),
                    ("isArchived", "Archive", "Unarchive"),
                    ("isTrash", "Trash", "Restore"),
                ] {
                    let yes = r[k] == true;
                    if ui
                        .button(tr(self.extra.lang, if yes { b } else { a }))
                        .clicked()
                    {
                        r[k] = json!(!yes);
                        if k == "isTrash" {
                            r["_trashed"] = if yes { Value::Null } else { json!(now()) }
                        }
                        self.dirty = true
                    }
                }
            }
            if task || self.page == 3 {
                if ui
                    .button(if self.confirm {
                        "Confirm deletion"
                    } else {
                        "Delete permanently"
                    })
                    .clicked()
                {
                    if self.confirm {
                        remove = true
                    }
                    self.confirm = !self.confirm;
                }
            }
        });
        if remove {
            list.remove(i);
            self.selected = None;
            self.dirty = true;
            return;
        }
        ui.add_space(14.);
        if self.page == 3 {
            ui.small("Notes moved here in this version expire after 28 days.");
        }
        let mut changed = field(ui, &mut r["title"], false, 16., 1., "");
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt(("body", i))
            .show(ui, |ui| {
                if !self.preview {
                    changed |= features::controls(ui, r, task, &tags, &mut self.extra.find);
                }
                if self.preview {
                    CommonMarkViewer::new().show(
                        ui,
                        &mut self.cache,
                        r[body].as_str().unwrap_or_default(),
                    );
                } else {
                    let size = r["textSize"].as_f64().unwrap_or(16.).clamp(10., 32.) as f32;
                    let spacing = r["lineSpacing"].as_u64().unwrap_or(1).min(2) as f32;
                    changed |= field(ui, &mut r[body], true, size, spacing, &self.extra.find);
                }
            });
        if changed {
            if !task {
                r["date"] = json!(now())
            }
            self.dirty = true
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_secs(1));
        self.appearance(ctx);
        let opts = self
            .v
            .as_ref()
            .map(|v| v.data["_ui"].clone())
            .unwrap_or_default();
        let signal = self
            .extra
            .guard
            .tick(ctx, opts["away"].as_u64().unwrap_or(15).min(1800));
        let mut lock = self.v.is_some()
            && (signal
                || self.last.elapsed().as_secs()
                    >= opts["idle"].as_u64().unwrap_or(300).clamp(5, 1800));
        if self.v.is_some()
            && (lock || opts["shield"] != false && !ctx.input(|i| i.focused))
            && !self.dirty
        {
            if lock {
                self.relock()
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.centered_and_justified(|ui| ui.heading("Encly · Hidden"));
            });
            return;
        }

        if ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { .. }
                        | egui::Event::Text(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::MouseWheel { .. }
                        | egui::Event::Paste(_)
                )
            })
        }) {
            self.last = Instant::now()
        }
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.add_space(4.);
            ui.label(if !self.msg.is_empty() {
                &self.msg
            } else if self.v.is_none() {
                "Locked"
            } else if self.dirty {
                "Saving…"
            } else {
                "Saved locally   •   SQLCipher"
            });
            ui.add_space(4.);
        });
        if self.v.is_some() {
            egui::SidePanel::left("nav")
                .exact_width(134.)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.add_space(16.);
                    ui.heading(
                        RichText::new("Encly")
                            .color(Color32::from_rgb(78, 167, 154))
                            .size(26.),
                    );
                    ui.add_space(26.);
                    for (i, title) in PAGES.iter().enumerate() {
                        if ui
                            .add_sized(
                                [124., 36.],
                                egui::SelectableLabel::new(
                                    i == self.page,
                                    tr(self.extra.lang, title),
                                ),
                            )
                            .clicked()
                        {
                            self.selected = None;
                            self.query.clear();
                            self.extra.filter.clear();
                            self.extra.find.clear();
                            self.confirm = false;
                            self.page = i;
                            self.extra.reset();
                            self.preview = false;
                            self.words.zeroize();
                            self.confirm = false;
                            self.msg.clear()
                        }
                    }
                    ui.add_space(24.);
                    if ui.button(tr(self.extra.lang, "Lock now")).clicked() {
                        lock = true
                    }
                });
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.v.is_none() {
                self.login(ui)
            } else if self.page == 4 {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.backup(ui);
                    self.transfers(ui);
                });
            } else if self.page == 5 {
                egui::ScrollArea::vertical().show(ui, |ui| self.tags(ui));
            } else if self.page == 6 {
                egui::ScrollArea::vertical().show(ui, |ui| self.settings(ui));
            } else {
                self.edit(ui)
            }
        });
        self.extra.guard.watch(ctx);
        if self.dirty {
            match self.v.as_ref().unwrap().save(&self.path, true) {
                Ok(()) => {
                    self.dirty = false;
                    if self.msg.starts_with("UNSAVED") {
                        self.msg.clear()
                    }
                }
                Err(e) => {
                    self.msg =
                        format!("UNSAVED — {e} Lock and quit paused. Retry after fixing storage.");
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    return;
                }
            }
        }
        if lock {
            self.relock()
        }
    }
}
impl App {
    fn relock(&mut self) {
        self.extra.guard.stop();
        self.extra.reset();
        self.words.zeroize();
        self.v = None;
        let _ = std::process::Command::new(std::env::current_exe().unwrap()).exec();
        std::process::exit(1);
    }
}
