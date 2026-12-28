//! Opt-in preview of a locally installed companion. Resolve its fixed set
//! of resources before listening. Never map a URL to a filesystem path.
use super::*;
use std::collections::BTreeMap;
use std::io::Read;
use std::net::Ipv4Addr;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio::time::timeout;
use tungstenite::handshake::{
    machine::TryParse,
    server::{self, Request},
};

mod socket;

struct App {
    home: Home,
    assets: BTreeMap<String, Vec<u8>>,
    origin: String,
    key: String,
    phones: Semaphore,
}

pub(super) struct Site {
    listener: TcpListener,
    app: Arc<App>,
}

fn read(root: &Path, name: &str) -> Result<Vec<u8>> {
    let path = root
        .join(name)
        .canonicalize()
        .with_context(|| format!("Missing companion asset {name}"))?;
    ensure!(path.starts_with(root), "Unexpected asset path");
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
        };
        let file = std::fs::File::options()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?;
        ensure!(
            file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Unexpected companion link"
        );
        file
    };
    #[cfg(unix)]
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    ensure!(file.metadata()?.is_file(), "Expected a companion file");
    let mut bytes = vec![];
    file.take(2_000_001).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 2_000_000, "Companion file too large");
    Ok(bytes)
}

fn shell_worker(bytes: Vec<u8>) -> Vec<u8> {
    // KirillSachkov/herdr-kit@98207c2e2170d1381e7454fcb961d9475448f9ed
    // (mobile/sw.js, MIT) removes only the preceding version.
    // CacheStorage.match searches oldest first, including unrelated entries.
    // Keep the companion's choice of cache, assets and update policy.
    if let Ok(script) = std::str::from_utf8(&bytes)
        && script.starts_with("const cache = \"kit-shell-v")
        && script.contains("caches.open(cache)")
        && script.contains("catch(() => caches.match(e.request))")
    {
        return script
            .replace(
                "catch(() => caches.match(e.request))",
                "catch(() => caches.match(e.request, {cacheName: cache}))",
            )
            .into_bytes();
    }
    bytes
}

fn assets(folder: &Path) -> Result<BTreeMap<String, Vec<u8>>> {
    let mobile = folder.canonicalize()?;
    let kit = mobile
        .parent()
        .context("Expected Kit mobile folder")?
        .join("herdr/mods/kit");
    let mut files = BTreeMap::new();
    for file in [
        "index.html",
        "app.js",
        "gallery.js",
        "zoom.js",
        "scanner.js",
        "pair.js",
        "secure.js",
        "steps.js",
        "timeline.js",
        "feed.js",
        "markdown.js",
        "limits.js",
        "style.css",
        "sw.js",
        "app.webmanifest",
        "192.png",
        "512.png",
    ] {
        let mut bytes = read(&mobile, file)?;
        if file == "style.css" {
            // Only the served copy gets these fixes for older companions.
            bytes.extend_from_slice(include_bytes!("touch.css"));
        } else if file == "sw.js" {
            bytes = shell_worker(bytes);
        }
        files.insert(format!("/{file}"), bytes);
    }
    for file in [
        "access.js",
        "choice.js",
        "model.js",
        "lang.js",
        "ru.js",
        "locale.js",
    ] {
        files.insert(format!("/{file}"), read(&kit, file)?);
    }
    files.insert(
        "/markdown-it.js".into(),
        read(&mobile, "node_modules/markdown-it/dist/markdown-it.min.js")?,
    );
    let mut qr = b"/*! jsQR\n".to_vec();
    qr.extend(read(&mobile, "node_modules/jsqr/LICENSE")?);
    qr.extend_from_slice(b"\n*/\n");
    qr.extend(read(&mobile, "node_modules/jsqr/dist/jsQR.js")?);
    files.insert("/jsqr.js".into(), qr);
    Ok(files)
}

impl Site {
    pub(super) async fn open(
        home: Home,
        mobile: &Path,
        port: u16,
        origin: Option<String>,
    ) -> Result<Self> {
        let assets = assets(mobile)?;
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let port = listener.local_addr()?.port();
        let origin = origin.unwrap_or_else(|| format!("http://localhost:{port}"));
        let key = access::temporary(&origin)?;
        let app = Arc::new(App {
            home,
            assets,
            origin,
            key,
            phones: Semaphore::new(24),
        });
        Ok(Self { listener, app })
    }

    pub(super) async fn serve(self) -> Result<()> {
        let slots = Arc::new(Semaphore::new(48));
        loop {
            let slot = slots.clone().acquire_owned().await?;
            let (mut stream, _) = self.listener.accept().await?;
            let app = self.app.clone();
            tokio::spawn(async move {
                let _slot = slot;
                if let Ok(Ok(true)) =
                    timeout(Duration::from_secs(5), app.handshake(&mut stream)).await
                {
                    let _ = socket::conversation(&app, stream).await;
                }
            });
        }
    }
}

async fn request(stream: &mut TcpStream) -> Result<Request> {
    let mut buf = vec![0; 16384];
    let mut len = 0;
    loop {
        let n = stream.read(&mut buf[len..]).await?;
        ensure!(n > 0, "Invalid HTTP request");
        len += n;
        if let Some((end, request)) = Request::try_parse(&buf[..len])? {
            ensure!(end == len, "Unexpected bytes after request");
            return Ok(request);
        }
    }
}

impl App {
    async fn handshake(&self, stream: &mut TcpStream) -> Result<bool> {
        let req = request(stream).await?;
        let header = |name, expected: &str| {
            let mut values = req.headers().get_all(name).iter();
            values.next().is_some_and(|v| v == expected) && values.next().is_none()
        };
        let host = self.origin.split_once("://").unwrap().1;
        if header("host", host) {
            let path = req.uri().to_string();
            if req.headers().contains_key("upgrade") {
                if path == "/socket" && header("origin", &self.origin) {
                    let mut upgrade = vec![];
                    server::write_response(&mut upgrade, &server::create_response(&req)?)?;
                    stream.write_all(&upgrade).await?;
                    return Ok(true);
                }
            } else {
                let path = if path == "/" {
                    "/index.html"
                } else {
                    path.as_str()
                };
                if let Some(content) = self.assets.get(path) {
                    let kind = match path.rsplit('.').next() {
                        Some("html") => "text/html",
                        Some("css") => "text/css",
                        Some("png") => "image/png",
                        Some("webmanifest") => "application/manifest+json",
                        _ => "text/javascript",
                    };
                    let socket = self.origin.replacen("http", "ws", 1);
                    let size = content.len();
                    let headers = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n\
                        Cache-Control: no-cache\r\nX-Content-Type-Options: nosniff\r\n\
                        Referrer-Policy: no-referrer\r\nContent-Length: {size}\r\nConnection: close\r\n\
                        Content-Security-Policy: default-src 'self'; img-src 'self' blob:; \
                        connect-src 'self' {socket}; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n\r\n"
                    );
                    stream.write_all(headers.as_bytes()).await?;
                    stream.write_all(content).await?;
                    return Ok(false);
                }
            }
        }
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .await?;
        Ok(false)
    }
}
