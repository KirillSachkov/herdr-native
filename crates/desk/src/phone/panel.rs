//! The desktop end of a single invitation. The code never goes into a
//! tooltip, accessibility identifier or clipboard. Only the bare origin does.

use super::*;
use feed::icons::icon;
use gpui::{
    AnyElement, ClipboardItem, Div, KeyDownEvent, PathBuilder, SharedString, canvas, div, point,
    px, rgb,
};
use gpui_base::input::{Enter, Input};

fn row() -> Div {
    div().flex().flex_none().items_center().gap(px(8.))
}

fn column() -> Div {
    div().flex().flex_col().flex_none().gap(px(10.))
}

fn center() -> Div {
    column().w_full().items_center().text_center()
}

fn label(name: Option<&str>) -> String {
    match name {
        Some(text) if text != "Browser" => text.into(),
        _ => tr::WEB_BROWSER.get().into(),
    }
}

fn since(online: bool, created: Option<u64>) -> String {
    let status = if online {
        tr::CONNECTED.get()
    } else {
        tr::OFFLINE.get()
    };
    let when = created.and_then(|ms| jiff::Timestamp::from_millisecond(ms.try_into().ok()?).ok());
    if let Some(time) = when {
        let local = time.to_zoned_datetime(jiff::tz::TimeZone::system());
        format!("{status} · {}", local.strftime("%d.%m.%Y  %H:%M"))
    } else {
        status.into()
    }
}

impl Phone {
    fn button(
        &self,
        action: &'static str,
        words: &'static str,
        id: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = Look::of(cx);
        let id = id.map(String::from);
        let key = SharedString::from(format!("phone-{action}-{}", id.as_deref().unwrap_or("")));
        let primary = matches!(action, "approve" | "setup")
            || (action == "pair" && self.state["offer"].is_null());
        let target = id.as_ref().and_then(|id| {
            self.state["devices"]
                .as_array()?
                .iter()
                .find(|d| d["id"].as_str() == Some(id))
        });
        let name = target.map_or_else(
            || words.to_owned(),
            |d| format!("{} · {}", words, label(d["name"].as_str())),
        );
        div()
            .id(key)
            .debug_selector(move || format!("phone-{action}"))
            .role(gpui::Role::Button)
            .aria_label(name)
            .flex()
            .items_center()
            .justify_center()
            .flex_none()
            .h(px(32.))
            .px(px(12.))
            .rounded(px(8.))
            .bg(if primary { look.text } else { look.raised })
            .text_color(if primary {
                look.back
            } else if action == "revoke" {
                look.bad
            } else {
                look.text
            })
            .when(self.locked(), |d| d.opacity(0.65))
            .when(!self.locked(), |d| {
                d.cursor_pointer()
                    .hover(move |s| {
                        if primary {
                            s.opacity(0.86)
                        } else {
                            s.bg(look.hover)
                        }
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        match action {
                            "confirm" => v.confirm = id.clone(),
                            "keep" => v.confirm = None,
                            _ => v.ask(action, id.clone(), cx),
                        }
                        cx.notify();
                    }))
            })
            .child(words)
            .into_any_element()
    }

    fn setup(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let look = Look::of(cx);
        let mut form = column()
            .debug_selector(|| "phone-form".into())
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(tr::CONNECT_YOUR_SERVER.get()),
            )
            .child(div().text_color(look.muted).child(tr::RELAY_SETUP.get()))
            .on_action(|_: &Enter, _, _| {})
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "tab" {
                    let i = v
                        .fields
                        .iter()
                        .position(|f| f.focus_handle(cx).is_focused(window));
                    let next = if ev.keystroke.modifiers.shift {
                        i.unwrap_or(0) + 2
                    } else {
                        i.unwrap_or(2) + 1
                    };
                    v.fields[next % 3].focus_handle(cx).focus(window, cx);
                    cx.stop_propagation();
                }
            }));
        for (i, (field, name)) in self
            .fields
            .iter()
            .zip(["host", "origin", "name"])
            .enumerate()
        {
            let focus = field.focus_handle(cx).is_focused(window);
            let title = [tr::SSH_HOST, tr::HTTPS_ADDRESS, tr::COMPUTER_NAME][i].get();
            form = form.child(
                column().gap(px(4.)).child(title).child(
                    div()
                        .debug_selector(move || format!("phone-{name}"))
                        .w_full()
                        .rounded(px(7.))
                        .border_1()
                        .border_color(if focus { look.focus } else { look.border })
                        .px(px(8.))
                        .py(px(6.))
                        .child(Input::new(field)),
                ),
            );
        }
        form.child(row().child(self.button("setup", tr::SAVE_AND_CONNECT.get(), None, cx)))
    }

    fn status(&self, cx: &mut Context<Self>) -> Div {
        let look = Look::of(cx);
        let s = &self.state;
        let enabled = s["enabled"] == true;
        let (key, words) = if enabled {
            ("off", tr::TURN_OFF.get())
        } else {
            ("on", tr::TURN_ON.get())
        };
        let (status, selector) = if !enabled {
            (tr::MOBILE_ACCESS_OFF.get(), "phone-disabled")
        } else if s["online"] == true {
            (tr::CONNECTED.get(), "phone-online")
        } else if s["error"] == true {
            (tr::RECONNECTING.get(), "phone-reconnecting")
        } else {
            (tr::CONNECTING.get(), "phone-connecting")
        };
        let toggle = div()
            .id("phone-access")
            .debug_selector(move || format!("phone-{key}"))
            .role(gpui::Role::Switch)
            .aria_label(words)
            .aria_toggled(if enabled {
                gpui::Toggled::True
            } else {
                gpui::Toggled::False
            })
            .flex()
            .items_center()
            .flex_none()
            .w(px(36.))
            .h(px(21.))
            .p(px(3.))
            .rounded(px(11.))
            .bg(if enabled { look.text } else { look.muted })
            .when(enabled, |d| d.justify_end())
            .when(!self.locked(), |d| {
                d.cursor_pointer()
                    .hover(|s| s.opacity(0.86))
                    .on_click(cx.listener(move |v, _, _, cx| v.ask(key, None, cx)))
            })
            .tooltip(move |_, cx| cx.new(|_| feed::Tip(words.into())).into())
            .child(div().size(px(15.)).rounded(px(8.)).bg(look.over));
        row()
            .debug_selector(move || selector.into())
            .child(
                div()
                    .size(px(7.))
                    .rounded(px(4.))
                    .flex_none()
                    .bg(if s["online"] == true {
                        look.works
                    } else {
                        look.dim
                    }),
            )
            .child(status)
            .child(div().flex_1().min_w_0())
            .child(
                div()
                    .truncate()
                    .max_w(px(155.))
                    .text_color(look.muted)
                    .child(s["name"].as_str().unwrap_or_default().to_owned()),
            )
            .child(toggle)
    }

    fn address(&self, cx: &mut Context<Self>) -> Div {
        let Some(origin) = self.state["origin"]
            .as_str()
            .filter(|s| s.starts_with("https://"))
        else {
            return div();
        };
        let origin = origin.to_owned();
        let look = Look::of(cx);
        row()
            .justify_center()
            .w_full()
            .child(
                div()
                    .truncate()
                    .text_size(px(SMALL))
                    .text_color(look.muted)
                    .child(origin.clone()),
            )
            .child(
                feed::button(
                    "phone-url".into(),
                    if self.copied { "check" } else { "copy" },
                    tr::COPY_ADDRESS.get(),
                    look,
                )
                .debug_selector(|| "phone-url".into())
                .on_click(cx.listener(move |v, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(origin.clone()));
                    v.copied = true;
                    cx.notify();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_secs(2)).await;
                        let _ = this.update(cx, |v, cx| {
                            v.copied = false;
                            cx.notify();
                        });
                    })
                    .detach();
                })),
            )
    }

    fn approval(&self, name: String, id: &str, pin: &str, cx: &mut Context<Self>) -> Div {
        let look = Look::of(cx);
        let digits = if pin.len() == 6 && pin.is_ascii() {
            format!("{} {}", &pin[..3], &pin[3..])
        } else {
            pin.into()
        };
        center()
            .child(
                div()
                    .mt(px(18.))
                    .text_size(px(16.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(name),
            )
            .child(
                div()
                    .debug_selector(|| "phone-pin".into())
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_size(px(34.))
                    .child(digits),
            )
            .child(
                div()
                    .text_color(look.muted)
                    .child(tr::CHECK_PAIRING_CODE.get()),
            )
            .child(
                row()
                    .child(self.button("decline", tr::DECLINE.get(), Some(id), cx))
                    .child(self.button("approve", tr::APPROVE.get(), Some(id), cx)),
            )
    }

    fn invitation(&self, width: f32, id: &str, cx: &mut Context<Self>) -> Div {
        let offer = &self.state["offer"];
        let left = offer["expires"]
            .as_u64()
            .unwrap_or_default()
            .saturating_sub(feed::now())
            .div_ceil(1000);
        let mut invite = center();
        if let Some(code) = self
            .code
            .as_ref()
            .filter(|code| offer["ready"] == true && code.id == id && left > 0)
        {
            let modules = code.rows.len() as f32 + 8.;
            let pixels = modules * ((width - 44.).min(222.) / modules).floor().max(1.);
            invite = invite
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(tr::SCAN_WITH_YOUR_CAMERA_OR_ENTER.get()),
                )
                .child(
                    div()
                        .debug_selector(|| "phone-qr".into())
                        .flex_none()
                        .child(qr(code.rows.clone(), pixels)),
                )
                .child(self.address(cx))
                .child(
                    div()
                        .debug_selector(|| "phone-groups".into())
                        .text_size(px(16.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(code.groups.clone()),
                );
        } else {
            invite = invite.child(
                div()
                    .text_color(Look::of(cx).muted)
                    .debug_selector(|| "phone-preparing".into())
                    .child(tr::PREPARING_QR_CODE.get()),
            );
        }
        invite.child(
            row()
                .when(left > 0, |r| {
                    r.child(div().text_color(Look::of(cx).muted).child(format!(
                        "{}:{:02}",
                        left / 60,
                        left % 60
                    )))
                })
                .child(self.button("pair", tr::NEW_CODE.get(), None, cx))
                .child(self.button("cancel", tr::CANCEL.get(), Some(id), cx)),
        )
    }

    fn devices(&self, devices: &[Value], cx: &mut Context<Self>) -> Div {
        let look = Look::of(cx);
        let mut body = column()
            .pt(px(10.))
            .border_t_1()
            .border_color(look.border)
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(tr::PAIRED_PHONES.get()),
            );
        for d in devices {
            let Some(id) = d["id"].as_str() else {
                continue;
            };
            let connected = d["connected"] == true;
            let name = label(d["name"].as_str());
            let status = since(connected, d["created"].as_u64());
            let mut line = row()
                .debug_selector(move || {
                    if connected {
                        "phone-active"
                    } else {
                        "phone-away"
                    }
                    .into()
                })
                .child(icon(
                    "phone",
                    17.,
                    if connected { look.works } else { look.muted },
                ))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .truncate()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_color(look.muted)
                                .text_size(px(SMALL))
                                .child(status),
                        ),
                );
            if self.confirm.as_deref() == Some(id) {
                line = line
                    .child(self.button("keep", tr::CANCEL.get(), Some(id), cx))
                    .child(self.button("revoke", tr::CONFIRM.get(), Some(id), cx));
            } else {
                line = line.child(self.button("confirm", tr::REVOKE.get(), Some(id), cx));
            }
            body = body.child(line);
        }
        body
    }
}

impl Render for Phone {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let width = (f32::from(window.viewport_size().width) - 20.).clamp(1., 420.);
        let height = (f32::from(window.viewport_size().height) - 32.).max(40.);
        let muted = |words: &'static str| div().flex_none().text_color(look.muted).child(words);
        let close = feed::button("phone-close".into(), "x", tr::CLOSE.get(), look)
            .debug_selector(|| "phone-close".into())
            .on_click(cx.listener(|v, _, window, cx| over::close(&v.model, window, cx)));
        let head = row()
            .child(icon("phone", 18., look.text))
            .child(
                div()
                    .flex_1()
                    .text_size(px(16.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(tr::MOBILE_ACCESS.get()),
            )
            .child(close);
        let s = &self.state;
        let configured = s["configured"] == true;
        let mut panel = div()
            .flex()
            .flex_col()
            .w(px(width))
            .max_h(px(height))
            .p(px(18.))
            .gap(px(14.))
            .text_color(look.text)
            .text_size(px(13.))
            .child(head);
        if configured {
            panel = panel.child(self.status(cx));
        }
        let mut parts = div()
            .id("phone-content")
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(15.));
        if let Some(reason) = self.failed {
            parts = parts.child(
                div()
                    .flex_none()
                    .debug_selector(|| "phone-error".into())
                    .text_color(look.bad)
                    .child(reason.get()),
            );
        }
        let pending = &s["pending"];
        let devices = s["devices"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let offer = s["offer"]["id"].as_str();
        let active = s["enabled"] == true;
        if s.is_null() {
            if self.failed.is_some() {
                parts =
                    parts.child(row().child(self.button("show", tr::TRY_AGAIN.get(), None, cx)));
            } else {
                parts = parts.child(muted(tr::CONNECTING.get()));
            }
        } else if !configured {
            parts = parts.child(self.setup(window, cx));
        } else if !active {
            parts = parts.child(muted(tr::PHONE_RECONNECT_HINT.get()));
        } else if self.failed.is_some() {
            parts = parts.child(row().child(self.button("show", tr::TRY_AGAIN.get(), None, cx)));
        } else if s["online"] != true {
            parts = parts.child(muted(if s["error"] == true {
                tr::CHECK_SSH_AND_RELAY_RETRYING.get()
            } else {
                tr::WAITING_FOR_SERVER.get()
            }));
        } else if let (Some(pin), Some(id)) = (pending["pin"].as_str(), pending["id"].as_str()) {
            parts = parts.child(self.approval(label(pending["name"].as_str()), id, pin, cx));
        } else if let Some(id) = offer {
            parts = parts.child(self.invitation(width, id, cx));
        } else {
            parts = parts.child(
                center()
                    .when(devices.is_empty(), |d| {
                        d.child(muted(tr::PHONE_FIRST_PAIR.get()))
                    })
                    .child(self.button("pair", tr::PAIR_PHONE.get(), None, cx))
                    .child(self.address(cx))
                    .when(!devices.is_empty(), |d| {
                        d.child(muted(tr::PHONE_ADDRESS_HINT.get()))
                    }),
            );
        }
        if !devices.is_empty() && offer.is_none() && pending.is_null() {
            parts = parts.child(self.devices(devices, cx));
        }
        panel.child(parts)
    }
}

fn qr(rows: Vec<String>, width: f32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let step = (f32::from(bounds.size.width) / (rows.len() + 8) as f32)
                .floor()
                .max(1.);
            let offset = (f32::from(bounds.size.width) - rows.len() as f32 * step) * 0.5;
            let mut path = PathBuilder::fill();
            for (y, row) in rows.iter().enumerate() {
                let mut first = None;
                for (x, c) in row.bytes().chain([b'0']).enumerate() {
                    if c == b'1' {
                        first.get_or_insert(x);
                    } else if let Some(start) = first.take() {
                        let at = |x: usize, y: usize| {
                            bounds.origin
                                + point(px(offset + x as f32 * step), px(offset + y as f32 * step))
                        };
                        path.move_to(at(start, y));
                        path.line_to(at(x, y));
                        path.line_to(at(x, y + 1));
                        path.line_to(at(start, y + 1));
                        path.close();
                    }
                }
            }
            if let Ok(p) = path.build() {
                window.paint_path(p, rgb(0));
            }
        },
    )
    .size(px(width))
    .bg(rgb(0xffffff))
}
