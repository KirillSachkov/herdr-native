//! What the feed costs: `cargo run --release -p feed --example cost [-- --check] [--shot <folder>] [--dark]`.
//!
//! Real text layout, no window: the numbers are the main thread's work for a
//! frame, before the graphics card. `--check` ends with an error when a
//! figure is over its budget in docs/native/architecture.md.

use feed::{Feed, Rows};
use gpui::{
    AppContext, Entity, HeadlessAppContext, InputEvent, ScrollDelta, ScrollEvent, WindowHandle,
    point, px, size,
};
use std::{sync::Arc, time::Instant};

const TURNS: usize = 5000;

fn words(n: usize, count: usize) -> String {
    const WORDS: [&str; 16] = [
        "check", "login", "server", "button", "form", "list", "reply", "error", "request", "table",
        "screen", "field", "data", "speed", "window", "stream",
    ];
    (0..count)
        .map(|i| WORDS[(n * 7 + i * 13) % 16])
        .collect::<Vec<_>>()
        .join(" ")
}

fn code(n: usize, lines: usize) -> String {
    let body: String = (0..lines)
        .map(|i| {
            format!(
                "export const value{i} = compute({n}, \"{}\"); // {}\n",
                words(i, 3),
                words(i + n, 4)
            )
        })
        .collect();
    format!("```ts\n{body}```")
}

fn answer(n: usize) -> String {
    let rows: String = (0..6)
        .map(|i| format!("| {} | {} ms | {} |\n", words(i, 2), i * n, words(i + 3, 3)))
        .collect();
    format!(
        "## Step {n}\n\n{}.\n\n- {}\n- **{}**\n- `src/file{n}.ts`\n\n{}\n\n| Name | Time | Result |\n|---|---|---|\n{rows}\n{}\n\n",
        words(n, 40),
        words(n + 1, 8),
        words(n + 2, 5),
        code(n, 24),
        words(n + 9, 60)
    )
}

fn talk(turns: usize) -> Rows {
    let mut rows = Rows::default();
    for n in 0..turns {
        rows.message(&format!("Next: {}", words(n, 12)));
        for k in 0..3 {
            rows.step("Bash", &format!("npm run step-{n}-{k}"));
        }
        rows.say(&answer(n));
    }
    rows
}

struct Bench {
    cx: HeadlessAppContext,
    window: WindowHandle<Feed>,
    over: Vec<String>,
}

impl Bench {
    fn open(rows: Rows) -> Self {
        let text = gpui_platform::current_platform(true).text_system();
        let mut cx = HeadlessAppContext::with_platform(
            text,
            Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let window = cx.open_window(size(px(900.), px(820.)), |_, cx| {
            gpui_base::init(cx);
            if std::env::args().any(|a| a == "--dark") {
                let theme = gpui_base::Theme::global_mut(cx);
                (theme.appearance, theme.tokens.colors) = (
                    gpui_base::ThemeAppearance::Dark,
                    gpui_base::ColorTokens::dark(),
                );
            }
            cx.new(|_| Feed::new(rows))
        });
        Self {
            cx,
            window: window.expect("a window without a screen"),
            over: vec![],
        }
    }

    /// One frame: what happens before it, the parsing it leads to, the drawing. Milliseconds of the main thread.
    fn frame(
        &mut self,
        happen: impl FnOnce(&Entity<Feed>, &mut gpui::Window, &mut gpui::App),
    ) -> f64 {
        let began = Instant::now();
        self.cx
            .update_window(self.window.into(), |root, window, cx| {
                happen(&root.downcast().expect("the feed"), window, cx);
            })
            .expect("the window");
        self.cx.run_until_parked();
        self.cx
            .update_window(self.window.into(), |_, window, cx| {
                window.draw(cx).clear(cx)
            })
            .expect("the window");
        began.elapsed().as_secs_f64() * 1000.
    }

    fn wheel(&mut self, dy: f32) -> f64 {
        self.frame(|_, window, cx| {
            let event = ScrollEvent {
                position: point(px(450.), px(400.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
                ..Default::default()
            };
            window.dispatch_event(event.to_platform_input(), cx);
        })
    }

    fn say(&mut self, more: &str) -> f64 {
        self.frame(|feed, _, cx| feed.update(cx, |feed, cx| feed.change(cx, |rows| rows.say(more))))
    }

    /// Prints a figure and holds its 99th of a hundred to `budget`.
    fn tell(&mut self, name: &str, mut all: Vec<f64>, budget: f64) {
        all.sort_by(f64::total_cmp);
        let part = |p: usize| all[(all.len() * p / 100).min(all.len() - 1)];
        println!(
            "{name:44} half {:5.2}  95th {:5.2}  99th {:5.2}  worst {:6.2} ms  of {budget}",
            part(50),
            part(95),
            part(99),
            part(100)
        );
        if part(99) > budget {
            self.over.push(name.to_owned());
        }
    }

    fn shot(&mut self, name: &str) {
        let Some(folder) = std::env::args().skip_while(|a| a != "--shot").nth(1) else {
            return;
        };
        let image = self
            .window
            .render_current_to_image(&mut self.cx)
            .expect("a picture");
        image
            .save(format!("{folder}/{name}.png"))
            .expect("the folder");
    }
}

/// Pieces of about `len` bytes, as a fast agent sends them between two frames.
fn pieces(text: &str, len: usize) -> impl Iterator<Item = &str> {
    text.as_bytes()
        .chunks(len)
        .map(|b| std::str::from_utf8(b).expect("plain words"))
}

/// Resident memory of this process, MB.
fn memory() -> f64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .expect("ps");
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .expect("a number")
        / 1024.
}

fn main() {
    let mut empty = Bench::open(Rows::default());
    empty.frame(|_, _, _| {});
    let before = memory();
    let began = Instant::now();
    let rows = talk(TURNS);
    println!(
        "{TURNS} turns, {} rows, cut in {:.0} ms",
        rows.len(),
        began.elapsed().as_secs_f64() * 1000.
    );
    let mut b = Bench::open(rows);
    let first = b.frame(|_, _, _| {});
    b.tell("the first frame of a long talk", vec![first], 50.);
    b.shot("end");

    let up = (0..600).map(|_| b.wheel(83.)).collect();
    b.tell("scrolling up, 5,000 px a second", up, 8.);
    b.shot("middle");
    let jump = (0..60).map(|_| b.wheel(5000.)).collect();
    b.tell("scrolling up by six screens a frame", jump, 16.);

    println!(
        "memory of the talk after scrolling: {:.0} MB over an empty window of {before:.0} MB",
        memory() - before
    );

    let reply: String = (0..8).map(answer).collect();
    let both = pieces(&reply, 24)
        .take(600)
        .map(|p| b.say(p).max(b.wheel(40.)))
        .collect();
    b.tell("scrolling while an answer streams below", both, 8.);
    b.frame(|feed, _, cx| feed.read(cx).list().scroll_to_end());
    let stream = pieces(&reply, 24).map(|p| b.say(p)).collect();
    b.tell("following an answer as it streams", stream, 8.);
    b.shot("stream");

    let long: String = (0..150).map(answer).collect();
    let all: Vec<f64> = pieces(&long, 200).map(|p| b.say(p)).collect();
    let tenth = all.len() / 10;
    println!("one answer of {} KB", long.len() / 1024);
    b.tell("  its first tenth", all[..tenth].to_vec(), 8.);
    b.tell("  its last tenth", all[all.len() - tenth..].to_vec(), 8.);

    let file = code(1, 10_000);
    let all: Vec<f64> = pieces(&file, 1000).map(|p| b.say(p)).collect();
    println!("a code block of 10,000 lines");
    b.tell(
        "  its last tenth",
        all[all.len() - all.len() / 10..].to_vec(),
        8.,
    );
    let end = pieces("\n\nDone, and then on with it.", 9)
        .map(|p| b.say(p))
        .collect();
    b.tell("  the words after it", end, 8.);
    b.shot("code");

    if std::env::args().any(|a| a == "--check") && !b.over.is_empty() {
        eprintln!("over budget: {}", b.over.join(", "));
        std::process::exit(1);
    }
}
