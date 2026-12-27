//! Pages and films that live in the panel, with a browser that draws nothing.

use super::files::Files;
use super::*;
use desk::Browser;
use feed::look::Look;
use std::cell::RefCell;
use std::ffi::c_void;
use std::fs;
use std::process::Command;
use std::ptr::NonNull;
use std::rc::Rc;
use web::{Answer, Asked, Event, Fail, Page, Question, Want};

type Tell = Rc<dyn Fn(Event)>;

/// What the window did with the pages.
#[derive(Default)]
struct Log {
    opened: Vec<(Want, Tell)>,
    calls: Vec<String>,
    pauses: usize,
}

struct Blank(Rc<RefCell<Log>>);

impl Page for Blank {
    fn view(&self) -> NonNull<c_void> {
        NonNull::dangling()
    }
    fn reload(&self) {
        self.0.borrow_mut().calls.push("reload".into());
    }
    fn dress(&self, dark: bool) {
        self.0.borrow_mut().calls.push(format!("dark {dark}"));
    }
    fn pause(&self) {
        self.0.borrow_mut().pauses += 1;
    }
}

impl Drop for Blank {
    fn drop(&mut self) {
        self.0.borrow_mut().calls.push("closed".into());
    }
}

struct Pages {
    files: Files,
    log: Rc<RefCell<Log>>,
}

impl std::ops::Deref for Pages {
    type Target = Files;
    fn deref(&self) -> &Files {
        &self.files
    }
}

impl std::ops::DerefMut for Pages {
    fn deref_mut(&mut self) -> &mut Files {
        &mut self.files
    }
}

impl Pages {
    fn open(cx: &mut TestAppContext) -> Self {
        let (mut files, log) = (Files::open(cx), Rc::<RefCell<Log>>::default());
        let to = log.clone();
        let open = move |want, tell| {
            to.borrow_mut().opened.push((want, tell));
            Some(Box::new(Blank(to.clone())) as Box<dyn Page>)
        };
        files
            .cx
            .update(|_, cx| cx.set_global(Browser(Rc::new(open))));
        Self { files, log }
    }

    fn tell(&mut self, event: Event) {
        self.tell_from(self.count() - 1, event);
    }

    fn tell_from(&mut self, page: usize, event: Event) {
        let tell = self.log.borrow().opened[page].1.clone();
        tell(event);
        self.cx.run_until_parked();
    }

    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.log.borrow_mut().calls)
    }

    fn count(&self) -> usize {
        self.log.borrow().opened.len()
    }

    /// `shop.html`, on the screen.
    fn shop(&mut self) {
        self.write_out("shop.html", "<title>Shop</title>");
        self.link("shop.html");
        assert_eq!(self.count(), 1);
        self.tell(Event::Shown);
        assert!(self.sees("live-page"));
    }

    /// As a press on the page does it: the system tells the window of it.
    fn take_keyboard(&mut self) {
        let at = self.cx.debug_bounds("live-page").unwrap().center();
        let window = self.cx.update(|window, _| window.window_handle());
        let window = self.cx.test_window(window);
        let view = window.hit_test_native_view(at).expect("the page is there");
        window.simulate_native_view_focused(view);
        self.cx.run_until_parked();
    }

    fn ask(&mut self, kind: Asked) -> Rc<RefCell<Option<Option<String>>>> {
        let said = Rc::<RefCell<_>>::default();
        let to = said.clone();
        self.tell(Event::Asks(Question {
            kind,
            words: "How many?".into(),
            answer: Answer::new(move |answer| *to.borrow_mut() = Some(answer)),
        }));
        assert!(self.sees("live-asks"));
        said
    }
}

#[gpui::test]
fn an_html_file_is_a_page_that_goes_along_with_its_file(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.write_out("shop.html", "<title>Shop</title>");
    pages.link("shop.html");
    // Nothing white flashes up before there is something to see.
    assert!(!pages.sees("live-page") && !pages.sees("paper-opens"));
    pages
        .cx
        .executor()
        .advance_clock(Duration::from_millis(400));
    pages.cx.run_until_parked();
    assert!(pages.sees("paper-opens"));
    pages.tell(Event::Shown);
    assert!(pages.sees("live-page") && !pages.sees("paper-opens"));
    {
        let log = pages.log.borrow();
        let want = &log.opened[0].0;
        assert_eq!(want.path, want.root.join("shop.html"));
        assert_eq!(want.root.to_string_lossy(), pages.root);
        assert_eq!(want.dark, initial_look().dark);
        assert!(!want.plays);
    }
    let room = pages.cx.debug_bounds("live-page").unwrap();
    pages.tell(Event::Loading(true));
    assert!(pages.sees("paper-loading") && pages.sees("live-page"));
    assert_eq!(pages.cx.debug_bounds("live-page"), Some(room));
    pages.tell(Event::Loading(false));
    assert!(!pages.sees("paper-loading"));
    pages.tell(Event::Title("The shop".into()));
    assert!(pages.sees("about: The shop"));
    pages.tell(Event::Title("The shop (2)".into()));
    assert!(pages.sees("about: The shop (2)"));

    // Only its own file offers a reload. A live form should not lose edits.
    pages.write_out("other.txt", "tea");
    assert_eq!(pages.calls(), Vec::<String>::new());
    pages.write_out("shop.html", "<title>New shop</title>");
    assert!(pages.calls().is_empty());
    assert!(pages.sees("paper-reload-changed") && pages.sees("live-page"));
    pages.press("paper-reload-changed");
    assert_eq!(pages.calls(), ["reload"]);
    assert!(pages.sees("paper-reload"));
    let next = if initial_look().dark {
        Look::light()
    } else {
        Look::dark()
    };
    let change = format!("dark {}", next.dark);
    pages.cx.update(|window, cx| {
        next.install(cx);
        window.refresh();
    });
    pages.cx.run_until_parked();
    assert_eq!(pages.calls(), [change]);

    // Its text is a switch away, and it is still the same page after that.
    pages.press("paper-text");
    assert!(!pages.sees("live-page"));
    pages.press("paper-drawn");
    assert!(pages.sees("live-page"));
    assert_eq!((pages.count(), pages.calls()), (1, vec![]));
    pages.press("paper-back");
    assert!(pages.calls().is_empty());
    pages.link("shop.html");
    assert!(pages.sees("live-page") && pages.count() == 1);
}

#[gpui::test]
fn what_leads_out_of_a_page_opens_as_from_the_chat(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    pages.tell(Event::Link("https://shop.test/a?b=1".into()));
    assert_eq!(
        pages.cx.opened_url().as_deref(),
        Some("https://shop.test/a?b=1")
    );
    pages.tell(Event::Link("javascript:alert(1)".into()));
    assert!(pages.sees("live-page"));
    fs::write(format!("{}/the end.txt", pages.root), "tea").unwrap();
    let url = format!("file://{}/the%20end.txt", pages.root);
    pages.tell(Event::Link(url));
    assert!(pages.sees("paper-body") && !pages.sees("live-page"));
    assert!(pages.sees("about: "));
    // “Back” leads to the page again.
    pages.press("paper-back");
    assert!(pages.sees("live-page"));
    // What it has saved opens, too.
    let saved = format!("{}/list.csv", pages.root);
    fs::write(&saved, "tea,2\n").unwrap();
    pages.tell(Event::Saved(saved.into()));
    assert!(pages.sees("grid"));
}

#[gpui::test]
fn a_page_asks_in_a_card_over_it(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    let said = pages.ask(Asked::Confirm);
    pages.press("live-yes");
    assert_eq!(said.take(), Some(Some(String::new())));
    assert!(!pages.sees("live-asks"));
    let said = pages.ask(Asked::Confirm);
    pages.press("live-no");
    assert_eq!(said.take(), Some(None));
    let said = pages.ask(Asked::Alert);
    assert!(!pages.sees("live-no"));
    // It does not take the keyboard from one who writes elsewhere.
    pages.keys("enter");
    assert_eq!(said.take(), None);
    pages.press("live-yes");
    assert_eq!(said.take(), Some(Some(String::new())));

    // The page has the keyboard: the card takes it over and gives it back.
    pages.take_keyboard();
    let said = pages.ask(Asked::Prompt("2".into()));
    pages.write("тр");
    pages.write("и");
    pages.keys("enter");
    assert_eq!(said.take(), Some(Some("три".into())));
    let said = pages.ask(Asked::Prompt("2".into()));
    pages.keys("escape");
    assert_eq!(said.take(), Some(None));
    assert!(pages.sees("live-page"));
    pages.keys("cmd-r");
    assert_eq!(pages.calls(), ["reload"]);

    let chosen = Rc::<RefCell<_>>::default();
    let to = chosen.clone();
    pages.tell(Event::Chooses {
        many: true,
        folders: false,
        answer: Answer::new(move |paths| *to.borrow_mut() = Some(paths)),
    });
    pages.cx.simulate_path_prompt_response(|wants| {
        assert!(wants.multiple && wants.files && !wants.directories);
        Some(vec!["/w/shop/a.txt".into()])
    });
    pages.cx.run_until_parked();
    assert_eq!(chosen.take(), Some(Some(vec!["/w/shop/a.txt".into()])));
}

#[gpui::test]
fn a_page_out_of_sight_goes_on_for_a_while(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    let wait = |pages: &mut Pages, minutes: u64| {
        let time = Duration::from_secs(minutes * 60);
        pages.cx.executor().advance_clock(time);
        pages.cx.run_until_parked();
    };
    // In sight it may stay for ever.
    wait(&mut pages, 60);
    assert!(pages.calls().is_empty());
    pages.keys("cmd-shift-e");
    assert!(!pages.sees("live-page"));
    wait(&mut pages, 14);
    pages.keys("cmd-shift-e");
    assert!(pages.sees("live-page") && pages.calls().is_empty());
    wait(&mut pages, 14);
    assert!(pages.calls().is_empty());
    pages.keys("cmd-shift-e");
    wait(&mut pages, 16);
    assert_eq!(pages.calls(), ["closed"]);
    pages.keys("cmd-shift-e");
    assert_eq!(pages.count(), 2);
}

#[gpui::test]
fn a_page_that_fails_says_why(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    pages.ask(Asked::Alert);
    pages.tell(Event::Fails(Fail::Closed));
    assert!(pages.sees("live-fails") && !pages.sees("live-asks"));
    pages.press("live-again");
    assert_eq!((pages.count(), pages.calls()), (2, vec!["closed".into()]));
    assert!(!pages.sees("live-fails"));
    pages.tell(Event::Shown);
    assert!(pages.sees("live-page"));

    for why in [Fail::Gone, Fail::Other("not readable".into())] {
        pages.tell(Event::Fails(why));
        assert!(pages.sees("live-fails") && pages.sees("live-again"));
        pages.keys("cmd-r");
        assert!(!pages.sees("live-fails"));
        pages.tell(Event::Shown);
        assert!(pages.sees("live-page"));
    }

    // A system that has nothing to draw it with.
    pages
        .cx
        .update(|_, cx| cx.set_global(Browser(Rc::new(|_, _| None))));
    pages.write_out("other.html", "tea");
    pages.link("other.html");
    assert!(pages.sees("live-fails") && !pages.sees("live-again"));
    assert!(pages.sees("live-out") && pages.sees("paper-text"));
}

#[gpui::test]
fn a_film_plays_or_is_told_in_frames(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    let film = format!("{}/a.mp4", pages.root);
    let source = "testsrc=duration=5:size=320x180:rate=8";
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", source, &film])
        .status();
    // Not every computer has it, and then there are no frames.
    let has_frames = made.is_ok_and(|s| s.success());
    if !has_frames {
        fs::write(&film, b"\0\0film").unwrap();
    }
    pages.link("a.mp4");
    {
        let log = pages.log.borrow();
        let want = &log.opened[0].0;
        assert!(want.plays && want.path.ends_with("player.html"));
        assert!(
            fs::read_to_string(&want.path)
                .unwrap()
                .contains("/a.mp4#t=")
        );
    }
    pages.tell(Event::Shown);
    assert!(pages.sees("live-page") && !pages.sees("paper-text"));
    // The browser does not know this one.
    pages.tell(Event::Fails(Fail::Mute));
    assert!(!pages.sees("live-page"));
    assert_eq!(pages.calls(), ["closed"]);
    if has_frames {
        pages.wait("film-shot");
        assert!(pages.sees("film-out"));
    }
}

#[gpui::test]
fn the_shortcut_in_a_video_copies_its_file_and_leaves_it_playing(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.write_out("price.mp4", "\0sound");
    pages.link("price.mp4");
    pages.tell(Event::Shown);
    pages.take_keyboard();
    pages.keys("cmd-c");
    let board = pages.cx.read_from_clipboard().expect("video file");
    let [gpui::ClipboardEntry::ExternalPaths(files)] = board.entries() else {
        panic!("expected one file")
    };
    assert_eq!(
        files.paths(),
        &[PathBuf::from(&pages.root).join("price.mp4")]
    );
    assert!(pages.sees("live-page") && pages.calls().is_empty());
}

#[gpui::test]
fn the_reload_key_survives_a_saving_editor_and_a_native_view(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    pages.press("paper-text");
    pages.press("paper-body");
    pages.keys("cmd-a");
    pages.write("<title>Order</title>");
    pages.keys("cmd-s");
    pages.press("paper-drawn");
    assert!(pages.sees("live-page") && pages.sees("paper-reload-changed"));
    assert!(pages.calls().is_empty());
    pages.keys("cmd-r");
    assert_eq!(pages.calls(), ["reload"]);
    assert!(pages.sees("paper-reload"));
    pages.take_keyboard();
    pages.keys("cmd-r");
    assert_eq!(pages.calls(), ["reload"]);
}

#[gpui::test]
fn page_queries_reach_links_back_and_the_browser(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    let next = format!("{}/part #2.html", pages.root);
    fs::write(&next, "<title>Part</title>").unwrap();
    let suffix = "?total=5#order";
    let address = feed::places::file_url(&next, suffix);
    let before = pages.cx.debug_bounds("live-page").unwrap();
    pages.tell(Event::Link(address.clone()));
    assert_eq!(pages.count(), 2);
    // Previous view is still visible until WebKit reports the new page.
    assert!(pages.sees("about: ") && pages.sees("live-page"));
    pages.tell(Event::Shown);
    assert_eq!(pages.cx.debug_bounds("live-page"), Some(before));
    {
        let log = pages.log.borrow();
        let want = &log.opened[1].0;
        assert_eq!(want.suffix, suffix);
        assert_eq!(want.path, PathBuf::from(&next));
    }
    pages.press("paper-more");
    pages.press("asset-link");
    assert_eq!(
        pages.cx.read_from_clipboard().unwrap().text(),
        Some(address.clone())
    );
    pages.press("paper-out");
    assert_eq!(pages.cx.opened_url(), Some(address));
    pages.press("paper-back");
    assert!(pages.sees("live-page") && pages.count() == 2);
    // The second page has become hidden. A late event from it cannot navigate.
    pages.tell_from(1, Event::Link(feed::places::file_url(&next, "#other")));
    assert_eq!(pages.count(), 2);
    pages.tell_from(0, Event::Link(feed::places::file_url(&next, "#other")));
    assert_eq!(pages.count(), 3);
    assert_eq!(pages.log.borrow().opened[2].0.suffix, "#other");
    pages.tell(Event::Shown);
    pages.press("paper-back");
    pages.tell_from(0, Event::Link(feed::places::file_url(&next, "#L1")));
    assert!(pages.sees("paper-body") && !pages.sees("live-page"));
    assert_eq!(pages.count(), 3);
}

#[gpui::test]
fn a_new_page_can_ask_before_it_has_painted(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    let path = format!("{}/price.html", pages.root);
    fs::write(&path, "Shop").unwrap();
    pages.tell(Event::Link(feed::places::file_url(&path, "")));
    let answer = pages.ask(Asked::Confirm);
    assert!(pages.sees("live-asks") && !pages.sees("paper-opens"));
    pages.press("live-no");
    assert_eq!(*answer.borrow(), Some(None));
    pages.tell(Event::Shown);
    assert!(pages.sees("live-page"));
}

#[gpui::test]
fn the_three_recent_pages_keep_their_state_and_evict_only_a_hidden_view(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    for name in ["a", "b", "c"] {
        let path = format!("{}/{name}.html", pages.root);
        fs::write(&path, "Shop").unwrap();
        pages.tell(Event::Link(feed::places::file_url(&path, "")));
        pages.tell(Event::Shown);
        pages.tell(Event::Title(name.into()));
    }
    assert_eq!(pages.calls(), ["closed"]);
    assert!(pages.sees("about: c"));
    pages.press("paper-back");
    assert!(pages.sees("about: b"));
    pages.press("paper-back");
    assert!(pages.sees("about: a"));
    assert_eq!(pages.count(), 4);
    pages.press("paper-back");
    assert_eq!(pages.count(), 5);
    assert!(pages.sees("about: a"));
    pages.tell(Event::Shown);
    pages.tell(Event::Title("first".into()));
    assert!(pages.sees("about: first") && !pages.sees("about: a"));
}

#[gpui::test]
fn hiding_a_page_cancels_its_picker_and_late_links(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    pages.take_keyboard();
    let window = pages.cx.update(|window, _| window.window_handle());
    let window = pages.cx.test_window(window);
    assert!(window.focused_native_view().is_some());
    let received = Rc::<RefCell<Option<Option<Vec<PathBuf>>>>>::default();
    let to = received.clone();
    pages.tell(Event::Chooses {
        many: true,
        folders: false,
        answer: Answer::new(move |paths| *to.borrow_mut() = Some(paths)),
    });
    assert!(received.borrow().is_none());
    pages.press("paper-text");
    assert_eq!(*received.borrow(), Some(None));
    assert!(window.focused_native_view().is_none());
    assert_eq!(pages.log.borrow().pauses, 1);
    let rejected = Rc::<RefCell<Option<Option<String>>>>::default();
    let to = rejected.clone();
    pages.tell(Event::Asks(Question {
        kind: Asked::Alert,
        words: "Late".into(),
        answer: Answer::new(move |words| *to.borrow_mut() = Some(words)),
    }));
    assert_eq!(*rejected.borrow(), Some(None));
    assert!(!pages.sees("live-asks"));
    pages
        .cx
        .simulate_path_prompt_response(|_| Some(vec![PathBuf::from("late.txt")]));
    pages.cx.run_until_parked();
    pages.tell(Event::Link("https://shop.example/late".into()));
    assert!(pages.cx.opened_url().is_none());
    assert_eq!(*received.borrow(), Some(None));
    pages.press("paper-drawn");
    assert!(pages.sees("live-page") && pages.count() == 1);
}

#[gpui::test]
fn a_newer_file_wins_while_the_previous_preview_is_still_opening(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    pages.write_out("next.html", "<title>Next</title>");
    pages.link("next.html");
    assert_eq!(pages.count(), 2);
    pages.link("src/cart.rs");
    assert!(pages.sees("paper-body") && !pages.sees("live-page"));
    pages.tell(Event::Shown);
    pages.tell(Event::Link("https://shop.example/late".into()));
    let received = Rc::<RefCell<Option<Option<String>>>>::default();
    let to = received.clone();
    pages.tell(Event::Asks(Question {
        kind: Asked::Confirm,
        words: "Late".into(),
        answer: Answer::new(move |words| *to.borrow_mut() = Some(words)),
    }));
    assert_eq!(*received.borrow(), Some(None));
    pages.frame(400);
    assert!(pages.cx.opened_url().is_none());
    assert!(pages.sees("paper-body") && !pages.sees("live-page"));
    pages.press("paper-back");
    assert!(pages.sees("leaf-0"));
}

#[gpui::test]
fn the_same_local_address_reaches_preview_from_chat_markdown_and_its_menu(cx: &mut TestAppContext) {
    use super::files::links::{right_on_link, words};
    let mut pages = Pages::open(cx);
    pages.write_out("part #2.html", "<p>site</p>");
    words(&mut pages, "[Checkout](part%20%232.html?q=p#checkout)");
    let at = right_on_link(&mut pages, "message-menu-1");
    pages.keys("escape");
    pages.cx.simulate_click(at, Modifiers::default());
    pages.cx.run_until_parked();
    pages.tell(Event::Shown);
    let path = PathBuf::from(&pages.root).join("part #2.html");
    {
        let log = pages.log.borrow();
        assert_eq!(log.opened[0].0.suffix, "?q=p#checkout");
        assert_eq!(log.opened[0].0.path, path);
    }
    pages.press("paper-back");
    pages.write_out("notes.md", "[Open shop](part%20%232.html?q=b#orders)");
    pages.link("notes.md");
    right_on_link(&mut pages, "part-1");
    pages.press("asset-here");
    pages.tell(Event::Shown);
    {
        let log = pages.log.borrow();
        assert_eq!(log.opened[1].0.suffix, "?q=b#orders");
        assert_eq!(log.opened[1].0.path, path);
    }
    pages.press("paper-back");
    assert!(pages.sees("part-1"));
    let at = right_on_link(&mut pages, "part-1");
    pages.keys("escape");
    pages.cx.simulate_click(at, Modifiers::default());
    pages.cx.run_until_parked();
    assert!(pages.sees("live-page") && pages.count() == 2);
    pages.press("paper-out");
    assert_eq!(
        pages.cx.opened_url(),
        Some(feed::places::file_url(
            path.to_str().unwrap(),
            "?q=b#orders"
        ))
    );
}

#[gpui::test]
fn the_previous_page_stands_until_a_failure_or_the_loading_deadline(cx: &mut TestAppContext) {
    let mut pages = Pages::open(cx);
    pages.shop();
    pages.frame(300);
    pages.tell(Event::Title("Cart".into()));
    pages.write_out("next.html", "<title>Next</title>");
    pages.link("next.html");
    pages.frame(349);
    assert!(pages.sees("about: Cart") && pages.sees("live-page"));
    assert!(!pages.sees("paper-opens"));
    pages.frame(1);
    assert!(pages.sees("paper-opens") && !pages.sees("live-page"));
    pages.tell(Event::Shown);
    assert!(pages.sees("live-page") && !pages.sees("paper-opens"));
    pages.tell(Event::Title("Next".into()));
    pages.write_out("last.html", "shop");
    pages.link("last.html");
    assert!(pages.sees("about: Next"));
    pages.tell(Event::Fails(Fail::Gone));
    assert!(pages.sees("live-fails") && !pages.sees("about: Next"));
    pages.press("live-again");
    pages.tell(Event::Shown);
    assert!(pages.sees("live-page"));
}
