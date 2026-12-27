//! WebKit, as macOS has it.

use crate::{Answer, Asked, Event, Fail, Page, Question, Want};
use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSEvent, NSMenu,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSKeyValueChangeKey, NSKeyValueObservingOptions,
    NSObjectNSKeyValueObserverRegistration, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
    NSURL, NSURLErrorCancelled, NSURLErrorDomain, NSURLErrorFileDoesNotExist, NSURLResponse,
};
use objc2_web_kit::{
    WKAudiovisualMediaTypes, WKDownload, WKDownloadDelegate, WKFrameInfo, WKNavigation,
    WKNavigationAction, WKNavigationActionPolicy, WKNavigationDelegate, WKNavigationResponse,
    WKNavigationResponsePolicy, WKOpenPanelParameters, WKScriptMessage, WKScriptMessageHandler,
    WKUIDelegate, WKUserContentController, WKWebView, WKWebViewConfiguration, WKWebsiteDataStore,
    WKWindowFeatures,
};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// So long after a press or a key a page does what the person wants.
const TOUCH: Duration = Duration::from_secs(3);
/// One that ends again so soon is not started a third time.
const AGAIN: Duration = Duration::from_secs(3);
/// WebKit's own word for “the answer was no”.
const REFUSED: isize = 102;
/// What is watched of the view.
const TITLE: &str = "title";
const LOADING: &str = "loading";

type Touched = Rc<Cell<Option<Instant>>>;

define_class!(
    /// The view knows when the person has touched it.
    // SAFETY: WKWebView may be subclassed, and this one only listens.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[name = "HerdrNativePage"]
    #[ivars = Touched]
    struct View;

    impl View {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.touch();
            unsafe { msg_send![super(self), mouseDown: event] }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            // The press may have been held for long; it counts when it is let go.
            self.touch();
            unsafe { msg_send![super(self), mouseUp: event] }
        }

        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.touch();
            unsafe { msg_send![super(self), otherMouseDown: event] }
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.touch();
            unsafe { msg_send![super(self), keyDown: event] }
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, event: &NSEvent) -> Bool {
            self.touch();
            unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }

        #[unsafe(method(didCloseMenu:withEvent:))]
        fn menu_closed(&self, menu: &NSMenu, event: Option<&NSEvent>) {
            self.touch();
            unsafe { msg_send![super(self), didCloseMenu: menu, withEvent: event] }
        }
    }
);

impl View {
    fn touch(&self) {
        self.ivars().set(Some(Instant::now()));
    }
}

struct Heard {
    want: Want,
    tell: Rc<dyn Fn(Event)>,
    touched: Touched,
    /// When the process of the page ended last.
    ended: Cell<Option<Instant>>,
    /// Downloads on their way, and where each goes.
    saves: RefCell<Vec<(Retained<WKDownload>, PathBuf)>>,
}

define_class!(
    /// Hears everything WebKit has to say of one page.
    // SAFETY: NSObject has no rules for those that come of it.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HerdrNativePageEars"]
    #[ivars = Heard]
    struct Ears;

    unsafe impl NSObjectProtocol for Ears {}

    impl Ears {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn observed(
            &self,
            path: Option<&NSString>,
            view: Option<&WKWebView>,
            _change: Option<&NSDictionary<NSKeyValueChangeKey, AnyObject>>,
            _context: *mut c_void,
        ) {
            let (Some(path), Some(view)) = (path, view) else {
                return;
            };
            if path.to_string() == LOADING {
                self.tell(Event::Loading(unsafe { view.isLoading() }));
            } else if let Some(title) = unsafe { view.title() } {
                self.tell(Event::Title(title.to_string()));
            }
        }
    }

    #[allow(non_snake_case)]
    unsafe impl WKNavigationDelegate for Ears {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn decide(
            &self,
            _: &WKWebView,
            action: &WKNavigationAction,
            decide: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            decide.call((self.decides(action),));
        }

        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn decide_response(
            &self,
            _: &WKWebView,
            response: &WKNavigationResponse,
            decide: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            decide.call((match unsafe { response.canShowMIMEType() } {
                true => WKNavigationResponsePolicy::Allow,
                false if self.touched() => WKNavigationResponsePolicy::Download,
                false => WKNavigationResponsePolicy::Cancel,
            },));
        }

        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_saves(&self, _: &WKWebView, _: &WKNavigationAction, download: &WKDownload) {
            unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        }

        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_saves(&self, _: &WKWebView, _: &WKNavigationResponse, download: &WKDownload) {
            unsafe { download.setDelegate(Some(ProtocolObject::from_ref(self))) };
        }

        #[unsafe(method(webView:didCommitNavigation:))]
        fn shows(&self, _: &WKWebView, _: Option<&WKNavigation>) {
            self.tell(Event::Shown);
        }

        #[unsafe(method(webView:didFailProvisionalNavigation:withError:))]
        fn fails(&self, _: &WKWebView, _: Option<&WKNavigation>, error: &NSError) {
            let domain = error.domain().to_string();
            let is_web = domain == unsafe { NSURLErrorDomain }.to_string();
            match error.code() {
                code if is_web && code == NSURLErrorCancelled => {}
                code if is_web && code == NSURLErrorFileDoesNotExist => {
                    self.tell(Event::Fails(Fail::Gone));
                }
                REFUSED if domain == "WebKitErrorDomain" => {}
                _ => {
                    let why = error.localizedDescription().to_string();
                    self.tell(Event::Fails(Fail::Other(why)));
                }
            }
        }

        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn died(&self, view: &WKWebView) {
            let heard = self.ivars();
            let last = heard.ended.replace(Some(Instant::now()));
            match last.is_some_and(|t| t.elapsed() < AGAIN) {
                true => self.tell(Event::Fails(Fail::Closed)),
                false => load(view, &heard.want),
            }
        }
    }

    unsafe impl WKUIDelegate for Ears {
        #[unsafe(method_id(webView:createWebViewWithConfiguration:forNavigationAction:windowFeatures:))]
        fn new_window(
            &self,
            _: &WKWebView,
            _: &WKWebViewConfiguration,
            action: &WKNavigationAction,
            _: &WKWindowFeatures,
        ) -> Option<Retained<WKWebView>> {
            self.link(&address(action));
            None
        }

        #[unsafe(method(webView:runJavaScriptAlertPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn alert(&self, _: &WKWebView, words: &NSString, _: &WKFrameInfo, done: &DynBlock<dyn Fn()>) {
            let done = done.copy();
            self.ask(Asked::Alert, words, Answer::new(move |_| done.call(())));
        }

        #[unsafe(method(webView:runJavaScriptConfirmPanelWithMessage:initiatedByFrame:completionHandler:))]
        fn confirm(&self, _: &WKWebView, words: &NSString, _: &WKFrameInfo, done: &DynBlock<dyn Fn(Bool)>) {
            let done = done.copy();
            let answer = Answer::new(move |said: Option<String>| done.call((said.is_some().into(),)));
            self.ask(Asked::Confirm, words, answer);
        }

        #[unsafe(method(webView:runJavaScriptTextInputPanelWithPrompt:defaultText:initiatedByFrame:completionHandler:))]
        fn prompt(
            &self,
            _: &WKWebView,
            words: &NSString,
            first: Option<&NSString>,
            _: &WKFrameInfo,
            done: &DynBlock<dyn Fn(*mut NSString)>,
        ) {
            let done = done.copy();
            let answer = Answer::new(move |said: Option<String>| {
                let said = said.map(|s| NSString::from_str(&s));
                done.call((said.as_deref().map_or(std::ptr::null_mut(), |s| std::ptr::from_ref(s).cast_mut()),));
            });
            let first = first.map(|f| f.to_string()).unwrap_or_default();
            self.ask(Asked::Prompt(first), words, answer);
        }

        #[unsafe(method(webView:runOpenPanelWithParameters:initiatedByFrame:completionHandler:))]
        fn choose(
            &self,
            _: &WKWebView,
            wants: &WKOpenPanelParameters,
            _: &WKFrameInfo,
            done: &DynBlock<dyn Fn(*mut NSArray<NSURL>)>,
        ) {
            let done = done.copy();
            let answer = Answer::new(move |paths: Option<Vec<PathBuf>>| {
                let urls = paths.map(|all| {
                    let all: Vec<_> = all.iter().map(|p| file(p)).collect();
                    NSArray::from_retained_slice(&all)
                });
                done.call((urls.as_deref().map_or(std::ptr::null_mut(), |u| std::ptr::from_ref(u).cast_mut()),));
            });
            let (many, folders) = unsafe { (wants.allowsMultipleSelection(), wants.allowsDirectories()) };
            self.tell(Event::Chooses { many, folders, answer });
        }
    }

    unsafe impl WKDownloadDelegate for Ears {
        #[unsafe(method(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:))]
        fn save_where(
            &self,
            download: &WKDownload,
            _: &NSURLResponse,
            name: &NSString,
            to: &DynBlock<dyn Fn(*mut NSURL)>,
        ) {
            let path = free(&self.ivars().want.downloads, &name.to_string());
            let url = file(&path);
            let id = unsafe { Retained::retain(std::ptr::from_ref(download).cast_mut()) };
            self.ivars().saves.borrow_mut().extend(id.map(|d| (d, path)));
            to.call((std::ptr::from_ref(&*url).cast_mut(),));
        }

        #[unsafe(method(downloadDidFinish:))]
        fn saved(&self, download: &WKDownload) {
            if let Some(path) = self.saves(download) {
                self.tell(Event::Saved(path));
            }
        }

        #[unsafe(method(download:didFailWithError:resumeData:))]
        fn not_saved(&self, download: &WKDownload, error: &NSError, _: Option<&AnyObject>) {
            self.saves(download);
            self.tell(Event::NotSaved(error.localizedDescription().to_string()));
        }
    }

    unsafe impl WKScriptMessageHandler for Ears {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn told(&self, _: &WKUserContentController, _: &WKScriptMessage) {
            self.tell(Event::Fails(Fail::Mute));
        }
    }
);

impl Ears {
    fn tell(&self, event: Event) {
        (self.ivars().tell)(event);
    }

    fn ask(&self, kind: Asked, words: &NSString, answer: Answer<String>) {
        let words = words.to_string();
        self.tell(Event::Asks(Question {
            kind,
            words,
            answer,
        }));
    }

    fn touched(&self) -> bool {
        self.ivars()
            .touched
            .get()
            .is_some_and(|t| t.elapsed() < TOUCH)
    }

    /// Only the person leads out of a page; what it does by itself is nothing.
    fn link(&self, url: &str) {
        if !url.is_empty() && self.touched() {
            self.tell(Event::Link(url.to_owned()));
        }
    }

    fn decides(&self, action: &WKNavigationAction) -> WKNavigationActionPolicy {
        let url = address(action);
        let is_file = url.starts_with("file:");
        if unsafe { action.shouldPerformDownload() } {
            // One of this disk is here already.
            if !is_file && self.touched() {
                return WKNavigationActionPolicy::Download;
            }
            self.link(&url);
            return WKNavigationActionPolicy::Cancel;
        }
        // No frame: it would be a new window, and that is asked for apart.
        let frame = unsafe { action.targetFrame() };
        if frame.is_none_or(|f| unsafe { !f.isMainFrame() }) {
            return WKNavigationActionPolicy::Allow;
        }
        let own = file(&self.ivars().want.path).absoluteString();
        let own = own.map(|s| s.to_string()).unwrap_or_default();
        let bare = |url: &str| url.split(['#', '?']).next().map(str::to_owned);
        if bare(&url) == bare(&own) {
            return WKNavigationActionPolicy::Allow;
        }
        self.link(&url);
        WKNavigationActionPolicy::Cancel
    }

    fn saves(&self, download: &WKDownload) -> Option<PathBuf> {
        let mut all = self.ivars().saves.borrow_mut();
        let at = all.iter().position(|s| std::ptr::eq(&*s.0, download))?;
        Some(all.remove(at).1)
    }
}

fn address(action: &WKNavigationAction) -> String {
    let url = unsafe { action.request() }.URL();
    let url = url.and_then(|u| u.absoluteString());
    url.map(|u| u.to_string()).unwrap_or_default()
}

fn file(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

/// A name nobody has there yet.
fn free(folder: &Path, name: &str) -> PathBuf {
    let name = Path::new(name).file_name().unwrap_or("file".as_ref());
    let name = Path::new(name);
    let stem = name.file_stem().unwrap_or_default().to_string_lossy();
    let end = name
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()));
    let end = end.unwrap_or_default();
    let more = (2..).map(|n| folder.join(format!("{stem} {n}{end}")));
    let mut all = std::iter::once(folder.join(name)).chain(more);
    all.find(|p| !p.exists()).expect("numbers do not end")
}

fn load(view: &WKWebView, want: &Want) {
    let root = match want.path.starts_with(&want.root) {
        true => &want.root,
        false => want.path.parent().unwrap_or(&want.path),
    };
    let local = file(&want.path);
    let at = (!want.plays
        && want.suffix.starts_with(['#', '?'])
        && !want.suffix.chars().any(char::is_control))
    .then(|| {
        let base = local.absoluteString()?;
        let address = NSString::from_str(&format!("{base}{}", want.suffix));
        NSURL::URLWithString(&address)
    })
    .flatten()
    .filter(|url| url.isFileURL() && url.to_file_path() == local.to_file_path())
    .unwrap_or(local);
    unsafe { view.loadFileURL_allowingReadAccessToURL(&at, &file(root)) };
}

struct Shown {
    view: Retained<View>,
    ears: Retained<Ears>,
}

pub fn open(want: Want, tell: Rc<dyn Fn(Event)>) -> Option<Box<dyn Page>> {
    let main = MainThreadMarker::new()?;
    let touched = Touched::default();
    let (dark, keeps, plays) = (want.dark, want.keeps, want.plays);
    let view = unsafe {
        let how = WKWebViewConfiguration::new(main);
        let store = match keeps {
            true => WKWebsiteDataStore::defaultDataStore(main),
            false => WKWebsiteDataStore::nonPersistentDataStore(main),
        };
        how.setWebsiteDataStore(&store);
        how.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::All);
        how.preferences()
            .setJavaScriptCanOpenWindowsAutomatically(false);
        let view = View::alloc(main).set_ivars(touched.clone());
        let size = NSRect::new(NSPoint::new(0., 0.), NSSize::new(600., 600.));
        let view: Retained<View> =
            msg_send![super(view), initWithFrame: size, configuration: &*how];
        view
    };
    let heard = Heard {
        want,
        tell,
        touched,
        ended: Cell::new(None),
        saves: RefCell::default(),
    };
    let ears = Ears::alloc(main).set_ivars(heard);
    let ears: Retained<Ears> = unsafe { msg_send![super(ears), init] };
    unsafe {
        view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*ears)));
        view.setUIDelegate(Some(ProtocolObject::from_ref(&*ears)));
        for path in [TITLE, LOADING] {
            view.addObserver_forKeyPath_options_context(
                &ears,
                &NSString::from_str(path),
                NSKeyValueObservingOptions::New,
                std::ptr::null_mut(),
            );
        }
        if plays {
            let all = view.configuration().userContentController();
            let name = NSString::from_str("film");
            all.addScriptMessageHandler_name(ProtocolObject::from_ref(&*ears), &name);
        }
    }
    let page = Shown { view, ears };
    page.dress(dark);
    load(&page.view, &page.ears.ivars().want);
    Some(Box::new(page))
}

impl Page for Shown {
    fn view(&self) -> NonNull<c_void> {
        NonNull::from(&*self.view).cast()
    }

    fn reload(&self) {
        let is_here = unsafe { self.view.URL() }.is_some();
        match is_here {
            true => drop(unsafe { self.view.reloadFromOrigin() }),
            false => load(&self.view, &self.ears.ivars().want),
        }
    }

    fn dress(&self, dark: bool) {
        let name = unsafe {
            match dark {
                true => NSAppearanceNameDarkAqua,
                false => NSAppearanceNameAqua,
            }
        };
        self.view
            .setAppearance(NSAppearance::appearanceNamed(name).as_deref());
    }

    fn pause(&self) {
        self.ears.ivars().touched.set(None);
        unsafe { self.view.pauseAllMediaPlaybackWithCompletionHandler(None) };
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        unsafe {
            self.view.stopLoading();
            self.view.setNavigationDelegate(None);
            self.view.setUIDelegate(None);
            for path in [TITLE, LOADING] {
                self.view
                    .removeObserver_forKeyPath(&self.ears, &NSString::from_str(path));
            }
            let all = self.view.configuration().userContentController();
            all.removeAllScriptMessageHandlers();
        }
    }
}
