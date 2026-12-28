//! Local phone access. Only the live popup receives an invitation.
//! A status refresh never renews a code or expands a pending approval.
use crate::{
    model::{Happened, Model},
    over::{self, Place},
};
use feed::{
    lang::book as tr,
    look::{Look, SMALL},
};
use gpui::prelude::*;
use gpui::{Context, Entity, Focusable, Window};
use gpui_base::input::{InputEvent, InputState};

use serde_json::Value;
use std::time::{Duration, Instant};
use talk::wire::{Request, VERSION};

mod panel;

/// One subscription for the model, independent of the popup and panels.
pub(crate) fn watch_theme(cx: &mut Context<Model>) {
    cx.observe_global::<Look>(|model, cx| theme(model, cx))
        .detach();
}

pub(crate) fn theme(model: &Model, cx: &gpui::App) {
    let look = Look::of(cx);
    let colors = [
        look.side,
        look.back,
        look.raised,
        look.hover,
        look.border,
        look.text,
        look.muted,
        look.works,
        look.text,
        look.back,
        look.works,
        look.asks,
        look.good,
        look.selected,
        look.bad,
        look.good,
        look.asks,
        look.works,
    ]
    .map(|c| {
        let c = c.to_rgb();
        u32::from_be_bytes([c.r, c.g, c.b, c.a].map(|v| (v * 255.).round() as u8))
    });
    model.ask(Request::PhoneTheme {
        palette: talk::wire::PhonePalette {
            dark: look.dark,
            russian: feed::lang::is_russian(),
            colors,
        },
    });
}

#[gpui::test]
fn a_desktop_appearance_or_colour_edit_reaches_the_phone_once_without_a_timer(
    cx: &mut gpui::TestAppContext,
) {
    use crate::launch::Host;
    use gpui::WindowAppearance;
    use std::{cell::RefCell, rc::Rc};

    cx.update(|cx| {
        gpui_base::init(cx);
        Look::light().install(cx);
    });
    let updates = Rc::new(RefCell::new(Vec::new()));
    let out = updates.clone();
    let model = cx.new(|cx| {
        let model = Model::new(
            move |request| {
                if let Request::PhoneTheme { palette } = request {
                    out.borrow_mut().push(palette);
                }
                1
            },
            None,
            cx,
        );
        watch_theme(cx);
        model
    });
    let dark = ().theme(WindowAppearance::Dark);
    let light = ().theme(WindowAppearance::Light);
    let custom = Look {
        side: gpui::rgba(0x12345678).into(),
        ..light
    };
    for look in [dark, light, custom] {
        cx.update(|cx| look.install(cx));
        let sent = updates.take();
        let [palette] = sent.as_slice() else {
            panic!("expected exactly one immediate palette update")
        };
        assert_eq!(palette.dark, look.dark);
        if look == custom {
            assert_eq!(palette.colors[0], 0x12345678);
        }
    }
    drop(model);
    cx.update(|cx| dark.install(cx));
    assert!(updates.borrow().is_empty());
}

pub(crate) fn open(model: &Entity<Model>, window: &mut Window, cx: &mut gpui::App) {
    over::open(model, "mobile", Place::Center, window, cx, |window, cx| {
        Phone::new(model.clone(), window, cx)
    });
}

struct Code {
    id: String,
    groups: String,
    rows: Vec<String>,
}

impl Code {
    fn read(value: &Value, id: &str) -> Option<Self> {
        let code = value["code"].as_str()?;
        if code.len() != 16 || !code.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let rows: Vec<String> = value["rows"]
            .as_array()?
            .iter()
            .map(|v| v.as_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        if !(21..=177).contains(&rows.len())
            || rows
                .iter()
                .any(|r| r.len() != rows.len() || !r.bytes().all(|b| matches!(b, b'0' | b'1')))
        {
            return None;
        }
        let groups = code
            .as_bytes()
            .chunks_exact(4)
            .map(String::from_utf8_lossy)
            .collect::<Vec<_>>()
            .join(" ");
        Some(Self {
            id: id.into(),
            groups,
            rows,
        })
    }
}

struct Phone {
    model: Entity<Model>,
    next: u64,
    busy: Option<(&'static str, Instant)>,
    last: Instant,
    state: Value,
    code: Option<Code>,
    confirm: Option<String>,
    failed: Option<tr::Text>,
    fields: [Entity<InputState>; 3],
    copied: bool,
}

impl Phone {
    fn new(model: Entity<Model>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let fields = [tr::SSH_EXAMPLE, tr::HTTPS_EXAMPLE, tr::COMPUTER_NAME]
            .map(|text| crate::words::search_field(&model, text, window, cx));
        for (i, field) in fields.iter().enumerate() {
            cx.subscribe_in(field, window, move |v: &mut Self, _, ev, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    if let Some(next) = v.fields.get(i + 1) {
                        next.focus_handle(cx).focus(window, cx);
                    } else {
                        v.ask("setup", None, cx);
                    }
                }
            })
            .detach();
        }
        cx.subscribe(&model, |phone: &mut Self, _, ev, cx| {
            let Happened::Phone(tag, result) = ev else {
                return;
            };
            if phone.next != *tag {
                return;
            }
            let Some((action, _)) = phone.busy.take() else {
                return;
            };
            phone.last = Instant::now();
            let Ok(s) = result else {
                phone.fail(action, cx);
                return;
            };
            let refresh = action != "status"
                || phone.failed.is_some()
                || !s["offer"].is_null()
                || s != &phone.state;
            phone.failed = None;
            let id = s["offer"]["id"].as_str();
            let pending = !s["pending"].is_null();
            if phone
                .code
                .as_ref()
                .is_some_and(|c| Some(c.id.as_str()) != id)
                || pending
            {
                phone.code = None;
            }
            if let Some(id) = id
                && !pending
                && s["code"].is_string()
            {
                phone.code = Code::read(s, id);
            }
            phone.state = s.clone();
            if let Some(obj) = phone.state.as_object_mut() {
                obj.remove("code");
                obj.remove("rows");
            }
            let empty = s["devices"].as_array().is_some_and(Vec::is_empty);
            if matches!(action, "on" | "setup" | "show")
                && s["enabled"] == true
                && empty
                && id.is_none()
                && !pending
            {
                phone.ask("pair", None, cx);
            } else if action == "status" && id.is_some() && !pending && phone.code.is_none() {
                phone.ask("show", None, cx);
            }
            if refresh {
                cx.notify();
            }
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this
                    .update_in(cx, |v, window, cx| {
                        if !window.is_visible() {
                            return;
                        }
                        if let Some((action, at)) = v.busy
                            && at.elapsed() > Duration::from_secs(6)
                        {
                            v.busy = None;
                            v.fail(action, cx);
                        }
                        if v.state["enabled"] != true || v.busy.is_some() {
                            return;
                        }
                        let quick = !v.state["offer"].is_null() || v.state["online"] != true;
                        if quick || v.last.elapsed() >= Duration::from_secs(4) {
                            v.ask("status", None, cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        let mut phone = Self {
            model,
            fields,
            next: 0,
            busy: None,
            last: Instant::now(),
            state: Value::Null,
            code: None,
            confirm: None,
            failed: None,
            copied: false,
        };
        phone.ask("show", None, cx);
        phone
    }

    fn fail(&mut self, action: &str, cx: &mut Context<Self>) {
        self.code = None;
        self.failed = Some(if action == "setup" {
            tr::PHONE_SETUP_FAILED
        } else {
            tr::PHONE_ACCESS_FAILED
        });
        self.confirm = None;
        cx.notify();
    }

    fn locked(&self) -> bool {
        self.busy.is_some_and(|(action, _)| action != "status")
    }

    fn ask(&mut self, action: &'static str, id: Option<String>, cx: &mut Context<Self>) {
        // A click supersedes a background status request. Replies are matched
        // by tag, so an older poll cannot bring back a cancelled invitation.
        if self.locked() {
            return;
        }
        let mut args = vec![action.into()];
        if action == "setup" {
            if self.state["configured"] != false {
                return;
            }
            args.extend(
                self.fields
                    .iter()
                    .map(|f| f.read(cx).value().trim().to_owned()),
            );
        } else {
            args.extend(id);
        }
        self.busy = Some((action, Instant::now()));
        self.next = uuid::Uuid::new_v4().as_u128() as u64;
        if action != "status" {
            self.confirm = None;
            self.failed = None;
            if matches!(action, "pair" | "cancel" | "off") {
                self.code = None;
            }
            cx.notify();
        }
        self.model.read(cx).ask(Request::Phone {
            version: VERSION,
            tag: self.next,
            args,
        });
    }
}
