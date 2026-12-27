//! Files that are no texts, and texts that have a look, on a real folder.

use super::files::Files;
use super::*;
use gpui::{Bounds, Pixels, point, px};
use std::fs;
use std::io::Write;
use std::time::Instant;

/// Of the table.
const ROW: f32 = 28.;

const GOODS: &str = "name;price;what\nTea 10;1 200,5;\"hot\nand sweet\"\nTea 9;90;\nJam;(15);red\n";

impl Files {
    fn put(&mut self, path: &str, bytes: impl AsRef<[u8]>) {
        fs::write(format!("{}/{path}", self.root), bytes).unwrap();
    }

    fn bounds(&mut self, what: &'static str) -> Bounds<Pixels> {
        self.cx
            .debug_bounds(what)
            .unwrap_or_else(|| panic!("no {what}"))
    }

    fn click(&mut self, x: Pixels, y: Pixels) {
        self.cx.simulate_click(point(x, y), Modifiers::default());
        self.cx.run_until_parked();
    }

    /// Presses the cell in this place under the head, and gives its words.
    fn cell(&mut self, x: f32, place: usize) -> Option<String> {
        let table = self.bounds("grid");
        let y = table.top() + px((place as f32 + 0.5) * ROW);
        self.click(table.left() + px(x), y);
        self.sees("cell").then(|| {
            self.press("cell-copy");
            let words = self.cx.read_from_clipboard().unwrap().text().unwrap();
            self.press("cell-close");
            assert!(!self.sees("cell"));
            words
        })
    }

    fn head(&mut self, x: f32) {
        let head = self.bounds("grid-head");
        self.click(head.left() + px(x), head.center().y);
    }

    /// What a thread of its own makes comes when it is ready.
    pub(super) fn wait(&mut self, what: &'static str) {
        let till = Instant::now() + Duration::from_secs(20);
        while !self.sees(what) {
            assert!(Instant::now() < till, "no {what}");
            std::thread::sleep(Duration::from_millis(5));
            self.cx.run_until_parked();
        }
    }
}

#[gpui::test]
fn a_table_is_sorted_and_its_cells_are_opened(cx: &mut TestAppContext) {
    let mut files = Files::open(cx);
    files.write_out("goods.csv", GOODS);
    files.link("goods.csv");
    let names = |files: &mut Files| [0, 1, 2].map(|n| files.cell(20., n).unwrap());
    assert_eq!(names(&mut files), ["Tea 10", "Tea 9", "Jam"]);
    files.head(20.);
    assert_eq!(names(&mut files), ["Jam", "Tea 9", "Tea 10"]);
    files.head(20.);
    assert_eq!(names(&mut files), ["Tea 10", "Tea 9", "Jam"]);
    files.head(20.);
    // By the numbers of the second column.
    files.head(120.);
    assert_eq!(names(&mut files), ["Jam", "Tea 9", "Tea 10"]);
    // The last column takes the rest of the panel; all lines of a cell are there.
    let far = f32::from(files.bounds("grid").size.width) - 20.;
    assert_eq!(files.cell(far, 2).unwrap(), "hot\nand sweet");
    assert_eq!(files.cell(far, 1), None);
    // The table goes along with its file, and stays sorted.
    files.write_out("goods.csv", "name;price\nTea;5\nHam;1\n");
    let names = [0, 1].map(|n| files.cell(20., n).unwrap());
    assert_eq!(names, ["Ham", "Tea"]);
}

#[gpui::test]
fn a_table_that_is_edited_shows_the_edit(cx: &mut TestAppContext) {
    let mut files = Files::open(cx);
    files.write_out("goods.csv", "name,price\nTea,5\n");
    files.link("goods.csv");
    assert!(files.sees("grid"));
    files.press("paper-text");
    assert!(!files.sees("grid"));
    let text = files.bounds("paper-body");
    files.click(text.left() + px(120.), text.bottom() - px(20.));
    files.cx.simulate_input("Jam,7\n");
    files.press("paper-drawn");
    assert_eq!(files.cell(20., 1).as_deref(), Some("Jam"));
    assert!(files.sees("paper-save"));
}

#[gpui::test]
fn a_wide_table_goes_aside_with_its_head(cx: &mut TestAppContext) {
    let mut files = Files::open(cx);
    let row = |of: &str| (0..40).map(|n| format!("{of}{n}")).collect::<Vec<_>>();
    let rows: Vec<_> = (0..300).map(|n| row(&format!("r{n}c")).join(",")).collect();
    files.write_out(
        "wide.csv",
        &format!("{}\n{}\n", row("c").join(","), rows.join("\n")),
    );
    files.link("wide.csv");
    assert_eq!(files.cell(20., 0).as_deref(), Some("r0c0"));
    let table = files.bounds("grid");
    files.cx.simulate_event(gpui::ScrollEvent {
        position: table.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(-1_000.), px(0.))),
        ..Default::default()
    });
    files.cx.simulate_event(gpui::ScrollEvent {
        position: table.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-10. * ROW))),
        ..Default::default()
    });
    files.cx.run_until_parked();
    let there = files.cell(20., 0).unwrap();
    assert!(there.starts_with("r10c") && there != "r10c0", "{there}");
    // The press falls on the column that is seen there. Numbers in words go by size.
    files.head(20.);
    files.head(20.);
    let down = files.cell(20., 0).unwrap();
    assert_eq!(down, there.replace("r10c", "r299c"));
}

#[gpui::test]
fn a_database_has_its_tables_beside_each_other(cx: &mut TestAppContext) {
    let mut files = Files::open(cx);
    let base = rusqlite::Connection::open(format!("{}/shop.db", files.root)).unwrap();
    base.execute_batch(
        "create table goods (name text); insert into goods values ('tea');
         create table people (name text); insert into people values ('anna');",
    )
    .unwrap();
    files.moved();
    files.link("shop.db");
    assert_eq!(files.cell(20., 0).as_deref(), Some("tea"));
    files.press("sheet-1");
    assert_eq!(files.cell(20., 0).as_deref(), Some("anna"));
    // It is no text, and there is nothing to switch to.
    assert!(!files.sees("paper-text"));
}

/// The smallest document with these words.
fn document(words: &str) -> Vec<u8> {
    let mut all = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    all.start_file(
        "word/document.xml",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    let body = format!(
        "<w:document xmlns:w='w'><w:body><w:p><w:r><w:t>{words}</w:t></w:r></w:p>\
         <w:p><w:r><w:t>Last.</w:t></w:r></w:p></w:body></w:document>"
    );
    all.write_all(body.as_bytes()).unwrap();
    all.finish().unwrap().into_inner()
}

#[gpui::test]
fn a_document_is_a_page_that_is_only_read(cx: &mut TestAppContext) {
    let mut files = Files::open(cx);
    files.put("plan.docx", document("The plan"));
    files.moved();
    files.link("plan.docx");
    assert!(files.sees("part-1") && files.sees("part-3"));
    assert!(!files.sees("paper-text") && !files.sees("paper-comment"));
    let line = files.bounds("part-1");
    files
        .cx
        .simulate_mouse_move(line.center(), None, Modifiers::default());
    files.cx.run_until_parked();
    assert!(!files.sees("plus-1"));
    // A broken one says why, and the next good one takes its place.
    files.put("plan.docx", "no document");
    files.moved();
    assert!(files.sees("why") && files.sees("paper-open") && !files.sees("part-1"));
    files.put("plan.docx", document(""));
    files.moved();
    assert!(files.sees("part-1") && !files.sees("why"));
}

#[gpui::test]
fn a_pdf_is_drawn_page_by_page_near_the_screen(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut files = Files::open(cx);
    files.put("a.pdf", paper(60));
    files.moved();
    files.link("a.pdf");
    files.wait("page-0");
    files.wait("page-1");
    // Taller than wide, with room on both sides.
    let page = files.bounds("page-0");
    let ratio = page.size.height / page.size.width;
    assert!((ratio - 1.5).abs() < 0.02, "{ratio}");
    assert!(!files.sees("page-30-waits"));
    let pages = files.bounds("leaves");
    files.cx.simulate_event(gpui::ScrollEvent {
        position: pages.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), -(page.size.height + px(12.)) * 30.)),
        ..Default::default()
    });
    files.wait("page-30");
    assert!(!files.sees("page-0"));
    // Another version of the file: its pages take the place of the old ones.
    files.put("a.pdf", paper(31));
    files.moved();
    files.wait("page-30");
    files.put("a.pdf", "no");
    files.moved();
    files.wait("why");
}

/// So many pages of 200 by 300 points.
fn paper(pages: usize) -> Vec<u8> {
    let kids: String = (0..pages).map(|n| format!("{} 0 R ", n + 3)).collect();
    let page = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 300]>>".to_owned();
    let mut parts = vec![
        "<</Type/Catalog/Pages 2 0 R>>".to_owned(),
        format!("<</Type/Pages/Count {pages}/Kids[{kids}]>>"),
    ];
    parts.extend(vec![page; pages]);
    let (mut out, mut at) = (String::from("%PDF-1.4\n"), String::new());
    for (n, part) in parts.iter().enumerate() {
        at += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj{part}endobj\n", n + 1);
    }
    let (from, count) = (out.len(), parts.len() + 1);
    out += &format!(
        "xref\n0 {count}\n0000000000 65535 f \n{at}trailer<</Size {count}/Root 1 0 R>>\n\
         startxref\n{from}\n%%EOF"
    );
    out.into_bytes()
}

#[gpui::test]
fn a_font_shows_itself_and_a_broken_sound_says_so(cx: &mut TestAppContext) {
    let mut files = Files::open(cx);
    let font = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/fonts/GeistMono-Variable.ttf"
    );
    files.put("a.ttf", fs::read(font).unwrap());
    files.put("a.wav", "no sound");
    files.moved();
    files.link("a.ttf");
    assert!(files.sees("paper-picture"));
    files.press("paper-back");
    files.link("a.wav");
    files.adapter(true);
    assert_eq!(files.control("Play")["aria"]["role"], "Button");
    files.press("play");
    // It says so when its player has given up, or at once when there is none.
    let till = Instant::now() + Duration::from_secs(20);
    while !files.sees("play-fails") {
        assert!(Instant::now() < till);
        std::thread::sleep(Duration::from_millis(20));
        files
            .cx
            .executor()
            .advance_clock(Duration::from_millis(500));
        files.cx.run_until_parked();
    }
    assert!(files.sees("play"));
}

#[gpui::test]
fn a_diagram_is_drawn_and_its_text_is_a_switch_away(cx: &mut TestAppContext) {
    let mut files = Files::open(cx);
    files.write_out("way.mmd", "flowchart LR\n A[Tea] --> B{Hot?}\n");
    files.link("way.mmd");
    files.wait("diagram");
    assert!(!files.sees("paper-save") && files.sees("paper-drawn"));
    files.press("paper-text");
    assert!(!files.sees("diagram"));
    files.press("paper-drawn");
    assert!(files.sees("diagram"));
    // What is not one stands there as it is written.
    files.write_out("way.mmd", "no diagram\n");
    files.cx.run_until_parked();
    assert!(!files.sees("diagram") && files.sees("paper-body"));
    // Beside other words it is drawn in its place.
    let page = "# Way\n\n```mermaid\nflowchart LR\n A --> B\n```\n\nThe end.\n";
    files.write_out("way.md", page);
    files.link("way.md");
    files.wait("diagram");
}
