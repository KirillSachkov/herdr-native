//! Plain terminals are pages. Their lifetime is independent of the side panel.
use super::*;
use desk::{Console, Happened};
use std::collections::BTreeMap;

pub(in crate::native) struct Center {
    owner: Entity<Terminals>,
    model: Entity<Model>,
    focus: bool,
}

impl Center {
    pub(in crate::native) fn new(
        owner: Entity<Terminals>,
        model: Entity<Model>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&model, |s: &mut Self, model, event, cx| {
            if matches!(event, Happened::Page | Happened::Field) {
                s.focus = model.read(cx).desk.page.terminal().is_some();
                cx.notify();
            }
            if let Happened::EndConsole(key) = event {
                s.owner.update(cx, |p, cx| p.close_console(key, cx));
            }
        })
        .detach();
        if !model.read(cx).desk.kept.consoles.is_empty() {
            owner.update(cx, |p, cx| p.restore(&model, cx));
        }
        Self {
            owner,
            model,
            focus: true,
        }
    }
}

impl Render for Center {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.model.read(cx).desk.page.terminal();
        let view = selected
            .and_then(|key| self.owner.read(cx).main.get(key))
            .map(|p| p.view.clone());
        if std::mem::take(&mut self.focus)
            && let Some(view) = &view
        {
            view.read(cx).focus_target(cx).focus(window, cx);
        }

        div()
            .debug_selector(|| "main-terminal".into())
            .size_full()
            .overflow_hidden()
            .on_action(
                cx.listener(|s, action: &herdr_shell::action::ShellAction, window, cx| {
                    let Some(key) = s.model.read(cx).desk.page.terminal().map(str::to_owned) else {
                        return cx.propagate();
                    };
                    if action.id() == "native.end-terminal" {
                        return s.owner.update(cx, |p, cx| p.close_console(&key, cx));
                    }
                    let Some(pane) = s.owner.read(cx).main.get(&key) else {
                        return cx.propagate();
                    };
                    if !command(pane.view.clone(), action.id(), window, cx) {
                        cx.propagate()
                    }
                }),
            )
            .children(view.map(|v| crate::window::shown_terminal(&v, cx)))
    }
}

pub(super) fn command(
    view: Entity<TerminalView>,
    id: &str,
    window: &mut Window,
    cx: &mut gpui::App,
) -> bool {
    view.update(cx, |v, cx| {
        match id {
            "terminal.search" => v.open_search(window, cx),
            "terminal.copy" => return v.copy(cx),
            "terminal.paste" => v.paste(cx),
            "terminal.paste_image" => v.paste_image(cx),
            "terminal.select_all" => v.select_all(cx),
            _ => return false,
        }
        true
    })
}

struct Started {
    address: String,
    folder: PathBuf,
    from: Option<String>,
    row: Console,
}

fn restored(
    rows: &serde_json::Value,
    expected: &mut BTreeMap<String, Option<String>>,
) -> Vec<Started> {
    let mut list = Vec::new();
    for row in rows["terminals"].as_array().into_iter().flatten() {
        if row["labels"]["native"] != "main" || row["state"] != "live" {
            continue;
        }
        let Some(address) = row["address"]
            .as_str()
            .filter(|s| !s.is_empty() && !s.contains('/'))
        else {
            continue;
        };
        let Some(folder) = row["labels"]["native_project"]
            .as_str()
            .filter(|s| std::path::Path::new(s).is_absolute())
        else {
            continue;
        };
        let Some(from) = expected.remove(address) else {
            continue;
        };
        let opened = row["created_ms"].as_u64().unwrap_or_default();
        list.push(Started {
            address: address.into(),
            folder: row["cwd"].as_str().unwrap_or(folder).into(),
            from,
            row: Console::new(address.into(), folder.into(), opened),
        });
    }
    list
}

impl Terminals {
    pub(in crate::native) fn main_shell(
        &mut self,
        what: &Launch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(model) = self.model.as_ref().and_then(gpui::WeakEntity::upgrade) else {
            return;
        };
        let desk = &model.read(cx).desk;
        let page = desk.page.clone();
        let at = match what {
            Launch::In(path) => Some(path.clone()),
            _ => None,
        };
        let project = desk
            .open()
            .map_or_else(|| desk.kept.folder.clone(), |r| r.folder.clone());
        let display = terminal::initial_display(window);
        let sh = crate::window::shell();
        let core = self.main_core.clone().or_else(|| self.core.clone());
        let from = page.chat().map(str::to_string);
        let start = cx.background_executor().spawn(async move {
            let path = folder(at, &project).map_err(anyhow::Error::msg)?;
            let dir = path.to_string_lossy().into_owned();
            let core = match core {
                Some(core) => core,
                None => Core::connect()?,
            };
            let address = core.run(
                vec![sh, "-l".into()],
                Some(dir.clone()),
                json!({"native":"main","native_project":dir}),
                None,
                Some((80, 24)),
                display,
            )?;
            let row = Console::new(address.clone(), dir, feed::now());
            anyhow::Ok((
                core,
                Started {
                    address,
                    folder: path,
                    from,
                    row,
                },
            ))
        });
        cx.spawn(async move |owner, cx| {
            let result = start.await;
            let _ = owner.update(cx, |p, cx| match result {
                Ok((core, started)) => {
                    let show = model.read(cx).desk.page == page;
                    p.attach_main(core, started, &model, show, false, cx)
                }
                Err(e) => model.update(cx, |m, cx| m.say(format!("{e:#}"), cx)),
            });
        })
        .detach();
    }

    fn restore(&mut self, model: &Entity<Model>, cx: &mut Context<Self>) {
        let mut expected = model.read(cx).desk.kept.consoles.clone();
        let model = model.clone();
        let list = cx.background_executor().spawn(async move {
            let core = Core::connect()?;
            let rows = core.call("terminal.list", json!({}))?;
            let shells = restored(&rows, &mut expected);
            anyhow::Ok((core, shells, expected))
        });
        cx.spawn(async move |owner, cx| {
            let result = list.await;
            let _ = owner.update(cx, |p, cx| match result {
                Ok((core, shells, stale)) => {
                    for key in stale.keys() {
                        model.update(cx, |m, cx| m.console_ended(key, cx));
                    }
                    for started in shells {
                        let show = model.read(cx).desk.kept.visible_console.as_ref()
                            == Some(&started.address);
                        p.attach_main(core.clone(), started, &model, show, true, cx);
                    }
                }
                Err(e) => model.update(cx, |m, cx| m.say(format!("{e:#}"), cx)),
            });
        })
        .detach();
    }

    fn attach_main(
        &mut self,
        core: Arc<Core>,
        started: Started,
        model: &Entity<Model>,
        show: bool,
        resume: bool,
        cx: &mut Context<Self>,
    ) {
        let Started {
            address,
            folder,
            from,
            row,
        } = started;
        self.watch(core.clone(), cx);
        self.main_core = Some(core.clone());
        let view = cx
            .new(|cx| TerminalView::attach_with_mode(core, address.clone(), (80, 24), resume, cx));
        view.update(cx, |v, _| {
            v.cwd = Some(folder.clone());
            *v.link_handlers.borrow_mut() = links::handlers();
        });
        cx.subscribe(&view, |p, v, event, cx| {
            let key = v.read(cx).address.clone();
            match event {
                TerminalEvent::Ended => p.remove_main(&key, cx),
                TerminalEvent::Link(click) => {
                    if let Some(target) = links::destination(&key, click) {
                        cx.emit(Open(target))
                    }
                }
                _ => {}
            }
        })
        .detach();
        self.main.insert(
            address,
            Pane {
                program: None,
                folder,
                view,
            },
        );
        model.update(cx, |m, cx| m.attach_console(row, from, show, cx));
        cx.notify();
    }

    fn remove_main(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.main.remove(key).is_some()
            && let Some(model) = self.model.as_ref().and_then(gpui::WeakEntity::upgrade)
        {
            model.update(cx, |m, cx| m.console_ended(key, cx));
            cx.notify();
        }
    }

    fn close_console(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(pane) = self.main.get(key) else {
            return;
        };
        let Some(core) = self.main_core.clone() else {
            return;
        };
        let address = key.to_owned();
        let view = pane.view.clone();
        let end = cx
            .background_executor()
            .spawn(async move { core.call("terminal.kill", json!({"terminal":address})) });
        cx.spawn(async move |owner, cx| {
            let result = end.await;
            let _ = owner.update(cx, |p, cx| {
                let key = view.read(cx).address.clone();
                if !p.main.get(&key).is_some_and(|pane| pane.view == view) {
                    return;
                }
                match result {
                    Ok(_) => p.remove_main(&key, cx),
                    Err(e) => {
                        if let Some(model) = p.model.as_ref().and_then(gpui::WeakEntity::upgrade) {
                            model.update(cx, |m, cx| m.say(e.to_string(), cx))
                        }
                    }
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_remembered_local_main_shells_return() {
        let mut expected = BTreeMap::new();
        let mut rows = vec![];
        for (key, native, state) in [
            ("a", "main", "live"),
            ("b", "terminal", "live"),
            ("c", "main", "ended"),
            ("server/d", "main", "live"),
            ("e", "main", "live"),
        ] {
            rows.push(json!({"address":key,"labels":{"native":native,"native_project":"/shop"},"state":state}));
            if key != "e" {
                expected.insert(key.to_string(), Some("shop".to_string()));
            }
        }
        let shells = restored(&json!({"terminals":rows}), &mut expected);
        assert_eq!(shells.len(), 1);
        assert_eq!(shells[0].address, "a");
        assert_eq!(shells[0].from.as_deref(), Some("shop"));
        assert_eq!(expected.len(), 3);
    }
}
