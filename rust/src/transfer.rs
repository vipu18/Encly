use super::*;
use std::{
    io::{Cursor, Read, Write},
    path::Path,
};
use vault::Result;
const ERR: &str =
    "Unsupported or invalid input. Use a decrypted Markdown, Keep JSON or Standard Notes export.";
const LIMIT: u64 = 16 * 1024 * 1024;
pub fn portable(d: &Value) -> Value {
    let mut copy = d.clone();
    copy.as_object_mut().unwrap().remove("_ui");
    for n in copy["notes"].as_array_mut().unwrap() {
        n.as_object_mut().unwrap().remove("_trashed");
        blocks::encode(n);
    }
    copy
}
fn parse(path: &Path, bytes: &[u8], out: &mut Vec<Value>) -> Result<()> {
    let mut add = |title: &str, text: &str| {
        let mut n = entry(false, 0);
        n["title"] = json!(title);
        n["value"] = json!(text);
        out.push(n)
    };
    match path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "md" | "markdown" | "txt" => {
            let text = std::str::from_utf8(bytes).map_err(|_| ERR)?;
            let name = path
                .file_stem()
                .and_then(|v| v.to_str())
                .unwrap_or("Imported");
            if let Some((head, meta)) = text
                .rsplit_once("\n\n")
                .filter(|(_, m)| m.contains("type_: ") && m.contains("id: "))
            {
                if meta.lines().any(|s| s.trim() == "type_: 1") {
                    let (title, body) = head.split_once('\n').unwrap_or((head, ""));
                    add(title, body.trim_start())
                }
            } else {
                add(name, text)
            }
        }
        "json" | "sn" => {
            let d: Value = serde_json::from_slice(bytes).map_err(|_| ERR)?;
            if let Some(items) = d["items"].as_array() {
                for item in items
                    .iter()
                    .filter(|i| i["content_type"] == "Note" && i["deleted"] != true)
                {
                    let c = &item["content"];
                    add(
                        c["title"].as_str().unwrap_or("Imported"),
                        c["text"].as_str().ok_or(ERR)?,
                    );
                }
            } else if d["textContent"].is_string() || d["listContent"].is_array() {
                let mut body = d["textContent"].as_str().unwrap_or("").to_owned();
                if let Some(rows) = d["listContent"].as_array() {
                    for row in rows {
                        body.push_str(&format!(
                            "\n- [{}] {}",
                            if row["isChecked"] == true { "x" } else { " " },
                            row["text"].as_str().unwrap_or("")
                        ))
                    }
                }
                add(d["title"].as_str().unwrap_or("Imported"), &body);
            }
        }
        _ => {}
    }
    Ok(())
}
fn import(path: &Path) -> Result<Vec<Value>> {
    let mut out = vec![];
    let mut raw = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| ERR)?
        .take(LIMIT + 1)
        .read_to_end(&mut raw)
        .map_err(|_| ERR)?;
    if raw.len() as u64 > LIMIT {
        return Err("Import limit is 16 MiB");
    }
    if raw.starts_with(b"PK\x03\x04") {
        let mut zip = zip::ZipArchive::new(Cursor::new(raw)).map_err(|_| ERR)?;
        if zip.len() > 2000 {
            return Err(ERR);
        }
        let mut left = LIMIT;
        for i in 0..zip.len() {
            let file = zip.by_index(i).map_err(|_| ERR)?;
            let name = PathBuf::from(file.name());
            let mut data = vec![];
            file.take(left + 1)
                .read_to_end(&mut data)
                .map_err(|_| ERR)?;
            left = left.checked_sub(data.len() as u64).ok_or(ERR)?;
            parse(&name, &data, &mut out)?;
        }
    } else {
        parse(path, &raw, &mut out)?
    }
    if out.is_empty() || out.len() > 5000 {
        return Err(ERR);
    }
    Ok(out)
}
fn archive(p: &Path, d: &Value) -> Result<()> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let err = "Could not create archive";
    for (i, n) in d["notes"].as_array().unwrap().iter().enumerate() {
        if n["isTrash"] == true {
            continue;
        }
        z.start_file(
            format!("note-{}.md", i + 1),
            zip::write::SimpleFileOptions::default(),
        )
        .map_err(|_| err)?;
        write!(
            z,
            "# {}\n\n{}",
            n["title"].as_str().unwrap_or(""),
            n["value"].as_str().unwrap_or("")
        )
        .map_err(|_| err)?;
    }
    let bytes = z.finish().map_err(|_| err)?.into_inner();
    vault::write(p, &bytes, false)
}
impl App {
    pub fn transfers(&mut self, ui: &mut egui::Ui) {
        let v = self.v.as_mut().unwrap();
        let x = &mut self.extra;
        ui.separator();
        ui.heading("Move notes");
        ui.label("Absolute path for import or export. Import Markdown, Keep JSON, Standard Notes JSON, Joplin or Notesnook Markdown, including ZIP. Text only, 16 MiB maximum.");
        ui.add(TextEdit::singleline(&mut x.import).desired_width(f32::INFINITY));
        let p = PathBuf::from(&x.import);
        if !p.is_absolute() {
            return;
        }
        if ui.button("Import as new notes").clicked() {
            self.msg = match import(&p) {
                Ok(notes) => {
                    let count = notes.len();
                    let mut candidate = v.data.clone();
                    candidate["notes"].as_array_mut().unwrap().extend(notes);
                    if serde_json::to_vec(&candidate).unwrap().len() + 77 > 64 * 1024 * 1024 {
                        "Import would exceed vault capacity".into()
                    } else {
                        v.data = candidate;
                        self.dirty = true;
                        format!("Added {count} notes")
                    }
                }
                Err(e) => e.into(),
            }
        }
        ui.label("Plaintext export includes archived notes. Choose .md for notes and tasks or .zip for separate notes. Anyone with access can read the files.");
        ui.add(
            TextEdit::singleline(&mut x.current)
                .password(true)
                .hint_text("Current passphrase"),
        );
        if ui.button("Export unencrypted files").clicked() {
            self.msg = match v.check(&self.path, &x.current).and_then(|_| {
                if p.extension().is_some_and(|e| e == "zip") {
                    archive(&p, &v.data)
                } else {
                    vault::markdown(&p, &v.data)
                }
            }) {
                Ok(()) => "Export saved.",
                Err(e) => e,
            }
            .into();
            x.current.zeroize();
        }
    }
}
#[test]
fn import_export() {
    let mut notes = vec![];
    parse(
        Path::new("keep.json"),
        br#"{"title":"hello","textContent":"abc"}"#,
        &mut notes,
    )
    .unwrap();
    parse(
        Path::new("a.json"),
        br#"{"items":[{"content_type":"Note","content":{"text":"test"}}]}"#,
        &mut notes,
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.zip");
    let d = json!({"notes":notes,"_ui":{"mode":"Light"}});
    archive(&file, &d).unwrap();
    assert_eq!(import(&file).unwrap().len(), 2);
    assert!(portable(&d).get("_ui").is_none());
}
