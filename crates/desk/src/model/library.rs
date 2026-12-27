//! Only the window knows these threads. Closing, finding and reopening them
//! changes its own state. The engine cannot watch, resume or export one.
use super::*;
use talk::snapshot::{self, Index, is_view};

pub(super) struct Library {
    dir: PathBuf,
    index: Index,
}

impl Library {
    pub(super) fn load(file: &Path, desk: &mut Desk, first: bool) -> Option<Self> {
        let dir = file.with_file_name(snapshot::DIR);
        let mut index: Index =
            serde_json::from_slice(&std::fs::read(dir.join(snapshot::INDEX)).ok()?).ok()?;
        index.rows.retain(|row| {
            is_view(&row.chat)
                && row.session.is_none()
                && row.live.is_none()
                && row.terminal.is_none()
        });
        for row in &mut index.rows {
            if let Some(&times) = desk.kept.views.get(&row.chat) {
                (row.opened, row.pinned) = times;
            }
            if row.opened > 0 {
                desk.born(row.clone());
            }
        }
        let selected = if first {
            index.selected.as_ref()
        } else {
            desk.kept.open.as_ref()
        };
        if let Some(chat) = selected.filter(|id| desk.row(id).is_some()).cloned() {
            desk.go(Page::Chat(chat));
        }
        Some(Self { dir, index })
    }
}

impl Model {
    pub(crate) fn snapshot(&self) -> Option<(Time, usize)> {
        let library = self.library.as_ref()?;
        Some((library.index.at, library.index.rows.len()))
    }

    pub(crate) fn in_snapshot(&self) -> bool {
        self.desk.page.chat().is_some_and(is_view)
    }

    pub(crate) fn archived(&self) -> &[Row] {
        self.library.as_ref().map_or(&[], |l| &l.index.rows)
    }

    pub(super) fn show_view(&mut self, chat: String, cx: &mut Context<Self>) {
        if self.desk.row(&chat).is_none() {
            let Some(mut row) = self.archived().iter().find(|r| r.chat == chat).cloned() else {
                return;
            };
            row.opened = now();
            row.pinned = 0;
            self.desk.kept.views.insert(chat.clone(), (row.opened, 0));
            self.desk.born(row);
        }
        self.go(Page::Chat(chat), cx);
    }

    pub(super) fn load_view(&mut self, chat: String, cx: &mut Context<Self>) {
        let Some(library) = &self.library else { return };
        if !is_view(&chat) || self.desk.row(&chat).is_none() {
            return;
        }
        let path = library.dir.join(&chat);
        let work = cx.background_executor().spawn(async move {
            let data = std::fs::read(path).ok()?;
            let items: Vec<Item> = serde_json::from_slice(&data).ok()?;
            Some(Rows::new(0, items, &Head::default()))
        });
        cx.spawn(async move |model, cx| {
            let rows = work.await;
            let _ = model.update(cx, |model, cx| {
                if !model.coming.contains(&chat) {
                    return;
                }
                model.coming.retain(|id| id != &chat);
                if model.desk.row(&chat).is_none() || model.open.iter().any(|o| o.chat == chat) {
                    return;
                }
                model.display(chat, rows.unwrap_or_default(), Head::default(), cx);
                cx.notify();
            });
        })
        .detach();
    }
}
