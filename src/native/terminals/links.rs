//! Route validated terminal links through the same viewer as a chat.
use crate::links::{Click, Handlers, Target};
use feed::places::{self, Leads, Place};
use serde_json::json;

pub(super) fn handlers() -> Handlers {
    let rules = serde_json::from_value::<Vec<crate::links::Rule>>(json!([
        {"kind":"file","pattern":".+"},
        {"kind":"url","pattern":".+"}
    ]))
    .expect("native terminal rules");
    vec![("desk".into(), rules.into())]
}

pub(in crate::native) struct Open(pub Leads);

pub(super) fn destination(address: &str, click: &Click) -> Option<Leads> {
    let data = &click.handlers.iter().find(|(id, _)| id == "desk")?.1;
    let raw = data["raw"].as_str()?;
    match click.native.as_ref()? {
        Target::File(path) if !address.contains('/') => {
            // The core resolver has already checked the full name first. A
            // literal trailing :12 belongs to the file when that file exists.
            let name = path.components().collect::<std::path::PathBuf>();
            let mut file = Place {
                path: name.to_str()?.into(),
                ..Place::default()
            };
            if raw.starts_with("file://") {
                let found = places::place(raw);
                if found.path == file.path {
                    file.line = found.line;
                    file.to = found.to;
                }
            } else {
                file.line = data["line"].as_u64().and_then(|line| line.try_into().ok());
            }
            Some(Leads::File(file))
        }
        Target::Url(url) if !url.to_ascii_lowercase().starts_with("file:") => {
            match places::leads(url)? {
                Leads::Page(page) => Some(Leads::Page(page)),
                Leads::File(place)
                    if !address.contains('/')
                        && std::path::Path::new(&place.path).is_absolute() =>
                {
                    Some(Leads::File(place))
                }
                Leads::Out(out) if out.starts_with("mailto:") => Some(Leads::Out(out)),
                _ => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terminal_files_keep_lines_and_remote_paths_stay_remote() {
        let dir = crate::test_tmp().join("terminal-links");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("site.rs");
        std::fs::write(&file, "pub fn shop() {}").unwrap();
        let to = |addr: &str, raw: &str| {
            let click =
                crate::links::resolve(raw, Some(&dir), addr.contains('/')).click(&handlers())?;
            destination(addr, &click)
        };
        let path = file.to_str().unwrap();
        let at = Some(Leads::File(Place {
            path: path.into(),
            line: Some(12),
            to: None,
        }));
        for raw in [
            "./site.rs:12:8".to_owned(),
            format!("file://{path}#L12"),
            format!("vscode://file{path}:12"),
            format!("cursor://file{path}:12"),
        ] {
            assert_eq!(to("t1", &raw), at, "{raw}");
            assert_eq!(to("remote/t1", &raw), None);
        }
        assert_eq!(
            to("t1", "https://example.org/shop"),
            Some(Leads::Page("https://example.org/shop".into()))
        );
        for raw in [
            "javascript:alert(1)",
            "file://remote/site.rs",
            "./absent.rs:5",
            "data:text/html,test",
        ] {
            assert_eq!(to("t1", raw), None);
        }
        std::fs::write(dir.join("site.rs:12"), "").unwrap();
        assert_eq!(
            to("t1", "./site.rs:12"),
            Some(Leads::File(Place {
                path: format!("{path}:12"),
                ..Place::default()
            }))
        );
    }
}
