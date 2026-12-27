//! Local phone access. Only the live popup receives an invitation.
//! A status refresh never renews a code or expands a pending approval.
use crate::{
    model::{Happened, Model},
    over::{self, Place},
};
use feed::{
    lang::t,
    look::{Look, SMALL},
};
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, PathBuilder, SharedString, Window, canvas, div, point, px, rgb,
};
use serde_json::Value;
use std::time::{Duration, Instant};
use talk::wire::{Request, VERSION};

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
            colors,
        },
    });
}

pub(crate) fn open(model: &Entity<Model>, window: &mut Window, cx: &mut gpui::App) {
    over::open(model, "mobile", Place::Center, window, cx, |_, cx| {
        Phone::new(model.clone(), cx)
    });
}

struct Phone {
    model: Entity<Model>,
    next: u64,
    busy: Option<(&'static str, Instant)>,
    last: Instant,
    state: Value,
    code: Option<(String, String, Vec<String>)>,
    confirm: Option<String>,
    failed: bool,
}

impl Phone {
    fn new(model: Entity<Model>, cx: &mut Context<Self>) -> Self {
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
                phone.failed = true;
                phone.code = None;
                cx.notify();
                return;
            };
            phone.failed = false;
            phone.state = s.clone();
            let id = s["offer"]["id"].as_str();
            if phone
                .code
                .as_ref()
                .is_some_and(|(key, ..)| Some(key.as_str()) != id)
                || !s["pending"].is_null()
            {
                phone.code = None;
            }
            if let (Some(key), Some(code), Some(rows)) =
                (id, s["code"].as_str(), s["rows"].as_array())
            {
                let rows: Vec<_> = rows
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
                if (21..=177).contains(&rows.len())
                    && rows.iter().all(|r| {
                        r.len() == rows.len() && r.bytes().all(|c| matches!(c, b'1' | b'0'))
                    })
                {
                    let grouped = code
                        .as_bytes()
                        .chunks(4)
                        .map(String::from_utf8_lossy)
                        .collect::<Vec<_>>()
                        .join(" ");
                    phone.code = Some((key.into(), grouped, rows));
                }
            }
            if action == "on"
                && s["enabled"] == true
                && s["devices"].as_array().is_some_and(|d| d.is_empty())
            {
                phone.ask("pair", None, cx);
            } else if action == "status"
                && id.is_some()
                && s["pending"].is_null()
                && phone.code.is_none()
            {
                phone.ask("show", None, cx);
            }
            cx.notify();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if this
                    .update(cx, |v, cx| {
                        if v.busy
                            .is_some_and(|(_, at)| at.elapsed() > Duration::from_secs(6))
                        {
                            v.busy = None;
                            v.code = None;
                            v.failed = true;
                            cx.notify();
                        }
                        let quick = !v.state["offer"].is_null() || v.state["online"] != true;
                        if v.busy.is_none() && (quick || v.last.elapsed() >= Duration::from_secs(4))
                        {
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
            next: 0,
            busy: None,
            last: Instant::now(),
            state: Value::Null,
            code: None,
            confirm: None,
            failed: false,
        };
        phone.ask("show", None, cx);
        phone
    }

    fn ask(&mut self, action: &'static str, id: Option<String>, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some((action, Instant::now()));
        self.next = uuid::Uuid::new_v4().as_u128() as u64;
        let mut args = vec![action.into()];
        args.extend(id);
        self.model.read(cx).ask(Request::Phone {
            version: VERSION,
            tag: self.next,
            args,
        });
    }

    fn button(
        &self,
        action: &'static str,
        label: &'static str,
        id: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let look = Look::of(cx);
        let id = id.map(String::from);
        let key = SharedString::from(format!("phone-{action}-{}", id.as_deref().unwrap_or("")));
        let bad = matches!(action, "confirm" | "off" | "revoke");
        div()
            .id(key)
            .debug_selector(move || format!("phone-{action}"))
            .role(gpui::Role::Button)
            .aria_label(label)
            .cursor_pointer()
            .flex_none()
            .bg(look.raised)
            .hover(|s| s.bg(look.hover))
            .border_1()
            .border_color(look.border)
            .rounded(px(7.))
            .px(px(11.))
            .py(px(6.))
            .text_color(if bad { look.bad } else { look.text })
            .child(label)
            .on_click(cx.listener(move |v, _, _, cx| {
                if action == "confirm" {
                    v.confirm = id.clone();
                } else {
                    v.confirm = None;
                    v.ask(action, id.clone(), cx);
                }
                cx.notify();
            }))
            .into_any_element()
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

impl Render for Phone {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::of(cx);
        let s = &self.state;
        let enabled = s["enabled"] == true;
        let width = (f32::from(window.viewport_size().width) - 20.).clamp(1., 420.);
        let row = || div().flex().flex_none().items_center().gap(px(8.));
        let subtitle = |v: &'static str| div().text_color(look.muted).child(v);
        let mut parts = div()
            .id("phone-content")
            .w(px(width))
            .max_h(px((f32::from(window.viewport_size().height) - 32.).max(40.)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(px(18.))
            .gap(px(12.))
            .text_size(px(SMALL))
            .child(
                row()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(17.))
                            .child(t("Mobile access", "Доступ с телефона")),
                    )
                    .when(s["configured"] == true, |d| {
                        d.child(if enabled {
                            self.button("off", t("Turn off", "Выключить"), None, cx)
                        } else {
                            self.button("on", t("Turn on", "Включить"), None, cx)
                        })
                    }),
            );
        if self.failed {
            parts = parts.child(div().text_color(look.bad).child(t(
                "Could not update phone access. Check the connection.",
                "Не удалось обновить доступ. Проверьте соединение.",
            )));
        }
        let invite = &s["offer"];
        let pending = &s["pending"];
        let offer = invite["id"].as_str();
        if s.is_null() {
            parts = parts.child(subtitle(t("Connecting…", "Подключаюсь…")));
        } else if s["configured"] != true {
            parts=parts.child(subtitle(t("Configure your own relay first. Replace the sample host and address in this terminal command.","Сначала настройте свой сервер. В команде для терминала замените имя и адрес на свои.")))
              .child(div().rounded(px(7.)).bg(look.raised).p(px(10.)).child("herdr-native-engine phone configure shop https://shop.example"));
        } else if !enabled {
            parts = parts.child(subtitle(t(
                "Paired phones reconnect when you turn access on.",
                "Сохранённые телефоны подключатся после включения доступа.",
            )));
        } else if s["online"] != true {
            parts = parts.child(subtitle(if s["error"] == true {
                t(
                    "Check SSH and the relay. Retrying…",
                    "Проверьте SSH и сервер. Пробую снова…",
                )
            } else {
                t("Waiting for the server…", "Жду ответа сервера…")
            }));
        } else if let (Some(pin), Some(id)) = (pending["pin"].as_str(), pending["id"].as_str()) {
            parts=parts.child(div().child(pending["name"].as_str().unwrap_or("Browser").to_owned()))
                .child(div().debug_selector(||"phone-pin".into()).text_size(px(30.)).child(pin.to_owned()))
                .child(subtitle(t("Approve only if both numbers match. This phone can read chats, send messages and grant permissions.","Сверьте цифры на двух экранах. Телефон сможет читать чаты, писать сообщения и выдавать разрешения.")))
                .child(row().child(self.button("decline",t("Decline","Отклонить"),Some(id),cx)).child(self.button("approve",t("Approve","Разрешить"),Some(id),cx)));
        } else if let Some(id) = offer {
            if invite["ready"] == true
                && let Some((_, code, rows)) = &self.code
            {
                let left = invite["expires"]
                    .as_u64()
                    .unwrap_or_default()
                    .saturating_sub(feed::now())
                    .div_ceil(1000);
                parts = parts
                    .child(subtitle(t(
                        "Scan with your camera or enter the code on your phone.",
                        "Наведите камеру телефона на QR-код или введите код вручную.",
                    )))
                    .child(
                        div()
                            .debug_selector(|| "phone-qr".into())
                            .flex()
                            .flex_none()
                            .justify_center()
                            .child(qr(rows.clone(), (width - 44.).clamp(200., 260.))),
                    )
                    .child(
                        row()
                            .justify_center()
                            .child(div().text_size(px(17.)).child(code.clone()))
                            .child(format!("{}:{:02}", left / 60, left % 60)),
                    );
            } else {
                parts = parts.child(subtitle(t("Preparing QR code…", "Готовлю QR-код…")));
            }
            parts = parts.child(
                row()
                    .child(self.button("pair", t("New code", "Новый код"), None, cx))
                    .child(self.button("cancel", t("Cancel", "Отмена"), Some(id), cx)),
            );
        } else {
            parts = parts.child(row().child(self.button(
                "pair",
                t("Pair a phone", "Подключить телефон"),
                None,
                cx,
            )));
        }
        for d in s["devices"].as_array().into_iter().flatten() {
            if let Some(id) = d["id"].as_str() {
                let name = d["name"].as_str().unwrap_or("Browser");
                let line = row()
                    .child(div().flex_1().truncate().child(name.to_owned()))
                    .child(subtitle(if d["connected"] == true {
                        t("Connected", "Подключён")
                    } else {
                        t("Offline", "Не в сети")
                    }));
                parts = parts.child(line.child(if self.confirm.as_deref() == Some(id) {
                    self.button("revoke", t("Confirm", "Подтвердить"), Some(id), cx)
                } else {
                    self.button("confirm", t("Revoke", "Отозвать доступ"), Some(id), cx)
                }));
            }
        }
        parts
    }
}
