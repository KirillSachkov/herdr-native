//! Optional phone access through the user's Herdr Kit v2 relay. The engine
//! owns trust. Only a local window or CLI can change it. The standalone
//! legacy CLI is the only mode that can open a loopback listener.
mod bridge;
pub use bridge::peer::serve as serve_desktop;
mod cipher;
mod computer;
mod legacy;
mod map;
mod pictures;
mod relay;
#[cfg(test)]
mod tests;
mod upload;

use crate::{Home, journal::Journal, now};
use anyhow::{Context, Result, bail, ensure};
use cipher::{Identity, random, route};
use qrcode::{Color, QrCode};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use talk::wire::{Call, News, PhonePalette, Request, VERSION};
use uuid::Uuid;

const TTL: u64 = 600_000;
const FACT: &str = "mobile access v2";

#[derive(Clone, Serialize, Deserialize)]
struct Device {
    id: String,
    name: String,
    public: String,
    created: u64,
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Config {
    host: String,
    origin: String,
    name: String,
    key: Option<String>,
    stdio: bool,
    enabled: bool,
    identity: String,
    devices: Vec<Device>,
    #[serde(skip)]
    offer: Option<Offer>,
    #[serde(skip)]
    palette: Option<PhonePalette>,
}

#[derive(Clone)]
struct Offer {
    id: String,
    code: String,
    expires: u64,
}
impl Offer {
    fn new(at: u64) -> Result<Self> {
        Ok(Self {
            id: Uuid::new_v4().to_string(),
            code: data_encoding::BASE32_NOPAD.encode(&random::<10>()?),
            expires: at + TTL,
        })
    }
    fn route(&self) -> String {
        route("pair", &self.code)
    }
}

#[derive(Clone)]
struct Wait {
    device: Device,
    pin: String,
    offer: String,
}

#[derive(Default, Clone)]
struct Live {
    online: bool,
    registered: Option<String>,
    pending: Option<Wait>,
    connected: BTreeSet<String>,
    failed: bool,
}
impl Config {
    fn current(&self, at: u64) -> Option<&Offer> {
        self.offer
            .as_ref()
            .filter(|o| self.enabled && at < o.expires && o.expires - at <= TTL)
    }
    fn pending<'a>(&self, live: &'a Live, at: u64) -> Option<&'a Wait> {
        let id = &self.current(at)?.id;
        live.pending
            .as_ref()
            .filter(|w| live.online && &w.offer == id && live.registered.as_ref() == Some(id))
    }
    fn configure(&mut self, args: &[String]) -> Result<()> {
        let stdio = args.first().is_some_and(|s| s == "--stdio");
        let args = &args[usize::from(stdio)..];
        ensure!(
            (2..=4).contains(&args.len()),
            "Expected an SSH host and an HTTPS origin"
        );
        let (host, origin) = server(&args[0], &args[1])?;
        let name = computer_name(args.get(2).map(String::as_str))?;
        let key = args.get(3).cloned();
        if let Some(key) = &key {
            ensure!(
                Path::new(key).is_absolute() && Path::new(key).is_file(),
                "Expected an absolute key path"
            );
        }
        ensure!(
            self.devices.is_empty() || self.host == host && self.origin == origin,
            "Revoke paired devices before changing the server"
        );
        if self.identity.is_empty() {
            self.identity = Identity::create()?.saved();
        }
        self.host = host.into();
        self.origin = origin;
        self.stdio = stdio;
        self.name = name.into();
        self.key = key;
        self.enabled = false;
        self.offer = None;
        Ok(())
    }
    fn change(&mut self, live: &Live, op: &str, args: &[String], at: u64) -> Result<()> {
        if op == "configure" {
            return self.configure(args);
        }
        // The first-run form both saves and enables, without a gap where
        // another window could replace the relay. The CLI keeps configure-only.
        if op == "setup" {
            ensure!(self.host.is_empty(), "Mobile access is already configured");
            ensure!(
                args.len() == 3 && args[0] != "--stdio",
                "Expected host, address and name"
            );
            self.configure(args)?;
            self.enabled = true;
            return Ok(());
        }
        ensure!(!self.host.is_empty(), "Set up the phone server first");
        match (op, args) {
            ("on" | "off", []) => {
                self.enabled = op == "on";
                self.offer = None;
            }
            ("pair", []) => {
                ensure!(self.enabled, "Turn on mobile access first");
                self.offer = Some(Offer::new(at)?);
            }
            ("cancel", [id]) if self.offer.as_ref().is_some_and(|o| o.id == *id) => {
                self.offer = None
            }
            ("decline", [id]) => {
                self.pending(live, at)
                    .filter(|w| w.device.id == *id)
                    .context("Pairing request expired")?;
                self.offer = None;
            }
            ("approve", [id]) => {
                let w = self
                    .pending(live, at)
                    .filter(|w| w.device.id == *id)
                    .context("Pairing request expired")?;
                ensure!(
                    !self.devices.iter().any(|d| d.public == w.device.public),
                    "Already approved"
                );
                self.devices.push(w.device.clone());
                self.offer = None;
            }
            ("revoke", [id]) => self.devices.retain(|d| d.id != *id),
            _ => {
                bail!(
                    "Expected configure, status, on, off, pair, show, cancel, decline, approve or revoke"
                )
            }
        }
        Ok(())
    }
    fn status(&self, live: &Live, at: u64, show: bool) -> Result<Value> {
        let active = self.enabled && live.online;
        let devices:Vec<_>=self.devices.iter().map(|d|json!({
            "name": d.name, "id":d.id,"created":d.created,"connected":active && live.connected.contains(&d.id)
        })).collect();
        let offer = self.current(at);
        let pending = self
            .pending(live, at)
            .map(|w| json!({"id":w.device.id,"name":w.device.name,"pin":w.pin}));
        let mut reply = json!({
            "configured":!self.host.is_empty(), "name":self.name,"enabled":self.enabled,"online":active,
            "error": self.enabled && live.failed, "devices":devices,"pending":pending,
            "offer":offer.map(|o|json!({"id":o.id,"expires":o.expires,"ready":active && live.registered.as_ref()==Some(&o.id)}))
        });
        // The local panel copies the base URL only while access is on.
        // Before activation even status and show omit the server address.
        if self.enabled {
            reply["origin"] = json!(self.origin);
        }
        if show
            && pending.is_none()
            && let Some(o) = offer
        {
            let code = QrCode::new(format!("{}/#pair={}", self.origin, o.code))?;
            let rows: Vec<String> = code
                .to_colors()
                .chunks_exact(code.width())
                .map(|r| {
                    r.iter()
                        .map(|c| if *c == Color::Dark { '1' } else { '0' })
                        .collect()
                })
                .collect();
            reply["code"] = json!(o.code);
            reply["rows"] = json!(rows);
        }
        Ok(reply)
    }
}

type Shared = Arc<Mutex<Live>>;
pub(crate) struct Phone {
    config: Config,
    unreadable: bool,
    live: Shared,
    worker: Option<relay::Worker>,
}

impl Drop for Phone {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.shutdown();
        }
    }
}

impl Phone {
    pub fn load(journal: &Journal, home: &Home) -> Self {
        let saved = journal.fact::<Config>(FACT).and_then(|saved| {
            if let Some(config) = &saved {
                Identity::load(&config.identity)?;
                let mut args = vec![
                    config.host.clone(),
                    config.origin.clone(),
                    config.name.clone(),
                ];
                if let Some(key) = &config.key {
                    args.push(key.clone());
                }
                config.clone().configure(&args)?;
            }
            Ok(saved)
        });
        let mut s = Self {
            unreadable: saved.is_err(),
            config: saved.ok().flatten().unwrap_or_default(),
            live: Shared::default(),
            worker: None,
        };
        s.sync(home);
        s
    }
    pub fn theme(&mut self, palette: PhonePalette) {
        if self.config.palette != Some(palette) {
            self.config.palette = Some(palette);
            if let Some(worker) = &self.worker {
                worker.update(&self.config);
            }
            // A desktop probe can time delivery to the engine without
            // pairing a device. Never record colours or connection data.
            #[cfg(debug_assertions)]
            if std::env::var_os("HERDR_NATIVE_PHONE_TEST").is_some_and(|s| s == "1")
                && std::env::var_os("HERDR_NATIVE_DRAWN").is_some_and(|s| s == "1")
                && std::env::var("HC_SESSION").is_ok_and(|s| s.starts_with("test-"))
            {
                let mode = if palette.dark { "dark" } else { "light" };
                eprintln!("native test phone {mode}");
            }
        }
    }
    fn sync(&mut self, home: &Home) {
        if !self.config.enabled {
            self.worker = None;
            self.live = Shared::default();
        } else if let Some(worker) = &self.worker {
            worker.update(&self.config);
        } else {
            self.worker = Some(relay::Worker::new(
                home.clone(),
                self.config.clone(),
                self.live.clone(),
            ));
        }
    }
    pub fn call(&mut self, journal: &Journal, home: &Home, args: &[String]) -> Result<Value> {
        ensure!(!self.unreadable, "Cannot read mobile settings");
        let (op, rest) = args
            .split_first()
            .map_or(("status", &[][..]), |(op, rest)| (op.as_str(), rest));
        let at = now();
        if !matches!(op, "show" | "status") {
            let mut next = self.config.clone();
            {
                let live = self.live.lock().unwrap();
                next.change(&live, op, rest, at)?;
                if !matches!(op, "pair" | "cancel" | "decline") {
                    journal.learn(FACT, &next)?;
                }
            }
            self.config = next;
            self.sync(home);
        }
        let live = self.live.lock().unwrap().clone();
        self.config
            .status(&live, now(), matches!(op, "pair" | "show"))
    }
}

fn server<'a>(host: &'a str, address: &str) -> Result<(&'a str, String)> {
    let host = host.trim();
    ensure!(
        !host.is_empty()
            && host.len() <= 255
            && !host.starts_with('-')
            && host
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-@".contains(&c)),
        "Invalid SSH host"
    );
    let address = address.trim().trim_end_matches('/').to_ascii_lowercase();
    let url = url::Url::parse(&address).context("Expected an HTTPS origin")?;
    let origin = url.origin().ascii_serialization();
    ensure!(
        url.scheme() == "https"
            && url.host_str().is_some()
            && (address == origin || address == format!("{origin}:443")),
        "Expected an HTTPS origin"
    );
    Ok((host, origin))
}

fn computer_name(name: Option<&str>) -> Result<&str> {
    let name = name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Herdr Native");
    ensure!(
        name.chars().count() <= 48 && !name.chars().any(char::is_control),
        "Invalid computer name"
    );
    Ok(name)
}

pub fn cli(args: &[&str]) -> Result<()> {
    if matches!(args, ["--help" | "help"]) {
        println!("{}", computer::USAGE);
        return Ok(());
    }
    if let ["legacy", rest @ ..] = args {
        let args = computer::arguments(rest, true)?;
        return legacy::cli(&args.iter().map(String::as_str).collect::<Vec<_>>());
    }
    let args = computer::arguments(args, false)?;
    let home = Home::find()?;
    let mut socket = client::connect(home.engine()?).context("Start Herdr Native first")?;
    let timeout = Some(Duration::from_secs(5));
    socket.set_read_timeout(timeout)?;
    socket.set_write_timeout(timeout)?;
    let call = Call {
        id: 1,
        request: Request::Phone {
            version: VERSION,
            tag: 1,
            args,
        },
    };
    writeln!(socket, "{}", serde_json::to_string(&call)?)?;
    let mut line = String::new();
    BufReader::new(socket).read_line(&mut line)?;
    match serde_json::from_str::<News>(&line)? {
        News::Phone {
            result: Ok(status), ..
        } => println!("{status}"),
        News::Phone {
            result: Err(reason),
            ..
        } => bail!("{reason}"),
        _ => bail!("Unexpected mobile reply"),
    }
    Ok(())
}
