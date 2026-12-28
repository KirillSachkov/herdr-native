//! Single outgoing SSH tunnel multiplexing independent phone sessions.
//! Frame names and close codes follow Herdr Kit mobile v2 (d0c9d8e).
use super::cipher::{Hello, Session};
use super::*;
use std::collections::BTreeMap;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, interval, sleep, timeout};

pub(super) const LIMIT: usize = 16 * 1024 * 1024;
pub(super) const TICK: Duration = Duration::from_secs(20);
const BAD: u16 = 4001;
const REVOKED: u16 = 4003;
const BUSY: u16 = 4009;
const LOST: u16 = 4010;

pub(super) struct Worker {
    config: watch::Sender<Config>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Worker {
    pub fn new(home: Home, initial: Config, live: Shared) -> Self {
        let tunnel = ssh(&initial);
        Self::start(home, initial, live, tunnel)
    }

    fn start(
        home: Home,
        initial: Config,
        live: Shared,
        mut tunnel: tokio::process::Command,
    ) -> Self {
        let (config, mut rx) = watch::channel(initial);
        let state = live.clone();
        let launch = std::thread::Builder::new()
            .name("phone relay".into())
            .spawn(move || {
                if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    runtime.block_on(async {
                        let mut wait = 1;
                        while rx.has_changed().is_ok() {
                            let started = Instant::now();
                            let _ = connect(&home, &mut rx, &live, &mut tunnel).await;
                            *live.lock().unwrap() = Live {
                                failed: true,
                                ..Live::default()
                            };
                            wait = if started.elapsed() > Duration::from_secs(30) {
                                1
                            } else {
                                (wait * 2).min(30)
                            };
                            tokio::select! {
                                _=sleep(Duration::from_secs(wait))=>{},
                                changed=rx.changed()=>if changed.is_err(){break;}
                            }
                        }
                    });
                } else {
                    live.lock().unwrap().failed = true;
                }
            });
        if launch.is_err() {
            state.lock().unwrap().failed = true;
        }
        Self {
            config,
            thread: launch.ok(),
        }
    }

    /// A process that is about to exit must let the tunnel close and reap
    /// its child. A detached worker would die with its runtime.
    pub fn shutdown(self) {
        drop(self.config);
        if let Some(thread) = self.thread {
            let _ = thread.join();
        }
    }
    pub fn update(&self, s: &Config) {
        self.config.send_replace(s.clone());
    }
}

pub(super) fn ssh_command() -> tokio::process::Command {
    #[cfg(windows)]
    let mut ssh = {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        let exe = std::path::Path::new(&root).join("System32/OpenSSH/ssh.exe");
        let mut ssh = tokio::process::Command::new(exe);
        client::background(ssh.as_std_mut());
        ssh
    };
    #[cfg(unix)]
    let mut ssh = tokio::process::Command::new("/usr/bin/ssh");
    ssh.args([
        "-T",
        "-oStrictHostKeyChecking=yes",
        "-oBatchMode=yes",
        "-oConnectTimeout=12",
        "-oForwardAgent=no",
        "-oServerAliveInterval=20",
        "-oServerAliveCountMax=3",
        "-oControlMaster=no",
        "-oControlPath=none",
    ]);
    ssh
}

// Changing a relay or key always disables access and ends its worker.
fn ssh(c: &Config) -> tokio::process::Command {
    let mut ssh = ssh_command();
    if let Some(key) = &c.key {
        ssh.args(["-oIdentitiesOnly=yes", "-oIdentityAgent=none", "-i", key]);
    }
    if c.stdio {
        ssh.args(["-oClearAllForwardings=yes", &c.host, "herdr-kit-phone"]);
    } else {
        ssh.args(["-W", "127.0.0.1:18740", &c.host]);
    }
    ssh
}

async fn connect(
    home: &Home,
    config: &mut watch::Receiver<Config>,
    live: &Shared,
    tunnel: &mut tokio::process::Command,
) -> Result<()> {
    let mut child = tunnel
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()?;
    let result = serve(
        home,
        config,
        live,
        child.stdout.take().unwrap(),
        child.stdin.take().unwrap(),
    )
    .await;
    let _ = child.kill().await;
    result
}

struct Peer {
    tag: Uuid,
    hello: Hello,
    invitation: Option<String>,
    deadline: Instant,
    keys: Option<Session>,
    waiting: Option<Wait>,
    palette: Option<PhonePalette>,
    active: Option<(String, bridge::Chat)>,
}

struct Link<'a> {
    home: &'a Home,
    config: Config,
    identity: Identity,
    host: String,
    sent: Option<String>,
    registered: bool,
    registration_at: Instant,
    peers: BTreeMap<String, Peer>,
    sender: mpsc::Sender<bridge::Output>,
}

impl Link<'_> {
    fn offer(&self) -> Option<&Offer> {
        self.config.current(now())
    }
    fn registration(&mut self) -> Value {
        self.sent = self.offer().map(Offer::route);
        self.registered = false;
        self.registration_at = Instant::now();
        json!({"v":2,"route":self.host,"offer":self.sent})
    }
    fn publish(&self, live: &Shared) {
        let mut status = Live {
            online: self.registered,
            ..Live::default()
        };
        if self.registered {
            status.registered = self.offer().map(|o| o.id.clone());
        }
        for peer in self.peers.values() {
            if let Some((id, _)) = &peer.active {
                status.connected.insert(id.clone());
            }
            if let Some(w) = &peer.waiting {
                status.pending = Some(w.clone());
            }
        }
        *live.lock().unwrap() = status;
    }
    fn open(&mut self, id: &str, selected: &str) -> Result<Value> {
        ensure!(self.registered, "not registered");
        if self.peers.contains_key(id) || self.peers.len() >= 24 {
            return Ok(json!({"session":id,"close":BUSY}));
        }
        let invitation = if selected == self.host {
            None
        } else {
            Some(
                self.offer()
                    .filter(|o| o.route() == selected)
                    .context("expired invitation")?
                    .id
                    .clone(),
            )
        };
        let hello = self.identity.hello()?;
        let data = serde_json::to_string(&hello)?;
        self.peers.insert(
            id.to_owned(),
            Peer {
                tag: Uuid::new_v4(),
                hello,
                invitation,
                deadline: Instant::now() + Duration::from_secs(12),
                keys: None,
                waiting: None,
                palette: None,
                active: None,
            },
        );
        Ok(json!({"session":id,"data":data}))
    }
    fn close(&mut self, id: &str, reason: u16) -> Value {
        self.peers.remove(id);
        json!({"session":id,"close":reason})
    }
    fn start(&mut self, id: &str, device: String) -> Result<Value> {
        let peer = self.peers.get_mut(id).context("no peer")?;
        peer.waiting = None;
        let chat = bridge::Chat::start(
            self.home.clone(),
            self.config.name.clone(),
            peer.tag,
            self.sender.clone(),
            self.config.palette.map(|p| p.russian),
        );
        peer.active = Some((device, chat));
        peer.send(id, r#"{"ready":true}"#)
    }
    fn incoming(&mut self, id: &str, data: &str) -> Result<Option<Value>> {
        let waiting = self.peers.values().any(|p| p.waiting.is_some());
        let peer = self.peers.get_mut(id).context("unknown session")?;
        if let Some((_, chat)) = &peer.active {
            let text = peer.keys.as_mut().context("missing session")?.open(data)?;
            chat.post(text)?;
            return Ok(None);
        }
        ensure!(
            peer.waiting.is_none() && data.len() <= 2048 && peer.deadline > Instant::now(),
            "unexpected greeting"
        );
        let body: Value = serde_json::from_str(data)?;
        let phone: Hello = serde_json::from_value(body.clone())?;
        let offer = match &peer.invitation {
            Some(expected) => Some(
                self.config
                    .current(now())
                    .filter(|o| o.id == *expected)
                    .context("expired")?,
            ),
            None => None,
        };
        let mut keys = self.identity.connect(
            &peer.hello,
            &phone,
            &self.config.origin,
            offer.map_or("", |o| o.code.as_str()),
        )?;
        let proof: Value =
            serde_json::from_str(&keys.open(body["proof"].as_str().context("missing proof")?)?)?;
        let known = self.config.devices.iter().find(|d| d.public == phone.key);
        let pin = keys.pin.clone();
        peer.keys = Some(keys);
        if let Some(o) = offer {
            ensure!(known.is_none(), "already paired");
            if waiting {
                return Ok(Some(self.close(id, BUSY)));
            }
            let name = proof["name"]
                .as_str()
                .filter(|s| matches!(*s, "Android" | "iPhone" | "iPad"))
                .unwrap_or("Browser");
            peer.waiting = Some(Wait {
                device: Device {
                    id: Uuid::new_v4().to_string(),
                    name: name.into(),
                    created: now(),
                    public: phone.key,
                },
                pin,
                offer: o.id.clone(),
            });
            return Ok(Some(peer.send(id, r#"{"waiting":true}"#)?));
        }
        let Some(device) = known else {
            return Ok(Some(self.close(id, REVOKED)));
        };
        Ok(Some(self.start(id, device.id.clone())?))
    }
    fn refresh(&mut self) -> Vec<Value> {
        let mut frames = vec![];
        if self.offer().map(Offer::route) != self.sent {
            frames.push(self.registration());
        }
        let mut close = vec![];
        let mut start = vec![];
        for (id, peer) in &self.peers {
            if let Some((device, _)) = &peer.active {
                if !self.config.devices.iter().any(|d| d.id == *device) {
                    close.push((id.clone(), REVOKED));
                }
            } else if let Some(w) = &peer.waiting
                && self
                    .config
                    .devices
                    .iter()
                    .any(|d| d.id == w.device.id && d.public == w.device.public)
            {
                start.push((id.clone(), w.device.id.clone()));
            } else if peer
                .invitation
                .as_ref()
                .is_some_and(|id| self.offer().is_none_or(|o| o.id != *id))
                || peer.waiting.is_none() && peer.deadline <= Instant::now()
            {
                close.push((id.clone(), BAD));
            }
        }
        for (id, code) in close {
            frames.push(self.close(&id, code));
        }
        for (id, device) in start {
            frames.push(
                self.start(&id, device)
                    .unwrap_or_else(|_| self.close(&id, LOST)),
            );
        }
        if let Some(palette) = self.config.palette {
            let mut encoded = None;
            for (id, peer) in &mut self.peers {
                if let Some((_, chat)) = &peer.active
                    && peer.palette != Some(palette)
                {
                    chat.language(palette.russian);
                    let text=encoded.get_or_insert_with(||{
                        let colors:BTreeMap<_,_>=PhonePalette::NAMES.into_iter().zip(palette.colors.map(|c|format!("#{c:08x}"))).collect();
                        json!([{"ev":"desktop.theme","data":{"base":if palette.dark {"graphite"}else{"paper"},"colors":colors}}]).to_string()
                    });
                    if let Ok(frame) = peer.send(id, text) {
                        frames.push(frame);
                        peer.palette = Some(palette);
                    }
                }
            }
        }
        frames
    }
}
impl Peer {
    fn send(&mut self, id: &str, text: &str) -> Result<Value> {
        let data = self.keys.as_mut().context("missing session")?.seal(text)?;
        Ok(json!({"session":id,"data":data}))
    }
}

pub(super) async fn send(out: &mut (impl AsyncWrite + Unpin), packet: Value) -> Result<()> {
    let mut bytes = serde_json::to_vec(&packet)?;
    ensure!(bytes.len() <= LIMIT, "oversize packet");
    bytes.push(b'\n');
    timeout(Duration::from_secs(2), out.write_all(&bytes)).await??;
    Ok(())
}

pub(super) async fn serve(
    home: &Home,
    config: &mut watch::Receiver<Config>,
    live: &Shared,
    input: impl AsyncRead + Unpin,
    mut out: impl AsyncWrite + Unpin,
) -> Result<()> {
    struct Reset<'a>(&'a Shared);
    impl Drop for Reset<'_> {
        fn drop(&mut self) {
            *self.0.lock().unwrap() = Live::default();
        }
    }
    let _reset = Reset(live);
    let c = config.borrow_and_update().clone();
    let identity = Identity::load(&c.identity)?;
    let host = route("host", &identity.public());
    let (sender, mut replies) = mpsc::channel(8);
    let mut link = Link {
        home,
        config: c,
        identity,
        host,
        sent: None,
        registered: false,
        registration_at: Instant::now(),
        peers: BTreeMap::new(),
        sender,
    };
    send(&mut out, link.registration()).await?;
    let mut tick = interval(Duration::from_secs(1));
    let mut last = Instant::now();
    let mut alive = true;
    let mut input = BufReader::new(input);
    let mut buf = Vec::new();
    loop {
        let mut reader = (&mut input).take((LIMIT + 1 - buf.len()) as u64);
        tokio::select! {
            biased;
            changed=config.changed()=>{
                changed?;
                link.config=config.borrow_and_update().clone();
                for packet in link.refresh(){send(&mut out,packet).await?;}
            }
            _=tick.tick()=>{
                for packet in link.refresh(){send(&mut out,packet).await?;}
                ensure!(link.registered || link.registration_at.elapsed()<TICK,"missing registration");
                if last.elapsed()>=TICK {
                    ensure!(alive,"missing heartbeat");
                    send(&mut out,json!({"ping":true})).await?;
                    last=Instant::now();
                    alive=false;
                }
            }
            Some(bridge::Output{tag,data})=replies.recv()=>{
                let Some((id,p))=link.peers.iter_mut().find(|(_,p)|p.tag==tag) else{continue};
                let id=id.clone();
                let packet=data.and_then(|s|p.send(&id,&s).ok()).unwrap_or_else(||link.close(&id,LOST));
                let closed=packet.get("close").is_some();
                send(&mut out,packet).await?;
                if !closed {continue;}
            }
            read=reader.read_until(b'\n',&mut buf)=>{
                ensure!(read?>0 && buf.last()==Some(&b'\n'),"relay closed");
                let frame:Value=serde_json::from_slice(&buf)?;
                buf.clear();
                if frame["pong"]==true {alive=true;continue;}
                if frame["registered"]==true {
                    if frame["offer"]==json!(link.sent) {link.registered=true;}
                }else{
                    let id=frame["session"].as_str().filter(|s|!s.is_empty() && s.len()<=64).context("invalid id")?;
                    let reply=if frame["open"]==true {
                        link.open(id,frame["route"].as_str().unwrap_or_default()).map(Some)
                    }else if !frame["close"].is_null() {
                        link.peers.remove(id);
                        Ok(None)
                    }else if link.peers.contains_key(id){
                        link.incoming(id,frame["data"].as_str().unwrap_or_default())
                    }else{continue;};
                    match reply{
                        Ok(Some(packet))=>send(&mut out,packet).await?,
                        Ok(None)=>{},
                        Err(_)=>send(&mut out,link.close(id,BAD)).await?,
                    }
                }
            }
        }
        link.publish(live);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::tests::Sandbox;

    #[test]
    fn phone_ssh_is_noninteractive_and_selects_only_the_configured_tunnel() {
        let home = Sandbox::new();
        let key = home.0.path().join("test key");
        std::fs::write(&key, "test").unwrap();
        let mut c = Config::default();
        c.configure(&[
            "shop".into(),
            "https://shop.example".into(),
            "Shop".into(),
            key.to_string_lossy().into(),
        ])
        .unwrap();
        let args = |c: &Config| {
            let cmd = ssh(c);
            let cmd = cmd.as_std();
            #[cfg(windows)]
            assert!(std::path::Path::new(cmd.get_program()).ends_with("System32/OpenSSH/ssh.exe"));
            #[cfg(unix)]
            assert_eq!(cmd.get_program(), "/usr/bin/ssh");
            cmd.get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        let direct = args(&c);
        for flag in [
            "-oBatchMode=yes",
            "-oStrictHostKeyChecking=yes",
            "-oForwardAgent=no",
            "-oIdentityAgent=none",
            "-oIdentitiesOnly=yes",
        ] {
            assert!(direct.iter().any(|a| a == flag));
        }
        assert!(direct.ends_with(&[
            "-i".into(),
            key.to_string_lossy().into(),
            "-W".into(),
            "127.0.0.1:18740".into(),
            "shop".into()
        ]));
        c.stdio = true;
        let stdio = args(&c);
        assert!(stdio.ends_with(&[
            "-oClearAllForwardings=yes".into(),
            "shop".into(),
            "herdr-kit-phone".into()
        ]));
        assert!(!stdio.iter().any(|a| a == "-W"));
    }

    #[test]
    #[cfg(unix)]
    fn phone_worker_restarts_a_lost_tunnel_and_stops_with_its_owner() {
        let home = Sandbox::new();
        let mut c = Config::default();
        let live = Shared::default();
        c.change(
            &Live::default(),
            "setup",
            &["shop".into(), "https://shop.example".into(), "Shop".into()],
            now(),
        )
        .unwrap();
        let mut fake = tokio::process::Command::new("/bin/sh");
        fake.current_dir(home.0.path()).args([
            "-c",
            r#"
            read -r registration || exit 1
            if ! test -f dropped; then
                : >dropped
                exit 0
            fi
            echo $$ >child
            echo '{"registered":true,"offer":null}'
            while read -r line; do :; done
        "#,
        ]);
        let worker = Worker::start(home.0.clone(), c, live.clone(), fake);
        let wait = |check: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(8);
            while !check() {
                assert!(Instant::now() < deadline, "tunnel did not change state");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        wait(&|| live.lock().unwrap().online);
        assert!(home.0.path().join("dropped").exists());
        let pid: i32 = std::fs::read_to_string(home.0.path().join("child"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(pid > 0);
        worker.shutdown();
        // Signal zero tests membership without signalling a process.
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
        assert!(!live.lock().unwrap().online);
    }
}
