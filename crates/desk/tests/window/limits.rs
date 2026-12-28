use super::*;

#[gpui::test]
fn plans_preserve_the_old_windows_reason_and_each_agents_seven_token_labels(
    cx: &mut TestAppContext,
) {
    let mut scene = Scene::with(cx, Head::default());
    scene.adapter(true);
    let known = Plan {
        at: feed::now(),
        error: Some("offline".into()),
        limits: vec![
            Limit {
                span: Stretch::Hours(5),
                used: 42.,
                ..Limit::default()
            },
            Limit {
                span: Stretch::Week,
                model: Some("Shop".into()),
                used: 105.,
                ..Limit::default()
            },
        ],
    };
    scene.hear(vec![Word::News(News::Plans {
        plans: vec![("claude".into(), known)],
        asking: false,
    })]);
    scene.press("limits-line");
    scene.frame(150);
    let days = scene.model(|m| m.week().to_vec());
    assert_eq!(days.len(), 8);
    assert_eq!(
        scene.control("claude · 5h · 58% · –")["aria"]["role"],
        "Label"
    );
    assert_eq!(
        scene.control("claude · Shop · Week · 0% · –")["aria"]["role"],
        "Label"
    );
    assert_eq!(
        scene.control("claude · Limits unavailable")["aria"]["description"],
        "offline"
    );
    assert_eq!(
        scene.control("claude · Tokens · 7 days · …")["aria"]["role"],
        "Label"
    );
    let deliver = |claude, codex| {
        Word::News(News::Tokens {
            days: days.clone(),
            used: vec![("claude".into(), claude), ("codex".into(), codex)],
        })
    };
    scene.hear(vec![deliver(vec![], vec![0; 7])]);
    assert_eq!(
        scene.control("claude · Tokens · 7 days · Unavailable")["aria"]["role"],
        "Label"
    );
    let used = vec![0, 1, 21, 21, 1, 1, 1234];
    scene.hear(vec![deliver(used.clone(), vec![3000; 7])]);
    assert_eq!(
        scene.control("claude · Tokens · 7 days · 1,279")["aria"]["role"],
        "Label"
    );
    assert_eq!(
        scene.control("codex · Tokens · 7 days · 21,000")["aria"]["role"],
        "Label"
    );
    assert_eq!(scene.model(Model::most_tokens), 3000);
    for (n, at) in days[..7].iter().enumerate() {
        let date = jiff::Timestamp::from_millisecond(*at as i64)
            .unwrap()
            .to_zoned_datetime(jiff::tz::TimeZone::system())
            .date();
        let day = feed::lang::day(date);
        let tokens = if n == 6 {
            "1,234".to_owned()
        } else {
            used[n].to_string()
        };
        for (agent, amount) in [("claude", tokens.as_str()), ("codex", "3,000")] {
            let label = format!("{agent} · {day} · Tokens: {amount}");
            assert_eq!(scene.control(&label)["aria"]["role"], "Image");
        }
    }
}

#[gpui::test]
fn the_context_meter_matches_its_menu_and_warns_only_above_eighty_five_percent(
    cx: &mut TestAppContext,
) {
    let head = |used| Head {
        context: Some((used, 200_000)),
        ..Default::default()
    };
    let mut scene = Scene::with(cx, head(120_000));
    scene.adapter(true);
    assert_eq!(
        scene.control("Context: 120K of 200K, 60%")["aria"]["role"],
        "Meter"
    );
    scene.press("context");
    assert!(scene.sees("menu: Context: 120K of 200K, 60%"));
    scene.keys("escape");
    scene.tell("a", head(170_000));
    assert!(scene.sees("context-room") && !scene.sees("context-full"));
    scene.tell("a", head(170_001));
    assert!(scene.sees("context-full") && !scene.sees("context-room"));
    scene.tell("a", head(0));
    assert!(!scene.sees("context"));
}

#[gpui::test]
fn the_refresh_preference_survives_reopening_a_window_without_scheduling_a_turn(
    cx: &mut TestAppContext,
) {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("window.json");
    let mut scene = Scene::new(cx, Some(file.clone()), vec![]);
    assert!(!scene.desk(|desk| desk.kept.limits_again));
    scene.press("limits-line");
    let _ = scene.asked();
    scene.press("limits-again");
    scene.frame(500);
    assert!(scene.asked().is_empty());
    drop(scene);
    let mut restored = Scene::new(cx, Some(file), vec![]);
    assert!(restored.desk(|desk| desk.kept.limits_again));
    restored.press("limits-line");
    assert!(!restored.sees("work-cancel-resume"));
    assert!(
        !restored
            .asked()
            .iter()
            .any(|ask| matches!(ask, Request::ContinueAfterLimit { .. }))
    );
}
