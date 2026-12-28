//! Observe the separate profile while this shell exists. Watch directories,
//! not individual files, so an editor can replace a file by renaming it.
use super::*;
use notify::{EventKind, RecursiveMode, Watcher as _};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

fn files(watcher: &mut notify::RecommendedWatcher, root: &Path) {
    for name in ["themes", "layouts"] {
        let path = root.join(name);
        let _ = watcher.unwatch(&path);
        if path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            let _ = watcher.watch(&path, RecursiveMode::NonRecursive);
        }
    }
}

fn read(root: &Path, appearance: WindowAppearance) -> Option<settings::NativeTheme> {
    let person = std::fs::read_to_string(root.join("settings.json")).ok()?;
    let style = std::fs::read(root.join("layouts/kit.json")).ok()?;
    let dark = matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    settings::NativeTheme::read(&person, &serde_json::from_slice(&style).ok()?, dark)
}

pub(in crate::native) fn watch(window: &Window, cx: &mut Context<Shell>) {
    let Ok(root) = mods::app_dir().canonicalize() else {
        return;
    };
    let (wake, changes) = async_channel::bounded(1);
    let base = root.clone();
    let reset = Arc::new(AtomicBool::new(false));
    let directories = reset.clone();
    let Ok(mut watcher) =
        notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let mut relevant = true;
            let mut reattach = true;
            if let Ok(event) = event
                && !event.need_rescan()
            {
                if matches!(event.kind, EventKind::Access(_)) {
                    return;
                }
                relevant = false;
                reattach = false;
                for path in event
                    .paths
                    .iter()
                    .filter_map(|p| p.strip_prefix(&base).ok())
                {
                    reattach |= path == Path::new("themes") || path == Path::new("layouts");
                    relevant |= path == Path::new("settings.json")
                        || path == Path::new("layouts/kit.json")
                        || path.starts_with("themes")
                            && path.extension().is_some_and(|e| e == "json");
                }
            }
            if reattach {
                directories.store(true, Ordering::Release);
            }
            if relevant || reattach {
                let _ = wake.try_send(());
            }
        })
    else {
        return;
    };
    if watcher.watch(&root, RecursiveMode::NonRecursive).is_err() {
        return;
    }
    files(&mut watcher, &root);
    let task = cx.spawn_in(window, async move |shell, cx| {
        while changes.recv().await.is_ok() {
            cx.background_executor()
                .timer(Duration::from_millis(100))
                .await;
            let _ = changes.try_recv();
            if reset.swap(false, Ordering::AcqRel) {
                files(&mut watcher, &root);
            }
            let Ok(mode) = shell.update_in(cx, |_, window, _| window.appearance()) else {
                break;
            };
            let folder = root.clone();
            let next = cx
                .background_executor()
                .spawn(async move { read(&folder, mode) })
                .await;
            let Some(next) = next.filter(|_| changes.is_empty()) else {
                continue;
            };
            let _ = shell.update_in(cx, |_, window, cx| {
                if mode == window.appearance()
                    && let Some(dark) = next.install()
                {
                    colours(dark).install(cx);
                    cx.refresh_windows();
                }
            });
        }
    });
    cx.on_release(move |_, _| drop(task)).detach();
}
