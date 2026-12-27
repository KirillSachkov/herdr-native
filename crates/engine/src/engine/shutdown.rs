//! Explicit shutdown is different from a transfer between versions. The
//! hosts must finish writing before we confirm that it is safe to leave.
use super::*;
use anyhow::ensure;
use std::io::{BufRead, BufReader};
use std::sync::mpsc::Receiver;

const DRAIN: Duration = Duration::from_secs(10);

pub fn stop(home: &Home) -> Result<()> {
    // A socket name or old process id alone never identifies an engine.
    match home.open_lock()?.try_lock() {
        Ok(()) => return Ok(()),
        Err(std::fs::TryLockError::WouldBlock) => {}
        Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
    }
    let mut stream = client::connect(home.engine()?)?;
    let timeout = Some(DRAIN + Duration::from_secs(5));
    stream.set_write_timeout(timeout)?;
    stream.set_read_timeout(timeout)?;
    let call = Call {
        id: 1,
        request: Request::Shutdown { version: VERSION },
    };
    writeln!(stream, "{}", serde_json::to_string(&call)?)?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply)?;
    ensure!(
        matches!(
            serde_json::from_str(&reply),
            Ok(News::Reply { to: 1, error: None })
        ),
        "The engine did not confirm shutdown"
    );
    Ok(())
}

impl Engine {
    fn hold_queues(&mut self) {
        for (chat, current) in &mut self.chats {
            if current.hold_for_shutdown() {
                self.touched.insert(chat.clone());
            }
        }
    }

    pub(super) fn shutdown(&mut self, inbox: &Receiver<In>) -> Result<()> {
        self.hold_queues();
        self.save()?;
        for id in self.closing.keys().cloned().collect::<Vec<_>>() {
            self.finish_close(&id)?;
        }
        for chat in self.chats.values_mut() {
            chat.end_for_shutdown();
        }
        // No settle here. It would start new work between a final reply
        // and the host's exit. A host may still be starting or replaying.
        let until = Instant::now() + DRAIN;
        while self.chats.values().any(|c| c.kept.run.is_some()) {
            let time = until.saturating_duration_since(Instant::now());
            ensure!(!time.is_zero(), "Timed out waiting for agent hosts");
            let first = inbox
                .recv_timeout(time)
                .context("Waiting for agent hosts")?;
            for input in std::iter::once(first).chain(inbox.try_iter().take(1000)) {
                if let In::Host { chat, host, word } = input {
                    let opening = matches!(word, Word::Open(_));
                    self.take(In::Host {
                        chat: chat.clone(),
                        host,
                        word,
                    })?;
                    if opening && let Some(chat) = self.chats.get_mut(&chat) {
                        chat.end_for_shutdown();
                    }
                }
            }
            self.save()?;
        }
        self.hold_queues();
        self.save()?;
        for (client, news) in std::mem::take(&mut self.replies) {
            self.clients.tell(client, &news);
        }
        self.clients.close();
        Ok(())
    }
}
