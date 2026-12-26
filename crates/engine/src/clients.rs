//! Windows and other programs that speak with the engine.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use talk::wire::News;

/// One that is so far behind is let go: it comes back and gets all anew.
const BEHIND: usize = 64 << 20;

pub struct Client {
    lines: mpsc::Sender<Arc<[u8]>>,
    behind: Arc<AtomicUsize>,
    stream: UnixStream,
    /// It has said who it is.
    pub known: bool,
    pub viewing: Option<String>,
}

#[derive(Default)]
pub struct Clients(HashMap<u64, Client>);

impl Clients {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `heard` gets its lines, and None when it is gone.
    pub fn add(
        &mut self,
        id: u64,
        stream: UnixStream,
        heard: impl Fn(Option<Vec<u8>>) + Send + 'static,
    ) -> std::io::Result<()> {
        let (lines, to_write) = mpsc::channel::<Arc<[u8]>>();
        let behind = Arc::new(AtomicUsize::new(0));
        let (mut out, wrote) = (stream.try_clone()?, behind.clone());
        thread::spawn(move || {
            for line in to_write {
                let written = out.write_all(&line);
                wrote.fetch_sub(line.len(), Relaxed);
                if written.is_err() {
                    break;
                }
            }
            let _ = out.shutdown(std::net::Shutdown::Both);
        });
        let mut input = BufReader::new(stream.try_clone()?);
        thread::spawn(move || {
            let mut line = vec![];
            while matches!(input.read_until(b'\n', &mut line), Ok(1..)) {
                heard(Some(std::mem::take(&mut line)));
            }
            heard(None);
        });
        let client = Client {
            lines,
            behind,
            stream,
            known: false,
            viewing: None,
        };
        self.0.insert(id, client);
        Ok(())
    }

    pub fn get(&mut self, id: u64) -> Option<&mut Client> {
        self.0.get_mut(&id)
    }

    pub fn remove(&mut self, id: u64) {
        self.0.remove(&id);
    }

    pub fn tell(&self, id: u64, news: &News) {
        self.tell_all(&[id], news);
    }

    pub fn tell_all(&self, ids: &[u64], news: &News) {
        if ids.is_empty() {
            return;
        }
        let mut line = serde_json::to_vec(news).expect("plain data");
        line.push(b'\n');
        let line: Arc<[u8]> = line.into();
        for client in ids.iter().filter_map(|id| self.0.get(id)) {
            if client.behind.fetch_add(line.len(), Relaxed) > BEHIND {
                let _ = client.stream.shutdown(std::net::Shutdown::Both);
                continue;
            }
            let _ = client.lines.send(line.clone());
        }
    }

    /// Lets the last words out before the process ends.
    pub fn close(&mut self) {
        let till = Instant::now() + Duration::from_millis(500);
        while Instant::now() < till && self.0.values().any(|c| c.behind.load(Relaxed) > 0) {
            thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn viewers(&self, chat: &str) -> Vec<u64> {
        self.0
            .iter()
            .filter(|(_, c)| c.known && c.viewing.as_deref() == Some(chat))
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn everyone(&self) -> Vec<u64> {
        let known = self.0.iter().filter(|c| c.1.known);
        known.map(|c| *c.0).collect()
    }
}
