//! Catch up a slow window on its writer thread. The engine serializes a
//! broadcast once. Only a writer with a backlog joins state changes.
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::{Arc, mpsc};
use talk::{
    Body, Grown, Head, Item, Update,
    wire::{News, Row},
};

const BEHIND: usize = 32 * 1024;
const BATCH: usize = 2 * 1024 * 1024;

#[derive(Clone)]
pub(super) struct Frame {
    bytes: Arc<[u8]>,
    state: bool,
}
impl Frame {
    pub fn new(news: &News) -> Self {
        let mut line = serde_json::to_vec(news).expect("plain data");
        line.push(b'\n');
        let state = matches!(news, News::Update { .. } | News::Chat { .. })
            || matches!(news,News::Rows{gone,..} if gone.is_empty());
        Self {
            bytes: line.into(),
            state,
        }
    }
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn write(
        self,
        out: &mut impl Write,
        lines: &mpsc::Receiver<Frame>,
        waiting: usize,
    ) -> io::Result<usize> {
        let mut bytes = self.len();
        if !self.state || waiting.saturating_sub(bytes) < BEHIND || bytes > BATCH {
            out.write_all(&self.bytes)?;
            return Ok(bytes);
        }
        let mut batch = vec![self];
        let mut after = None;
        while bytes < BATCH && batch.len() < 512 {
            let Ok(next) = lines.try_recv() else { break };
            bytes += next.len();
            // Never merge across a reply, removal, history page or user event.
            if !next.state || bytes > BATCH {
                after = Some(next);
                break;
            }
            batch.push(next);
        }
        if batch.len() == 1 {
            out.write_all(&batch[0].bytes)?;
        } else {
            let mut pending = Pending::default();
            for frame in &batch {
                match serde_json::from_slice(&frame.bytes) {
                    Ok(news) => pending.push(news),
                    Err(_) => {
                        // If a future wire type cannot be read back, keep
                        // the original packet and preserve its position.
                        pending.write(out)?;
                        out.write_all(&frame.bytes)?;
                    }
                }
            }
            pending.write(out)?;
        }
        if let Some(frame) = after {
            out.write_all(&frame.bytes)?;
        }
        Ok(bytes)
    }
}

#[derive(Default)]
struct Pending {
    chats: BTreeMap<String, Changes>,
    revision: Option<[u64; 2]>,
    rows: BTreeMap<String, Row>,
}
impl Pending {
    fn push(&mut self, news: News) {
        match news {
            News::Chat {
                chat,
                start,
                items,
                head,
            } => {
                self.chats.insert(
                    chat,
                    Changes {
                        snapshot: Some((start, items, head)),
                        ..Default::default()
                    },
                );
            }
            News::Update { chat, update } => self.chats.entry(chat).or_default().append(*update),
            News::Rows { revision, rows, .. } => {
                self.revision = Some(revision);
                for r in rows {
                    self.rows.insert(r.chat.clone(), r);
                }
            }
            _ => unreachable!("only state frames can be batched"),
        }
    }

    fn write(&mut self, out: &mut impl Write) -> io::Result<()> {
        let mut send = |news: News| out.write_all(&Frame::new(&news).bytes);
        // Deliver the final words before a sidebar row can indicate completion.
        for (chat, mut changes) in std::mem::take(&mut self.chats) {
            if let Some((start, items, head)) = changes.snapshot.take() {
                send(News::Chat {
                    chat: chat.clone(),
                    start,
                    items,
                    head,
                })?;
            }
            let update = changes.finish();
            if !update.is_empty() {
                send(News::Update {
                    chat,
                    update: Box::new(update),
                })?;
            }
        }
        if let Some(revision) = self.revision.take() {
            let rows = std::mem::take(&mut self.rows).into_values().collect();
            send(News::Rows {
                revision,
                rows,
                gone: vec![],
            })?;
        }
        Ok(())
    }
}

#[derive(Default)]
struct Changes {
    snapshot: Option<(usize, Vec<Item>, Box<Head>)>,
    cut: Option<usize>,
    whole: BTreeMap<usize, Item>,
    more: BTreeMap<usize, String>,
    head: Option<Head>,
}
impl Changes {
    fn append(&mut self, next: Update) {
        if let Some(cut) = next.cut {
            self.cut = Some(self.cut.map_or(cut, |was| was.min(cut)));
            self.whole.split_off(&cut);
            self.more.split_off(&cut);
        }
        for (n, item) in next.items {
            self.more.remove(&n);
            self.whole.insert(n, item);
        }
        for g in next.grown {
            match self.whole.get_mut(&g.place).map(|i| &mut i.body) {
                Some(Body::Text { text } | Body::Thought { text }) => text.push_str(&g.more),
                None => self.more.entry(g.place).or_default().push_str(&g.more),
                _ => {}
            }
        }
        if next.head.is_some() {
            self.head = next.head;
        }
    }
    fn finish(self) -> Update {
        Update {
            cut: self.cut,
            head: self.head,
            items: self.whole.into_iter().collect(),
            grown: self
                .more
                .into_iter()
                .map(|(place, more)| Grown { place, more })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use talk::Status;

    fn item(n: usize, s: &str) -> Item {
        Item {
            id: n.to_string(),
            at: 1,
            body: Body::Text { text: s.into() },
            over: false,
            end: None,
        }
    }
    fn change(update: Update) -> News {
        News::Update {
            chat: "a".into(),
            update: Box::new(update),
        }
    }
    fn grow(at: usize, words: &str) -> News {
        change(Update {
            grown: vec![Grown {
                place: at,
                more: words.into(),
            }],
            ..Default::default()
        })
    }
    fn rows(index: u64, status: Status) -> News {
        News::Rows {
            revision: [1, index],
            gone: vec![],
            rows: vec![Row {
                chat: "a".into(),
                status,
                ..Default::default()
            }],
        }
    }
    fn drain(input: Vec<News>) -> Vec<News> {
        let (tx, rx) = mpsc::channel();
        let mut waiting = 0;
        for n in &input {
            let frame = Frame::new(n);
            waiting += frame.len();
            tx.send(frame).unwrap();
        }
        drop(tx);
        let mut out = vec![];
        while let Ok(frame) = rx.recv() {
            let bytes = frame.write(&mut out, &rx, waiting).unwrap();
            waiting -= bytes;
        }
        assert_eq!(waiting, 0);
        std::str::from_utf8(&out)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
    #[test]
    fn slow_windows_receive_the_latest_rows_after_the_last_words() {
        let mut input = vec![rows(1, Status::Working)];
        for i in 2..80 {
            input.push(grow(0, &"x".repeat(1024)));
            input.push(rows(i, Status::Working));
        }
        input.push(change(Update {
            items: vec![(0, item(0, "final"))],
            ..Default::default()
        }));
        input.push(grow(0, " words"));
        input.push(rows(80, Status::Idle));
        let reply = News::Reply { to: 1, error: None };
        input.push(reply.clone());
        input.push(rows(81, Status::Working));
        let got = drain(input);
        assert_eq!(
            got,
            vec![
                change(Update {
                    items: vec![(0, item(0, "final words"))],
                    ..Default::default()
                }),
                rows(80, Status::Idle),
                reply,
                rows(81, Status::Working)
            ]
        );
    }

    #[test]
    fn a_new_snapshot_supersedes_waiting_deltas_and_keeps_only_subsequent_changes() {
        let snapshot = News::Chat {
            chat: "a".into(),
            start: 42,
            items: vec![item(42, "new")],
            head: Box::default(),
        };
        let got = drain(vec![
            grow(42, "old"),
            grow(42, &"x".repeat(BEHIND)),
            snapshot.clone(),
            grow(42, " text"),
            grow(42, "."),
        ]);
        assert_eq!(got, vec![snapshot, grow(42, " text.")]);
    }

    #[test]
    fn joining_growth_replacements_and_cuts_matches_applying_each_in_order() {
        let mut changes = Changes::default();
        let mut original = (0..4).map(|i| item(i, "start")).collect::<Vec<_>>();
        let mut separate = original.clone();
        let mut head = Head::default();
        for n in 0..128 {
            let at = n % 4;
            let update = Update {
                cut: (n % 9 == 0).then_some(at),
                items: if n % 5 == 1 || n % 9 == 0 {
                    (at..4).map(|i| (i, item(i, &n.to_string()))).collect()
                } else {
                    vec![]
                },
                grown: vec![Grown {
                    place: at,
                    more: format!("+{n}"),
                }],
                head: (n % 7 == 0).then_some(Head {
                    since: n as u64,
                    ..Default::default()
                }),
            };
            update.clone().apply(&mut separate, &mut head);
            changes.append(update);
        }
        let mut joined = Head::default();
        changes.finish().apply(&mut original, &mut joined);
        assert_eq!((original, joined), (separate, head));
    }
}
