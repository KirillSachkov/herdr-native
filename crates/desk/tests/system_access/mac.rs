//! Use NSAccessibility directly on this process's content view. This
//! requires no cross-process AX trust, VoiceOver or foreground activation.
use anyhow::{Context, Result, bail, ensure};
use gpui::Window;
use objc2::{
    msg_send,
    rc::Retained,
    runtime::{AnyObject, Bool},
};
use objc2_foundation::{NSArray, NSString};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

#[derive(Default)]
pub(super) struct Reader {
    invoked: bool,
}

impl Reader {
    pub fn waiting(&self) -> &'static str {
        if self.invoked {
            "waiting for the Settings search field"
        } else {
            "reading the composer and Settings button"
        }
    }
    pub fn step(&mut self, window: &Window) -> Result<bool> {
        let RawWindowHandle::AppKit(raw) = HasWindowHandle::window_handle(window)
            .ok()
            .context("own window handle")?
            .as_raw()
        else {
            bail!("expected an AppKit window")
        };
        // SAFETY: GPUI keeps the NSView and its NSWindow alive for this
        // main-thread call. AccessKit's view returns its own retained
        // NSAccessibility elements, which implement these getters.
        unsafe {
            let view = raw.ns_view.as_ptr().cast::<AnyObject>();
            let owner: *mut AnyObject = msg_send![view, window];
            ensure!(!owner.is_null(), "no NSWindow");
            let visible: Bool = msg_send![owner, isVisible];
            let key: Bool = msg_send![owner, isKeyWindow];
            ensure!(
                !visible.as_bool() && !key.as_bool(),
                "window was not hidden"
            );
            let root: Option<Retained<AnyObject>> = msg_send![owner, contentView];
            let mut queue = vec![root.context("content view")?];
            let mut remaining = 1024;
            let mut message = false;
            let mut search = false;
            let mut settings = None;
            while let Some(node) = queue.pop() {
                let children: Option<Retained<NSArray<AnyObject>>> =
                    msg_send![&*node, accessibilityChildren];
                if let Some(children) = children {
                    ensure!(
                        children.count() <= remaining,
                        "unexpectedly large accessibility tree"
                    );
                    remaining -= children.count();
                    for i in 0..children.count() {
                        let element = children.objectAtIndex(i);
                        let title: Option<Retained<NSString>> =
                            msg_send![&*element, accessibilityTitle];
                        let role: Option<Retained<NSString>> =
                            msg_send![&*element, accessibilityRole];
                        if let (Some(title), Some(role)) = (title, role) {
                            match (title.to_string().as_str(), role.to_string().as_str()) {
                                ("Message", "AXTextArea") => {
                                    let value: Option<Retained<NSString>> =
                                        msg_send![&*element, accessibilityValue];
                                    message = value.is_some_and(|text| {
                                        text.to_string() == crate::probe::DRAFT
                                    });
                                }
                                ("Settings", "AXButton") => settings = Some(element.clone()),
                                ("Search settings", "AXTextField") => {
                                    let subrole: Option<Retained<NSString>> =
                                        msg_send![&*element, accessibilitySubrole];
                                    search =
                                        subrole.is_some_and(|s| s.to_string() == "AXSearchField");
                                }
                                _ => {}
                            }
                        }
                        queue.push(element);
                    }
                }
            }
            if self.invoked {
                return Ok(search);
            }
            if message && let Some(settings) = settings {
                ensure!(!search, "settings already open before pressing");
                let pressed: Bool = msg_send![&*settings, accessibilityPerformPress];
                ensure!(pressed.as_bool(), "NSAccessibility press refused");
                self.invoked = true;
            }
        }
        Ok(false)
    }
}
