//! Capacity belongs to the whole side panel, including parked folders.
use super::*;
use serde_json::Value;
use std::collections::HashSet;

const LIMIT: usize = 12;

fn full() -> anyhow::Error {
    anyhow::anyhow!(
        "{}",
        t(
            "Something runs in every one of them. Close one",
            "Во всех что-то работает. Закрой один из них"
        )
    )
}

// A shell at the front can still be waiting for background jobs. Only pay
// for the process table when reclaiming slots. Missing data is never idle.
#[cfg(unix)]
fn parents() -> Option<HashSet<u64>> {
    let output = std::process::Command::new("/bin/ps")
        .args(["-A", "-o", "ppid="])
        .output()
        .ok()?;
    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }
    std::str::from_utf8(&output.stdout)
        .ok()?
        .split_whitespace()
        .map(|s| s.parse().ok())
        .collect()
}

#[cfg(not(unix))]
fn parents() -> Option<HashSet<u64>> {
    None
}

fn idle(row: &Value, parents: &HashSet<u64>) -> Option<u64> {
    let pid = row["pid"].as_u64()?;
    let fg = &row["foreground"];
    (pid > 1
        && fg["pid"].as_u64() == Some(pid)
        && !fg["name"].as_str()?.trim_start_matches('-').is_empty()
        && live::status(row).program.is_none()
        && !parents.contains(&pid)
        && row["state"] == "live"
        && row["labels"]["native"] == "terminal")
        .then_some(pid)
}

fn candidate<'a>(
    list: &Value,
    sessions: &'a [Session],
    visible: Option<&str>,
    parents: &HashSet<u64>,
) -> Option<(&'a Session, u64)> {
    let rows = list["terminals"].as_array()?;
    sessions
        .iter()
        .filter(|s| Some(s.address.as_str()) != visible)
        .find_map(|s| {
            let row = rows.iter().find(|r| r["address"] == s.address)?;
            Some((s, idle(row, parents)?))
        })
}

/// Only addresses attached to this window at the time of the confirmation
/// are candidates. Core exit notifications handle removal from the pane list.
pub(super) fn retire(
    core: &Core,
    folder: &str,
    addresses: &HashSet<String>,
    still_hidden: impl Fn() -> bool,
) {
    let Ok(list) = core.call("terminal.list", json!({})) else {
        return;
    };
    let Some(children) = parents() else { return };
    for session in existing(&list) {
        if session.project != folder || !addresses.contains(&session.address) {
            continue;
        }
        let Some((_, pid)) = candidate(&list, std::slice::from_ref(&session), None, &children)
        else {
            continue;
        };
        if !still_hidden() {
            return;
        }
        let _ = close_idle(core, &session, pid, &still_hidden);
    }
}

fn close_idle(
    core: &Core,
    session: &Session,
    pid: u64,
    still_hidden: impl Fn() -> bool,
) -> anyhow::Result<()> {
    let params = json!({"terminal":session.address});
    let now = core.call("terminal.get", params.clone())?;
    if now["address"] != session.address
        || now["labels"]["native_project"] != session.project
        || idle(&now, &parents().ok_or_else(full)?) != Some(pid)
        || !still_hidden()
    {
        return Err(full());
    }
    core.call("terminal.kill", params)?;
    Ok(())
}

pub(super) fn make_room(
    core: &Core,
    list: &Value,
    sessions: &mut Vec<Session>,
    visible: Option<&str>,
) -> anyhow::Result<()> {
    if sessions.len() < LIMIT {
        return Ok(());
    }
    // Never close several shells on a single click after a downgrade.
    anyhow::ensure!(sessions.len() == LIMIT, "{}", full());
    let (session, pid) =
        candidate(list, sessions, visible, &parents().ok_or_else(full)?).ok_or_else(full)?;
    let address = session.address.clone();
    close_idle(core, session, pid, || true)?;
    sessions.retain(|s| s.address != address);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shells() -> Value {
        let rows: Vec<_> = (1..=12)
            .rev()
            .map(|n| {
                json!({
                    "address":format!("t{n}"),"pid":100+n,"created_ms":n,"state":"live",
                    "labels":{"native":"terminal","native_project":if n%2==0{"/shop"}else{"/site"}},
                    "foreground":{"pid":100+n,"name":"-zsh"}
                })
            })
            .collect();
        json!({"terminals":rows})
    }

    #[test]
    fn oldest_hidden_shell_without_work_across_folders() {
        let mut list = shells();
        let rows = list["terminals"].as_array_mut().unwrap();
        rows[10]["foreground"]["name"] = json!("cargo");
        rows[9]["foreground"] = Value::Null;
        rows[8]["foreground"]["pid"] = json!(999);
        rows[7]["pid"] = Value::Null;
        let sessions = existing(&list);
        let (quiet, _) = candidate(&list, &sessions, Some("t1"), &HashSet::from([106])).unwrap();
        assert_eq!(quiet.address, "t7");
    }

    #[test]
    fn no_kill_when_every_slot_is_busy_or_the_shell_changed() {
        let mut list = shells();
        for row in list["terminals"].as_array_mut().unwrap() {
            row["foreground"]["name"] = json!("vim");
        }
        let mut sessions = existing(&list);
        let core = crate::hc::with_test_rpc(|q| {
            assert_eq!(q["method"], "terminal.get");
            let mut now = shells()["terminals"][11].take();
            now["foreground"]["name"] = json!("sleep");
            Some(Ok(now))
        });
        assert!(make_room(&core, &list, &mut sessions, None).is_err());
        assert_eq!(sessions.len(), LIMIT);
        assert!(make_room(&core, &shells(), &mut sessions, None).is_err());
        sessions.pop();
        make_room(&core, &list, &mut sessions, None).unwrap();
    }

    /// Only scripts/test-native-terminal starts this in a fresh Core.
    #[test]
    #[ignore]
    #[cfg(unix)]
    fn capacity_in_a_private_core() {
        let home = std::env::home_dir().unwrap().canonicalize().unwrap();
        assert!(home.starts_with("/private/tmp") || home.starts_with("/tmp"));
        assert!(std::env::var("HC_SESSION").unwrap().starts_with("test-"));
        let core = Core::connect().unwrap();
        let list = || core.call("terminal.list", json!({})).unwrap();
        assert!(existing(&list()).is_empty());
        let mut own = vec![];
        for n in 0..LIMIT {
            let cmd = match n {
                0 => vec!["/bin/sleep".into(), "60".into()],
                2 => vec!["/bin/sh".into(), "-c".into(), "sleep 60 & wait".into()],
                _ => vec!["/bin/sh".into(), "-i".into()],
            };
            let address = core
                .run(
                    cmd,
                    Some(home.to_string_lossy().into_owned()),
                    json!({"native":"terminal","native_project":home,"native_lease":format!("shop-{n}")}),
                    None,
                    None,
                    json!({}),
                )
                .unwrap();
            own.push(address);
        }
        let mut current = list();
        for _ in 0..100 {
            if current["terminals"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| row["foreground"]["pid"].is_number())
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
            current = list();
        }
        let mut sessions = existing(&current);
        assert_eq!(sessions.len(), LIMIT);
        assert!(sessions.iter().all(|s| own.contains(&s.address)));
        let protected = Some(own[1].as_str());
        let (oldest, _) =
            candidate(&current, &sessions, protected, &parents().unwrap()).expect("idle shells");
        assert_eq!(oldest.address, own[3]);
        make_room(&core, &current, &mut sessions, protected).unwrap();
        let remaining = existing(&list());
        assert_eq!(remaining.len(), LIMIT - 1);
        assert!(remaining.iter().all(|s| s.address != own[3]));
        let hidden = remaining
            .iter()
            .filter(|s| Some(s.address.as_str()) != protected)
            .map(|s| s.address.clone())
            .collect::<HashSet<_>>();
        retire(&core, &home.to_string_lossy(), &hidden, || false);
        assert_eq!(existing(&list()).len(), LIMIT - 1);
        retire(&core, &home.to_string_lossy(), &hidden, || true);
        let remaining = existing(&list());
        assert_eq!(
            remaining.iter().map(|s| &s.address).collect::<HashSet<_>>(),
            own[..3].iter().collect()
        );
        assert!(super::super::return_chat(&core, "expired").is_err());
        assert_eq!(existing(&list()).len(), 3);
        super::super::return_chat(&core, "shop-0").unwrap();
        let remaining = existing(&list());
        assert_eq!(
            remaining.iter().map(|s| &s.address).collect::<HashSet<_>>(),
            own[1..3].iter().collect()
        );
        for s in remaining {
            assert!(own.contains(&s.address));
            core.call("terminal.kill", json!({"terminal":s.address}))
                .unwrap();
        }
    }

    #[gpui::test]
    #[ignore = "scripts/test-native-terminal provides a private Core"]
    fn plus_reclaims_one_hidden_shell_and_explains_a_full_panel(cx: &mut gpui::TestAppContext) {
        use gpui::{MouseButton, VisualTestContext};
        use std::{fs, time::Duration};
        let home = std::env::home_dir().unwrap().canonicalize().unwrap();
        assert!(home.starts_with("/private/tmp") || home.starts_with("/tmp"));
        assert!(std::env::var("HC_SESSION").unwrap().starts_with("test-"));
        assert_eq!(std::env::var("SHELL").unwrap(), "/bin/sh");
        cx.executor().allow_parking();
        let core = Core::connect().unwrap();
        let list = || core.call("terminal.list", json!({})).unwrap();
        assert!(existing(&list()).is_empty());
        let work = home.join("checkout");
        let parked = home.join("parked");
        fs::create_dir(&work).unwrap();
        fs::create_dir(&parked).unwrap();
        let mut own = vec![];
        for n in 0..LIMIT {
            let command = if n == 1 {
                vec!["/bin/sh".into(), "-i".into()]
            } else {
                vec!["/bin/sleep".into(), "60".into()]
            };
            own.push(
                core.run(
                    command,
                    Some(parked.to_string_lossy().into_owned()),
                    json!({"native":"terminal","native_project":parked}),
                    None,
                    None,
                    json!({}),
                )
                .unwrap(),
            );
        }
        let step = Duration::from_millis(25);
        for _ in 0..120 {
            if list()["terminals"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["address"] == own[1] && r["foreground"]["pid"] == r["pid"])
            {
                break;
            }
            std::thread::sleep(step);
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
        let window = cx.add_window(|_, _| Terminals {
            project: work.to_string_lossy().into_owned(),
            ..Default::default()
        });
        let panel = window.root(cx).unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        let wait = |cx: &mut VisualTestContext| {
            std::thread::sleep(step);
            cx.executor().advance_clock(step);
            cx.run_until_parked();
        };
        let add = |cx: &mut VisualTestContext| {
            let at = cx.debug_bounds("new-terminal").unwrap().center();
            cx.simulate_mouse_down(at, MouseButton::Left, Default::default());
            cx.simulate_mouse_up(at, MouseButton::Left, Default::default());
            for _ in 0..120 {
                wait(cx);
                if !panel.read_with(cx, |p, _| p.starting) {
                    return;
                }
            }
            panic!("terminal start took too long");
        };
        cx.run_until_parked();
        add(cx);
        let visible = panel.read_with(cx, |p, cx| {
            assert!(p.error.is_none(), "{:?}", p.error);
            assert_eq!(p.panes.len(), 1);
            p.panes[0].view.read(cx).address.clone()
        });
        let remaining = || {
            existing(&list())
                .into_iter()
                .map(|s| s.address)
                .collect::<HashSet<_>>()
        };
        let mut expected = own.into_iter().collect::<Vec<_>>();
        expected[1] = visible;
        let expected = expected.into_iter().collect::<HashSet<_>>();
        assert_eq!(remaining(), expected);
        // Even when the foreground is the only quiet shell it is protected.
        add(cx);
        assert!(cx.debug_bounds("terminal-error").is_some());
        assert_eq!(remaining(), expected);
        cx.simulate_input("sleep 60");
        cx.simulate_keystrokes("enter");
        for _ in 0..120 {
            wait(cx);
            if cx.debug_bounds("terminal-running-0-true").is_some() {
                break;
            }
        }
        assert!(cx.debug_bounds("terminal-running-0-true").is_some());
        add(cx);
        assert_eq!(
            panel.read_with(cx, |p, _| p.error.clone()),
            Some(full().to_string())
        );
        assert!(cx.debug_bounds("terminal-error").is_some());
        assert_eq!(remaining(), expected);
        for id in expected {
            core.call("terminal.kill", json!({"terminal":id})).unwrap();
        }
    }
}
