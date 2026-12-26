//! Windows and other programs that speak with the engine.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};
use talk::wire::News;

/// One that is so far behind is let go: it comes back and gets all anew.
const BEHIND: usize = 64 << 20;

/// Count even those waiting for the engine loop or draining a final reply.
/// A single descriptor serves the reader, writer and cancellation.
pub struct Connection {
    stream: UnixStream,
    _slot: Arc<()>,
}

fn room() -> usize {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: limit is a live, writable rlimit. Never raise the hard limit.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } != 0 {
        return 64;
    }
    let soft = limit.rlim_cur;
    limit.rlim_cur = limit.rlim_max.min(8192);
    // SAFETY: same resource and hard limit as the successful getrlimit.
    if soft >= limit.rlim_cur || unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) } != 0 {
        limit.rlim_cur = soft;
    }
    // Leave room for the journal, hosts, searches and file watches. Each
    // window also needs two threads, so bound their number on large systems.
    (limit.rlim_cur / 2).clamp(1, 96) as usize
}

pub fn listen(
    listener: UnixListener,
    accept: impl Fn(u64, Arc<Connection>) -> bool + Send + 'static,
) {
    let capacity = room();
    thread::spawn(move || {
        let slots = Arc::new(());
        for (n, incoming) in listener.incoming().enumerate() {
            match incoming {
                Ok(stream) => {
                    if Arc::strong_count(&slots) > capacity {
                        continue;
                    }
                    let client = Connection {
                        stream,
                        _slot: slots.clone(),
                    };
                    if !accept(n as u64, Arc::new(client)) {
                        return;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                // EMFILE and ENFILE last until somebody closes a file.
                Err(_) => thread::sleep(Duration::from_millis(100)),
            }
        }
    });
}

pub struct Client {
    lines: mpsc::Sender<Arc<[u8]>>,
    behind: Arc<AtomicUsize>,
    connection: Arc<Connection>,
    /// It has said who it is.
    pub known: bool,
    pub first_due: Option<Instant>,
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
        connection: Arc<Connection>,
        heard: impl Fn(Option<Vec<u8>>) + Send + 'static,
    ) -> std::io::Result<()> {
        let (lines, to_write) = mpsc::channel::<Arc<[u8]>>();
        let behind = Arc::new(AtomicUsize::new(0));
        let (writer, wrote) = (connection.clone(), behind.clone());
        thread::Builder::new().spawn(move || {
            let mut out = &writer.stream;
            for line in to_write {
                let written = out.write_all(&line);
                wrote.fetch_sub(line.len(), Relaxed);
                if written.is_err() {
                    break;
                }
            }
            let _ = out.shutdown(std::net::Shutdown::Both);
        })?;
        let reader = connection.clone();
        thread::Builder::new().spawn(move || {
            let mut input = BufReader::new(&reader.stream);
            let mut line = vec![];
            while matches!(input.read_until(b'\n', &mut line), Ok(1..)) {
                heard(Some(std::mem::take(&mut line)));
            }
            heard(None);
        })?;
        let client = Client {
            lines,
            behind,
            connection,
            known: false,
            first_due: Some(Instant::now() + Duration::from_secs(5)),
            viewing: None,
        };
        self.0.insert(id, client);
        Ok(())
    }

    /// A stalled caller cannot keep a slot with an unfinished first line.
    /// Kit and the terminal also use this socket without a window greeting.
    pub fn expire(&mut self, now: Instant) -> Option<Instant> {
        self.0
            .values_mut()
            .filter_map(|client| {
                let at = client.first_due?;
                if at > now {
                    return Some(at);
                }
                client.first_due = None;
                let _ = client.connection.stream.shutdown(std::net::Shutdown::Both);
                None
            })
            .min()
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
                let _ = client.connection.stream.shutdown(std::net::Shutdown::Both);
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
