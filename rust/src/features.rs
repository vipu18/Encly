use super::*;
const THEMES: [(&str, [u8; 3]); 5] = [
    ("Paper", [175, 120, 70]),
    ("Forest", [38, 148, 102]),
    ("Ocean", [38, 137, 210]),
    ("Graphite", [126, 132, 147]),
    ("Midnight", [116, 92, 202]),
];
#[derive(Default)]
pub struct Extras {
    pub guard: privacy::Guard,
    pub font: Option<usize>,
    pub current: String,
    pub next: String,
    pub again: String,
    pub action: usize,
    pub migrate: bool,
    pub danger: String,
    pub recovery: bool,
    pub tag: String,
    pub filter: String,
    pub find: String,
    pub lang: usize,
    pub import: String,
}
impl Extras {
    pub fn reset(&mut self) {
        self.current.zeroize();
        self.next.zeroize();
        self.again.zeroize();
        self.danger.clear();
        self.action = 0;
        self.find.clear()
    }
}
fn masked(ui: &mut egui::Ui, s: &mut String, label: &str) {
    ui.add(
        TextEdit::singleline(s)
            .desired_width(360.)
            .hint_text(label)
            .password(true),
    );
}
impl App {
    pub fn recovery(&mut self, ui: &mut egui::Ui) {
        ui.heading("Recover local vault");
        ui.label("Use the recovery phrase enrolled in Settings. Backup-only words cannot unlock the local vault.");
        ui.label(
            "Resetting disables the old decoy and emergency credentials. Export decoy data first.",
        );
        masked(ui, &mut self.words, "12 recovery words");
        masked(ui, &mut self.pass, "New passphrase");
        masked(ui, &mut self.repeat, "Repeat new passphrase");
        if ui.button("Reset passphrase").clicked() {
            if self.pass != self.repeat {
                self.msg = "Passphrases differ".into();
                return;
            }
            match Vault::recover(&self.path, &self.words, &self.pass) {
                Ok(()) => {
                    self.msg = "Passphrase reset. Sign in with the new passphrase.".into();
                    self.extra.recovery = false
                }
                Err(e) => self.msg = e.into(),
            }
            self.words.zeroize();
            self.pass.zeroize();
            self.repeat.zeroize();
        }
        if ui.button("Back").clicked() {
            self.extra.recovery = false;
            self.words.zeroize();
            self.pass.zeroize();
            self.repeat.zeroize()
        }
    }
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        let v = self.v.as_mut().unwrap();
        let x = &mut self.extra;
        ui.heading(tr(x.lang, "Settings"));
        ui.label("Appearance");
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Source Sans", "IBM Plex", "Playfair"].iter().enumerate() {
                if ui.selectable_label(x.font == Some(i), *name).clicked() {
                    v.data["_ui"]["font"] = json!(i);
                    self.dirty = true
                }
            }
        });
        ui.small("Navigation language · some controls remain in English");
        ui.horizontal_wrapped(|ui| {
            for (i, (theme, _)) in THEMES.iter().enumerate() {
                if ui
                    .selectable_label(v.data["_ui"]["theme"] == i, *theme)
                    .clicked()
                {
                    v.data["_ui"]["theme"] = json!(i);
                    self.dirty = true
                }
            }
        });
        ui.horizontal(|ui| {
            for mode in ["System", "Light", "Dark"] {
                if ui
                    .selectable_label(v.data["_ui"]["mode"] == mode, mode)
                    .clicked()
                {
                    v.data["_ui"]["mode"] = json!(mode);
                    self.dirty = true
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, label) in [
                "English",
                "Deutsch",
                "Español",
                "Français",
                "Italiano",
                "Nederlands",
                "Polski",
                "Português",
                "Українська",
                "العربية",
            ]
            .iter()
            .enumerate()
            {
                if ui.selectable_label(x.lang == i, *label).clicked() {
                    x.lang = i;
                    v.data["_ui"]["lang"] = json!(i);
                    self.dirty = true;
                }
            }
        });
        ui.separator();
        for (key, label, default) in [
            ("idle", "Idle lock", 300),
            ("away", "Lock after focus loss", 15),
        ] {
            ui.label(label);
            ui.horizontal_wrapped(|ui| {
                for secs in [0u64, 5, 15, 30, 60, 300, 600, 1800] {
                    if key == "idle" && secs == 0 {
                        continue;
                    }
                    if ui
                        .selectable_label(
                            v.data["_ui"][key].as_u64().unwrap_or(default) == secs,
                            format!("{secs}s"),
                        )
                        .clicked()
                    {
                        v.data["_ui"][key] = json!(secs);
                        self.dirty = true;
                    }
                }
            });
        }
        let mut shield = v.data["_ui"]["shield"] != false;
        if ui
            .checkbox(&mut shield, "Hide content while unfocused")
            .changed()
        {
            v.data["_ui"]["shield"] = json!(shield);
            self.dirty = true
        }
        ui.small("Does not block screenshots. Clipboard clearing after 60 seconds is best effort.");
        ui.separator();
        ui.heading("Access and recovery");
        ui.horizontal_wrapped(|ui| {
            for (i, name) in ["Passphrase", "Decoy", "Emergency wipe", "Recovery"]
                .iter()
                .enumerate()
            {
                if ui.selectable_label(x.action == i, *name).clicked() {
                    x.reset();
                    x.action = i;
                }
            }
        });
        masked(ui, &mut x.current, "Current passphrase");
        if x.action == 3 {
            if ui.button("Generate local recovery phrase").clicked() {
                x.next = bip39::Mnemonic::generate(12).unwrap().to_string()
            }
            ui.label("Write these words down privately. They can reset your passphrase.");
            ui.label(RichText::new(&x.next).strong());
        } else {
            if x.action == 1 {
                ui.label("Opens a separate vault. Its existence can be detected by inspecting local files.");
            }
            if x.action == 2 {
                ui.colored_label(Color32::LIGHT_RED,"Entering this passphrase on the lock screen permanently removes both local vaults without another prompt. Backups are untouched. This is not physical secure erasure.");
                ui.add(TextEdit::singleline(&mut x.danger).hint_text("Type ENABLE WIPE"));
            }
            masked(ui, &mut x.next, "New passphrase");
            masked(ui, &mut x.again, "Repeat new passphrase");
        }
        let enabled = !x.next.is_empty()
            && (x.action == 3 || x.next == x.again)
            && (x.action != 2 || x.danger == "ENABLE WIPE");
        if ui
            .add_enabled(enabled, egui::Button::new("Apply change"))
            .clicked()
        {
            self.msg = match v.configure(&self.path, &x.current, x.action, &x.next) {
                Ok(()) => "Access updated.",
                Err(e) => e,
            }
            .into();
            x.reset()
        }
        if x.action == 1 {
            ui.label("Disabling makes decoy data inaccessible. Export first. Type DISABLE DECOY to proceed.");
            ui.text_edit_singleline(&mut x.danger);
        }
        if x.action > 0
            && ui
                .add_enabled(
                    x.action != 1 || x.danger == "DISABLE DECOY",
                    egui::Button::new("Disable selected credential"),
                )
                .clicked()
        {
            self.msg = match v.configure(&self.path, &x.current, x.action, "") {
                Ok(()) => "Credential disabled.",
                Err(e) => e,
            }
            .into();
            x.reset()
        }
        ui.separator();
        ui.label("Encly Rust · Offline preview");
        ui.hyperlink_to(
            "Check releases in browser",
            "https://github.com/vipu18/Encly/releases",
        );
    }
    pub fn tags(&mut self, ui: &mut egui::Ui) {
        let d = &mut self.v.as_mut().unwrap().data;
        ui.heading(tr(self.extra.lang, "Tags"));
        ui.horizontal(|ui|{
 ui.text_edit_singleline(&mut self.extra.tag);
 if ui.button("Add tag").clicked()&&!self.extra.tag.trim().is_empty(){
 let tags=d["tags"].as_array_mut().unwrap();
 tags.push(json!({"uid":uuid::Uuid::new_v4().to_string(),"name":self.extra.tag.trim(),"visible":true,"position":tags.len()}));
 self.extra.tag.clear();self.dirty=true;
 }});
        let mut remove = None;
        for (i, t) in d["tags"].as_array_mut().unwrap().iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let mut name = t["name"].as_str().unwrap_or("").to_owned();
                    if ui.text_edit_singleline(&mut name).changed() {
                        t["name"] = json!(name);
                        self.dirty = true
                    }
                    if ui.button("Remove tag").clicked() {
                        remove = Some(i)
                    }
                })
            });
        }
        if let Some(i) = remove {
            let tag = d["tags"].as_array_mut().unwrap().remove(i);
            for n in d["notes"].as_array_mut().unwrap() {
                if let Some(ids) = n["tagUids"].as_array_mut() {
                    ids.retain(|id| id != &tag["uid"])
                }
            }
            for t in d["tasks"].as_array_mut().unwrap() {
                if t["categoryTagUid"] == tag["uid"] {
                    t["categoryTagUid"] = Value::Null
                }
            }
            self.extra.filter.clear();
            self.dirty = true;
        }
    }
    pub fn appearance(&mut self, ctx: &egui::Context) {
        let Some(v) = self.v.as_ref() else { return };
        let opts = &v.data["_ui"];
        let font = opts["font"].as_u64().unwrap_or(0).min(2) as usize;
        if self.extra.font != Some(font) {
            fonts(ctx, font);
            self.extra.font = Some(font)
        }
        self.extra.lang = opts["lang"].as_u64().unwrap_or(0).min(9) as usize;
        let dark = match opts["mode"].as_str() {
            Some("Light") => false,
            Some("Dark") => true,
            _ => ctx.system_theme() != Some(egui::Theme::Light),
        };
        let index = opts["theme"].as_u64().unwrap_or(1).min(4) as usize;
        let [r, g, b] = THEMES[index].1;
        let mut style = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        let color = Color32::from_rgb(r, g, b);
        style.selection.bg_fill = color.gamma_multiply(0.75);
        style.widgets.active.bg_fill = color;
        style.hyperlink_color = color;
        style.panel_fill = style.panel_fill.lerp_to_gamma(color, 0.065);
        ctx.set_visuals(style);
    }
}
pub fn controls(
    ui: &mut egui::Ui,
    r: &mut Value,
    task: bool,
    tags: &Value,
    find: &mut String,
) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for tag in tags.as_array().unwrap() {
            let id = &tag["uid"];
            let on = if task {
                r["categoryTagUid"] == *id
            } else {
                r["tagUids"].as_array().is_some_and(|a| a.contains(id))
            };
            if ui
                .selectable_label(on, tag["name"].as_str().unwrap_or("Tag"))
                .clicked()
            {
                if task {
                    r["categoryTagUid"] = if on { Value::Null } else { id.clone() }
                } else {
                    if !r["tagUids"].is_array() {
                        r["tagUids"] = json!([])
                    }
                    let ids = r["tagUids"].as_array_mut().unwrap();
                    if on {
                        ids.retain(|v| v != id)
                    } else {
                        ids.push(id.clone())
                    }
                }
                changed = true;
            }
        }
    });
    if task {
        ui.horizontal(|ui| {
            ui.label("Priority");
            for (n, label) in ["Low", "Normal", "High"].iter().enumerate() {
                if ui.selectable_label(r["priority"] == n, *label).clicked() {
                    r["priority"] = json!(n);
                    changed = true
                }
            }
        });
        if !r["subtasks"].is_array() {
            r["subtasks"] = json!([])
        }
        let items = r["subtasks"].as_array_mut().unwrap();
        let mut del = None;
        for (n, t) in items.iter_mut().enumerate() {
            ui.push_id(n, |ui| {
                ui.horizontal(|ui| {
                    let mut done = t["isCompleted"] == true;
                    let mut title = t["title"].as_str().unwrap_or("").to_owned();
                    if ui.checkbox(&mut done, "").changed() {
                        t["isCompleted"] = json!(done);
                        changed = true
                    }
                    if ui.text_edit_singleline(&mut title).changed() {
                        t["title"] = json!(title);
                        changed = true
                    }
                    if ui.small_button("×").clicked() {
                        del = Some(n)
                    }
                })
            });
        }
        if let Some(i) = del {
            items.remove(i);
            for (i, t) in items.iter_mut().enumerate() {
                t["position"] = json!(i)
            }
            changed = true
        }
        if ui.button("+ Subtask").clicked() {
            items.push(json!({"uid":uuid::Uuid::new_v4().to_string(),"title":"","isCompleted":false,"position":items.len()}));
            changed = true
        }
    } else {
        ui.horizontal_wrapped(|ui| {
            for (name, color) in [
                ("none", Color32::GRAY),
                ("red", Color32::LIGHT_RED),
                ("green", Color32::LIGHT_GREEN),
                ("blue", Color32::LIGHT_BLUE),
                ("yellow", Color32::YELLOW),
                ("orange", Color32::from_rgb(230, 114, 31)),
                ("pink", Color32::from_rgb(217, 95, 146)),
                ("purple", Color32::from_rgb(157, 98, 196)),
                ("teal", Color32::from_rgb(28, 146, 149)),
            ] {
                if ui
                    .selectable_label(r["color"] == name, RichText::new("●").color(color))
                    .on_hover_text(name)
                    .clicked()
                {
                    r["color"] = json!(name);
                    changed = true
                }
            }
            let mut size = r["textSize"].as_u64().unwrap_or(16);
            if ui
                .add(egui::Slider::new(&mut size, 10..=32).text("Size"))
                .changed()
            {
                r["textSize"] = json!(size);
                changed = true
            }
            let mut spacing = r["lineSpacing"].as_u64().unwrap_or(1);
            if ui
                .add(egui::Slider::new(&mut spacing, 0..=2).text("Spacing"))
                .changed()
            {
                r["lineSpacing"] = json!(spacing);
                changed = true
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (label, token) in [
                ("Heading", "# "),
                ("Quote", "> "),
                ("List", "- "),
                ("Sublist", "  - "),
                ("Check", "- [ ] "),
                ("Code", "```\n\n```"),
                ("Table", "| A | B |\n|---|---|\n|   |   |"),
                ("Link", "[title](https://)"),
                ("Rule", "---"),
            ] {
                if ui.small_button(label).clicked() {
                    r["value"] = json!(format!("{}\n{}", r["value"].as_str().unwrap_or(""), token));
                    changed = true
                }
            }
        });
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(find).hint_text("Find in note"));
            if !find.is_empty() {
                ui.label(format!(
                    "{} matches",
                    r["value"]
                        .as_str()
                        .unwrap_or("")
                        .matches(find.as_str())
                        .count()
                ));
            }
        });
    }
    changed
}
pub fn tr(lang: usize, key: &str) -> &str {
    static TEXT: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    TEXT.get_or_init(|| serde_json::from_str(include_str!("labels.json")).unwrap())[key][lang]
        .as_str()
        .unwrap_or(key)
}

pub fn fonts(ctx: &egui::Context, index: usize) {
    let choices: [&'static [u8]; 3] = [
        include_bytes!(
            "../../shared/src/commonMain/composeResources/font/source_sans3_variable.ttf"
        ),
        include_bytes!(
            "../../shared/src/commonMain/composeResources/font/ibm_plex_sans_variable.ttf"
        ),
        include_bytes!(
            "../../shared/src/commonMain/composeResources/font/playfair_display_variable.ttf"
        ),
    ];
    let mut defs = egui::FontDefinitions::default();
    defs.font_data.insert(
        "body".into(),
        egui::FontData::from_static(choices[index]).into(),
    );
    defs.font_data.insert(
        "arabic".into(),
        egui::FontData::from_static(include_bytes!(
            "../../desktopApp/src/desktopMain/resources/fonts/NotoSansArabic-Regular.ttf"
        ))
        .into(),
    );
    let family = defs
        .families
        .get_mut(&egui::FontFamily::Proportional)
        .unwrap();
    family.insert(0, "body".into());
    family.push("arabic".into());
    ctx.set_fonts(defs);
}
pub fn tint(n: &Value) -> Option<Color32> {
    Some(match n["color"].as_str()? {
        "red" => Color32::from_rgb(210, 82, 85),
        "green" => Color32::from_rgb(26, 158, 106),
        "blue" => Color32::from_rgb(44, 138, 211),
        "yellow" => Color32::from_rgb(201, 157, 22),
        "orange" => Color32::from_rgb(230, 114, 31),
        "pink" => Color32::from_rgb(217, 95, 146),
        "purple" => Color32::from_rgb(157, 98, 196),
        "teal" => Color32::from_rgb(28, 146, 149),
        _ => return None,
    })
}
