//! What lies over the window, one at a time: it takes the keyboard and gives it back.

use crate::model::Model;
use feed::look::Look;
use gpui::prelude::*;
use gpui::{
    AnyElement, AnyView, App, Context, Entity, FocusHandle, KeyBinding, Window, actions, div, px,
};

actions!(desk, [CloseOver]);

/// Where it lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// In the middle, so far from the top.
    Top(f32),
    Center,
    /// Over the line under the list.
    Corner,
    /// Under the search of the list.
    List,
}

pub struct Over {
    /// Which one it is.
    pub of: &'static str,
    view: AnyView,
    place: Place,
    focus: FocusHandle,
    back: Option<FocusHandle>,
}

pub fn keys(cx: &mut App) {
    // Before the field, which takes Esc for itself.
    let keys = ["Over", "Over > Input"].map(|c| KeyBinding::new("escape", CloseOver, Some(c)));
    cx.bind_keys(keys);
}

/// A replacement borrows the original focus, even when switching between
/// a popup and a dialog. Never restore focus to a dismissed search field.
pub(crate) fn replace(model: &Entity<Model>, window: &Window, cx: &mut App) -> Option<FocusHandle> {
    let previous = model.update(cx, |m, _| {
        let over = m.over.take();
        let menu = m.menu.take();
        over.map(|o| o.back).or_else(|| menu.map(|m| m.back))
    });
    previous.unwrap_or_else(|| window.focused(cx))
}

/// `make` may take the keyboard for a field of its own.
pub fn open<V: Render>(
    model: &Entity<Model>,
    of: &'static str,
    place: Place,
    window: &mut Window,
    cx: &mut App,
    make: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) {
    let back = replace(model, window, cx);
    let focus = cx.focus_handle();
    focus.focus(window, cx);
    let view = cx.new(|cx| make(window, cx)).into();
    let over = Over {
        of,
        view,
        place,
        focus,
        back,
    };
    model.update(cx, |model, cx| {
        model.over = Some(over);
        cx.notify();
    });
}

pub fn close(model: &Entity<Model>, window: &mut Window, cx: &mut App) {
    let over = model.update(cx, |model, cx| {
        cx.notify();
        model.over.take()
    });
    if let Some(back) = over.and_then(|o| o.back) {
        back.focus(window, cx);
    }
}

pub fn draw(model: &Entity<Model>, cx: &App) -> Option<AnyElement> {
    let look = Look::of(cx);
    let over = model.read(cx).over.as_ref()?;
    let (esc, out) = (model.clone(), model.clone());
    let card = div()
        .id("over")
        .debug_selector(|| over.of.into())
        .key_context("Over")
        .track_focus(&over.focus)
        .occlude()
        .rounded(px(14.))
        .border_1()
        .border_color(look.border)
        .bg(look.over)
        .shadow_lg()
        .text_color(look.text)
        .overflow_hidden()
        .on_action(move |_: &CloseOver, window, cx| close(&esc, window, cx))
        .on_mouse_down_out(move |event, window, cx| {
            if !out.read(cx).hits_notice(event.position) {
                close(&out, window, cx);
            }
        })
        .child(over.view.clone());
    let layer = div().absolute().inset_0().flex();
    let layer = match over.place {
        Place::Center => layer.justify_center().items_center(),
        Place::Top(top) => layer.justify_center().items_start().pt(px(top)),
        Place::List => {
            let top = crate::side::BAR + crate::side::SEARCH;
            layer.items_start().pl(px(8.)).pt(px(top))
        }
        Place::Corner => layer.items_end().pl(px(8.)).pb(px(crate::side::FOOT + 6.)),
    };
    Some(layer.child(card).into_any_element())
}
