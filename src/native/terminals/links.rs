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
                    file = found;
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
            let link = if addr.contains('/') {
                crate::links::remote_url(raw)?
            } else {
                crate::links::resolve(raw, Some(&dir), false)
            };
            let click = link.click(&handlers())?;
            destination(addr, &click)
        };
        let path = file.to_str().unwrap();
        let home = std::env::home_dir().unwrap();
        assert_eq!(
            to("t1", "~/"),
            Some(Leads::File(Place {
                path: home.to_string_lossy().into(),
                ..Place::default()
            }))
        );
        assert!(crate::links::remote_url("~/").is_none());
        assert!(crate::links::remote_url(path).is_none());
        assert!(crate::links::remote_url(&format!("file://{path}")).is_none());
        assert_eq!(
            to("remote/t1", "https://example.org/shop"),
            Some(Leads::Page("https://example.org/shop".into()))
        );
        let page = dir.join("part #2.html");
        std::fs::write(&page, "site").unwrap();
        let name = page.to_str().unwrap();
        let suffix = "?q=buy#cart";
        let url = places::file_url(name, suffix);
        assert_eq!(
            to("t1", &url),
            Some(Leads::File(Place {
                path: name.into(),
                suffix: suffix.into(),
                ..Place::default()
            }))
        );
        assert_eq!(to("remote/t1", &url), None);
        let at = Some(Leads::File(Place {
            path: path.into(),
            line: Some(12),
            ..Place::default()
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

    #[gpui::test]
    fn pointer_links_respect_the_originating_machine(cx: &mut gpui::TestAppContext) {
        use crate::terminal::{TerminalEvent, TerminalView};
        use feed::look::Look;
        use gpui::*;
        struct Root {
            terminal: Entity<TerminalView>,
            clicks: Vec<Leads>,
        }
        impl Render for Root {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().size_full().child(self.terminal.clone())
            }
        }
        cx.update(|cx| {
            gpui_base::init(cx);
            if std::env::var_os("NATIVE_DARK").is_some() {
                Look::dark()
            } else {
                Look::light()
            }
            .install(cx);
        });
        let dir = crate::test_tmp().join("clicks");
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("shop.rs");
        std::fs::write(&file, "pub fn shop() {}").unwrap();
        let path = file.to_str().unwrap();
        let body = format!(
            "./shop.rs:12:8\r\n\x1b]8;;file://{path}#L8\x1b\\shop.rs\x1b]8;;\x1b\\\r\n\x1b]8;;cursor://file{path}:7\x1b\\editor\x1b]8;;\x1b\\\r\nhttps://example.org/shop"
        );
        for address in ["t1", "site/t1"] {
            let (root, cx) = cx.add_window_view(|_, cx| {
                let terminal = cx.new(|cx| {
                    let mut view = TerminalView::attach_with_mode(
                        crate::hc::offline(),
                        address.into(),
                        (80, 10),
                        false,
                        cx,
                    );
                    view.cwd = Some(dir.clone());
                    view.remote_urls_only = true;
                    *view.link_handlers.borrow_mut() = handlers();
                    view.fixture_text(body.as_bytes());
                    view
                });
                cx.subscribe(&terminal, move |r: &mut Root, _, event, cx| {
                    if let TerminalEvent::Link(click) = event
                        && let Some(result) = destination(address, click)
                    {
                        r.clicks.push(result);
                        cx.notify();
                    }
                })
                .detach();
                Root {
                    terminal,
                    clicks: vec![],
                }
            });
            cx.run_until_parked();
            let modifiers = Modifiers {
                platform: cfg!(target_os = "macos"),
                control: !cfg!(target_os = "macos"),
                ..Default::default()
            };
            for row in 0..4 {
                let pos = root.read_with(cx, |r, cx| {
                    r.terminal.read(cx).fixture_position(3., row as f32)
                });
                cx.simulate_mouse_move(pos, None, modifiers);
                cx.simulate_mouse_down(pos, MouseButton::Left, modifiers);
                cx.simulate_mouse_up(pos, MouseButton::Left, modifiers);
                cx.run_until_parked();
            }
            root.read_with(cx, |r, _| {
                let mut expected = Vec::new();
                if address == "t1" {
                    for line in [12, 8, 7] {
                        expected.push(Leads::File(Place {
                            path: path.into(),
                            line: Some(line),
                            ..Place::default()
                        }));
                    }
                }
                expected.push(Leads::Page("https://example.org/shop".into()));
                assert_eq!(r.clicks, expected, "{address}");
            });
        }
    }
}
