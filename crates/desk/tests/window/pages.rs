//! From one conversation to another, and what stands in the place of one.

use super::*;
use talk::wire::Refusal;

fn text(id: &str, over: bool) -> Item {
    Item {
        id: id.into(),
        at: 1,
        end: None,
        over,
        body: Body::Text {
            text: format!("Words of {id}."),
        },
    }
}

fn told(chat: &str, items: Vec<Item>, head: Head) -> Vec<Word> {
    vec![Word::News(News::Chat {
        chat: chat.into(),
        start: 0,
        items,
        head: Box::new(head),
    })]
}

impl Scene {
    /// The first of three threads on the screen, with an answer in it.
    fn three(cx: &mut TestAppContext) -> Self {
        let rows = ["a", "b", "c"].map(|c| row(c, 1, Status::Idle));
        let mut scene = Self::new(cx, None, rows.into());
        scene.go(Page::Chat("a".into()));
        scene.hear(told("a", vec![text("a1", true)], Head::default()));
        scene.asked();
        scene
    }
}

#[gpui::test]
fn the_conversation_before_stays_until_the_next_one_is_ready(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.go(Page::Chat("b".into()));
    assert!(scene.sees("last"));
    // A newer press wins.
    scene.go(Page::Chat("c".into()));
    scene.hear(told("b", vec![text("b1", true)], Head::default()));
    assert!(scene.sees("last"));
    scene.pass(210);
    scene.hear(told("c", vec![text("c1", true)], Head::default()));
    assert!(!scene.sees("last") && !scene.sees("comes-in"));
    let open = |scene: &Scene| scene.model(|m| m.here().map(|o| o.chat.clone()));
    assert_eq!(open(&scene).as_deref(), Some("c"));
    assert_eq!(scene.model(|m| m.notice.clone()), None);
    // One that takes long is waited for on an empty page, and does not pop up.
    scene.rows(vec![row("d", 1, Status::Idle)], &[]);
    scene.go(Page::Chat("d".into()));
    scene.pass(230);
    assert!(!scene.sees("last"));
    scene.hear(told("d", vec![text("d1", true)], Head::default()));
    assert!(scene.sees("comes-in"));
    // It has the keyboard all along.
    scene.write("hi");
    assert_eq!(scene.field(), "hi");
}

#[gpui::test]
fn an_empty_page_says_why(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.go(Page::Chat("b".into()));
    scene.hear(told("b", vec![], Head::default()));
    assert!(scene.sees("blank: Write the first message"));
    scene.hear(vec![Word::Away("no engine".into())]);
    scene.go(Page::Chat("c".into()));
    assert!(scene.sees("blank: no engine"));
}

#[gpui::test]
fn the_folder_is_read_before_the_panel_is_asked_for(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    scene.go(Page::Chat("b".into()));
    scene.pass(200);
    let is_read = |r: &Request| matches!(r, Request::Changes { .. });
    assert!(!scene.asked().iter().any(is_read));
    // Only of the one the person stays with.
    scene.go(Page::Chat("c".into()));
    scene.pass(310);
    let read = Request::Changes {
        folder: "/w/shop".into(),
    };
    let asked = scene.asked();
    let asked: Vec<_> = asked.iter().filter(|r| is_read(r)).collect();
    assert_eq!(asked, [&read]);
}

#[gpui::test]
fn a_conversation_open_elsewhere_goes_on_in_a_copy(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    assert!(!scene.sees("away"));
    let mut other = row("a", 1, Status::Idle);
    other.live = Some(Live {
        app: "cli".into(),
        ..Live::default()
    });
    scene.rows(vec![other], &[]);
    assert!(scene.sees("away"));
    scene.press("away-copy");
    let asked = scene.asked();
    let copy = |r: &Request| matches!(r, Request::Copy { of, before: None, .. } if of == "a");
    assert!(asked.iter().any(copy), "{asked:?}");
}

#[gpui::test]
fn changing_agent_from_an_error_card_sends_the_request_or_continues(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    let item = |id: &str, body| Item {
        id: id.into(),
        at: 1,
        end: None,
        over: false,
        body,
    };
    for worked in [false, true] {
        let mut items = vec![item(
            "u",
            Body::User(Said {
                transition: None,
                text: "inspect".into(),
                files: vec!["/w/shop/plan.md".into()],
                mid: false,
                reached: Reached::Taken,
                turn: Some("t".into()),
            }),
        )];
        if worked {
            items.push(text("draft", false));
        }
        items.push(item(
            "x",
            Body::Error(Problem {
                why: Why::Other,
                text: "stopped".into(),
            }),
        ));
        scene.hear(told("a", items, Head::default()));
        scene.press("continue-with-codex");
        let asked = scene.asked();
        let Some(Request::Pass { next, message, .. }) =
            asked.iter().find(|r| matches!(r, Request::Pass { .. }))
        else {
            panic!("{asked:?}")
        };
        assert_eq!(next.agent, "codex");
        assert_eq!(
            message.text,
            if worked {
                "Go on from where you stopped"
            } else {
                "inspect"
            }
        );
        assert_eq!(message.files.is_empty(), worked);
    }
    let mut absent = agent("codex");
    absent.installed = false;
    scene.hear(vec![Word::News(News::Agent(absent))]);
    assert!(!scene.sees("continue-with-codex"));
}

#[gpui::test]
fn a_message_nothing_came_of_is_sent_again_in_its_place(cx: &mut TestAppContext) {
    let mut scene = Scene::three(cx);
    let said = Said {
        transition: None,
        text: "go".into(),
        files: vec!["/w/shop/plan.md".into()],
        mid: false,
        reached: Reached::Taken,
        turn: Some("t".into()),
    };
    let item = |id: &str, body| Item {
        id: id.into(),
        at: 1,
        end: None,
        over: false,
        body,
    };
    let problem = Problem {
        why: Why::Other,
        text: "it broke".into(),
    };
    let items = vec![
        text("a1", true),
        item("u", Body::User(said)),
        item("x", Body::Error(problem)),
    ];
    scene.hear(told("a", items, Head::default()));
    assert!(scene.sees("fault: it broke"));
    scene.press("again: Try again");
    let asked = scene.asked();
    let [
        Request::Rewrite {
            instead, message, ..
        },
    ] = &asked[..]
    else {
        panic!("{asked:?}");
    };
    let is = (instead.as_str(), message.text.as_str(), &message.files[..]);
    assert_eq!(is, ("u", "go", &["/w/shop/plan.md".to_owned()][..]));
    // The agent has it no longer: the words are in the field.
    let error = Some(Refusal::NoReturn);
    scene.hear(vec![Word::News(News::Reply {
        to: scene.last.get(),
        error,
    })]);
    assert_eq!(scene.field(), "go");
}
