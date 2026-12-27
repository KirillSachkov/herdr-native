//! Effects of file actions. File reads, conversions, listing applications and
//! starting them run away from the window. A late reply cannot reopen a menu.
use super::platform::{self, Handler, Target};
use super::{Action, Asset, Do, Line, Model, Verb, places, reveal_label, tr};
use gpui::{
    App, AppContext as _, ClipboardEntry, ClipboardItem, Context, ExternalPaths, Global, Image,
    ImageFormat, Window,
};
use papers::export;
use std::io::{self, Cursor};
use std::path::{Path, PathBuf};

/// Only the actual app may invoke other applications or use the system
/// clipboard. Offscreen windows use their GPUI platform's private facilities.
pub(crate) struct Desktop;
impl Global for Desktop {}

fn pixels(path: &Path) -> io::Result<Vec<u8>> {
    let source = export::image(path)?;
    let image = feed::prints::pixels(&source).ok_or(io::ErrorKind::InvalidData)?;
    if source.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Ok(source);
    }
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(out.into_inner())
}

fn clipboard(item: ClipboardEntry, cx: &mut App) {
    cx.write_to_clipboard(item.into());
}

fn saved(path: PathBuf, model: &mut Model, cx: &mut Context<Model>) {
    let title = format!("{} · {}", tr::COPY_SAVED.get(), reveal_label());
    model.attention(
        title,
        path.display().to_string(),
        move |_, cx| cx.reveal_path(&path),
        cx,
    );
}

fn save(source: PathBuf, folder: Option<PathBuf>, name: Option<String>, cx: &mut Context<Model>) {
    let task = cx.background_spawn(async move {
        match folder {
            None => export::to_downloads(&source, name.as_deref()),
            Some(folder) => export::copy(&source, &folder, name.as_deref()),
        }
    });
    cx.spawn(async move |model, cx| {
        let result = task.await;
        let _ = model.update(cx, |model, cx| match result {
            Ok(path) => saved(path, model, cx),
            Err(error) => model.warn(tr::FILE_COULD_NOT_BE_SAVED.get(), error.to_string(), cx),
        });
    })
    .detach();
}

fn save_as(source: PathBuf, name: Option<String>, window: &mut Window, cx: &mut Context<Model>) {
    let Some(folder) = source.parent() else {
        return;
    };
    let default = name
        .as_deref()
        .or_else(|| source.file_name().and_then(|n| n.to_str()));
    let answer = cx.prompt_for_new_path(folder, default);
    cx.spawn_in(window, async move |model, cx| {
        let Ok(result) = answer.await else { return };
        let _ = model.update(cx, |model, cx| match result {
            Ok(Some(path)) => {
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .filter(|name| export::valid_name(name));
                if let Some((folder, name)) = path.parent().filter(|p| p.is_absolute()).zip(name) {
                    save(source, Some(folder.to_owned()), Some(name.to_owned()), cx);
                } else {
                    model.failure(tr::ENTER_A_FILE_NAME_WITHOUT_A_PATH.get().into(), cx);
                }
            }
            Err(err) => model.warn(tr::COULDNT_SELECT_A_FOLDER.get(), err.to_string(), cx),
            Ok(None) => {}
        });
    })
    .detach();
}

fn copy(path: PathBuf, picture: bool, cx: &mut Context<Model>) {
    let desktop = cx.has_global::<Desktop>();
    let task = cx.background_spawn(async move {
        if picture {
            let png = pixels(&path)?;
            if desktop {
                platform::copy_pixels(&png)?;
                return Ok(None);
            }
            Ok(Some(ClipboardEntry::Image(Image::from_bytes(
                ImageFormat::Png,
                png,
            ))))
        } else if desktop {
            platform::copy_file(&path)?;
            Ok(None)
        } else {
            if !path.is_file() && !path.is_dir() {
                return Err(io::ErrorKind::NotFound.into());
            }
            Ok::<_, io::Error>(Some(ClipboardEntry::ExternalPaths(ExternalPaths(
                [path].into_iter().collect(),
            ))))
        }
    });
    cx.spawn(async move |model, cx| {
        let result = task.await;
        let _ = model.update(cx, |model, cx| match result {
            Ok(Some(item)) => clipboard(item, cx),
            Ok(None) => {}
            Err(error) => model.warn(tr::COPY_FAILED.get(), error.to_string(), cx),
        });
    })
    .detach();
}

fn contents(path: PathBuf, file: &Asset, cx: &mut Context<Model>) {
    if !file.text {
        return;
    }
    if let Some(text) = &file.draft {
        return cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    }
    let task = cx.background_spawn(async move { papers::read(&path, None) });
    cx.spawn(async move |model, cx| {
        let result = task.await;
        let _ = model.update(cx, |model, cx| match result {
            Ok(papers::Found::Text(text)) if !text.is_part => {
                cx.write_to_clipboard(ClipboardItem::new_string(text.text))
            }
            _ => model.warn(
                tr::COPY_FAILED.get(),
                tr::COPY_THE_FILE_INSTEAD.get().into(),
                cx,
            ),
        });
    })
    .detach();
}

fn open_error(error: io::Error, model: &mut Model, cx: &mut Context<Model>) {
    model.warn(tr::COULDNT_OPEN_IT.get(), error.to_string(), cx);
}

fn external(work: impl FnOnce() -> io::Result<()> + Send + 'static, cx: &mut Context<Model>) {
    let task = cx.background_spawn(async move { work() });
    cx.spawn(async move |model, cx| {
        if let Err(error) = task.await {
            let _ = model.update(cx, |model, cx| open_error(error, model, cx));
        }
    })
    .detach();
}

fn launch(target: Target, app: Option<PathBuf>, cx: &mut Context<Model>) {
    if cx.has_global::<Desktop>() {
        return external(move || platform::open(target.resolve()?, app), cx);
    }
    let task = cx.background_spawn(async move { target.resolve() });
    cx.spawn(async move |model, cx| {
        let result = task.await;
        let _ = model.update(cx, |model, cx| match result {
            Ok(Target::File(path)) => cx.open_with_system(&path),
            Ok(target) => cx.open_url(&target.address()),
            Err(error) => open_error(error, model, cx),
        });
    })
    .detach();
}

fn choose(
    file: std::rc::Rc<Asset>,
    target: Target,
    model: &Model,
    window: &mut Window,
    cx: &mut Context<Model>,
) {
    #[cfg(not(target_os = "macos"))]
    if platform::windows()
        && cx.has_global::<Desktop>()
        && let Some(path) = target.path()
    {
        let path = path.to_owned();
        return external(move || super::windows::choose(&path), cx);
    }
    let finder = cx.has_global::<Desktop>();
    let path = target.path().map(Path::to_owned);
    let default_label = tr::DEFAULT.get();
    let list = cx.background_spawn(async move {
        if finder {
            platform::handlers(path.as_deref())
        } else {
            Ok(vec![Handler {
                name: default_label.into(),
                path: PathBuf::new(),
                default: false,
            }])
        }
    });
    let entity = cx.entity();
    let at = window.mouse_position();
    let page = model.desk.page.clone();
    window.defer(cx, move |window, cx| {
        if entity.read(cx).desk.page != page || entity.read(cx).menu.is_some() {
            return;
        }
        super::waiting(&entity, at, window, cx, list, move |result, _| {
            let mut lines = vec![];
            let act = |verb| {
                Do::Asset(Box::new(Action {
                    file: file.clone(),
                    verb,
                }))
            };
            match result {
                Ok(handlers) => {
                    for app in handlers {
                        let action = act(Verb::Launch(target.clone(), app.path));
                        let mut line = Line::pick(app.name, false, action).with("external-link");
                        if app.default {
                            line = line.tail(tr::DEFAULT.get());
                        }
                        lines.push(line);
                    }
                }
                Err(_) => lines.push(Line::Say(tr::COULDNT_LIST_APPLICATIONS.get().into())),
            }
            #[cfg(target_os = "macos")]
            if target.path().is_some() {
                lines.push(Line::pick(tr::OTHER_APP.get(), false, act(Verb::Other)).with("folder"));
            }
            if lines.is_empty() {
                lines.push(Line::Say(tr::NO_APPLICATIONS_FOUND.get().into()));
            }
            lines
        });
    });
}

#[cfg(target_os = "macos")]
fn pick_app(path: PathBuf, window: &mut Window, cx: &mut Context<Model>) {
    let answer = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(tr::OPEN_WITH.get().into()),
    });
    cx.spawn_in(window, async move |model, cx| {
        let Ok(Ok(Some(chosen))) = answer.await else {
            return;
        };
        if let Some(app) = chosen.into_iter().next().filter(|a| {
            a.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
        }) {
            let _ = model.update(cx, |_, cx| launch(Target::File(path), Some(app), cx));
        }
    })
    .detach();
}

impl Action {
    pub fn run(self, model: &mut Model, window: &mut Window, cx: &mut Context<Model>) {
        use Verb::*;
        let file = self.file;
        let path = PathBuf::from(&file.place.path);
        let text = |s: String, cx: &mut App| cx.write_to_clipboard(ClipboardItem::new_string(s));
        let link = || file.link.as_deref().and_then(places::leads);
        match self.verb {
            Here => model.open_file(&file.place.path, file.place.lines(), file.from, cx),
            Selected => {
                if let Some(s) = file.selected.as_ref() {
                    text(s.clone(), cx)
                }
            }
            Follow => match link() {
                Some(places::Leads::Page(url) | places::Leads::Out(url)) => cx.open_url(&url),
                Some(places::Leads::File(p)) => model.open_file(&p.path, p.lines(), file.from, cx),
                None => {}
            },
            Linked => {
                if let Some(s) = file.link.as_ref() {
                    text(s.clone(), cx)
                }
            }
            CopyPath => text(file.place.path.clone(), cx),
            Relative(s) => text(s, cx),
            Link => text(file.as_url(), cx),
            Resource => {
                if let Some(s) = file.resource.as_ref() {
                    text(s.clone(), cx)
                }
            }
            Reveal => {
                #[cfg(not(target_os = "macos"))]
                if platform::windows() && cx.has_global::<Desktop>() {
                    return external(move || super::windows::reveal(&path), cx);
                }
                cx.reveal_path(&path)
            }
            Browser | Outside | PickBrowser | With | LinkBrowser => {
                let target = if path.as_os_str().is_empty() || self.verb == LinkBrowser {
                    match link() {
                        Some(places::Leads::Page(url)) => Target::Web(url),
                        Some(places::Leads::Out(url)) if self.verb == Outside => {
                            Target::External(url)
                        }
                        _ => return,
                    }
                } else {
                    if matches!(self.verb, Browser | PickBrowser) {
                        Target::Browser(path, file.place.suffix.clone())
                    } else {
                        Target::File(path)
                    }
                };
                if matches!(self.verb, PickBrowser | With | LinkBrowser) {
                    choose(file, target, model, window, cx);
                } else {
                    launch(target, None, cx);
                }
            }
            Launch(target, app) => launch(target, Some(app), cx),
            #[cfg(target_os = "macos")]
            Other => pick_app(path, window, cx),
            Image => copy(path, true, cx),
            File => copy(path, false, cx),
            Contents => contents(path, &file, cx),
            Save => save_as(path, file.suggested.clone(), window, cx),
            Download => {
                let dir = if cx.has_global::<Desktop>() {
                    None
                } else {
                    let Some(parent) = path.parent().filter(|p| p.is_absolute()) else {
                        return;
                    };
                    Some(parent.join("Downloads"))
                };
                save(path, dir, file.suggested.clone(), cx);
            }
        }
    }
}
