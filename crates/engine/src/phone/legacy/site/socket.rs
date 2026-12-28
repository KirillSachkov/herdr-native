//! A nonblocking WebSocket on the same local runtime as the engine bridge.
//! Tungstenite retains a partial read or write across WouldBlock.
use super::*;
use std::io;
use tokio::sync::mpsc;
use tokio::time::{Instant, interval_at};
use tungstenite::{
    Error, Message,
    protocol::{CloseFrame, Role, WebSocket, WebSocketConfig},
};

const PING: Duration = Duration::from_secs(25);
const LIMIT: usize = 8 * 1024 * 1024;
type Socket = WebSocket<Transport>;
struct Transport(TcpStream);

impl io::Read for Transport {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.try_read(buf)
    }
}
impl io::Write for Transport {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.try_write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

async fn receive(ws: &mut Socket) -> Result<Message> {
    loop {
        match ws.read() {
            Err(Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {
                ws.get_ref().0.readable().await?
            }
            result => return Ok(result?),
        }
    }
}

async fn send(ws: &mut Socket, packet: Option<Message>) -> Result<()> {
    timeout(Duration::from_secs(2), async {
        let mut result = match packet {
            Some(m) => ws.send(m),
            None => ws.flush(),
        };
        loop {
            match result {
                Err(Error::Io(e)) if e.kind() == io::ErrorKind::WouldBlock => {
                    ws.get_ref().0.writable().await?;
                    result = ws.flush();
                }
                result => return Ok(result?),
            }
        }
    })
    .await?
}

async fn close(ws: &mut Socket, code: u16) -> Result<()> {
    send(
        ws,
        Some(Message::Close(Some(CloseFrame {
            code: code.into(),
            reason: "".into(),
        }))),
    )
    .await
}

pub(super) async fn conversation(app: &App, stream: TcpStream) -> Result<()> {
    let config = WebSocketConfig::default()
        .read_buffer_size(8192)
        .max_message_size(Some(128))
        .max_frame_size(Some(128))
        .max_write_buffer_size(4_000_128);
    let mut ws = WebSocket::from_raw_socket(Transport(stream), Role::Server, Some(config));
    let first = timeout(Duration::from_secs(10), receive(&mut ws)).await??;
    if !(first.is_text() || first.is_binary())
        || !constant_time_eq::constant_time_eq(&first.into_data(), app.key.as_bytes())
    {
        return close(&mut ws, 4001).await;
    }
    let Ok(_phone) = app.phones.try_acquire() else {
        return close(&mut ws, 4009).await;
    };
    ws.set_config(|config| {
        config.max_message_size = Some(LIMIT);
        config.max_frame_size = Some(LIMIT);
    });
    let (sender, mut replies) = mpsc::channel(1);
    let chat = bridge::Chat::start(
        app.home.clone(),
        computer_name(None)?.into(),
        Uuid::new_v4(),
        sender,
        None,
    );
    let mut tick = interval_at(Instant::now() + PING, PING);
    let mut alive = true;
    loop {
        tokio::select! {
            _ = tick.tick() => {
                ensure!(alive, "No response from phone");
                alive = false;
                send(&mut ws, Some(Message::Ping(Default::default()))).await?;
            }
            reply = replies.recv() => match reply.and_then(|out| out.data) {
                Some(text) => send(&mut ws, Some(Message::Text(text.into()))).await?,
                None => return close(&mut ws, 4010).await,
            },
            frame = receive(&mut ws) => match frame? {
                Message::Text(text) => chat.post(text.to_string())?,
                Message::Binary(bytes) => chat.post(String::from_utf8(bytes.into())?)?,
                Message::Pong(_) => alive = true,
                Message::Ping(_) => send(&mut ws, None).await?,
                Message::Close(_) => return send(&mut ws, None).await,
                Message::Frame(_) => unreachable!(),
            }
        }
    }
}
