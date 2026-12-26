//! The files of the checkout beside the conversation: a tree with a search, and
//! an open file that can be read, edited and commented on.

mod doc;
mod edits;
mod grid;
mod leaves;
mod live;
mod noise;
mod paint;
mod paper;
mod timing;
pub use timing::time_file_work;
mod tree;
mod view;

use crate::panel::Tab;
use feed::lang::t;
use feed::look::{Look, SMALL};
use gpui::prelude::*;
use gpui::{Div, div, px};
pub use live::Browser;
pub use live::look_at;
pub use noise::only as hush_all_but;
use papers::Why;
pub use view::FilesView;

/// A line of the tree, and the width of the tree beside an open file.
const ROW: f32 = 27.;
const NAMES: f32 = 270.;

/// A file or a folder to be shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// In the checkout, or its whole path.
    pub path: String,
    /// Lines from 1, both ends included.
    pub lines: Option<(u32, u32)>,
    /// Where “back” leads.
    pub from: Option<Tab>,
    /// A request from this chat may not take focus or follow the user elsewhere.
    pub source: Option<String>,
}

pub fn keys(cx: &mut gpui::App) {
    view::keys(cx);
    live::keys(cx);
}

/// In place of a file that takes its time.
fn opening(look: Look) -> gpui::AnyElement {
    div()
        .debug_selector(|| "paper-opens".into())
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .text_color(look.dim)
        .child(feed::icons::spinner(13., look.dim))
        .child(t("Opening…", "Открываю…"))
        .into_any_element()
}

/// The line under a table, pages or a picture that tells how many there are.
fn foot(look: Look) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(30.))
        .px(px(14.))
        .border_t_1()
        .border_color(look.border)
        .text_size(px(SMALL))
        .text_color(look.dim)
}

fn note(words: String, look: Look) -> Div {
    div().text_size(px(SMALL)).text_color(look.dim).child(words)
}

/// Why a file is not shown.
fn why(why: &Why) -> String {
    match why {
        Why::Gone => t("There is no such file", "Такого файла нет"),
        Why::Shut(why) => {
            let words = t("The file could not be read", "Файл не удалось прочитать");
            return format!("{words}: {why}");
        }
        Why::Locked => t(
            "It could not be opened: it is protected by a password, damaged, or not what its name says",
            "Открыть не удалось: файл защищён паролем, повреждён или это не то, что сказано в имени",
        ),
        Why::Password => t(
            "The PDF is protected by a password",
            "PDF защищён паролем",
        ),
        Why::NotSuch => t(
            "What is inside is not what the name of the file says",
            "Внутри не то, что сказано в имени файла",
        ),
        Why::Damaged => t("The file is damaged", "Файл повреждён"),
        Why::Empty => t("There is nothing in the file", "В файле ничего нет"),
        Why::OnlyMac => t(
            "This format opens only on macOS",
            "Этот формат открывается только на macOS",
        ),
        Why::Nothing => t(
            "Nothing here can show this format",
            "Показать этот формат здесь нечем",
        ),
        Why::Mute => t(
            "There is nothing to play it with: install ffmpeg",
            "Воспроизвести нечем: установите ffmpeg",
        ),
        Why::Long => t(
            "It took too long to open the file",
            "Файл открывался слишком долго",
        ),
    }
    .to_owned()
}
