//! Neither test service has credentials. The model records requests and
//! the GPUI test platform records URLs without opening a browser.
use super::*;
use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, px};

fn ready() -> Resets {
    Resets {
        count: 2,
        until: Some(feed::now() + 2 * 86_400_000),
        offer: Some([1; 16]),
        state: ResetState::Ready,
    }
}

fn display(scene: &mut Scene, resets: Option<Resets>) {
    let now = feed::now();
    let codex = Plan {
        at: now,
        resets,
        limits: vec![
            Limit {
                span: Stretch::Hours(5),
                used: 42.,
                resets: Some(now + 132 * 60_000),
                ..Limit::default()
            },
            Limit {
                span: Stretch::Week,
                used: 100.,
                model: Some("Shop".into()),
                ..Limit::default()
            },
        ],
        ..Default::default()
    };
    scene.hear(vec![Word::News(News::Plans {
        plans: vec![("codex".into(), codex)],
        asking: false,
    })]);
    scene.frame(380);
}

fn opened(cx: &mut TestAppContext) -> Scene {
    let mut scene = Scene::with(cx, Head::default());
    scene.write("a preserved draft");
    scene.adapter(true);
    scene.press("limits-line");
    scene.frame(200);
    scene.asked();
    scene
}

fn requests(scene: &mut Scene) -> Vec<[u8; 16]> {
    scene
        .asked()
        .into_iter()
        .filter_map(|r| match r {
            Request::UseReset { offer } => Some(offer),
            _ => None,
        })
        .collect()
}

#[gpui::test]
fn plan_windows_show_time_left_exact_time_and_a_reduced_motion_balance(cx: &mut TestAppContext) {
    let mut scene = opened(cx);
    display(&mut scene, Some(ready()));
    let row = scene
        .tree()
        .into_iter()
        .find(|node| {
            node["aria"]["label"]
                .as_str()
                .is_some_and(|text| text.starts_with("codex · 5h · 58% · Resets "))
        })
        .expect("exact date and local time");
    assert_eq!(row["aria"]["description"], "resets in 2h 12m");
    let percent = |s: &mut Scene| {
        let track = s.cx.debug_bounds("limit-codex-0-track").unwrap().size.width;
        let bar = s.cx.debug_bounds("limit-codex-0-fill").unwrap().size.width;
        (100. * f32::from(bar) / f32::from(track)).round() as u8
    };
    assert_eq!(percent(&mut scene), 58);
    scene.cx.update(|_, cx| cx.set_reduce_motion(true));
    let mut plan = scene.model(|m| m.plan("codex").unwrap().clone());
    plan.limits[0].used = 91.;
    plan.limits[0].resets = Some(1);
    scene.hear(vec![Word::News(News::Plans {
        plans: vec![("codex".into(), plan)],
        asking: false,
    })]);
    scene.frame(16);
    assert_eq!(percent(&mut scene), 9);
    assert_eq!(
        scene.control("codex · 5h · 9% · –")["aria"]["role"],
        "Label"
    );
    assert!(requests(&mut scene).is_empty());
}

#[gpui::test]
fn daily_bars_keep_idle_days_and_scale_to_the_agents_own_peak(cx: &mut TestAppContext) {
    let mut scene = opened(cx);
    let days = scene.model(|m| m.week().to_vec());
    scene.hear(vec![Word::News(News::Tokens {
        days,
        models: vec![],
        used: vec![
            ("codex".into(), vec![0, 1, 50, 100, 25, 1, 0]),
            ("claude".into(), vec![3000; 7]),
        ],
    })]);
    let mut height = |id| scene.cx.debug_bounds(id).unwrap().size.height;
    assert_eq!(height("day-codex-0-bar"), px(2.));
    assert_eq!(height("day-codex-1-bar"), px(3.));
    assert_eq!(height("day-codex-2-bar"), px(8.));
    assert_eq!(height("day-codex-3-bar"), px(16.));
    assert_eq!(height("day-claude-3-bar"), px(16.));
    assert!(scene.sees("tokens-claude-21K"));
    assert_eq!(
        scene.control("claude · Tokens · 7 days · 21,000")["aria"]["role"],
        "Label"
    );
    let row = scene.cx.debug_bounds("tokens-claude").unwrap();
    for selector in ["day-claude-0-bar", "day-claude-6-bar", "tokens-claude-21K"] {
        let b = scene.cx.debug_bounds(selector).unwrap();
        assert!(
            b.top() >= row.top() && b.bottom() <= row.bottom(),
            "{selector} {b:?} in {row:?}"
        );
    }
}

#[gpui::test]
fn automatic_refresh_has_a_trailing_switch_in_the_compact_popup(cx: &mut TestAppContext) {
    let mut scene = opened(cx);
    let label = "At 0%, refresh when the limit resets";
    assert_eq!(scene.control(label)["aria"]["role"], "Switch");
    let panel = scene.cx.debug_bounds("limits-popup").unwrap();
    assert_eq!(panel.size.width, px(300.));
    let track = scene.cx.debug_bounds("limits-toggle").unwrap();
    assert!(track.left() > panel.center().x);
    let thumb = scene.cx.debug_bounds("limits-thumb").unwrap();
    assert!(thumb.center().x < track.center().x);
    scene.press("limits-thumb");
    assert_eq!(scene.control(label)["aria"]["toggled"], "True");
    let thumb = scene.cx.debug_bounds("limits-thumb").unwrap();
    assert!(thumb.center().x > track.center().x);
    assert!(scene.asked().is_empty());
}

#[gpui::test]
fn the_claude_page_and_a_manual_refresh_each_need_their_own_click(cx: &mut TestAppContext) {
    let mut scene = opened(cx);
    display(&mut scene, None);
    assert!(!scene.sees("codex-resets") && !scene.sees("reset-count"));
    assert!(scene.cx.opened_url().is_none());
    assert_eq!(scene.control("Refresh")["aria"]["role"], "Button");
    // The open project's delayed Changes request is independent of limits.
    assert!(
        scene
            .asked()
            .iter()
            .all(|r| matches!(r, Request::Changes { .. }))
    );
    scene.press("limits-refresh");
    assert!(scene.sees("limits-refreshing") && !scene.sees("limits-refresh"));
    assert_eq!(scene.asked(), [Request::Plans]);
    display(&mut scene, Some(Resets::default()));
    assert!(scene.sees("reset-count") && !scene.sees("codex-resets"));
    assert_eq!(scene.control("No resets")["aria"]["role"], "Label");
    assert!(scene.cx.opened_url().is_none());
    scene.press("claude-resets");
    assert_eq!(
        scene.cx.opened_url().as_deref(),
        Some("https://claude.ai/settings/usage")
    );
    assert_eq!(over(&scene), None);
    assert_eq!(scene.field(), "a preserved draft");
    assert!(requests(&mut scene).is_empty());
}

#[gpui::test]
fn codex_requires_the_same_offer_until_the_confirmation_click(cx: &mut TestAppContext) {
    let mut scene = opened(cx);
    let initial = ready();
    display(&mut scene, Some(initial));
    scene.press("codex-resets");
    assert!(scene.sees("reset-question"));
    let question = scene.control("Codex · Use one reset now?");
    let details = question["aria"]["description"].as_str().unwrap();
    assert!(details.contains("58% is still left.") && details.contains("good until"));
    scene.press("reset-cancel");
    assert!(requests(&mut scene).is_empty());
    scene.press("codex-resets");
    let other = Resets {
        offer: Some([2; 16]),
        ..initial
    };
    display(&mut scene, Some(other));
    assert!(!scene.sees("reset-confirm"));
    assert!(scene.sees("reset-cancel"));
    scene.press("reset-cancel");
    assert!(requests(&mut scene).is_empty());
    scene.press("codex-resets");
    scene.press("reset-confirm");
    assert_eq!(requests(&mut scene), [[2; 16]]);
    assert!(scene.sees("reset-result") && !scene.sees("codex-resets"));
    assert_eq!(
        scene.control("Resetting the limit…")["aria"]["role"],
        "Status"
    );
    scene.keys("escape");
    assert_eq!(scene.field(), "a preserved draft");
}

#[gpui::test]
fn a_refresh_cannot_rearm_an_old_confirmation(cx: &mut TestAppContext) {
    let mut scene = opened(cx);
    let initial = ready();
    display(&mut scene, Some(initial));
    scene.press("codex-resets");
    scene.keys("tab");
    scene.hear(vec![Word::News(News::Plans {
        plans: vec![],
        asking: true,
    })]);
    display(&mut scene, Some(initial));
    assert!(!scene.sees("reset-confirm"));
    // The vanished confirmation must not leave the keyboard in the draft.
    scene.activate("enter");
    assert_eq!(scene.field(), "a preserved draft");
    assert!(!scene.sees("reset-question"));
    assert!(requests(&mut scene).is_empty());
    scene.press("codex-resets");
    display(
        &mut scene,
        Some(Resets {
            count: 1,
            ..initial
        }),
    );
    assert!(!scene.sees("reset-confirm"));
    scene.keys("escape");
    assert_eq!(scene.field(), "a preserved draft");
    assert!(requests(&mut scene).is_empty());
}

#[gpui::test]
fn a_double_click_and_duplicate_reports_never_spend_a_second_reset(cx: &mut TestAppContext) {
    let mut scene = opened(cx);
    let first = ready();
    display(&mut scene, Some(first));
    scene.spoken_click("2 resets");
    let position = scene.cx.debug_bounds("reset-confirm").unwrap().center();
    let button = MouseButton::Left;
    let modifiers = Modifiers::default();
    scene.cx.simulate_event(MouseDownEvent {
        position,
        button,
        modifiers,
        click_count: 2,
        first_mouse: false,
    });
    scene.cx.simulate_event(MouseUpEvent {
        position,
        button,
        modifiers,
        click_count: 2,
    });
    scene.frame(30);
    assert!(scene.sees("reset-confirm") && requests(&mut scene).is_empty());
    scene.spoken_click("Use");
    assert_eq!(requests(&mut scene), [[1; 16]]);
    let retry = Resets {
        state: ResetState::Unknown,
        offer: Some([3; 16]),
        ..first
    };
    for _ in 0..2 {
        display(&mut scene, Some(retry));
    }
    assert_eq!(
        scene.control("Couldn’t confirm the reset")["aria"]["role"],
        "Status"
    );
    scene.spoken_click("Try again");
    assert!(scene.sees("reset-confirm") && requests(&mut scene).is_empty());
    scene.press("reset-confirm");
    assert_eq!(requests(&mut scene), [[3; 16]]);
    for (state, text) in [
        (ResetState::Reset, "Done, the limit is full again"),
        (
            ResetState::AlreadyRedeemed,
            "The reset has gone through, the limit is full again",
        ),
        (
            ResetState::NothingToReset,
            "The limit is already full, so the reset is still yours",
        ),
        (ResetState::NoCredit, "There are no resets left"),
        (
            ResetState::Changed,
            "The available resets changed. Check the latest limits.",
        ),
    ] {
        display(
            &mut scene,
            Some(Resets {
                state,
                offer: None,
                ..first
            }),
        );
        assert_eq!(scene.control(text)["aria"]["role"], "Status");
        assert!(!scene.sees("codex-resets") && !scene.sees("reset-confirm"));
        assert!(requests(&mut scene).is_empty());
    }
}

#[test]
fn reset_controls_are_reachable_in_both_languages_at_triple_zoom() {
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .env_remove("HERDR_NATIVE_LANG")
        .args([
            "--exact",
            "limits::resets::zoomed",
            "--ignored",
            "--nocapture",
        ])
        .status()
        .unwrap();
    assert!(status.success());
}

fn zoomed_click(scene: &mut Scene, id: &'static str) {
    let bounds = scene
        .cx
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"));
    let size = scene.cx.update(|window, _| window.viewport_size());
    assert!(
        bounds.top() >= px(0.)
            && bounds.bottom() <= size.height
            && bounds.left() >= px(0.)
            && bounds.right() <= size.width,
        "{id} {bounds:?} in {size:?}"
    );
    scene
        .cx
        .simulate_click(bounds.center().map(|p| p * 3.), Modifiers::default());
    scene.frame(35);
}

#[gpui::test]
#[ignore = "the parent test gives the application a private language"]
fn zoomed(cx: &mut TestAppContext) {
    for (choice, count, question) in [
        (Language::En, "2 resets", "Codex · Use one reset now?"),
        (Language::Ru, "2 сброса", "Codex · Потратить один сброс?"),
    ] {
        let mut scene = opened(cx);
        scene.hear(vec![Word::News(News::Language { choice })]);
        display(&mut scene, Some(ready()));
        scene.cx.simulate_resize(gpui::size(px(560.), px(420.)));
        scene.cx.update(|window, cx| {
            cx.set_reduce_motion(true);
            window.set_content_zoom(3., cx);
        });
        scene.frame(50);
        assert_eq!(scene.control(count)["aria"]["role"], "Button");
        // Refresh, the account page, then Codex.
        for _ in 0..3 {
            scene.keys("tab");
            scene.frame(30);
        }
        zoomed_click(&mut scene, "codex-resets");
        assert_eq!(scene.control(question)["aria"]["role"], "Status");
        assert!(requests(&mut scene).is_empty());
        zoomed_click(&mut scene, "reset-cancel");
        scene.activate("space");
        assert!(scene.sees("reset-confirm"));
        // Cancel is the initial focus. Reopening with the keyboard must
        // still require a distinct Tab and Enter before using one.
        scene.activate("enter");
        assert!(!scene.sees("reset-question"));
        scene.activate("space");
        assert!(scene.sees("reset-confirm") && requests(&mut scene).is_empty());
        scene.keys("tab");
        scene.activate("enter");
        assert_eq!(requests(&mut scene), [[1; 16]]);
        zoomed_click(&mut scene, "limits-toggle");
        assert!(scene.desk(|desk| desk.kept.limits_again));
        assert!(requests(&mut scene).is_empty());
        scene.keys("escape");
        assert_eq!(scene.field(), "a preserved draft");
    }
}
