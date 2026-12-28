//! Use UI Automation from its own MTA: the window thread must remain
//! available for WM_GETOBJECT, arbitrary provider calls and GPUI actions.
#[path = "host.rs"]
mod host;
use anyhow::{Context, Result, bail, ensure};
use gpui::Window;
pub(super) use host::offscreen;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    },
    UI::{
        Accessibility::*,
        WindowsAndMessaging::{GetWindowThreadProcessId, IsWindowVisible},
    },
};

#[derive(Default)]
pub(super) struct Reader(Option<JoinHandle<Result<()>>>);

impl Reader {
    pub fn waiting(&self) -> &'static str {
        "waiting for UI Automation"
    }
    pub fn step(&mut self, window: &Window) -> Result<bool> {
        if self.0.is_none() {
            let RawWindowHandle::Win32(raw) = HasWindowHandle::window_handle(window)
                .ok()
                .context("own window handle")?
                .as_raw()
            else {
                bail!("expected a Win32 window")
            };
            *self = Self::start(raw.hwnd.get());
        }
        self.ready().with_context(|| tree_summary(window))
    }

    fn start(hwnd: isize) -> Self {
        Self(Some(thread::spawn(move || probe(HWND(hwnd as _)))))
    }

    fn ready(&mut self) -> Result<bool> {
        if self.0.as_ref().is_some_and(JoinHandle::is_finished) {
            self.0
                .take()
                .unwrap()
                .join()
                .map_err(|_| anyhow::anyhow!("UIA reader exited"))??;
            return Ok(true);
        }
        Ok(false)
    }
}

// On failure, distinguish a missing GPUI action from a stale UIA fragment.
// Neither the full tree nor text values belong in the runner log.
fn tree_summary(window: &Window) -> String {
    let tree: Option<serde_json::Value> = window
        .debug_a11y_tree_json()
        .and_then(|json| serde_json::from_str(&json).ok());
    let Some(nodes) = tree.as_ref().and_then(|tree| tree["nodes"].as_object()) else {
        return "GPUI has no accessibility tree".into();
    };
    let has = |label: &str| nodes.values().any(|node| node["aria"]["label"] == label);
    format!(
        "GPUI nodes={}, Settings={}, Search settings={}",
        nodes.len(),
        has("Settings"),
        has("Search settings")
    )
}

fn probe(hwnd: HWND) -> Result<()> {
    // SAFETY: this new thread owns the COM apartment and all interfaces
    // created in it. The GPUI thread keeps its own hidden HWND alive.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? }
    let result = inspect(hwnd);
    unsafe { CoUninitialize() }
    result
}

fn inspect(hwnd: HWND) -> Result<()> {
    // SAFETY: accessed only on the initialized MTA. Only query children
    // of the verified handle. Never use the desktop root or global focus.
    unsafe {
        let client: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let all = client.CreateTrueCondition()?;
        let mut invoked = false;
        let mut frames = 0;
        let mut previous = None;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            let mut pid = 0;
            ensure!(
                GetWindowThreadProcessId(hwnd, Some(&mut pid)) != 0
                    && pid == std::process::id()
                    && !IsWindowVisible(hwnd).as_bool(),
                "expected our hidden window"
            );
            let root = client.ElementFromHandle(hwnd)?;
            ensure!(root.CurrentProcessId()? as u32 == pid, "wrong UIA provider");
            let elements = root.FindAll(TreeScope_Descendants, &all)?;
            let count = elements.Length()?;
            ensure!(
                (0..=1024).contains(&count),
                "unexpectedly large accessibility tree"
            );
            let mut message = false;
            let mut settings = None;
            let mut search = false;
            let mut edits = 0;
            let mut buttons = 0;
            for index in 0..count {
                let element = elements.GetElement(index)?;
                let kind = element.CurrentControlType()?;
                if kind != UIA_ButtonControlTypeId && kind != UIA_EditControlTypeId {
                    continue;
                }
                edits += i32::from(kind == UIA_EditControlTypeId);
                buttons += i32::from(kind == UIA_ButtonControlTypeId);
                let name = element.CurrentName()?.to_string();
                if kind == UIA_EditControlTypeId && name == "Message" {
                    let value: IUIAutomationValuePattern =
                        element.GetCurrentPatternAs(UIA_ValuePatternId)?;
                    message = value.CurrentValue()?.to_string().replace("\r\n", "\n")
                        == crate::probe::DRAFT;
                } else if kind == UIA_ButtonControlTypeId && name == "Settings" {
                    settings = Some(element);
                } else if kind == UIA_EditControlTypeId && name == "Search settings" {
                    search = true;
                }
            }
            frames += 1;
            let state = (
                invoked,
                message,
                settings.is_some(),
                search,
                count,
                edits,
                buttons,
            );
            if previous != Some(state) && frames <= 12 {
                eprintln!(
                    "UIA at {} ms: nodes={count} edits={edits} buttons={buttons} Message={message} Settings={} invoked={invoked} Search settings={search}",
                    start.elapsed().as_millis(),
                    settings.is_some()
                );
                previous = Some(state);
            }
            if invoked && search {
                return Ok(());
            }
            if !invoked
                && message
                && let Some(settings) = settings
            {
                ensure!(!search, "settings already open before invoking");
                let invoke: IUIAutomationInvokePattern =
                    settings.GetCurrentPatternAs(UIA_InvokePatternId)?;
                invoke.Invoke()?;
                invoked = true;
            }
            thread::sleep(Duration::from_millis(80));
        }
        ensure!(
            invoked,
            "UIA did not find the composer and Settings in {frames} frames"
        );
        bail!("UIA did not find the Settings search field after invoking ({frames} frames)")
    }
}
