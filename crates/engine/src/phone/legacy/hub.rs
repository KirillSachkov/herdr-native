//! The v1 gateway authenticates the visitor by the hash of the access key.
//! Each phone gets a fresh engine connection and the same restricted set
//! of operations as a v2 phone. A reused session ID cannot inherit replies.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, BufReader};
use tokio::sync::mpsc;
use tokio::time::{Instant, interval_at};

pub(super) struct Connector<'a> {
    home: Home,
    name: &'a str,
    route: String,
}

struct Peer {
    tag: Uuid,
    chat: bridge::Chat,
}

impl<'a> Connector<'a> {
    pub(super) fn new(home: Home, name: &'a str, key: &str) -> Self {
        Self {
            home,
            name,
            route: format!("{:x}", Sha256::digest(key.as_bytes())),
        }
    }

    pub(super) async fn serve(
        &self,
        input: impl AsyncRead + Unpin,
        mut out: impl AsyncWrite + Unpin,
    ) -> Result<()> {
        let mut peers = BTreeMap::<String, Peer>::new();
        let (sender, mut replies) = mpsc::channel::<bridge::Output>(8);
        let mut input = BufReader::new(input);
        let mut buf = Vec::new();
        let mut tick = interval_at(Instant::now() + relay::TICK, relay::TICK);
        let mut alive = true;
        relay::send(&mut out, json!({"route": self.route})).await?;
        loop {
            let mut reader = (&mut input).take((relay::LIMIT + 1 - buf.len()) as u64);
            tokio::select! {
                _ = tick.tick() => {
                    ensure!(alive, "missing heartbeat");
                    alive = false;
                    relay::send(&mut out, json!({"ping": true})).await?;
                }
                Some(bridge::Output { tag, data }) = replies.recv() => {
                    let Some((id, _)) = peers.iter().find(|(_, p)| p.tag == tag) else { continue };
                    if let Some(data) = data {
                        relay::send(&mut out, json!({"session": id, "data": data})).await?;
                    } else {
                        relay::send(&mut out, json!({"session": id, "close": true})).await?;
                        peers.retain(|_, p| p.tag != tag);
                    }
                }
                read = reader.read_until(b'\n', &mut buf) => {
                    ensure!(read? > 0 && buf.last() == Some(&b'\n'), "relay closed");
                    let frame: Value = serde_json::from_slice(&buf)?;
                    buf.clear();
                    if frame["pong"] == true {
                        alive = true;
                        continue;
                    }
                    let id = frame["session"].as_str().filter(|s| !s.is_empty() && s.len() <= 64)
                        .context("invalid id")?;
                    if frame["open"] == true {
                        if peers.len() >= 24 || peers.contains_key(id) {
                            relay::send(&mut out, json!({"session": id, "close": 4009})).await?;
                            continue;
                        }
                        let tag = Uuid::new_v4();
                        let chat = bridge::Chat::start(self.home.clone(), self.name.into(), tag, sender.clone(), None);
                        peers.insert(id.to_owned(), Peer { tag, chat });
                    } else if frame["close"] == true {
                        peers.remove(id);
                    } else if let Some(peer) = peers.get(id)
                        && frame["data"].as_str().is_none_or(|s| peer.chat.post(s.into()).is_err())
                    {
                        peers.remove(id);
                        relay::send(&mut out, json!({"session": id, "close": true})).await?;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::tests::Sandbox;
    use tokio::io::{AsyncWriteExt, duplex, split};

    #[tokio::test(start_paused = true)]
    async fn legacy_route_sends_only_a_digest_and_disconnects_on_a_missing_pong() -> Result<()> {
        let root = Sandbox::new();
        let key = "shop".repeat(8);
        let expected = json!({"route": format!("{:x}", Sha256::digest(&key))});
        let (computer, phone) = duplex(1024);
        let (input, output) = split(computer);
        let mut reader = BufReader::new(phone);
        let task = tokio::spawn(async move {
            Connector::new(root.0.clone(), "Shop", &key)
                .serve(input, output)
                .await
        });
        let start = Instant::now();
        let mut frame = String::new();
        reader.read_line(&mut frame).await?;
        assert_eq!(serde_json::from_str::<Value>(&frame)?, expected);
        for at in [20, 40] {
            frame.clear();
            reader.read_line(&mut frame).await?;
            assert_eq!(
                serde_json::from_str::<Value>(&frame)?,
                json!({"ping": true})
            );
            assert_eq!(start.elapsed(), Duration::from_secs(at));
            if at == 20 {
                reader.get_mut().write_all(b"{\"pong\":true}\n").await?;
            }
        }
        assert_eq!(task.await?.unwrap_err().to_string(), "missing heartbeat");
        assert_eq!(start.elapsed(), Duration::from_secs(60));
        Ok(())
    }
}
