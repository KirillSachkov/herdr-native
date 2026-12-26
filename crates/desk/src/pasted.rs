//! What the person pastes that is not words for the field: a long text, a
//! picture, files. It becomes files that go with the message. They have no
//! other copy, so nobody takes them away.

use crate::composer::Composer;
use crate::model::Model;
use feed::lang::t;
use gpui::{ClipboardEntry, ClipboardItem, Context, ImageFormat, Window};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn keep(folder: &Path, kind: &str, data: &[u8]) -> std::io::Result<PathBuf> {
    let file = folder.join(format!("{}.{kind}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(folder)?;
    std::fs::write(&file, data)?;
    Ok(file)
}

/// As agents take pictures: what they don't know becomes a PNG.
fn as_known(picture: &gpui::Image) -> Option<(&'static str, Vec<u8>)> {
    use ImageFormat::*;
    if matches!(picture.format, Png | Jpeg | Gif | Webp | Svg) {
        return Some((picture.format.extension(), picture.bytes.clone()));
    }
    let read = image::load_from_memory(&picture.bytes).ok()?;
    let mut data = std::io::Cursor::new(vec![]);
    read.write_to(&mut data, image::ImageFormat::Png).ok()?;
    Some(("png", data.into_inner()))
}

impl Model {
    fn pasted(&self) -> Option<PathBuf> {
        Some(self.home_folder()?.join("pasted"))
    }

    /// Writes a long paste down, for the agent to read as a file.
    pub fn keep_paste(&mut self, text: &str, cx: &mut Context<Self>) -> Option<String> {
        self.begin_action(cx);
        match keep(&self.pasted()?, "txt", text.as_bytes()) {
            Ok(file) => Some(file.to_string_lossy().into_owned()),
            Err(e) => {
                self.not_kept(e.to_string(), cx);
                None
            }
        }
    }

    fn not_kept(&mut self, why: String, cx: &mut Context<Self>) {
        let words = t(
            "The paste could not be saved",
            "Вставку не удалось сохранить",
        );
        self.field_issue = Some((words.to_owned(), Some(why)));
        cx.notify();
    }
}

impl Composer {
    /// Files or a picture out of the clipboard. False: there are only words in it.
    pub(crate) fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ClipboardItem { entries }) = cx.read_from_clipboard() else {
            return false;
        };
        // A file manager gives the names of the files as words, too.
        let files = entries.iter().find_map(|e| match e {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
            _ => None,
        });
        if let Some(files) = files.filter(|f| !f.is_empty()) {
            self.attach(&files, cx);
            return true;
        }
        let words = |e: &ClipboardEntry| match e {
            ClipboardEntry::String(words) => !words.text().is_empty(),
            _ => false,
        };
        let picture = entries.iter().find_map(|e| match e {
            ClipboardEntry::Image(picture) => Some(Arc::new(picture.clone())),
            _ => None,
        });
        let Some(picture) = picture.filter(|_| !entries.iter().any(words)) else {
            return false;
        };
        let Some(folder) = self.model.read(cx).pasted() else {
            return true;
        };
        let page = self.model.read(cx).desk.page.clone();
        let action = self.model.update(cx, Model::begin_action);
        // One from a large screen takes its time.
        let kept = cx.background_executor().spawn(async move {
            let (kind, data) = as_known(&picture).ok_or_else(|| {
                let words = t("this is not a picture", "это не картинка");
                std::io::Error::other(words)
            })?;
            keep(&folder, kind, &data)
        });
        cx.spawn_in(window, async move |composer, cx| {
            let kept = kept.await;
            let _ = composer.update(cx, |composer, cx| match kept {
                Ok(file) if composer.model.read(cx).desk.page == page => {
                    composer.attach(&[file], cx)
                }
                Ok(_) => {}
                Err(_) if composer.model.read(cx).field_action != action => {}
                Err(e) => composer
                    .model
                    .update(cx, |model, cx| model.not_kept(e.to_string(), cx)),
            });
        })
        .detach();
        true
    }
}
