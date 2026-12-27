//! One right-click menu for files, web pages and other links.
use super::{Do, Line, Model, open};
use feed::lang::t;
use feed::places::{Leads, is_page};
use gpui::{App, Entity, Pixels, Point, Window};
use std::path::Path;

pub(crate) fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        t("Show in Finder", "Показать в Finder")
    } else if cfg!(windows) {
        t("Show in Explorer", "Показать в Проводнике")
    } else {
        t("Show in the file manager", "Показать в файловом менеджере")
    }
}

pub(crate) fn browser_label() -> &'static str {
    t("Open in the browser", "Открыть в браузере")
}

fn browser(action: Do) -> Line {
    Line::pick(browser_label(), false, action).with("globe")
}

pub(crate) fn file(
    model: &Entity<Model>,
    path: &str,
    gone: bool,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut lines = vec![];
    if !gone && is_page(path) && Path::new(path).is_file() {
        lines.push(browser(Do::OpenHtml(path.to_owned())));
    }
    let copy = t("Copy the path", "Скопировать путь");
    lines.push(Line::pick(copy, false, Do::Clipboard(path.to_owned())).with("files"));
    lines.push(Line::pick(reveal_label(), false, Do::Reveal(path.to_owned())).with("folder"));
    open(
        model,
        "link",
        move |_, _| lines.clone().into(),
        Some(at),
        window,
        cx,
    );
}

pub(crate) fn link(
    model: &Entity<Model>,
    target: &Leads,
    at: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut lines = vec![];
    let url = match target {
        Leads::File(place) => return file(model, &place.path, false, at, window, cx),
        Leads::Page(url) => {
            lines.push(browser(Do::OpenPage(url.clone())));
            url
        }
        Leads::Out(url) => url,
    };
    let copy = t("Copy the link", "Скопировать ссылку");
    lines.push(Line::pick(copy, false, Do::Clipboard(url.clone())).with("copy"));
    open(
        model,
        "link",
        move |_, _| lines.clone().into(),
        Some(at),
        window,
        cx,
    );
}
