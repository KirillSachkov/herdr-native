//! The desk owns one contiguous range of the GPUI keymap. Replacing it
//! keeps platform and input bindings and removes even abandoned chords.
use super::{Mapping, bind, herdr};
use crate::{Host, Shell};
use gpui::{App, Context};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

type Stamp = Option<(SystemTime, u64)>;

#[derive(Default)]
struct Keys {
    profile: Value,
    own: Mapping,
}

struct Files {
    native: PathBuf,
    profile: Option<PathBuf>,
    seen: [Stamp; 2],
}

fn stamp(file: &Path) -> Stamp {
    let meta = std::fs::metadata(file).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn read<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Option<T> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(T::default()),
        Err(_) => None,
    }
}

impl Files {
    fn stamps(&self) -> [Stamp; 2] {
        [stamp(&self.native), self.profile.as_deref().and_then(stamp)]
    }

    // Only read a file when its stamp changes. During a partial save, keep
    // using the previous valid map, including the person's disabled keys.
    fn poll(&mut self) -> Option<Keys> {
        let next = self.stamps();
        if self.seen == next {
            return None;
        }
        let profile = match self.profile.as_deref() {
            Some(path) if next[1].is_some() => {
                let mut v: Value = read(path)?;
                if !v.is_object() {
                    return None;
                }
                super::platform_keys(&mut v, super::MAC);
                v
            }
            _ => Value::Null,
        };
        let own = read(&self.native)?;
        self.seen = next;
        Some(Keys { profile, own })
    }
}

struct Bindings {
    host: Rc<dyn Host>,
    start: usize,
    end: usize,
    keys: Keys,
}

impl Bindings {
    fn apply(&mut self, shell: &mut Shell, cx: &mut App) {
        let table = herdr(&self.keys.profile)
            .into_iter()
            .chain(self.keys.own.clone())
            .filter_map(|(key, cmd)| Some((super::normalized(super::MAC, &key)?, cmd)))
            .collect();
        bind(table, cx);
        let panels = self
            .host
            .bind_panels(&shell.tabs.guests, &self.keys.profile, cx);
        shell.tabs.shortcuts.clear();
        for (id, key) in panels.tabs {
            shell.guest_key(&id, &key);
        }
        let mut commands = indexmap::IndexMap::<String, Vec<String>>::new();
        for (id, key) in panels.commands {
            commands.entry(id).or_default().push(super::plain(&key));
        }
        shell.tabs.commands = commands.into_iter().collect();
        self.end = cx.key_bindings().borrow().bindings().len();
    }

    fn replace(&mut self, shell: &mut Shell, keys: Keys, cx: &mut Context<Shell>) {
        // The stamp changed. Equal JSON objects can still have a
        // different first shortcut, the one shown on buttons.
        let bindings: Vec<_> = cx.key_bindings().borrow().bindings().cloned().collect();
        if bindings.len() < self.end {
            return;
        }
        self.keys = keys;
        cx.clear_key_bindings();
        cx.bind_keys(bindings[..self.start].iter().cloned());
        let end = self.end;
        self.apply(shell, cx);
        cx.bind_keys(bindings.into_iter().skip(end));
        cx.notify();
    }
}

impl Shell {
    pub fn watch_keys(&mut self, native: PathBuf, host: Rc<dyn Host>, cx: &mut Context<Self>) {
        let mut files = Files {
            native,
            profile: host.keyboard(),
            seen: [None, None],
        };
        let mut bindings = Bindings {
            host,
            start: cx.key_bindings().borrow().bindings().len(),
            end: 0,
            keys: files.poll().unwrap_or_default(),
        };
        bindings.apply(self, cx);
        cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let (next, change) = cx
                    .background_executor()
                    .spawn(async move {
                        let change = files.poll();
                        (files, change)
                    })
                    .await;
                files = next;
                if let Some(keys) = change {
                    if shell
                        .update(cx, |s, cx| bindings.replace(s, keys, cx))
                        .is_err()
                    {
                        break;
                    }
                } else if shell.upgrade().is_none() {
                    break;
                }
            }
        })
        .detach();
    }
}
