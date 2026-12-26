//! The whole window over a real engine with stand-ins for agents, without a
//! screen: `cargo run -p desk --example shots -- <folder> [--dark] [--ru]`.
//! Build the engine and its stand-in first:
//! `cargo build -p engine --bins --examples`.

#[path = "../../engine/tests/whole/rig.rs"]
#[allow(dead_code)]
mod rig;

use client::{Client, Word};
use desk::{Draft, Model, Page, Shell, keys};
use feed::icons::Icons;
use feed::look::{Look, fonts};
use gpui::{
    AppContext, HeadlessAppContext, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent,
    WindowHandle, point, px, size,
};
use gpui::{InputEvent, Keystroke};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};
use talk::Status;

struct Stage {
    cx: HeadlessAppContext,
    window: WindowHandle<Shell>,
    words: Receiver<Word>,
    folder: String,
}

fn is(arg: &str) -> bool {
    std::env::args().any(|a| a == arg)
}

impl Stage {
    fn new(rig: &rig::Rig, folder: String) -> Self {
        let text = gpui_platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(Icons),
            gpui_platform::current_headless_renderer,
        );
        let (heard, words) = channel();
        let client = Client::new(rig.home(), || Ok(()), move |word| _ = heard.send(word));
        let window = cx.open_window(size(px(1180.), px(780.)), |window, cx| {
            gpui_base::init(cx);
            keys(cx);
            fonts(cx);
            let look = if is("--dark") {
                Look::dark()
            } else {
                Look::light()
            };
            look.install(cx);
            let model = cx.new(|cx| Model::new(move |request| _ = client.ask(request), None, cx));
            cx.new(|cx| Shell::new(model, window, cx))
        });
        let window = window.expect("a window without a screen");
        Self {
            cx,
            window,
            words,
            folder,
        }
    }

    fn turn(&mut self) {
        let all: Vec<Word> = self.words.try_iter().collect();
        self.with(|shell, _, cx| {
            if !all.is_empty() {
                shell.model.update(cx, |model, cx| model.hear(all, cx));
            }
        });
        self.cx.run_until_parked();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                window.draw(cx).clear(cx)
            })
            .expect("the window");
    }

    fn with<R>(
        &mut self,
        f: impl FnOnce(&mut Shell, &mut gpui::Window, &mut gpui::Context<Shell>) -> R,
    ) -> R {
        let done = self
            .cx
            .update_window(self.window.into(), |root, window, cx| {
                let shell = root.downcast::<Shell>().expect("the shell");
                shell.update(cx, |shell, cx| f(shell, window, cx))
            });
        done.expect("the window")
    }

    fn till(&mut self, what: &str, is: impl Fn(&Model) -> bool) {
        let end = Instant::now() + Duration::from_secs(8);
        loop {
            self.turn();
            if self.with(|shell, _, cx| is(shell.model.read(cx))) {
                return;
            }
            assert!(Instant::now() < end, "not in 8 s: {what}");
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn wait(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.turn();
            std::thread::sleep(Duration::from_millis(8));
        }
    }

    fn send(&mut self, text: &str) {
        let draft = Draft {
            text: text.into(),
            files: vec![],
        };
        self.with(|shell, _, cx| {
            shell
                .model
                .update(cx, |model, cx| model.send(draft, false, cx))
        });
    }

    fn key(&mut self, key: &str) {
        let key = Keystroke::parse(key.to_owned().leak()).expect("a key");
        let _ = self.cx.update_window(self.window.into(), |_, window, cx| {
            window.dispatch_keystroke(key, cx)
        });
        self.turn();
    }

    fn click(&mut self, x: f32, y: f32, button: MouseButton) {
        let position = point(px(x), px(y));
        let down = MouseDownEvent {
            position,
            button,
            click_count: 1,
            modifiers: Modifiers::default(),
            first_mouse: false,
        };
        let up = MouseUpEvent {
            position,
            button,
            click_count: 1,
            modifiers: Modifiers::default(),
        };
        for event in [down.to_platform_input(), up.to_platform_input()] {
            let _ = self.cx.update_window(self.window.into(), |_, window, cx| {
                window.dispatch_event(event, cx)
            });
            self.turn();
        }
    }

    fn shot(&mut self, name: &str) {
        self.turn();
        let image = self
            .window
            .render_current_to_image(&mut self.cx)
            .expect("a picture");
        image
            .save(format!("{}/{name}.png", self.folder))
            .expect("the folder");
    }
}

fn main() {
    let folder = std::env::args().nth(1).expect("a folder for the pictures");
    if is("--ru") {
        feed::lang::speak("ru");
    }
    let rig = rig::Rig::new("shots", rig::USUAL);
    let work = |name: &str| {
        let path = rig.root.join("work").join(name);
        std::fs::create_dir_all(&path).unwrap();
        path.to_string_lossy().into_owned()
    };
    let (shop, site) = (work("shop"), work("site"));
    let mut stage = Stage::new(&rig, folder);
    stage.till("the agents", |m| m.desk.agents.len() == 2);
    stage.shot("1-nothing");
    let choose = |agent: &'static str, folder: String| {
        move |shell: &mut Shell, _: &mut gpui::Window, cx: &mut gpui::Context<Shell>| {
            shell.model.update(cx, |model, cx| {
                model.go(Page::New, cx);
                model.desk.kept.agent = agent.into();
                model.desk.learn_folder(&folder);
                model.desk.kept.folder = folder;
                cx.notify();
            })
        }
    };
    let idle = |m: &Model| {
        m.here()
            .is_some_and(|o| o.head.status == Status::Idle && o.head.queue.is_empty())
            && m.desk.open().is_some_and(|r| r.status == Status::Idle)
    };
    stage.with(choose("claude", shop.clone()));
    stage.send("count 60 steps");
    stage.till("the answer", idle);
    stage.with(choose("codex", site));
    stage.send("limit");
    stage.till("the limit", idle);
    stage.shot("2-error");
    records(&rig.root);
    stage.click(60., 760., MouseButton::Left);
    stage.till("the tokens", |m| m.tokens("claude").is_some());
    stage.till("the plans", |m| !m.asks_plans);
    stage.shot("13-limits");
    stage.key("escape");
    stage.with(choose("claude", shop));
    stage.shot("3-new");
    stage.send("count 400 every 10 steps");
    stage.till("words", |m| {
        m.here().is_some_and(|o| o.head.status == Status::Working)
    });
    stage.wait(700);
    stage.send("ask about the delivery page");
    stage.send("recall what was said");
    stage.wait(300);
    stage.shot("4-working");
    stage.key("escape");
    stage.till("the stop", idle_with_queue);
    stage.shot("5-stopped");
    stage.key(if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    });
    stage.till("an ask", |m| {
        m.here().is_some_and(|o| o.head.status == Status::Blocked)
    });
    stage.wait(100);
    stage.shot("6-asks");
    for letter in "use the test server".chars() {
        let key = if letter == ' ' {
            "space".to_owned()
        } else {
            letter.to_string()
        };
        stage.key(&key);
    }
    stage.shot("7-words");
    stage.key("enter");
    stage.wait(500);
    stage.shot("8-refused");
    stage.till("the end", idle);
    let menus = [
        ("agent", 330., 470.),
        ("folder", 420., 470.),
        ("model", 430., 726.),
        ("access", 500., 726.),
    ];
    for (n, (menu, x, y)) in menus.into_iter().enumerate() {
        // In a thread its agent and folder are settled.
        if n == 0 {
            stage.with(|shell, _, cx| shell.model.update(cx, |m, cx| m.go(Page::New, cx)));
        } else if n == 2 {
            stage.key("ctrl-tab");
        }
        stage.click(x, y, MouseButton::Left);
        stage.shot(&format!("9-{menu}"));
        stage.key("escape");
    }
    stage.click(150., 100., MouseButton::Right);
    stage.shot("9-thread");
    stage.key("down");
    stage.key("enter");
    stage.till("a pinned one", |m| m.desk.rows()[0].pinned > 0);
    stage.shot("9-pinned");
    stage.key("f2");
    stage.shot("9-rename");
    stage.key("escape");
    stage.click(150., 130., MouseButton::Left);
    stage.click(150., 100., MouseButton::Left);
    stage.send("question about the colour");
    stage.till("a question", |m| {
        m.here().is_some_and(|o| !o.head.asks.is_empty())
    });
    stage.wait(400);
    stage.shot("10-question");
    stage.click(500., 640., MouseButton::Left);
    stage.till("the end", idle);
    for file in ["src/cart.rs", "src/delivery/cart_total.rs", "README.md"] {
        let file = rig.root.join("work/shop").join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "x").unwrap();
    }
    let hints = |letters: &str, name: &str, stage: &mut Stage| {
        for letter in letters.chars() {
            stage.key(&letter.to_string());
        }
        stage.wait(800);
        stage.shot(name);
        stage.key("escape");
        for _ in letters.chars() {
            stage.key("backspace");
        }
        stage.key("escape");
    };
    hints("/", "12-commands", &mut stage);
    hints("@cart", "12-files", &mut stage);
    stage.with(|shell, _, cx| shell.model.update(cx, |m, cx| m.go(Page::New, cx)));
    hints("/r", "12-new", &mut stage);
    stage.click(150., 100., MouseButton::Left);
    let files = [
        "plan.md",
        "crates/feed/icons/a-long-name-of-a-file-that-is-attached.svg",
    ];
    let paths: Vec<std::path::PathBuf> = files.iter().map(|f| rig.root.join(f)).collect();
    for path in &paths {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }
    stage.with(|shell, _, cx| shell.composer.update(cx, |c, cx| c.attach(&paths, cx)));
    stage.shot("11-files");
}

/// Conversations of the last days, for the tokens of the week.
fn records(root: &std::path::Path) {
    let folder = root.join("home/.claude/projects/-w-shop");
    std::fs::create_dir_all(&folder).unwrap();
    let line = |(n, tokens): (u64, u64)| {
        let at = std::time::SystemTime::now() - Duration::from_secs(n * 86_400);
        let at = jiff::Timestamp::try_from(at).unwrap();
        format!(
            "{{\"type\":\"assistant\",\"timestamp\":\"{at}\",\"message\":{{\"id\":\"m{n}\",\"usage\":{{\"output_tokens\":{tokens}}}}}}}\n"
        )
    };
    let days = [
        (0, 4_200_000),
        (1, 31_000_000),
        (2, 9_000_000),
        (4, 600_000),
        (5, 18_000_000),
    ];
    let lines: String = days.into_iter().map(line).collect();
    std::fs::write(folder.join("a.jsonl"), lines).unwrap();
}

fn idle_with_queue(m: &Model) -> bool {
    m.here().is_some_and(|o| o.head.status == Status::Idle)
}
