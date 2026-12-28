//! Project lists cross profiles only on request. Sessions, permissions,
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
    client::create_private(path, &serde_json::to_vec_pretty(value)?)?;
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

fn project(s: &str, windows: bool) -> Option<std::borrow::Cow<'_, str>> {
    if s.contains('\0') {
        return None;
    }
    if windows {
        #[cfg(windows)]
        let path = std::borrow::Cow::Owned(client::place::wire(Path::new(s)));
        #[cfg(not(windows))]
        let path = feed::places::slash(s);
        feed::places::windows_path(&path).then_some(path)
    } else {
        s.starts_with('/').then_some(std::borrow::Cow::Borrowed(s))
    }
}

fn projects(shared: &Value, prefs: &mut Value, windows: bool) -> talk::wire::Projects {
    use talk::wire::{Projects, Turn};
    let mut list = Projects::default();
    for (key, turn) in [
        ("kit.projects", Turn::Add),
        ("kit.pins.projects", Turn::Pin),
        ("kit.projects.gone", Turn::Hide),
    ] {
        for p in shared[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter_map(|s| project(s, windows))
        {
            if turn == Turn::Pin {
                list.turn(&p, Turn::Add);
            }
            list.turn(&p, turn);
        }
    }
    let visible = |p: &str| !list.hidden.iter().any(|h| h == p);
    for key in ["kit.project", "kit.focus", "kit.one"] {
        if key == "kit.one" && shared[key] == "" {
            prefs[key] = json!("");
        } else if let Some(p) = shared[key]
            .as_str()
            .and_then(|s| project(s, windows))
            .filter(|s| visible(s))
        {
            prefs[key] = json!(p);
        }
    }
    for (p, state) in shared["kit.folds"].as_object().into_iter().flatten() {
        if state.is_boolean()
            && let Some(p) = project(p, windows).filter(|s| visible(s))
        {
            prefs["kit.folds"][p.as_ref()] = state.clone();
        }
    }
    list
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
    let path = |key: &str| {
        shared[key]
            .as_str()
            .and_then(|s| project(s, cfg!(windows)))
            .map(|s| s.into_owned())
    };
    kept.folder = path("kit.project").unwrap_or_default();
    kept.list.only = path("kit.focus");
    kept.list.one = if shared["kit.one"] == "" {
        Some(String::new())
    } else {
        path("kit.one")
    };
    for (p, state) in shared["kit.folds"].as_object().into_iter().flatten() {
        if let Some(p) = project(p, cfg!(windows))
            && let Some(open) = state.as_bool()
        {
            kept.list.fold(&p, open);
        }
    }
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
    prepare(target, from, None)
}

/// Import a profile together with the project list into two fresh homes.
pub fn prepare_with_projects(target: &Path, from: &Path, state: &Path) -> Result<()> {
    ensure!(
        !state.try_exists()?
            || (state.symlink_metadata()?.is_dir() && fs::read_dir(state)?.next().is_none()),
        "choose an empty engine home for import"
    );
    let home = client::Home::at(state.to_owned())?;
    ensure!(
        fs::read_dir(home.path())?.next().is_none(),
        "choose an empty engine home for import"
    );
    let lock = home.open_lock()?;
    lock.try_lock().context("engine already running")?;
    ensure!(!home.journal().try_exists()?, "engine already started");
    prepare(target, Some(from), Some(&home))
}

fn prepare(target: &Path, from: Option<&Path>, home: Option<&client::Home>) -> Result<()> {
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
        let mut keys = read(&source.join("keys.json"))?;
        crate::keys::platform_keys(&mut keys, cfg!(target_os = "macos"));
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
        if let Some(home) = home {
            let list = projects(&shared, &mut prefs, cfg!(windows));
            save(&home.first_projects(), &json!(list))?;
        }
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
            &only(
                &keys,
                &[
                    "layout:kit",
                    "mod:kit",
                    "terminal",
                    "global",
                    "mod:task-kit",
                    "mod:skill-library",
                    "mod:wiki-kit",
                ],
            ),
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
    fn windows_project_aliases_share_visibility_selection_and_folding() {
        let shared = json!({
            "kit.projects": [r"D:\Чай с мятой\shop", "D:/Чай с мятой/shop", r"\\server\share\site",
                             r"C:relative", "/unix", "C:/bad\0path", r"\\.\pipe\shop"],
            "kit.pins.projects": [r"D:\Чай с мятой\shop", "//server/share/site"],
            "kit.projects.gone": [r"\\server\share\site"],
            "kit.project": r"D:\Чай с мятой\shop",
            "kit.focus": "//server/share/site",
            "kit.folds": {r"D:\Чай с мятой\shop":true, "//server/share/site":false}
        });
        let mut prefs = json!({});
        let list = projects(&shared, &mut prefs, true);
        assert_eq!(list.added, ["D:/Чай с мятой/shop"]);
        assert_eq!(list.pinned, list.added);
        assert_eq!(list.hidden, ["//server/share/site"]);
        assert_eq!(
            prefs,
            json!({
                "kit.project": "D:/Чай с мятой/shop",
                "kit.folds":{"D:/Чай с мятой/shop":true}
            })
        );
    }
    #[test]
    fn project_import_is_explicit_and_respects_hidden_folders() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let from = temp.path();
        let other = from.join("plain");
        let target = from.join("trial");
        let state = from.join("engine");
        let prefix = if cfg!(windows) { "C:/w" } else { "/w" };
        let shop = format!("{prefix}/shop");
        let site = format!("{prefix}/site");
        let hidden = format!("{prefix}/hidden");
        save(
            &from.join("shared.json"),
            &json!({
                "kit.project":shop, "kit.focus":site, "kit.one":"",
                "kit.projects":[site,site,"relative",hidden,false],
                "kit.projects.gone":[hidden],
                "kit.pins.projects":[shop,hidden,site],
                "kit.folds":{(shop.clone()):false,(site.clone()):true,(hidden.clone()):true,"kids-chat":true,(format!("{prefix}/bad")):7},
                "kit.pins.threads":["chat"], "kit.draft":"draft", "kit.here":{"cwd":"private"}
            }),
        )?;
        prepare_profile(&other, Some(from))?;
        assert!(!fs::read_to_string(other.join("shared.json"))?.contains("/w/"));
        prepare_with_projects(&target, from, &state)?;
        let shared = read(&target.join("shared.json"))?;
        let kept = preferences(&shared);
        assert_eq!(kept.folder, shop);
        assert_eq!(kept.list.only.as_deref(), Some(site.as_str()));
        assert_eq!(kept.list.one.as_deref(), Some(""));
        assert_eq!(kept.list.folds.len(), 2);
        assert!(!kept.list.folds[&shop] && kept.list.folds[&site]);
        for k in ["kit.projects", "kit.pins.threads", "kit.draft", "kit.here"] {
            assert!(shared.get(k).is_none());
        }
        let file = client::Home::at(state.clone())?.first_projects();
        let list: talk::wire::Projects = serde_json::from_slice(&fs::read(&file)?)?;
        assert_eq!(list.added, [site.as_str(), shop.as_str()]);
        assert_eq!(list.pinned, [shop, site]);
        assert_eq!(list.hidden, [hidden]);
        assert!(list.used.is_empty());
        assert!(prepare_with_projects(&from.join("retry"), from, &state).is_err());
        assert!(!from.join("retry").exists());
        assert_eq!(json!(list), read(&file)?);
        Ok(())
    }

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
    fn key_order_and_disables_cross_once_without_touching_either_map() {
        let home = tempfile::tempdir().unwrap();
        let target = home.path().join("other");
        let from = home.path().join("from");
        fs::create_dir(&from).unwrap();
        save(&from.join("shared.json"), &json!({})).unwrap();
        let original = r#"{
            "layout:kit": {"f9":"kit.new","f7":"kit.new","cmd-n":null},
            "mod:kit": {"cmd-w":"kit.close"},
            "mod:task-kit":{"ctrl-j":"task-kit.next"},
            "mod:wiki-kit":{"ctrl-k":null},
            "mod:skill-library":{"ctrl-l":"skill-library.help"},
            "mod:unknown":{"ctrl-k":"unknown.open"}
        }"#;
        fs::write(from.join("keys.json"), original).unwrap();
        prepare_profile(&target, Some(&from)).unwrap();
        let file = target.join("keys.json");
        let keys = read(&file).unwrap();
        let order: Vec<_> = keys["layout:kit"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(order, ["f9", "f7", "cmd-n"]);
        assert!(keys["layout:kit"]["cmd-n"].is_null());
        for section in ["mod:task-kit", "mod:wiki-kit", "mod:skill-library"] {
            assert_eq!(
                keys[section],
                read(&from.join("keys.json")).unwrap()[section]
            );
        }
        assert!(keys.get("mod:unknown").is_none());
        let before = fs::read(&file).unwrap();
        prepare_profile(&target, None).unwrap();
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(
            fs::read_to_string(from.join("keys.json")).unwrap(),
            original
        );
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
