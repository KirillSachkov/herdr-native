//! Only appearance and input preferences cross profiles. Sessions, permissions,
//! local storage and executable mods stay in the profile that owns them.
use crate::{Kept, Shape};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn read(path: &Path) -> Result<Value> {
    match fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).with_context(|| path.display().to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}

fn save(path: &Path, value: &Value) -> Result<()> {
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

fn only(value: &Value, keys: &[&str]) -> Value {
    let mut map = json!({});
    for key in keys {
        if let Some(v) = value.get(*key) {
            map[*key] = v.clone();
        }
    }
    map
}

fn shape(v: &Value) -> Shape {
    let mut prefs = serde_json::to_value(Shape::default()).unwrap();
    for field in [
        "list", "group", "row", "branch", "mark", "under", "few", "count", "mine",
    ] {
        if let Some(value) = v.get(field) {
            let mut next = prefs.clone();
            next[field] = value.clone();
            if serde_json::from_value::<Shape>(next.clone()).is_ok() {
                prefs = next;
            }
        }
    }
    if let Some(icon) = v.get("icon") {
        let mut next = prefs.clone();
        next["sign"] = icon.clone();
        if serde_json::from_value::<Shape>(next.clone()).is_ok() {
            prefs = next;
        }
    }
    let mut s: Shape = serde_json::from_value(prefs).unwrap();
    s.threads_first = v["first"] == "threads";
    s.all_threads = v["lower"] == "all";
    s.calm_line = v["calm"] == "line";
    s.words = v["step"] != false;
    s.nest_two = v["nest"] == "two";
    s.one = v["unfold"] == "one";
    s.high = (100. * v["high"].as_f64().unwrap_or(1.))
        .round()
        .clamp(70., 170.) as u32;
    s.scale = (100. * v["scale"].as_f64().unwrap_or(1.))
        .round()
        .clamp(85., 130.) as u32;
    s.few = s.few.min(1000);
    s.sound()
}

pub fn preferences(shared: &Value) -> Kept {
    let mut kept = Kept::default();
    if let Some(id) = shared["kit.agent"].as_str().filter(|s| {
        s.len() <= 80
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    }) {
        kept.agent = id.to_owned();
    }
    kept.language = shared["native.language"]
        .as_str()
        .filter(|s| matches!(*s, "en" | "ru"))
        .map(String::from);
    kept.list.shape = shape(&shared["kit.look"]);
    if let Some(share) = shared["kit.share"].as_f64() {
        kept.list.share = share.clamp(0.15, 0.85) as f32
    }
    kept.list_hidden = shared["sidebar.collapsed"] == true;
    kept.panel.tree = shared["kit.tree"] == true;
    kept.panel.row = shared["kit.all"] == true;
    kept.panel.source = shared["kit.preview"] == false;
    if let Some(px) = shared["kit.split"].as_f64().filter(|n| *n > 0.) {
        kept.panel.split = px.clamp(48., 4096.) as f32;
    }
    if let Some(w) = shared[r#"["sidebar.width","kit"]"#].as_f64() {
        kept.sidebar = Some(w.clamp(180., 600.) as f32);
    }
    for (name, width) in shared["kit.widths"].as_object().into_iter().flatten() {
        if let Some(n) = width.as_f64() {
            let width = n.clamp(180., 1800.) as f32;
            match name.as_str() {
                "list" => kept.panel.names = width,
                "code" => kept.panel.code = width,
                _ => {
                    kept.panel.widths.insert(name.clone(), width);
                }
            }
        }
    }
    for (agent, choice) in shared["kit.taste"].as_object().into_iter().flatten() {
        if let Ok(settings) = serde_json::from_value(only(choice, &["model", "effort", "speed"])) {
            kept.choices.insert(agent.clone(), settings);
        }
    }
    kept
}

/// Create a fresh Herdr profile with an empty panel slot for the installers.
/// Never merge a live shared store into another instance.
pub fn prepare_profile(target: &Path, from: Option<&Path>) -> Result<()> {
    let layout = target.join("layouts/kit.json");
    if from.is_none() && layout.exists() {
        return Ok(());
    }
    if let Some(source) = from {
        ensure!(
            source.join("shared.json").is_file(),
            "missing Herdr profile"
        );
        ensure!(
            !target.exists() || fs::read_dir(target)?.next().is_none(),
            "choose an empty destination for import"
        );
        let s = read(&source.join("settings.json"))?;
        let shared = read(&source.join("shared.json"))?;
        let keys = read(&source.join("keys.json"))?;
        let settings = only(
            &s,
            &[
                "appearance",
                "theme",
                "colors",
                "font",
                "ui_font",
                "font_size",
                "font_weight",
                "font_weight_bold",
                "font_ligatures",
                "terminal_line_height",
                "terminal_cell_width",
                "terminal_scroll_speed",
                "zoom",
                "sounds",
                "minimum_contrast",
            ],
        );
        let prefs = only(
            &shared,
            &[
                "kit.look",
                "kit.share",
                "kit.taste",
                "kit.widths",
                "kit.font",
                "sidebar.collapsed",
                r#"["sidebar.width","kit"]"#,
            ],
        );
        let mut prefs = prefs;
        let agent = preferences(&shared).agent;
        if !agent.is_empty() {
            prefs["kit.agent"] = json!(agent);
        }
        // Read only the generated literal. No source code enters the profile.
        let locale = source.join("mods/kit/locale.js");
        if fs::symlink_metadata(&locale).is_ok_and(|m| m.is_file() && m.len() <= 4096)
            && let Ok(text) = fs::read_to_string(locale)
            && let Some(language) = text.lines().find_map(|line| match line.trim() {
                r#"export const locale = "ru";"# => Some("ru"),
                r#"export const locale = "en";"# => Some("en"),
                _ => None,
            })
        {
            prefs["native.language"] = json!(language);
        }
        // The global view switches are safe to carry over. Per-folder
        // trees, scope, files and review notes belong to the old profile.
        for key in ["kit.tree", "kit.all", "kit.preview"] {
            if let Some(value) = shared[key].as_bool() {
                prefs[key] = json!(value);
            }
        }
        if let Some(px) = shared["kit.split"].as_f64() {
            prefs["kit.split"] = json!(px);
        }
        prefs["kit.taste"] = serde_json::to_value(preferences(&prefs).choices)?;
        fs::create_dir_all(target.join("themes"))?;
        save(&target.join("settings.json"), &settings)?;
        save(&target.join("shared.json"), &prefs)?;
        save(
            &target.join("keys.json"),
            &only(&keys, &["layout:kit", "mod:kit", "terminal", "global"]),
        )?;
        let themes = source.join("themes");
        if themes.is_dir() {
            for file in fs::read_dir(themes)? {
                let file = file?;
                if file.file_type()?.is_file()
                    && file.path().extension().is_some_and(|ext| ext == "json")
                {
                    save(
                        &target.join("themes").join(file.file_name()),
                        &read(&file.path())?,
                    )?;
                }
            }
        }
    }
    fs::create_dir_all(target.join("layouts"))?;
    save(
        &layout,
        &json!({"id":"kit","type":"row","children":[{"id":"panel-body","type":"column","children":[]}]}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_preferences_travel_without_project_state() {
        let dir = tempfile::tempdir().unwrap();
        let other = dir.path().join("second");
        save(
            &dir.path().join("shared.json"),
            &json!({
                "kit.tree":true, "kit.all":true, "kit.preview":false, "kit.split":280,
                "kit.trees":{"/w/shop":"/w/site"}, "kit.view":{"root":"/w/shop"},
                "kit.notes":["private"], "kit.file": {"path":"shop.rs"}
            }),
        )
        .unwrap();
        prepare_profile(&other, Some(dir.path())).unwrap();
        let imported = read(&other.join("shared.json")).unwrap();
        let panel = preferences(&imported).panel;
        assert!(panel.tree && panel.row && panel.source);
        assert_eq!(panel.split, 280.);
        for key in ["kit.trees", "kit.view", "kit.notes", "kit.file"] {
            assert!(imported.get(key).is_none());
        }
        let defaults =
            preferences(&json!({"kit.tree":"yes","kit.all":1,"kit.preview":0,"kit.split":-23}));
        assert_eq!(defaults.panel, crate::panel::Panel::default());
        assert_eq!(preferences(&json!({"kit.split":1e90})).panel.split, 4096.);
    }

    #[test]
    fn only_preferences_cross_profiles() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source");
        let target = dir.path().join("other");
        fs::create_dir_all(source.join("themes")).unwrap();
        fs::create_dir_all(source.join("mods/kit")).unwrap();
        fs::write(
            source.join("mods/kit/locale.js"),
            "// generated\nexport const locale = \"ru\";\n",
        )
        .unwrap();
        let shared = json!({"kit.agent":"codex","kit.look":{"list":"split","row":"line","icon":"letters","group":"status","lower":"all","unfold":"many","v":2},"kit.taste":{"agent":{"model":"a","access":"full","effort":"high"}},"kit.here":{"cwd":"private"},"kit.draft":"draft","kit.widths":{"notes":504},"[\"sidebar.width\",\"kit\"]":373});
        save(&source.join("shared.json"), &shared).unwrap();
        save(
            &source.join("settings.json"),
            &json!({"zoom":1.5,"theme":"night","token":"secret"}),
        )
        .unwrap();
        save(
            &source.join("themes/night.json"),
            &json!({"background":"#181818"}),
        )
        .unwrap();
        prepare_profile(&target, Some(&source)).unwrap();
        let v = read(&target.join("shared.json")).unwrap();
        let kept = preferences(&v);
        assert!(v.get("kit.here").is_none() && v.get("kit.draft").is_none());
        assert_eq!(kept.agent, "codex");
        assert_eq!(kept.language.as_deref(), Some("ru"));
        assert!(!target.join("mods").exists());
        assert_eq!(kept.sidebar, Some(373.));
        assert_eq!(kept.panel.widths["notes"], 504.);
        assert_eq!(kept.choices["agent"].model.as_deref(), Some("a"));
        assert_eq!(kept.choices["agent"].access, None);
        assert!(kept.list.shape.all_threads);
        assert_eq!(kept.list.shape.list, crate::shape::List::Split);
        assert_eq!(
            read(&target.join("settings.json")).unwrap(),
            json!({"zoom":1.5,"theme":"night"})
        );
        assert!(target.join("themes/night.json").is_file());
        assert!(prepare_profile(&target, Some(&source)).is_err());
        assert_eq!(read(&source.join("shared.json")).unwrap(), shared);
        prepare_profile(&target, None).unwrap();
    }
}
