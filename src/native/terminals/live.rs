//! A single Core subscription feeds visible and parked terminals. No per-tab timer.
use super::*;
use crate::hc::{EventLines, Stream};
use std::collections::HashMap;

#[derive(Default, Debug, Eq, PartialEq)]
pub(super) struct Status {
    pub(super) program: Option<String>,
    pub(super) cwd: Option<PathBuf>,
}

pub(super) fn status(row: &serde_json::Value) -> Status {
    let fg = &row["foreground"];
    let program = fg["name"]
        .as_str()
        .map(|name| name.trim_start_matches('-'))
        .filter(|name| {
            !matches!(
                name.to_ascii_lowercase().as_str(),
                "" | "sh"
                    | "bash"
                    | "zsh"
                    | "fish"
                    | "nu"
                    | "dash"
                    | "ksh"
                    | "tcsh"
                    | "pwsh"
                    | "powershell"
                    | "powershell.exe"
                    | "pwsh.exe"
                    | "login"
            )
        })
        .map(str::to_owned);
    let cwd = fg["cwd"]
        .as_str()
        .filter(|s| s.starts_with('/'))
        .or_else(|| row["cwd"].as_str().filter(|s| s.starts_with('/')))
        .map(PathBuf::from);
    Status { program, cwd }
}

struct Channel(Arc<Core>, u32);

impl Drop for Channel {
    fn drop(&mut self) {
        self.0.detach(self.1);
    }
}

impl Terminals {
    pub(super) fn watch(&mut self, core: Arc<Core>, cx: &mut Context<Self>) {
        if self.watcher.is_some() {
            return;
        }
        let subscribe = cx.background_executor().spawn({
            let core = core.clone();
            async move { core.subscribe() }
        });
        self.watcher = Some(cx.spawn(async move |panel, cx| {
            let Ok((channel, events, snapshot)) = subscribe.await else {
                return;
            };
            let _channel = Channel(core.clone(), channel);
            let mut lines = EventLines::new(&snapshot);
            loop {
                let rows = lines.live();
                let mut states: HashMap<_, _> = rows["terminals"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|row| {
                        matches!(row["labels"]["native"].as_str(), Some("terminal" | "main"))
                    })
                    .filter_map(|row| Some((row["address"].as_str()?, status(row))))
                    .collect();
                if panel
                    .update(cx, |panel, cx| {
                        let mut redraw = false;
                        let active: HashMap<_, _> = panel
                            .groups
                            .iter()
                            .map(|(k, g)| (g.active.clone(), k.clone()))
                            .collect();
                        for p in panel
                            .panes
                            .iter_mut()
                            .chain(panel.others.values_mut().flat_map(|(panes, _)| panes))
                            .chain(panel.main.values_mut())
                        {
                            let view = p.view.read(cx);
                            let Some(now) = states.remove(view.address.as_str()) else {
                                continue;
                            };
                            let moved = now.cwd != view.cwd;
                            if (moved || p.program != now.program)
                                && let Some(model) =
                                    panel.model.as_ref().and_then(gpui::WeakEntity::upgrade)
                                && let Some(address) = active.get(&view.address)
                            {
                                let address = address.clone();
                                model.update(cx, |m, cx| {
                                    m.console_activity(
                                        &address,
                                        now.program.clone(),
                                        now.cwd.as_deref(),
                                        cx,
                                    )
                                });
                            }
                            if moved {
                                p.view.update(cx, |v, _| v.cwd.clone_from(&now.cwd));
                                redraw = true;
                            }
                            if p.program != now.program {
                                p.program = now.program;
                                redraw = true;
                            }
                        }
                        if redraw {
                            cx.notify()
                        }
                    })
                    .is_err()
                {
                    break;
                }
                loop {
                    let Ok(Stream::Data(bytes)) = events.recv().await else {
                        return;
                    };
                    let update = lines.push(&bytes);
                    core.credit(channel, bytes.len());
                    if update.terminals {
                        break;
                    }
                }
            }
        }));
    }
}

pub(super) fn label<'a>(name: &'a str, counts: &mut HashMap<&'a str, usize>) -> String {
    let n = counts.entry(name).or_default();
    *n += 1;
    if *n == 1 {
        name.into()
    } else {
        format!("{name} {n}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn foreground_and_folder_name_tabs_and_number_repeated_names() {
        for name in [
            "-bash",
            "sh",
            "zsh",
            "fish",
            "nu",
            "dash",
            "ksh",
            "tcsh",
            "pwsh",
            "PowerShell",
            "powershell.exe",
            "pwsh.exe",
            "login",
            "",
        ] {
            let row = json!({"foreground":{"name":name}, "cwd":"/shop"});
            assert_eq!(
                status(&row),
                Status {
                    program: None,
                    cwd: Some("/shop".into())
                }
            );
        }
        let row = json!({"foreground":{"name":"cargo","cwd":"/shop/site"}, "cwd":"/shop"});
        assert_eq!(
            status(&row),
            Status {
                program: Some("cargo".into()),
                cwd: Some("/shop/site".into())
            }
        );
        let mut counts = HashMap::new();
        assert_eq!(
            ["shop", "cargo", "shop", "shop", "cargo"].map(|s| label(s, &mut counts)),
            ["shop", "cargo", "shop 2", "shop 3", "cargo 2"]
        );
    }
}
