//! Recovery never writes to the project. Restoring creates a private edit;
//! copying and discarding also work with missing and non-text paths.
use super::*;

impl Paper {
    pub(in crate::files) fn select_draft(&mut self, choice: Offer, cx: &mut Context<Self>) {
        self.choice = Some(choice);
        self.discard = None;
        cx.notify();
    }

    fn closed_draft(&self, cx: &App) -> Option<Offer> {
        let model = self.model.read(cx);
        if self.doc.kind == Kind::Loading
            || model.desk.kept.panel.tab != Some(Tab::Files)
            || model.root().as_ref() != Some(&self.doc.root)
        {
            return None;
        }
        let edits = self.edits.borrow();
        edits
            .offer(&self.doc.root, &self.doc.full, self.choice.as_ref(), model)
            .or_else(|| {
                self.choice
                    .as_ref()
                    .and_then(|_| edits.offer(&self.doc.root, &self.doc.full, None, model))
            })
    }

    fn active_draft(&self, offer: &Offer, turn: u64, window: &Window, cx: &Context<Self>) -> bool {
        window.is_window_active()
            && cx.active_window() == Some(window.window_handle())
            && self.model.read(cx).front
            && self.turn == turn
            && self.closed_draft(cx).as_ref() == Some(offer)
            && self.view.upgrade().is_some_and(|view| {
                view.read(cx)
                    .paper()
                    .is_some_and(|p| p.entity_id() == cx.entity_id())
            })
    }

    fn can_restore(&self) -> bool {
        !self.doc.dirty && self.doc.can_merge() && self.edits.borrow().of(&self.doc.full).is_none()
    }

    fn copy_draft(&self, offer: &Offer, turn: u64, window: &Window, cx: &mut Context<Self>) {
        if self.active_draft(offer, turn, window, cx)
            && let Some(edit) = self.edits.borrow().offered(&self.doc.full, offer)
        {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(edit.text));
            self.model
                .update(cx, |m, cx| m.say(tr::COPIED.get().into(), cx));
        }
    }

    fn recover(
        &mut self,
        offer: &Offer,
        turn: u64,
        restore: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = move |paper: &Self, offer: &Offer, window: &Window, cx: &Context<Self>| {
            paper.active_draft(offer, turn, window, cx)
                && if restore {
                    paper.can_restore()
                } else {
                    paper.discard.as_ref() == Some(&(offer.clone(), turn))
                }
        };
        if !active(self, offer, window, cx) {
            return;
        }
        let full = self.doc.full.clone();
        let Some(operation) = self.edits.borrow().transfer(&full, offer, restore) else {
            return;
        };
        let offer = offer.clone();
        let edits = self.edits.clone();
        let view = self.view.clone();
        let stage = cx.background_spawn(async move {
            operation.check()?;
            let found = if restore {
                let found = papers::read(&full, None)?;
                if !matches!(&found,Found::Text(text) if !text.is_part && text.letters.is_none()) {
                    return Err(io::Error::from(io::ErrorKind::InvalidData));
                }
                Some(found)
            } else {
                None
            };
            Ok((operation, found))
        });
        cx.spawn_in(window, async move |paper, cx| {
            let staged = stage.await;
            let prepared = paper.update_in(cx, |p, w, cx| {
                if !active(p, &offer, w, cx) {
                    return None;
                }
                match staged {
                    Ok(ready) => Some(ready),
                    Err(error) => {
                        p.model.update(cx, |m, cx| m.failure(error.to_string(), cx));
                        None
                    }
                }
            });
            let Ok(Some((operation, found))) = prepared else {
                return;
            };
            let (operation, result) = cx
                .background_executor()
                .spawn(async move {
                    let result = if restore {
                        operation.publish()
                    } else {
                        operation.discard()
                    };
                    (operation, result)
                })
                .await;
            if let Err(error) = result {
                let _ = paper.update_in(cx, |p, w, cx| {
                    if active(p, &offer, w, cx) {
                        p.model.update(cx, |m, cx| m.failure(error.to_string(), cx));
                    }
                });
                return;
            }
            if !restore {
                // This was an explicit, committed deletion. Retire the
                // shared warning even if the original paper has gone.
                if edits.borrow_mut().accept(&operation, &offer) {
                    let _ = view.update(cx, |_, cx| cx.notify());
                    let _ = paper.update_in(cx, |p, _, cx| {
                        if p.discard.as_ref() == Some(&(offer, turn)) {
                            p.discard = None;
                            p.choice = None;
                            cx.notify();
                        }
                    });
                }
                return;
            }
            let accepted = paper
                .update_in(cx, |p, w, cx| {
                    if !active(p, &offer, w, cx) || !edits.borrow_mut().accept(&operation, &offer) {
                        return false;
                    }
                    p.discard = None;
                    p.choice = None;
                    if let Some(found) = found {
                        p.as_text = true;
                        p.doc = Doc::new(&p.doc.root, &p.doc.path);
                        p.came(Ok(found), None, w, cx);
                    }
                    cx.notify();
                    true
                })
                .unwrap_or(false);
            cx.background_executor()
                .spawn(async move {
                    if let Err(error) = operation.finish(accepted) {
                        eprintln!("finishing draft recovery: {error}");
                    }
                })
                .detach();
        })
        .detach();
    }

    pub(super) fn draft_bar(&self, look: Look, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let offer = self.closed_draft(cx)?;
        let turn = self.turn;
        let mut buttons = vec![];
        let tip = offer.details(&self.doc.full);
        let words = if self
            .discard
            .as_ref()
            .is_some_and(|(o, t)| o == &offer && *t == turn)
        {
            let cancel = act("cancel-discard-window-draft", tr::CANCEL.get(), false, look)
                .on_click(cx.listener(|p, _, _, cx| {
                    p.discard = None;
                    cx.notify();
                }));
            let confirm = act(
                "confirm-discard-window-draft",
                tr::DISCARD_WINDOW_DRAFT.get(),
                true,
                look,
            )
            .on_click(cx.listener(move |p, _, w, cx| p.recover(&offer, turn, false, w, cx)));
            buttons.extend([cancel.into_any_element(), confirm.into_any_element()]);
            tr::CONFIRM_DISCARD_WINDOW_DRAFT.get().to_owned()
        } else {
            let title = format!("{} · {}", offer.label(), tr::CLOSED_WINDOW_DRAFT.get());
            if self.can_restore() {
                let target = offer.clone();
                let restore = act("recover-file-draft", tr::RESTORE.get(), true, look).on_click(
                    cx.listener(move |p, _, w, cx| p.recover(&target, turn, true, w, cx)),
                );
                buttons.push(restore.into_any_element());
            }
            let source = offer.clone();
            let copy = act(
                "copy-window-draft",
                tr::COPY_WINDOW_DRAFT.get(),
                !self.can_restore(),
                look,
            )
            .on_click(cx.listener(move |p, _, w, cx| p.copy_draft(&source, turn, w, cx)));
            let discard = act(
                "discard-window-draft",
                tr::DISCARD_WINDOW_DRAFT.get(),
                false,
                look,
            )
            .on_click(cx.listener(move |p, _, w, cx| {
                if p.active_draft(&offer, turn, w, cx) {
                    p.discard = Some((offer.clone(), turn));
                    cx.notify();
                }
            }));
            buttons.extend([copy.into_any_element(), discard.into_any_element()]);
            title
        };
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(5.))
                .mx(px(8.))
                .mb(px(6.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(9.))
                .bg(look.raised)
                .text_size(px(12.5))
                .child(
                    div()
                        .id("draft-source")
                        .tooltip(feed::says(tip))
                        .child(words),
                )
                .child(div().flex().flex_wrap().gap(px(5.)).children(buttons)),
        )
    }
}
