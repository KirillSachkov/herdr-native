//! A PDF: the sizes of its pages at once, and each page as a picture when it is
//! near the screen. One thread for a document draws them: what it learned of the
//! fonts and pictures of one page serves the next.

use crate::Why;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};

const PAGES: usize = 3_000;
/// Of one page: 96 MB of memory.
const DOTS: f32 = 24_000_000.;
/// A graphics card takes no larger picture.
const SIDE: f32 = 16_000.;
/// After so many pages what was learned of them is forgotten: it only grows.
const ROUND: usize = 40;

/// A page that was drawn.
pub struct Leaf {
    pub page: usize,
    /// As it was asked for.
    pub wide: u32,
    /// Of the picture, in its own dots.
    pub size: (u32, u32),
    /// Blue, green, red and opacity of each dot, as the window takes them.
    /// None: the page could not be drawn.
    pub dots: Option<Vec<u8>>,
}

#[derive(Default)]
struct Asked {
    /// What is wanted now, the first is the most.
    wants: Vec<(usize, u32)>,
    /// What is being drawn.
    busy: Option<(usize, u32)>,
    over: bool,
}

pub struct Pages {
    /// Width and height of each, in points.
    pub sizes: Vec<(f32, f32)>,
    pdf: Option<Pdf>,
    asked: Arc<(Mutex<Asked>, Condvar)>,
}

impl Pages {
    pub fn open(path: &Path) -> Result<Self, Why> {
        let pdf = Pdf::new(std::fs::read(path)?).map_err(|e| match e {
            LoadPdfError::Decryption(_) => Why::Password,
            _ => Why::Damaged,
        })?;
        let pages = pdf.pages().iter().take(PAGES);
        let sizes: Vec<_> = pages.map(|p| p.render_dimensions()).collect();
        if sizes.is_empty() {
            return Err(Why::Empty);
        }
        Ok(Self {
            sizes,
            pdf: Some(pdf),
            asked: Arc::default(),
        })
    }

    /// Whoever is told of the pages from now on.
    pub fn start(&mut self, tell: impl Fn(Leaf) + Send + 'static) {
        let Some(pdf) = self.pdf.take() else {
            return;
        };
        let asked = self.asked.clone();
        std::thread::spawn(move || {
            loop {
                let cache = RenderCache::new();
                for _ in 0..ROUND {
                    let Some((page, wide)) = next(&asked) else {
                        return;
                    };
                    tell(leaf(&pdf, &cache, page, wide));
                }
            }
        });
    }

    /// These pages, each so many dots wide, in this order. What was asked for
    /// before and is not drawn yet is not wanted any more.
    pub fn want(&self, mut pages: Vec<(usize, u32)>) {
        let mut asked = self.asked.0.lock().expect("the pages");
        pages.retain(|page| asked.busy != Some(*page));
        asked.wants = pages;
        drop(asked);
        self.asked.1.notify_one();
    }
}

impl Drop for Pages {
    fn drop(&mut self) {
        self.asked.0.lock().expect("the pages").over = true;
        self.asked.1.notify_one();
    }
}

fn next(asked: &(Mutex<Asked>, Condvar)) -> Option<(usize, u32)> {
    let mut now = asked.0.lock().expect("the pages");
    now.busy = None;
    loop {
        if now.over {
            return None;
        }
        if !now.wants.is_empty() {
            now.busy = Some(now.wants.remove(0));
            return now.busy;
        }
        now = asked.1.wait(now).expect("the pages");
    }
}

fn scale((w, h): (f32, f32), wide: u32) -> Option<f32> {
    if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. || wide == 0 {
        return None;
    }
    let factor = (wide as f32 / w)
        .min((DOTS / (w * h)).sqrt())
        .min(SIDE / w.max(h));
    (factor.is_finite() && factor > 0.).then_some(factor)
}

fn leaf<'a>(pdf: &'a Pdf, cache: &RenderCache<'a>, number: usize, wide: u32) -> Leaf {
    let mut leaf = Leaf {
        page: number,
        wide,
        size: (0, 0),
        dots: None,
    };
    let Some(page) = pdf.pages().get(number) else {
        return leaf;
    };
    let Some(scale) = scale(page.render_dimensions(), wide) else {
        return leaf;
    };
    // One damaged page is not the end of the others.
    let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let settings = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
        };
        let look = InterpreterSettings::default();
        hayro::render(page, cache, &look, &RenderSettings::default(), &settings)
    }));
    if let Ok(drawn) = drawn {
        leaf.size = (drawn.width() as u32, drawn.height() as u32);
        let mut dots = drawn.data_as_u8_slice().to_vec();
        for dot in dots.chunks_exact_mut(4) {
            dot.swap(0, 2);
        }
        leaf.dots = Some(dots).filter(|d| !d.is_empty());
    }
    leaf
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn a_pdf_tells_its_pages_and_draws_one_as_wide_as_asked() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a.pdf");
        std::fs::write(&path, crate::tests::paper()).unwrap();
        let mut pages = Pages::open(&path).unwrap();
        assert_eq!(pages.sizes, [(200., 300.), (300., 200.)]);
        let (tell, told) = channel();
        // What was wanted before is not drawn: nobody has begun it.
        pages.want(vec![(1, 100)]);
        pages.want(vec![(0, 800), (7, 100)]);
        pages.start(move |leaf| _ = tell.send(leaf));
        let hear = || told.recv_timeout(Duration::from_secs(20)).unwrap();
        let leaf = hear();
        assert_eq!((leaf.page, leaf.size), (0, (800, 1200)));
        let dots = leaf.dots.unwrap();
        assert_eq!(dots.len(), 800 * 1200 * 4);
        // Red, with blue in the first place.
        assert_eq!(dots[..4], [0, 0, 255, 255]);
        let leaf = hear();
        assert_eq!((leaf.page, leaf.dots), (7, None));
        // Its thread ends with it.
        drop(pages);
        assert!(told.recv_timeout(Duration::from_secs(20)).is_err());
    }

    #[test]
    fn a_page_fits_both_the_pixel_budget_and_the_gpu() {
        assert_eq!(scale((100., 150.), 1200), Some(12.));
        for (w, h) in [(25., 400.), (100., 150.), (250., 1.), (1., 10000.)] {
            let ratio = scale((w, h), 100_000).unwrap();
            let (width, height) = ((w * ratio) as u64, (h * ratio) as u64);
            assert!(width * height <= 24_000_000);
            assert!(width.max(height) <= 16_000);
        }
        for bad in [0., f32::NAN, f32::INFINITY, -1.] {
            assert_eq!(scale((bad, 150.), 1200), None);
            assert_eq!(scale((100., bad), 1200), None);
        }
    }

    #[test]
    fn what_can_not_be_opened_says_why() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a.pdf");
        std::fs::write(&path, "no").unwrap();
        assert_eq!(Pages::open(&path).err(), Some(Why::Damaged));
        assert_eq!(
            Pages::open(&root.path().join("b.pdf")).err(),
            Some(Why::Gone)
        );
        let locked = String::from_utf8(crate::tests::paper()).unwrap();
        let locked = locked.replace(
            "/Root 1 0 R",
            "/Root 1 0 R/ID[<00><00>]/Encrypt<</Filter/Standard/V 1/R 2/P -4\
             /O<0000000000000000000000000000000000000000000000000000000000000000>\
             /U<0000000000000000000000000000000000000000000000000000000000000000>>>",
        );
        std::fs::write(&path, locked).unwrap();
        assert_eq!(Pages::open(&path).err(), Some(Why::Password));
    }
}
