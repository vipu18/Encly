use super::*;
fn render(raw: &str) -> Option<String> {
    let blocks: Vec<Value> = serde_json::from_str(raw).ok()?;
    let mut lines = vec![];
    for b in blocks {
        let t = b["text"].as_str().unwrap_or("");
        let kind = b["blockType"].as_str()?;
        match kind {
            "TEXT" => lines.push(t.into()),
            "H1" | "H2" | "H3" | "H4" => {
                lines.push(format!("{} {t}", "#".repeat(kind[1..].parse().ok()?)))
            }
            "QUOTE" => lines.push(format!("> {t}")),
            "CODE" => lines.push(format!("```\n{t}\n```")),
            "LINK" => lines.push(format!(
                "[{}]({})",
                b["block"]["title"].as_str().unwrap_or(""),
                b["block"]["url"].as_str().unwrap_or("")
            )),
            "SEPARATOR" => lines.push("---".into()),
            "TABLE" => {
                for (i, row) in b["rows"].as_array()?.iter().enumerate() {
                    let cols = row.as_array()?;
                    lines.push(format!(
                        "| {} |",
                        cols.iter()
                            .map(|v| v.as_str().unwrap_or(""))
                            .collect::<Vec<_>>()
                            .join(" | ")
                    ));
                    if i == 0 && b["hasHeader"] == true {
                        lines.push(format!("{}|", "|---".repeat(cols.len())));
                    }
                }
            }
            "LIST_NUMBER" | "LIST_BULLET" | "LIST_CHECK" => {
                for (i, item) in b["items"].as_array()?.iter().enumerate() {
                    let prefix = match item["kind"].as_str().unwrap_or(kind) {
                        "LIST_CHECK" => {
                            if item["isCheck"] == true {
                                "- [x] ".into()
                            } else {
                                "- [ ] ".into()
                            }
                        }
                        "LIST_NUMBER" => format!("{}. ", i + 1),
                        _ => "- ".into(),
                    };
                    lines.push(format!(
                        "{}{}{}",
                        "  ".repeat(item["level"].as_u64().unwrap_or(0).min(12) as usize),
                        prefix,
                        item["value"].as_str().unwrap_or("")
                    ));
                }
            }
            _ => return None,
        }
    }
    Some(lines.join("\n"))
}
pub fn restore(d: &mut Value) {
    d.as_object_mut().unwrap().remove("_ui");
    for n in d["notes"].as_array_mut().unwrap() {
        let raw = n["value"].as_str().unwrap_or("").to_owned();
        n.as_object_mut().unwrap().remove("_original");
        n.as_object_mut().unwrap().remove("_trashed");
        if let Some(s) = render(&raw) {
            n["_original"] = json!(raw);
            n["value"] = json!(s)
        }
    }
}
pub fn encode(n: &mut Value) {
    let text = n["value"].as_str().unwrap_or("");
    let raw=n["_original"].as_str().filter(|s|render(s).as_deref()==Some(text)).map(str::to_owned).unwrap_or_else(||{
 let mut blocks=vec![];
 for line in text.split('\n'){
 let mut kind="TEXT".to_string();let mut body=line;
 for (prefix,k)in [("# ","H1"),("## ","H2"),("### ","H3"),("#### ","H4"),("> ","QUOTE")]{if let Some(rest)=line.strip_prefix(prefix){kind=k.into();body=rest;break}}
 if line=="---"{blocks.push(json!({"blockType":"SEPARATOR"}))}
 else if let Some(value)=line.strip_prefix("- [ ] ").or_else(||line.strip_prefix("- [x] ")){
 blocks.push(json!({"blockType":"LIST_CHECK","items":[{"value":value,"isCheck":line.starts_with("- [x] ")}] }))}
 else{blocks.push(json!({"blockType":kind,"text":body}))}
 }
 serde_json::to_string(&blocks).unwrap()
 });
    n.as_object_mut().unwrap().remove("_original");
    n["value"] = json!(raw);
}
#[test]
fn preserved() {
    let original = r#"[{"blockType":"H2","text":"Demo"},{"blockType":"LIST_CHECK","items":[{"value":"done","isCheck":true}]}]"#;
    let mut data = json!({"notes":[{"value":original}]});
    restore(&mut data);
    assert_eq!(data["notes"][0]["value"], "## Demo\n- [x] done");
    encode(&mut data["notes"][0]);
    assert_eq!(data["notes"][0]["value"], original);
}
#[test]
#[ignore = "exchange via the upstream Kotlin codec"]
fn kotlin_exchange() {
    let words = "abandon ".repeat(11) + "about";
    let dir = PathBuf::from(std::env::var("EXCHANGE_DIR").unwrap());
    if dir.join("reply").exists() {
        let data = vault::import(&dir.join("reply"), &words).unwrap();
        assert_eq!(data["notes"][0]["title"], "Kotlin reply");
        assert_eq!(
            render(data["notes"][0]["value"].as_str().unwrap()).unwrap(),
            "# Interop\n- [x] done"
        );
    } else {
        let mut n = entry(false, 0);
        n["value"] = json!("# Interop\n- [x] done");
        let d = json!({"schema":6,"notes":[n],"tasks":[entry(true,0)],"tags":[],"exportedAt":now(),"settings":{}});
        vault::export(&dir.join("request"), &words, &transfer::portable(&d)).unwrap();
    }
}
