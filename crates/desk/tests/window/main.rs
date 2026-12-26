//! The window as the person meets it: keys and presses go in, requests to the
//! engine come out. The engine is played by the test; in `whole` it is real.

mod whole;

use client::Word;
use desk::{Desk, Model, Page, Shell, keys};
use feed::look::Look;
use gpui::{AppContext, Entity, Modifiers, TestAppContext, VisualTestContext};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use talk::wire::*;
use talk::*;

type Asked = Rc<RefCell<Vec<Request>>>;

struct Scene {
    cx: VisualTestContext,
    shell: Entity<Shell>,
    asked: Asked,
}

fn row(chat: &str, opened: Time, status: Status) -> Row {
    Row {
        chat: chat.into(),
        agent: "claude".into(),
        folder: "/w/shop".into(),
        settings: Settings::default(),
        title: Title::Words(format!("thread {chat}")),
        line: String::new(),
        status,
        ended: Ended::No,
        unread: false,
        back: false,
        turn: 7,
        since: 0,
        opened,
        pinned: 0,
        updated: opened,
    }
}

fn agent(id: &str) -> AgentRow {
    let model = |id: &str, efforts: &[&str]| talk::Model {
        id: id.into(),
        name: id.into(),
        efforts: efforts.iter().map(|e| e.to_string()).collect(),
        ..talk::Model::default()
    };
    AgentRow {
        agent: id.into(),
        name: id.into(),
        installed: true,
        can: Can {
            steer: true,
            ..Can::default()
        },
        offers: Offers {
            models: vec![model("big", &["low", "high"]), model("small", &[])],
            commands: vec![],
        },
    }
}

fn message(id: &str, text: &str) -> Message {
    Message {
        id: id.into(),
        text: text.into(),
        ..Message::default()
    }
}

fn leave(id: &str) -> Ask {
    let act = Act::Run {
        command: "rm x".into(),
        about: String::new(),
    };
    Ask {
        id: id.into(),
        from: None,
        what: AskWhat::Leave {
            act,
            edits: vec![],
            why: String::new(),
            always: None,
            only_no: false,
            rights: vec![],
        },
    }
}

impl Scene {
    /// A window over an engine with two agents and these threads.
    fn new(cx: &mut TestAppContext, file: Option<PathBuf>, rows: Vec<Row>) -> Self {
        let asked = Asked::default();
        cx.update(|cx| {
            gpui_base::init(cx);
            keys(cx);
            Look::light().install(cx);
        });
        let to = asked.clone();
        let model = cx.new(|cx| Model::new(move |r| to.borrow_mut().push(r), file, cx));
        let window = cx.add_window(|window, cx| Shell::new(model, window, cx));
        let shell = window.root(cx).unwrap();
        let cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        let mut scene = Self { cx, shell, asked };
        scene.hear(vec![
            Word::Here,
            Word::News(News::Agent(agent("claude"))),
            Word::News(News::Agent(agent("codex"))),
            Word::News(News::Rows { rows, gone: vec![] }),
        ]);
        scene
    }

    fn hear(&mut self, words: Vec<Word>) {
        let model = self.shell.read_with(&self.cx, |s, _| s.model.clone());
        self.cx
            .update(|_, cx| model.update(cx, |model, cx| model.hear(words, cx)));
        self.cx.run_until_parked();
    }

    /// The engine tells a chat whole.
    fn tell(&mut self, chat: &str, head: Head) {
        let news = News::Chat {
            chat: chat.into(),
            start: 0,
            items: vec![],
            head: Box::new(head),
        };
        self.hear(vec![Word::News(news)]);
    }

    /// A thread on the screen with this going on in it.
    fn with(cx: &mut TestAppContext, head: Head) -> Self {
        let mut scene = Self::new(cx, None, vec![row("a", 1, head.status)]);
        scene.go(Page::Chat("a".into()));
        scene.tell("a", head);
        scene.asked.take();
        scene
    }

    fn go(&mut self, page: Page) {
        let model = self.shell.read_with(&self.cx, |s, _| s.model.clone());
        self.cx
            .update(|_, cx| model.update(cx, |model, cx| model.go(page, cx)));
        self.cx.run_until_parked();
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn write(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn press(&mut self, what: &'static str) {
        let bounds = self.cx.debug_bounds(what);
        let bounds = bounds.unwrap_or_else(|| panic!("{what} is not on the screen"));
        self.cx
            .simulate_click(bounds.center(), Modifiers::default());
        self.cx.run_until_parked();
    }

    /// With the right button.
    fn press_right(&mut self, what: &'static str) {
        let at = self.cx.debug_bounds(what).unwrap().center();
        let (right, none) = (gpui::MouseButton::Right, Modifiers::default());
        self.cx.simulate_mouse_down(at, right, none);
        self.cx.simulate_mouse_up(at, right, none);
        self.cx.run_until_parked();
        assert!(self.model(|m| m.menu.is_some()));
    }

    /// Rows of the engine that are new or changed.
    fn rows(&mut self, rows: Vec<Row>, gone: &[&str]) {
        let gone = gone.iter().map(|c| c.to_string()).collect();
        self.hear(vec![Word::News(News::Rows { rows, gone })]);
    }

    fn sees(&mut self, what: &'static str) -> bool {
        self.cx.debug_bounds(what).is_some()
    }

    fn field(&self) -> String {
        self.shell
            .read_with(&self.cx, |s, cx| s.composer.read(cx).draft(cx).text)
    }

    fn model<R>(&self, read: impl FnOnce(&Model) -> R) -> R {
        self.shell
            .read_with(&self.cx, |s, cx| read(s.model.read(cx)))
    }

    fn desk<R>(&self, read: impl FnOnce(&Desk) -> R) -> R {
        self.model(|m| read(&m.desk))
    }

    /// What was asked of the engine since the last time.
    fn asked(&mut self) -> Vec<Request> {
        self.asked.take()
    }

    fn sent(&mut self) -> Vec<(String, bool)> {
        let sent = |r| match r {
            Request::Send { message, now, .. } => Some((message.text, now)),
            _ => None,
        };
        self.asked().into_iter().filter_map(sent).collect()
    }

    fn answers(&mut self) -> Vec<Answer> {
        let answer = |r| match r {
            Request::Answer { answer, .. } => Some(answer),
            _ => None,
        };
        self.asked().into_iter().filter_map(answer).collect()
    }
}

/// A press on a card counts only when the card has stood a moment.
fn look_at_the_card() {
    std::thread::sleep(Duration::from_millis(360));
}

#[gpui::test]
fn the_first_message_makes_a_thread(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, None, vec![row("a", 1, Status::Idle)]);
    scene.asked();
    // The field has the keyboard from the start.
    scene.write("fix the login");
    scene.keys("shift-enter");
    scene.write("and the form");
    scene.press("agent");
    scene.press("line-1");
    assert_eq!(scene.field(), "fix the login\nand the form");
    scene.keys("enter enter");
    let asked = scene.asked();
    let [
        Request::New {
            chat,
            agent,
            folder,
            ..
        },
        Request::Send { message, .. },
        Request::Watch { chat: watched },
    ] = &asked[..]
    else {
        panic!("{asked:#?}");
    };
    assert_eq!(
        (agent.as_str(), folder.as_str(), watched),
        ("codex", "/w/shop", chat)
    );
    assert_eq!(message.text, "fix the login\nand the form");
    assert_eq!(
        (scene.field().as_str(), scene.desk(|d| d.page.clone())),
        ("", Page::Chat(chat.clone()))
    );
    // Its row stands on top before the engine has said a word.
    assert_eq!(
        scene.desk(|d| d.rows()[0].title.clone()),
        Title::Words("fix the login".into())
    );
}

#[gpui::test]
fn a_message_waits_for_the_end_of_the_turn_or_goes_into_it(cx: &mut TestAppContext) {
    let head = Head {
        status: Status::Working,
        queue: vec![message("q1", "first"), message("q2", "second")],
        ..Head::default()
    };
    let mut scene = Scene::with(cx, head);
    scene.write("later");
    scene.keys("enter");
    scene.write("now");
    scene.keys("cmd-enter");
    scene.write("later too");
    scene.press("send");
    assert_eq!(
        scene.sent(),
        [
            ("later".into(), false),
            ("now".into(), true),
            ("later too".into(), false)
        ]
    );
    // With an empty field: the first of those that wait.
    scene.keys("cmd-enter");
    assert_eq!(scene.sent(), [("first".into(), true)]);
    scene.press("now-1");
    assert_eq!(scene.sent(), [("second".into(), true)]);
    scene.write("mine");
    scene.press("edit-0");
    let gone = |r: &Request| matches!(r, Request::Unqueue { message, .. } if message == "q1");
    assert!(scene.asked().iter().any(gone));
    assert_eq!(scene.field(), "first\n\nmine");
}

#[gpui::test]
fn escape_and_the_button_stop_the_turn_on_the_screen(cx: &mut TestAppContext) {
    let head = Head {
        status: Status::Working,
        ..Head::default()
    };
    let mut scene = Scene::with(cx, head);
    let stop = [Request::Stop {
        chat: "a".into(),
        turn: 7,
    }];
    scene.keys("escape");
    assert_eq!(scene.asked(), stop);
    scene.press("send");
    assert_eq!(scene.asked(), stop);
    // Esc closes what is open first, and the keyboard is back in the field.
    scene.press("model");
    assert!(scene.sees("menu") || scene.model(|m| m.menu.is_some()));
    scene.keys("escape");
    assert!(scene.model(|m| m.menu.is_none()) && scene.asked().is_empty());
    scene.write("x");
    assert_eq!(scene.field(), "x");
    scene.keys("escape");
    assert_eq!(scene.asked(), stop);
}

#[gpui::test]
fn letters_typed_over_the_conversation_go_to_the_field(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let answer = Item {
        id: "i".into(),
        at: 1,
        end: Some(2),
        over: true,
        body: Body::Text {
            text: "a long answer of many words ".repeat(20),
        },
    };
    scene.hear(vec![Word::News(News::Chat {
        chat: "a".into(),
        start: 0,
        items: vec![answer],
        head: Box::default(),
    })]);
    for (n, y) in [80., 100., 300.].into_iter().enumerate() {
        let at = gpui::point(gpui::px(500.), gpui::px(y));
        scene.cx.simulate_click(at, Modifiers::default());
        scene.keys("h");
        scene.write("i");
        assert_eq!(scene.field(), "hi".repeat(n + 1), "after a press at {y}");
    }
}

#[gpui::test]
fn a_permission_is_given_by_a_press_and_refused_by_words(cx: &mut TestAppContext) {
    let blocked = |asks: Vec<Ask>| Head {
        status: Status::Blocked,
        asks,
        ..Head::default()
    };
    let mut scene = Scene::with(cx, blocked(vec![leave("1"), leave("2")]));
    // Meant for whatever stood there before.
    scene.press("allow");
    assert_eq!(scene.answers(), []);
    look_at_the_card();
    scene.press("allow");
    assert_eq!(scene.answers(), [Answer::Allow]);
    // The keyboard is back in the field, so that a dictated word gets there, too.
    let focused = scene.cx.update(|window, cx| {
        let composer = scene.shell.read(cx).composer.clone();
        composer.read(cx).has_focus(window, cx)
    });
    assert!(focused);
    let update = |head| {
        let update = Update {
            head: Some(head),
            ..Update::default()
        };
        vec![Word::News(News::Update {
            chat: "a".into(),
            update: Box::new(update),
        })]
    };
    scene.hear(update(blocked(vec![leave("2")])));
    scene.press("deny");
    assert_eq!(scene.answers(), []);
    look_at_the_card();
    scene.press("deny");
    assert_eq!(scene.answers(), [Answer::Deny(String::new())]);
    scene.write("use the test server");
    scene.keys("enter");
    assert_eq!(
        scene.answers(),
        [Answer::Deny("use the test server".into())]
    );
    assert_eq!(scene.field(), "");
    scene.hear(update(Head::default()));
    assert!(!scene.sees("allow"));
}

#[gpui::test]
fn questions_are_answered_one_after_another(cx: &mut TestAppContext) {
    let question = |id: &str, many| Question {
        id: id.into(),
        header: String::new(),
        text: format!("which {id}"),
        many,
        options: ["red", "blue"]
            .map(|label| Choice {
                label: label.into(),
                about: String::new(),
            })
            .into(),
    };
    let ask = Ask {
        id: "1".into(),
        from: None,
        what: AskWhat::Questions {
            questions: vec![
                question("a", false),
                question("b", true),
                question("c", false),
            ],
        },
    };
    let head = Head {
        status: Status::Blocked,
        asks: vec![ask],
        ..Head::default()
    };
    let mut scene = Scene::with(cx, head);
    look_at_the_card();
    scene.press("option-1");
    look_at_the_card();
    scene.press("option-0");
    scene.press("option-1");
    scene.press("next");
    assert_eq!(scene.answers(), []);
    scene.write("green");
    scene.keys("enter");
    let own = |all: &[&str]| all.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let answers = BTreeMap::from([
        ("a".into(), own(&["blue"])),
        ("b".into(), own(&["red", "blue"])),
        ("c".into(), own(&["green"])),
    ]);
    assert_eq!(scene.answers(), [Answer::Chosen(answers)]);
}

#[gpui::test]
fn a_menu_is_walked_with_the_keys(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    scene.press("model");
    // Around the ends: big, small, and big again.
    scene.keys("down down down enter");
    let set = scene.asked();
    let model = |r: &Request| match r {
        Request::Set { settings, .. } => settings.model.clone(),
        _ => None,
    };
    assert_eq!(
        set.iter().map(model).collect::<Vec<_>>(),
        [Some("big".to_owned())]
    );
    // The keyboard is back in the field.
    scene.write("hi");
    assert_eq!(scene.field(), "hi");
    scene.press("access");
    scene.press("line-4");
    assert_eq!(scene.desk(|d| d.settings().access), Some(Access::Full));
    // A second press on its button closes a menu.
    scene.press("access");
    assert!(scene.model(|m| m.menu.is_some()));
    scene.press("access");
    assert!(scene.model(|m| m.menu.is_none()));
}

#[gpui::test]
fn a_thread_has_a_menu_under_the_right_button(cx: &mut TestAppContext) {
    let rows = vec![row("a", 1, Status::Idle), row("b", 2, Status::Idle)];
    let mut scene = Scene::new(cx, None, rows);
    scene.asked();
    scene.press_right("row-a");
    scene.keys("escape");
    assert!(scene.model(|m| m.menu.is_none()));
    scene.press_right("row-a");
    // Up from nowhere is the last line: to close the thread.
    scene.keys("up enter");
    assert_eq!(scene.asked(), [Request::Close { chat: "a".into() }]);
    // One at work is not offered to be closed or marked: pin, rename, the path.
    scene.rows(vec![row("b", 2, Status::Working)], &[]);
    scene.press_right("row-b");
    let lines = scene.model(|m| m.menu.as_ref().unwrap().lines.len());
    assert_eq!(lines, 3);
    scene.keys("down enter");
    let pin = |on| Request::Pin {
        chat: "b".into(),
        on,
    };
    assert_eq!(scene.asked(), [pin(true)]);
    // The pin of the row takes it back.
    let pinned = Row {
        pinned: 5,
        ..row("b", 2, Status::Idle)
    };
    scene.rows(vec![pinned], &[]);
    let at = scene.cx.debug_bounds("row-b").unwrap().center();
    scene.cx.simulate_mouse_move(at, None, Modifiers::default());
    scene.press("pin-b");
    assert_eq!(scene.asked(), [pin(false)]);
}

#[gpui::test]
fn a_thread_is_renamed_in_one_field(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let mut renames = |keys: &str, text: &str, end: &str| {
        scene.keys(keys);
        assert!(scene.sees("rename"));
        // The whole name is chosen: letters take its place.
        scene.write(text);
        scene.keys(end);
        assert!(!scene.sees("rename"));
        scene.asked()
    };
    let name = Request::Rename {
        chat: "a".into(),
        name: "The login".into(),
    };
    assert_eq!(renames("f2", "The login", "enter"), [name]);
    assert_eq!(renames("f2", "The login", "escape"), []);
    assert_eq!(renames("f2", "The login", "cmd-w"), []);
    assert_eq!(renames("f2", " ", "enter"), []);
    assert_eq!(renames("f2", "", "enter"), []);
    // The keyboard is back where it was.
    scene.write("x");
    assert_eq!(scene.field(), "x");
    // From the menu, too.
    scene.press_right("row-a");
    scene.press("line-1");
    assert!(scene.sees("rename"));
}

#[gpui::test]
fn a_closed_thread_comes_back_to_the_screen(cx: &mut TestAppContext) {
    let rows = vec![row("a", 1, Status::Idle), row("b", 2, Status::Idle)];
    let mut scene = Scene::new(cx, None, rows);
    scene.go(Page::Chat("a".into()));
    scene.keys("cmd-w");
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("b".into()));
    scene.asked();
    scene.keys("cmd-shift-t");
    assert_eq!(scene.asked(), [Request::Reopen { chat: "a".into() }]);
    scene.rows(vec![row("a", 9, Status::Idle)], &[]);
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("a".into()));
    assert_eq!(scene.asked(), [Request::Watch { chat: "a".into() }]);
    // There is no other one.
    scene.keys("cmd-shift-t");
    assert_eq!(scene.asked(), []);
    assert!(scene.model(|m| m.notice.is_some()));
}

#[gpui::test]
fn a_thread_marked_unread_stays_so_until_it_is_opened_anew_or_goes_on(cx: &mut TestAppContext) {
    let unread = |status, updated| Row {
        unread: status == Status::Idle,
        updated,
        ..row("a", 1, status)
    };
    let seen = [Request::Seen { chat: "a".into() }];
    for anew in [true, false] {
        let mut scene = Scene::with(cx, Head::default());
        scene.press_right("row-a");
        scene.press("line-2");
        assert_eq!(scene.asked(), [Request::Unread { chat: "a".into() }]);
        scene.rows(vec![unread(Status::Idle, 2)], &[]);
        scene.rows(vec![unread(Status::Idle, 3)], &[]);
        assert_eq!(scene.asked(), []);
        if anew {
            scene.press("row-a");
        } else {
            scene.rows(vec![unread(Status::Working, 4)], &[]);
            scene.rows(vec![unread(Status::Idle, 5)], &[]);
        }
        assert_eq!(scene.asked(), seen);
    }
}

#[gpui::test]
fn what_is_begun_waits_in_its_thread_and_survives_a_restart(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("hn-desk-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("window.json");
    let rows = || vec![row("a", 1, Status::Idle), row("b", 2, Status::Idle)];
    let mut scene = Scene::new(cx, Some(file.clone()), rows());
    scene.write("new");
    scene.press("row-a");
    assert_eq!(scene.field(), "");
    scene.write("for a");
    scene.keys("ctrl-tab");
    assert_eq!(
        (scene.field().as_str(), scene.desk(|d| d.page.clone())),
        ("", Page::Chat("b".into()))
    );
    scene.keys("ctrl-shift-tab");
    assert_eq!(scene.field(), "for a");
    scene.keys("cmd-n");
    assert_eq!(scene.field(), "new");
    scene.keys("cmd-2 cmd-b");
    scene
        .cx
        .executor()
        .advance_clock(Duration::from_millis(500));
    scene.cx.run_until_parked();
    drop(scene);
    let mut scene = Scene::new(cx, Some(file), rows());
    assert_eq!(
        (scene.field().as_str(), scene.desk(|d| d.page.clone())),
        ("for a", Page::Chat("a".into()))
    );
    assert!(!scene.sees("row-a"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[gpui::test]
fn a_working_thread_is_closed_by_the_second_press(cx: &mut TestAppContext) {
    let mut scene = Scene::new(
        cx,
        None,
        vec![row("a", 1, Status::Working), row("b", 2, Status::Idle)],
    );
    let removes = |scene: &mut Scene| {
        let all = scene.asked().into_iter();
        let removed = all.filter_map(|r| match r {
            Request::Close { chat } => Some(chat),
            _ => None,
        });
        removed.collect::<String>()
    };
    scene.press("row-a");
    scene.keys("cmd-w");
    assert_eq!(removes(&mut scene), "");
    assert!(scene.model(|m| m.notice.is_some()));
    // Held down, a key closes once.
    scene.keys("cmd-w cmd-w");
    assert_eq!(removes(&mut scene), "");
    let let_go = || std::thread::sleep(Duration::from_millis(260));
    let_go();
    // First what is open over the thread.
    scene.press("model");
    scene.keys("cmd-w");
    assert!(scene.model(|m| m.menu.is_none()));
    assert_eq!(removes(&mut scene), "");
    let_go();
    scene.keys("cmd-w");
    assert_eq!(removes(&mut scene), "a");
    assert_eq!(scene.desk(|d| d.page.clone()), Page::Chat("b".into()));
    // This key closes the thread whatever is over it.
    scene.press("model");
    scene.keys("cmd-shift-backspace");
    assert_eq!(
        (removes(&mut scene).as_str(), scene.desk(|d| d.page.clone())),
        ("b", Page::New)
    );
}

#[gpui::test]
fn an_answer_is_read_when_the_person_has_it_before_their_eyes(cx: &mut TestAppContext) {
    let mut scene = Scene::with(cx, Head::default());
    let done = |updated| Row {
        ended: Ended::Done,
        unread: true,
        updated,
        ..row("a", 1, Status::Idle)
    };
    let rows = |row| {
        vec![Word::News(News::Rows {
            rows: vec![row],
            gone: vec![],
        })]
    };
    let front = |scene: &mut Scene, front| {
        let model = scene.shell.read_with(&scene.cx, |s, _| s.model.clone());
        scene
            .cx
            .update(|_, cx| model.update(cx, |model, cx| model.in_front(front, cx)));
        scene.cx.run_until_parked();
    };
    let seen = [Request::Seen { chat: "a".into() }];
    scene.hear(rows(done(2)));
    assert_eq!(scene.asked(), seen);
    front(&mut scene, false);
    scene.hear(rows(done(3)));
    assert_eq!(scene.asked(), []);
    front(&mut scene, true);
    assert_eq!(scene.asked(), seen);
    scene.go(Page::New);
    scene.asked();
    scene.hear(rows(done(4)));
    assert_eq!(scene.asked(), []);
}

#[gpui::test]
fn without_a_project_a_message_stays_in_the_field(cx: &mut TestAppContext) {
    let mut scene = Scene::new(cx, None, vec![]);
    scene.asked();
    scene.write("hi");
    scene.keys("enter");
    assert_eq!((scene.field().as_str(), scene.asked()), ("hi", vec![]));
    assert!(scene.model(|m| m.notice.is_some()));
}
