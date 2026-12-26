use crate::Blocks;
use std::ops::Range;

/// Lines of code in one row: a file of thousands of lines is laid out in parts.
const PIECE: usize = 20;

/// A part of a text that is one row. The text only grows, so the same span is
/// the same words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    from: u32,
    to: u32,
    /// For code: where its block begins, and whether this is its beginning and end.
    pub code: Option<(u32, bool, bool)>,
}

impl Piece {
    /// The byte where it begins: it keeps its name while the text grows.
    pub fn start(&self) -> u32 {
        self.from
    }
}

/// A text of the agent cut into rows. A new word cuts only the open end anew.
#[derive(Default)]
pub struct Words {
    blocks: Blocks,
    pieces: Vec<Piece>,
    /// The piece where each block begins.
    begins: Vec<usize>,
    /// The code block that is being written, and what of it is cut for good.
    code: Option<(usize, Cut)>,
}

/// The pieces of a code block that new lines cannot change, and the byte of
/// its code where they end.
#[derive(Clone, Copy, Default)]
struct Cut {
    pieces: usize,
    at: usize,
}

impl Words {
    pub fn new(text: &str) -> Self {
        let mut words = Self::default();
        words.push(text);
        words
    }

    pub fn all(&self) -> &str {
        self.blocks.text()
    }

    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    pub fn text(&self, piece: Piece) -> &str {
        &self.all()[span(piece)]
    }

    /// The word after the fence that begins the block of a piece of code.
    pub fn language(&self, piece: Piece) -> &str {
        let Some((at, ..)) = piece.code else {
            return "";
        };
        let line = self.all()[at as usize..].lines().next().unwrap_or("");
        Blocks::code(line).map_or("", |c| c.0)
    }

    /// The code of the whole block that a piece is of.
    pub fn code(&self, piece: Piece) -> &str {
        let at = piece.code.map(|c| c.0 as usize);
        let block = (0..self.blocks.len()).find(|&n| Some(self.blocks.start(n)) == at);
        let code = block.and_then(|n| Blocks::code(self.blocks.get(n)));
        code.map_or("", |c| c.1)
    }

    /// Whether the text goes on from what is there; if not, it is another one.
    pub fn go_on(&mut self, text: &str) -> bool {
        let Some(more) = text.strip_prefix(self.all()) else {
            return false;
        };
        let more = more.to_owned();
        self.push(&more);
        true
    }

    pub fn push(&mut self, more: &str) {
        if more.is_empty() {
            return;
        }
        let first = self.blocks.push(more);
        let end = self.pieces.len();
        let begin = self.begins.get(first).copied().unwrap_or(end);
        let mut done = self
            .code
            .take()
            .filter(|(block, _)| *block == first)
            .map_or(Cut::default(), |(_, cut)| cut);
        self.begins.truncate(first);
        self.pieces.truncate(begin + done.pieces);
        for index in first..self.blocks.len() {
            let from = if index == first {
                begin
            } else {
                self.pieces.len()
            };
            self.begins.push(from);
            self.code = self
                .cut(index, std::mem::take(&mut done))
                .map(|cut| (index, cut));
        }
    }

    /// Adds the pieces of a block after those `done`; for code, what is done now.
    fn cut(&mut self, index: usize, done: Cut) -> Option<Cut> {
        let (block, start) = (self.blocks.get(index), self.blocks.start(index));
        let Some((_, code)) = Blocks::code(block) else {
            let to = (start + block.len()) as u32;
            self.pieces.push(Piece {
                from: start as u32,
                to,
                code: None,
            });
            return None;
        };
        let begins = match code {
            "" => start + block.len(),
            _ => start + (code.as_ptr() as usize - block.as_ptr() as usize),
        };
        let lines: Vec<usize> = code[done.at..].split('\n').map(str::len).collect();
        let pieces = lines.chunks(PIECE).len();
        let (mut now, mut at) = (done, done.at);
        for (n, piece) in lines.chunks(PIECE).enumerate() {
            let len = piece.iter().sum::<usize>() + piece.len() - 1;
            self.pieces.push(Piece {
                from: (begins + at) as u32,
                to: (begins + at + len) as u32,
                code: Some((start as u32, done.pieces + n == 0, n + 1 == pieces)),
            });
            at += len + 1;
            // The last line may turn out to be the closing fence, and take a piece
            // of its own with it: the two last pieces stay open.
            if n + 2 < pieces {
                now = Cut {
                    pieces: now.pieces + 1,
                    at,
                };
            }
        }
        Some(now)
    }
}

fn span(piece: Piece) -> Range<usize> {
    piece.from as usize..piece.to as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(words: &Words) -> Vec<(String, String, bool, bool)> {
        let all = words.pieces().iter();
        all.map(|p| {
            let (_, first, last) = p.code.unwrap_or_default();
            let language = words.language(*p).to_owned();
            (words.text(*p).to_owned(), language, first, last)
        })
        .collect()
    }

    /// Cutting on from the last pieces gives what cutting the whole does.
    #[test]
    fn code_written_in_parts_is_cut_as_the_whole() {
        let line = |n: usize| match n % 9 {
            0..3 => "\n".to_owned(),
            _ => format!("line {n}\n"),
        };
        let code: String = (0..130).map(line).collect();
        let text = format!(
            "Words.\n\n```ts\n{code}``\n{}```\nAfter.\n\n~~~\n{code}~~~\n",
            "x\n".repeat(29)
        );
        for size in [1, 2, 3, 11, 170] {
            let mut words = Words::default();
            for piece in text.as_bytes().chunks(size) {
                words.push(std::str::from_utf8(piece).unwrap());
                let whole = Words::new(words.all());
                assert_eq!(seen(&words), seen(&whole), "by {size}: {:?}", words.all());
            }
            assert_eq!(words.pieces().len(), 1 + 8 + 1 + 7);
            assert_eq!(words.code(words.pieces()[12]), code.trim_end_matches('\n'));
        }
    }

    #[test]
    fn a_word_changes_only_the_last_piece_of_long_code() {
        let mut words = Words::new(&format!("```\n{}", "x\n".repeat(390)));
        let was = words.pieces().to_vec();
        words.push("y");
        let same = was.iter().zip(words.pieces()).take_while(|(a, b)| a == b);
        assert_eq!((same.count(), words.pieces().len()), (was.len() - 1, 20));
    }

    #[test]
    fn a_whole_text_goes_on_from_its_beginning_or_is_another() {
        let mut words = Words::new("One.\n\nTw");
        assert!(words.go_on("One.\n\nTwo."));
        assert_eq!(words.text(words.pieces()[1]), "Two.");
        assert!(!words.go_on("Else"));
    }
}
