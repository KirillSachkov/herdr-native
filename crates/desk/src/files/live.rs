//! A page or a film that lives in the panel. The browser engine of the system
//! draws it beneath the window's own picture, so menus and cards lie over it.

use super::paper::act;
use feed::lang::t;
use feed::look::{Look, TEXT};
use feed::places::{Leads, leads};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Global, KeyBinding,
    MouseButton, NativeView, PathPromptOptions, Subscription, Task, WeakEntity, Window, actions,
    div, px,
};
use gpui_base::input::{Input, InputState};
use papers::Stamp;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use web::{Asked, Event, Fail, Page, Question, Want};

actions!(live, [LoadAgain, SayYes, SayNo]);

/// One nobody looks at for so long is closed; it opens anew for the next look.
const IDLE: Duration = Duration::from_secs(15 * 60);
/// What comes sooner needs no word about waiting.
const SLOW: Duration = Duration::from_millis(350);

pub fn keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(
            if cfg!(target_os = "macos") {
                "cmd-r"
            } else {
                "ctrl-r"
            },
            LoadAgain,
            Some("Live"),
        ),
        KeyBinding::new("enter", SayYes, Some("LiveAsks")),
        KeyBinding::new("escape", SayNo, Some("LiveAsks")),
        // Before the field, which has them for itself.
        KeyBinding::new("enter", SayYes, Some("LiveAsks > Input")),
        KeyBinding::new("escape", SayNo, Some("LiveAsks > Input")),
    ]);
}

type Tell = Rc<dyn Fn(Event)>;

/// What opens a page: the tests put one in its place that draws nothing.
pub struct Browser(pub Rc<Opens>);

type Opens = dyn Fn(Want, Tell) -> Option<Box<dyn Page>>;

impl Global for Browser {}

pub enum Said {
    /// There is something to see, or a reason why not.
    Ready,
    /// The person went on to this file.
    Open(String),
    /// The film has to be shown in another way.
    Mute,
}

#[derive(Clone, Debug, PartialEq)]
enum Fails {
    Of(Fail),
    /// Nothing here can draw a page.
    Nothing,
}

struct Open {
    view: NativeView,
    page: Box<dyn Page>,
    _hears: Task<()>,
}

struct Asks {
    question: Question,
    field: Option<Entity<InputState>>,
    focus: FocusHandle,
    /// The keyboard goes back there.
    back: Option<FocusHandle>,
    _sees: Option<Subscription>,
}

pub struct Live {
    path: PathBuf,
    root: PathBuf,
    /// A film: where the page with its player is put.
    film: Option<PathBuf>,
    open: Option<Open>,
    opens: Option<Task<()>>,
    /// The version of the file that is loaded.
    stamp: Option<Stamp>,
    dark: bool,
    is_shown: bool,
    is_slow: bool,
    fails: Option<Fails>,
    pub title: String,
    pub loads: bool,
    /// Why something it wanted to save is not there.
    not_saved: Option<String>,
    asks: Option<Asks>,
    rests: Option<Task<()>>,
}

impl EventEmitter<Said> for Live {}

/// The one on the screen.
struct Looked(Option<WeakEntity<Live>>);

impl Global for Looked {}

/// Tells which one is on the screen; what plays in the one before goes on, but
/// not for ever.
pub fn look_at(shown: Option<WeakEntity<Live>>, cx: &mut App) {
    let was = cx.try_global::<Looked>().and_then(|l| l.0.clone());
    if was == shown {
        return;
    }
    cx.set_global(Looked(shown.clone()));
    if let Some(was) = was {
        let _ = was.update(cx, |live, cx| {
            live.rests = Some(cx.spawn(async move |live, cx| {
                cx.background_executor().timer(IDLE).await;
                let _ = live.update(cx, |live, _| live.close());
            }));
        });
    }
    if let Some(shown) = shown {
        let _ = shown.update(cx, |live, _| live.rests = None);
    }
}

impl Live {
    /// `film`: the folder for the page with its player, when it is one.
    pub fn new(path: PathBuf, root: PathBuf, film: Option<PathBuf>) -> Self {
        Self {
            path,
            root,
            film,
            open: None,
            opens: None,
            stamp: None,
            dark: false,
            is_shown: false,
            is_slow: false,
            fails: None,
            title: String::new(),
            loads: false,
            not_saved: None,
            asks: None,
            rests: None,
        }
    }

    fn close(&mut self) {
        (self.open, self.opens, self.asks) = (None, None, None);
        (self.is_shown, self.loads, self.is_slow) = (false, false, false);
    }

    /// The file is of this version now.
    pub fn of(&mut self, stamp: Option<Stamp>, window: &mut Window, cx: &mut Context<Self>) {
        if self.stamp != stamp {
            let is_first = self.stamp.is_none();
            self.stamp = stamp;
            if !is_first {
                self.again(window, cx);
            }
        }
    }

    fn again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.not_saved = None;
        match (self.fails.take(), &self.open) {
            (None, Some(open)) => open.page.reload(),
            _ => {
                self.close();
                self.start(window, cx);
            }
        }
        cx.notify();
    }

    pub fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open.is_some() || self.opens.is_some() || self.fails.is_some() {
            return;
        }
        let slow = cx.spawn(async move |live, cx| {
            cx.background_executor().timer(SLOW).await;
            let _ = live.update(cx, |live: &mut Self, cx| {
                live.is_slow = !live.is_shown;
                cx.emit(Said::Ready);
                cx.notify();
            });
        });
        let (path, all, stamp) = (self.path.clone(), self.film.clone(), self.stamp);
        let player = cx.background_spawn(async move {
            let Some(all) = all else {
                return Ok(None);
            };
            let parts = papers::parts(&all, &path, stamp.unwrap_or_default())?;
            papers::player(&path, &parts).map(Some)
        });
        self.opens = Some(cx.spawn_in(window, async move |live, cx| {
            let player = player.await;
            let _ = live.update_in(cx, |live, window, cx| match player {
                Ok(player) => live.open(player, window, cx),
                Err(why) => {
                    let why = match why {
                        papers::Why::Gone => Fail::Gone,
                        why => Fail::Other(super::why(&why)),
                    };
                    live.fail(Fails::Of(why), cx);
                }
            });
            // It is told apart by whether something is shown when its time comes.
            slow.await;
        }));
        cx.notify();
    }

    fn open(&mut self, player: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let home = std::env::home_dir().unwrap_or_default();
        self.dark = Look::of(cx).dark;
        let want = Want {
            plays: player.is_some(),
            // Its film lies elsewhere, and the page is this app's own.
            root: match player.is_some() {
                true => PathBuf::from("/"),
                false => self.root.clone(),
            },
            path: player.unwrap_or_else(|| self.path.clone()),
            dark: self.dark,
            downloads: home.join("Downloads"),
            keeps: true,
        };
        let (tell, hears) = async_channel::unbounded();
        let tell: Tell = Rc::new(move |event| _ = tell.try_send(event));
        let page = match cx.try_global::<Browser>().map(|b| b.0.clone()) {
            Some(open) => open(want, tell),
            None => web::open(want, tell),
        };
        let view = page.as_ref().and_then(|page| {
            // SAFETY: the page has made this view for itself, nobody has put it
            // anywhere, and it is held for as long as this handle.
            unsafe { NativeView::new(page.view(), window, cx) }.ok()
        });
        let (Some(page), Some(view)) = (page, view) else {
            return self.fail(Fails::Nothing, cx);
        };
        let hears = cx.spawn_in(window, async move |live, cx| {
            while let Ok(event) = hears.recv().await {
                let heard = live.update_in(cx, |live, window, cx| live.hear(event, window, cx));
                if heard.is_err() {
                    return;
                }
            }
        });
        self.open = Some(Open {
            view,
            page,
            _hears: hears,
        });
    }

    fn fail(&mut self, why: Fails, cx: &mut Context<Self>) {
        self.asks = None;
        self.fails = Some(why);
        cx.emit(Said::Ready);
        cx.notify();
    }

    fn hear(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Shown => {
                (self.is_shown, self.is_slow) = (true, false);
                cx.emit(Said::Ready);
            }
            Event::Title(title) => self.title = title,
            Event::Loading(loads) => self.loads = loads,
            Event::Link(url) => match leads(&url) {
                Some(Leads::Page(url) | Leads::Out(url)) => cx.open_url(&url),
                Some(Leads::File(place)) => cx.emit(Said::Open(place.path)),
                None => {}
            },
            Event::Asks(question) => self.ask(question, window, cx),
            Event::Chooses {
                many,
                folders,
                answer,
            } => {
                let paths = cx.prompt_for_paths(PathPromptOptions {
                    files: !folders,
                    directories: folders,
                    multiple: many,
                    prompt: None,
                });
                cx.spawn(async move |_, _| {
                    if let Ok(Ok(Some(paths))) = paths.await {
                        answer.give(paths);
                    }
                })
                .detach();
            }
            Event::Saved(path) => cx.emit(Said::Open(path.to_string_lossy().into_owned())),
            Event::NotSaved(why) => self.not_saved = Some(why),
            Event::Fails(Fail::Mute) => cx.emit(Said::Mute),
            Event::Fails(why) => self.fail(Fails::Of(why), cx),
        }
        cx.notify();
    }

    fn ask(&mut self, question: Question, window: &mut Window, cx: &mut Context<Self>) {
        let focus = cx.focus_handle();
        let field = match &question.kind {
            Asked::Prompt(first) => Some(cx.new(|cx| {
                let mut field = InputState::new(window, cx);
                field.set_value(first.clone(), window, cx);
                field.set_selected_range(0..first.len(), cx);
                field
            })),
            _ => None,
        };
        // Who writes elsewhere goes on writing there.
        let own = self.open.as_ref().map(|o| o.view.focus_handle(cx));
        let back = own.filter(|own| own.is_focused(window));
        if back.is_some() {
            match &field {
                Some(field) => field.focus_handle(cx).focus(window, cx),
                None => focus.focus(window, cx),
            }
        }
        let sees = field
            .as_ref()
            .map(|field| cx.observe(field, |_, _, cx| cx.notify()));
        self.asks = Some(Asks {
            question,
            field,
            focus,
            back,
            _sees: sees,
        });
    }

    fn reply(&mut self, yes: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asks) = self.asks.take() else {
            return;
        };
        if yes {
            let words = asks.field.map(|f| f.read(cx).value().to_string());
            asks.question.answer.give(words.unwrap_or_default());
        }
        if let Some(back) = asks.back {
            back.focus(window, cx);
        }
        cx.notify();
    }

    fn card(&self, look: Look, cx: &mut Context<Self>) -> Option<AnyElement> {
        let asks = self.asks.as_ref()?;
        let no = (asks.question.kind != Asked::Alert).then(|| {
            act("live-no", t("Cancel", "Отмена"), false, look)
                .on_click(cx.listener(|live, _, window, cx| live.reply(false, window, cx)))
        });
        let yes = act("live-yes", "OK", true, look)
            .on_click(cx.listener(|live, _, window, cx| live.reply(true, window, cx)));
        let field = asks.field.as_ref().map(|field| {
            div()
                .px(px(10.))
                .py(px(6.))
                .rounded(px(9.))
                .border_1()
                .border_color(look.border)
                .bg(look.back)
                .child(Input::new(field))
        });
        let card = div()
            .id("live-asks")
            .debug_selector(|| "live-asks".into())
            .key_context("LiveAsks")
            .track_focus(&asks.focus)
            .w(px(380.))
            .max_w_full()
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(look.border)
            .bg(look.over)
            .shadow_lg()
            .text_size(px(TEXT))
            .on_action(cx.listener(|live, _: &SayYes, window, cx| live.reply(true, window, cx)))
            .on_action(cx.listener(|live, _: &SayNo, window, cx| live.reply(false, window, cx)))
            .child(
                div()
                    .id("live-said")
                    .max_h(px(240.))
                    .overflow_y_scroll()
                    .child(asks.question.words.clone()),
            )
            .children(field)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(6.))
                    .children(no)
                    .child(yes),
            );
        let layer = div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_start()
            .justify_center()
            .pt(px(48.))
            .px(px(16.))
            .bg(gpui::black().opacity(0.33))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(card);
        Some(layer.into_any_element())
    }

    fn told(&self, why: &Fails, look: Look, cx: &mut Context<Self>) -> AnyElement {
        let words = match why {
            Fails::Nothing => t(
                "Pages can't be shown here on this system yet",
                "На этой системе страницы здесь пока не показать",
            )
            .to_owned(),
            Fails::Of(Fail::Gone) => {
                t("The file is no longer there", "Файла здесь больше нет").to_owned()
            }
            Fails::Of(Fail::Other(why)) => {
                let words = t(
                    "The page could not be opened",
                    "Страницу не удалось открыть",
                );
                format!("{words}: {why}")
            }
            Fails::Of(Fail::Closed | Fail::Mute) => t(
                "The page has closed: its process ended twice",
                "Страница закрылась: её процесс завершился дважды",
            )
            .to_owned(),
        };
        let again = (*why != Fails::Nothing).then(|| {
            act("live-again", t("Try again", "Повторить"), true, look)
                .on_click(cx.listener(|live, _, window, cx| live.again(window, cx)))
        });
        let out = act(
            "live-out",
            t("Open in the browser", "Открыть в браузере"),
            false,
            look,
        )
        .on_click(cx.listener(|live, _, _, cx| cx.open_with_system(&live.path)));
        div()
            .debug_selector(|| "live-fails".into())
            .size_full()
            .child(crate::changes::empty(words, look))
            .child(
                div()
                    .px(px(14.))
                    .flex()
                    .gap(px(6.))
                    .children(again)
                    .child(out),
            )
            .into_any_element()
    }
}

impl Render for Live {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        self.start(window, cx);
        if let Some(open) = self.open.as_ref().filter(|_| self.dark != look.dark) {
            open.page.dress(look.dark);
            self.dark = look.dark;
        }
        let body = match (&self.fails, &self.open) {
            (Some(why), _) => {
                let why = why.clone();
                Some(self.told(&why, look, cx))
            }
            (None, Some(open)) if self.is_shown => {
                open.view.set_background(look.back, cx);
                let view = div().debug_selector(|| "live-page".into()).size_full();
                Some(view.child(open.view.clone()).into_any_element())
            }
            _ => self.is_slow.then(|| super::opening(look)),
        };
        let bar = self.not_saved.as_ref().map(|why| {
            let words = t("It could not be saved", "Сохранить не удалось");
            super::foot(look).child(format!("{words}: {why}"))
        });
        div()
            .key_context("Live")
            .size_full()
            .flex()
            .flex_col()
            .on_action(cx.listener(|live, _: &LoadAgain, window, cx| live.again(window, cx)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .children(body)
                    .children(self.card(look, cx)),
            )
            .children(bar)
    }
}
