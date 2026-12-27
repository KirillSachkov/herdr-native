//! Real pages in WebKit, in a window nobody sees. It needs the main thread, so
//! it is a program of its own.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    let only = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let mut count = 0;
    for (name, test) in mac::TESTS {
        if only.as_ref().is_some_and(|o| !name.contains(o)) {
            continue;
        }
        println!("test {name}");
        test();
        count += 1;
    }
    println!("{count} passed");
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent,
        NSEventModifierFlags, NSEventType, NSWindow, NSWindowStyleMask,
    };
    use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize, NSString};
    use objc2_web_kit::WKWebView;
    use std::cell::RefCell;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::time::{Duration, Instant};
    use web::{Asked, Event, Fail, Page, Want};

    pub const TESTS: &[(&str, fn())] = &[
        ("a_page_is_shown_and_hears_the_mouse_and_the_keys", hears),
        ("a_page_asks_and_waits_for_the_answer", asks),
        (
            "a_hidden_form_survives_a_file_change_until_reload",
            keep_form,
        ),
        ("only_the_person_leads_out_of_a_page", leads_out),
        (
            "a_file_query_and_fragment_keep_their_escaped_name",
            location,
        ),
        ("a_page_reads_its_folder_and_nothing_else", reads),
        ("leaving_a_changed_page_does_not_block_reload", leaving),
        ("a_page_cannot_download_on_an_old_press", expired),
        ("what_a_page_saves_goes_to_the_downloads", saves),
        ("a_page_that_is_not_there_or_has_died_says_so", fails),
        ("a_film_that_cannot_be_played_says_so", films),
    ];

    struct Rig {
        folder: tempfile::TempDir,
        page: Option<Box<dyn Page>>,
        window: Retained<NSWindow>,
        heard: Rc<RefCell<Vec<Event>>>,
    }

    fn turn() {
        let till = NSDate::dateWithTimeIntervalSinceNow(0.01);
        NSRunLoop::mainRunLoop().runUntilDate(&till);
    }

    impl Rig {
        fn new() -> Self {
            let main = MainThreadMarker::new().unwrap();
            let app = NSApplication::sharedApplication(main);
            app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
            let place = NSRect::new(NSPoint::new(-20000., -20000.), NSSize::new(600., 600.));
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(main),
                    place,
                    NSWindowStyleMask::Borderless,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            unsafe { window.setReleasedWhenClosed(false) };
            Self {
                folder: tempfile::tempdir().unwrap(),
                page: None,
                window,
                heard: Rc::default(),
            }
        }

        fn put(&self, name: &str, words: impl AsRef<[u8]>) -> PathBuf {
            let path = self.path(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, words).unwrap();
            path
        }

        fn path(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn want(&self, path: &Path, root: &Path) -> Want {
            Want {
                path: path.to_owned(),
                suffix: String::new(),
                root: root.to_owned(),
                dark: false,
                downloads: self.path("downloads"),
                keeps: false,
                plays: false,
            }
        }

        fn open(&mut self, want: Want) {
            self.page = None;
            self.heard.borrow_mut().clear();
            let heard = self.heard.clone();
            let page = web::open(want, Rc::new(move |e| heard.borrow_mut().push(e))).unwrap();
            self.page = Some(page);
            self.window.setContentView(Some(&self.view()));
        }

        /// One with these words in its body, on the screen.
        fn body(&mut self, words: &str) {
            let words = format!("<!doctype html><meta charset=utf-8><body>{words}");
            let path = self.put("site/a b #1 чай.html", words);
            self.open(self.want(&path, &self.path("site")));
            self.wait(|e| matches!(e, Event::Loading(false)));
        }

        fn view(&self) -> Retained<WKWebView> {
            let view = self.page.as_ref().unwrap().view().cast::<WKWebView>();
            unsafe { Retained::retain(view.as_ptr()) }.unwrap()
        }

        /// Takes the event that has come, or comes in a while.
        fn wait(&self, is: impl Fn(&Event) -> bool) -> Event {
            let till = Instant::now() + Duration::from_secs(20);
            loop {
                let at = self.heard.borrow().iter().position(&is);
                if let Some(at) = at {
                    return self.heard.borrow_mut().remove(at);
                }
                assert!(
                    Instant::now() < till,
                    "it did not come: {:?}",
                    self.heard.borrow()
                );
                turn();
            }
        }

        fn is_told(&self, is: impl Fn(&Event) -> bool) -> bool {
            self.heard.borrow().iter().any(is)
        }

        fn rest(&self, time: Duration) {
            let till = Instant::now() + time;
            while Instant::now() < till {
                turn();
            }
        }

        fn js(&self, code: &str) -> String {
            let said = Rc::new(RefCell::new(None));
            let to = said.clone();
            let done = block2::RcBlock::new(move |value: *mut AnyObject, _| {
                let value = unsafe { value.as_ref() };
                let words = value.and_then(|v| v.downcast_ref::<NSString>());
                *to.borrow_mut() = Some(words.map(|w| w.to_string()).unwrap_or_default());
            });
            let code = NSString::from_str(&format!("String({code})"));
            unsafe {
                self.view()
                    .evaluateJavaScript_completionHandler(&code, Some(&done))
            };
            let till = Instant::now() + Duration::from_secs(20);
            while said.borrow().is_none() {
                assert!(Instant::now() < till, "no answer to {code}");
                turn();
            }
            said.take().unwrap()
        }

        fn until(&self, code: &str, is: &str) {
            let till = Instant::now() + Duration::from_secs(20);
            loop {
                let said = self.js(code);
                if said == is {
                    return;
                }
                assert!(Instant::now() < till, "{code} is {said}, not {is}");
                self.rest(Duration::from_millis(20));
            }
        }

        /// Presses in the middle of what the selector finds.
        fn press(&self, what: &str) {
            let place = self.js(&format!(
                "(r => r.x + r.width / 2 + ' ' + (r.y + r.height / 2))\
                 (document.querySelector('{what}').getBoundingClientRect())"
            ));
            let (x, y) = place.split_once(' ').unwrap();
            let at = NSPoint::new(x.parse().unwrap(), 600. - y.parse::<f64>().unwrap());
            let view = self.view();
            for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
                let event = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                    kind, at, NSEventModifierFlags(0), 0., self.window.windowNumber(), None, 0, 1, 1.,
                ).unwrap();
                match kind {
                    NSEventType::LeftMouseDown => view.mouseDown(&event),
                    _ => view.mouseUp(&event),
                }
            }
        }

        fn key(&self, letter: &str) {
            self.window.makeFirstResponder(Some(&self.view()));
            let letter = NSString::from_str(letter);
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                    kind, NSPoint::new(0., 0.), NSEventModifierFlags(0), 0., self.window.windowNumber(), None, &letter, &letter, false, 0,
                ).unwrap();
                match kind {
                    NSEventType::KeyDown => self.view().keyDown(&event),
                    _ => self.view().keyUp(&event),
                }
            }
        }
    }

    fn hears() {
        let mut rig = Rig::new();
        rig.body(
            "<title>Tea</title><input id=name><button onclick='document.title = \"Jam\"'>Go</button>",
        );
        rig.wait(|e| matches!(e, Event::Shown));
        rig.wait(|e| matches!(e, Event::Title(t) if t == "Tea"));
        rig.press("button");
        rig.wait(|e| matches!(e, Event::Title(t) if t == "Jam"));
        rig.press("#name");
        rig.until("document.activeElement.id", "name");
        rig.key("ч");
        rig.until("document.querySelector('#name').value", "ч");

        let page = rig.page.as_ref().unwrap();
        page.dress(true);
        rig.until("matchMedia('(prefers-color-scheme: dark)').matches", "true");
        rig.page.as_ref().unwrap().dress(false);
        rig.until(
            "matchMedia('(prefers-color-scheme: dark)').matches",
            "false",
        );

        // What is on the disk now, at the place where the person was.
        rig.put(
            "site/a b #1 чай.html",
            "<title>New</title><body><p style='height:5000px'>",
        );
        rig.js("(document.body.style.height = '5000px', scrollTo(0, 900))");
        rig.until("scrollY", "900");
        rig.page.as_ref().unwrap().reload();
        rig.wait(|e| matches!(e, Event::Title(t) if t == "New"));
        rig.until("scrollY", "900");
    }

    fn keep_form() {
        let mut rig = Rig::new();
        for dark in [false, true] {
            rig.body("<input id=name><p style='height:2000px'>Shop");
            rig.wait(|e| matches!(e, Event::Shown));
            rig.page.as_ref().unwrap().dress(dark);
            rig.until(
                "matchMedia('(prefers-color-scheme: dark)').matches",
                if dark { "true" } else { "false" },
            );
            rig.press("#name");
            rig.until("document.activeElement.id", "name");
            rig.key("ж");
            rig.until("document.querySelector('#name').value", "ж");
            let view = rig.view();
            let first = rig.page.take().unwrap();
            rig.window.makeFirstResponder(None);
            rig.window.setContentView(None);
            first.pause();
            let next = rig.put("site/next.html", "<input id=amount>");
            rig.open(rig.want(&next, &rig.path("site")));
            rig.wait(|e| matches!(e, Event::Shown));
            rig.page.as_ref().unwrap().dress(dark);
            rig.press("#amount");
            rig.until("document.activeElement.id", "amount");
            rig.key("2");
            rig.until("document.querySelector('#amount').value", "2");
            rig.put("site/a b #1 чай.html", "<p id=changed>New</p>");
            rig.window.makeFirstResponder(None);
            rig.window.setContentView(Some(&view));
            rig.page = Some(first);
            rig.until("document.querySelector('#name').value", "ж");
            rig.page.as_ref().unwrap().reload();
            rig.until("document.querySelector('#changed')?.innerText", "New");
        }
    }

    fn asks() {
        let mut rig = Rig::new();
        rig.body("<p id=said>");
        let ask = |rig: &Rig, code: &str| {
            rig.js(&format!(
                "setTimeout(() => {{ said.textContent = {code} }}, 0)"
            ));
            match rig.wait(|e| matches!(e, Event::Asks(_))) {
                Event::Asks(question) => question,
                _ => unreachable!(),
            }
        };
        let asked = ask(&rig, "alert('Tea?')");
        assert_eq!((asked.kind, &*asked.words), (Asked::Alert, "Tea?"));
        drop(asked.answer);
        let asked = ask(&rig, "confirm('More?')");
        assert_eq!(asked.kind, Asked::Confirm);
        asked.answer.give(String::new());
        rig.until("said.textContent", "true");
        drop(ask(&rig, "confirm('More?')"));
        rig.until("said.textContent", "false");
        let asked = ask(&rig, "prompt('How many?', '2')");
        assert_eq!(asked.kind, Asked::Prompt("2".into()));
        asked.answer.give("три".into());
        rig.until("said.textContent", "три");

        rig.body("<input type=file multiple style='width:300px;height:80px'>");
        rig.press("input");
        let chosen = rig.put("site/list.txt", "tea");
        match rig.wait(|e| matches!(e, Event::Chooses { .. })) {
            Event::Chooses { many, answer, .. } => {
                assert!(many);
                answer.give(vec![chosen]);
            }
            _ => unreachable!(),
        }
        rig.until("document.querySelector('input').files[0]?.name", "list.txt");
    }

    fn location() {
        let mut rig = Rig::new();
        let path = rig.put(
            "site/a #1 чай.html",
            "<!doctype html><meta charset=utf-8><p id=orders>shop</p>",
        );
        for suffix in ["?view=tax%20included#orders", "#orders", "?mode=screen"] {
            let mut want = rig.want(&path, &rig.path("site"));
            want.suffix = suffix.into();
            rig.open(want);
            rig.wait(|e| matches!(e, Event::Shown));
            rig.until("location.search + location.hash", suffix);
            rig.until(
                "decodeURIComponent(location.pathname).split('/').pop().normalize('NFC')",
                "a #1 чай.html",
            );
            rig.until("location.protocol", "file:");
        }
        let mut want = rig.want(&path, &rig.path("site"));
        want.suffix = "/../site.html?here".into();
        rig.open(want);
        rig.wait(|e| matches!(e, Event::Shown));
        rig.until("location.search + location.hash", "");
        rig.until("document.body.innerText.trim()", "shop");
    }

    fn leads_out() {
        let mut rig = Rig::new();
        let is_link = |e: &Event| matches!(e, Event::Link(_));
        // One that is not there is not even asked for.
        rig.put("site/next one.html", "next");
        rig.body(
            "<a href='#end'>end</a><script>\
             open('https://shop.test/by-itself');\
             setTimeout(() => { location.href = 'https://shop.test/later' }, 50)</script>\
             <button id=open onclick='window.open(\"https://shop.test/new\")'>open</button>\
             <a id=site href='https://shop.test/a'>site</a>\
             <a id=next href='next%20one.html?q=a#end'>next</a><p id=end>",
        );
        rig.rest(Duration::from_millis(400));
        assert!(!rig.is_told(is_link), "{:?}", rig.heard.borrow());
        rig.press("a");
        rig.until("location.hash", "#end");
        assert!(!rig.is_told(is_link));
        for (what, to) in [
            ("#open", "https://shop.test/new"),
            ("#site", "https://shop.test/a"),
            ("#next", "/site/next%20one.html?q=a#end"),
        ] {
            rig.press(what);
            match rig.wait(is_link) {
                Event::Link(url) => assert!(url.ends_with(to), "{url}"),
                _ => unreachable!(),
            }
        }
        // It is still the same page.
        rig.until("location.hash", "#end");
        rig.until("typeof webkit", "undefined");
    }

    fn reads() {
        let mut rig = Rig::new();
        for path in ["https://shop.test", "javascript:void(0)", "next.html"] {
            let want = rig.want(Path::new(path), &rig.path("site"));
            assert!(web::open(want, Rc::new(|_| {})).is_none());
        }
        rig.put("site/look/a.js", "document.title = 'read'");
        rig.put("secret/b.js", "document.title = 'too much'");
        rig.body(
            "<script src='look/a.js'></script><script src='../secret/b.js' onerror='document.title += \" and no more\"'></script>",
        );
        rig.wait(|e| matches!(e, Event::Title(t) if t == "read and no more"));
    }

    fn leaving() {
        let mut rig = Rig::new();
        rig.body("<input id=name><script>window.onbeforeunload=event=>{event.preventDefault();event.returnValue='ask'}</script>");
        rig.press("#name");
        rig.key("ж");
        rig.until("document.querySelector('#name').value", "ж");
        rig.put("site/a b #1 чай.html", "<title>Cart</title>");
        rig.page.as_ref().unwrap().reload();
        let event = rig
            .wait(|e| matches!(e, Event::Asks(_)) || matches!(e, Event::Title(t) if t == "Cart"));
        assert!(matches!(event, Event::Title(_)), "{event:?}");
    }

    fn expired() {
        let mut rig = Rig::new();
        fs::create_dir(rig.path("downloads")).unwrap();
        rig.body(
            "<button id=press>Press</button><a id=make download='amount.csv'>amount</a>\
             <a id=open href='https://shop.test/end'>open</a>\
             <script>make.href=URL.createObjectURL(new Blob(['tea;2']))</script>",
        );
        rig.press("#press");
        rig.rest(Duration::from_millis(3100));
        rig.js("document.querySelector('#make').click()");
        rig.js("document.querySelector('#open').click()");
        rig.rest(Duration::from_millis(350));
        assert!(
            !rig.is_told(|e| matches!(e, Event::Link(_) | Event::Saved(_) | Event::NotSaved(_)))
        );
        assert!(!rig.path("downloads/amount.csv").exists());
    }

    fn saves() {
        let mut rig = Rig::new();
        fs::create_dir(rig.path("downloads")).unwrap();
        rig.put("downloads/list.csv", "old");
        rig.put("site/b.txt", "tea");
        rig.body(
            "<a id=make download='list.csv'>make</a><a id=here download href='b.txt'>here</a>\
             <script>make.href = URL.createObjectURL(new Blob(['tea;2']))</script>",
        );
        rig.press("#make");
        match rig.wait(|e| matches!(e, Event::Saved(_) | Event::NotSaved(_))) {
            Event::Saved(path) => {
                assert_eq!(path, rig.path("downloads/list 2.csv"));
                assert_eq!(fs::read_to_string(path).unwrap(), "tea;2");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            fs::read_to_string(rig.path("downloads/list.csv")).unwrap(),
            "old"
        );
        // What is on this disk already is only opened.
        rig.press("#here");
        rig.wait(|e| matches!(e, Event::Link(url) if url.ends_with("/site/b.txt")));
        // A press on a page that is no longer visible is not consent for
        // another automatic download, even if the press was recent.
        rig.page.as_ref().unwrap().pause();
        rig.js("document.querySelector('#make').click()");
        rig.js("document.querySelector('#here').click()");
        rig.rest(Duration::from_millis(300));
        assert!(
            !rig.is_told(|e| matches!(e, Event::Link(_) | Event::Saved(_) | Event::NotSaved(_)))
        );
        assert!(!rig.path("downloads/list 3.csv").exists());
    }

    fn fails() {
        let mut rig = Rig::new();
        let path = rig.path("site/none.html");
        rig.open(rig.want(&path, &rig.path("site")));
        rig.wait(|e| matches!(e, Event::Fails(Fail::Gone)));

        rig.body("<title>Tea</title>");
        let end = |rig: &Rig| {
            let id: i32 = unsafe { objc2::msg_send![&*rig.view(), _webProcessIdentifier] };
            assert!(id > 0);
            // The process of this very page.
            std::process::Command::new("kill")
                .args(["-9", &id.to_string()])
                .status()
                .unwrap();
        };
        rig.heard.borrow_mut().clear();
        end(&rig);
        rig.wait(|e| matches!(e, Event::Loading(false)));
        assert!(!rig.is_told(|e| matches!(e, Event::Fails(_))));
        end(&rig);
        rig.wait(|e| matches!(e, Event::Fails(Fail::Closed)));
    }

    fn films() {
        let mut rig = Rig::new();
        let path = rig.put(
            "film.html",
            "<!doctype html><script>webkit.messageHandlers.film.postMessage(0)</script>",
        );
        let want = Want {
            plays: true,
            ..rig.want(&path, Path::new("/"))
        };
        rig.open(want);
        rig.wait(|e| matches!(e, Event::Fails(Fail::Mute)));
    }
}
