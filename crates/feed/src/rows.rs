use crate::Blocks;
use std::ops::Range;

/// Lines of code in one row: a file of thousands of lines is laid out in parts.
const PIECE: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    /// What the person said.
    Message(String),
    /// A block of the agent's words.
    Prose(String),
    /// A part of a code block: the language, the lines, whether it begins and ends the block.
    Code {
        language: String,
        lines: String,
        first: bool,
        last: bool,
    },
    /// Something the agent did.
    Step { name: String, about: String },
}

/// Which rows were replaced, and by how many.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub old: Range<usize>,
    pub new: usize,
}

/// A conversation as rows. Everything that happens to it answers with the one
/// change the list has to hear.
#[derive(Default)]
pub struct Rows {
    rows: Vec<Row>,
    open: Option<Open>,
}

/// The words that are being said.
#[derive(Default)]
struct Open {
    blocks: Blocks,
    /// The row where each block begins.
    begins: Vec<usize>,
    /// The first row after the words said before.
    from: usize,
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

impl Rows {
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn get(&self, index: usize) -> &Row {
        &self.rows[index]
    }

    pub fn message(&mut self, text: &str) -> Change {
        self.add(Row::Message(text.to_owned()))
    }

    pub fn step(&mut self, name: &str, about: &str) -> Change {
        self.add(Row::Step {
            name: name.to_owned(),
            about: about.to_owned(),
        })
    }

    fn add(&mut self, row: Row) -> Change {
        self.open = None;
        self.rows.push(row);
        Change {
            old: self.rows.len() - 1..self.rows.len() - 1,
            new: 1,
        }
    }

    /// More words of the agent, joined to those before unless something came between.
    pub fn say(&mut self, more: &str) -> Change {
        let end = self.rows.len();
        let open = self.open.get_or_insert_with(|| Open {
            from: end,
            ..Open::default()
        });
        let first = open.blocks.push(more);
        let begin =
            open.begins
                .get(first)
                .copied()
                .unwrap_or(if first == 0 { open.from } else { end });
        let mut done = open
            .code
            .take()
            .filter(|(block, _)| *block == first)
            .map_or(Cut::default(), |(_, cut)| cut);
        let from = begin + done.pieces;
        open.begins.truncate(first);
        let mut new = vec![];
        for index in first..open.blocks.len() {
            open.begins.push(if index == first {
                begin
            } else {
                from + new.len()
            });
            open.code = cut(open.blocks.get(index), std::mem::take(&mut done), &mut new)
                .map(|cut| (index, cut));
        }
        let same = self.rows[from..]
            .iter()
            .zip(&new)
            .take_while(|(a, b)| a == b)
            .count();
        self.rows.truncate(from + same);
        let count = new.len() - same;
        self.rows.extend(new.into_iter().skip(same));
        Change {
            old: from + same..end,
            new: count,
        }
    }
}

/// Adds the rows of a block after those `done`; for code, what is done now.
fn cut(block: &str, done: Cut, rows: &mut Vec<Row>) -> Option<Cut> {
    let Some((language, code)) = Blocks::code(block) else {
        rows.push(Row::Prose(block.to_owned()));
        return None;
    };
    let lines: Vec<&str> = code[done.at..].split('\n').collect();
    let pieces = lines.chunks(PIECE).len();
    let mut now = done;
    for (n, piece) in lines.chunks(PIECE).enumerate() {
        let lines = piece.join("\n");
        // The last line may turn out to be the closing fence, and take a piece
        // of its own with it: the two last pieces stay open.
        if n + 2 < pieces {
            now = Cut {
                pieces: now.pieces + 1,
                at: now.at + lines.len() + 1,
            };
        }
        rows.push(Row::Code {
            language: language.to_owned(),
            lines,
            first: done.pieces + n == 0,
            last: n + 1 == pieces,
        });
    }
    Some(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The list hears of the same rows as the conversation has, whatever is said.
    #[test]
    fn a_change_told_is_the_change_made() {
        let mut rows = Rows::default();
        let mut list: Vec<Row> = vec![];
        let mut apply = |rows: &Rows, c: Change| {
            let at = c.old.start;
            list.splice(c.old, (at..at + c.new).map(|i| rows.get(i).clone()));
            assert_eq!(list, rows.rows);
        };
        let c = rows.message("Fix the login");
        apply(&rows, c);
        let code = (0..95).map(|n| format!("line {n}\n")).collect::<String>();
        for piece in format!("Words.\n\n```ts\n{code}```\n\n- a\n- b\n")
            .as_bytes()
            .chunks(7)
        {
            let c = rows.say(std::str::from_utf8(piece).unwrap());
            apply(&rows, c);
        }
        let c = rows.step("Bash", "npm test");
        apply(&rows, c);
        let c = rows.say("Done.");
        apply(&rows, c);
        assert_eq!(rows.len(), 1 + 1 + 3 + 1 + 1 + 1);
        assert_eq!(rows.get(7), &Row::Prose("Done.".into()));
    }

    /// Cutting on from the last pieces gives what cutting the whole does.
    #[test]
    fn code_written_in_parts_is_cut_as_the_whole() {
        let code: String = (0..130)
            .map(|n| {
                if n % 9 < 3 {
                    "\n".into()
                } else {
                    format!("line {n}\n")
                }
            })
            .collect();
        let text = format!(
            "Words.\n\n```ts\n{code}``\n{}```\nAfter.\n\n~~~\n{code}~~~\n",
            "x\n".repeat(29)
        );
        for size in [1, 2, 3, 11, 170] {
            let (mut rows, mut said) = (Rows::default(), 0);
            for piece in text.as_bytes().chunks(size) {
                said += piece.len();
                rows.say(std::str::from_utf8(piece).unwrap());
                let mut whole = Rows::default();
                whole.say(&text[..said]);
                assert_eq!(rows.rows, whole.rows, "by {size}, after {said}");
            }
        }
    }

    #[test]
    fn a_word_changes_only_the_last_piece_of_long_code() {
        let mut rows = Rows::default();
        rows.say(&format!("```\n{}", "x\n".repeat(390)));
        let was = rows.len();
        assert_eq!(
            rows.say("y"),
            Change {
                old: was - 1..was,
                new: 1
            }
        );
    }
}
