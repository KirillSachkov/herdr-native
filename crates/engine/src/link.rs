//! The engine's end of a host.

use crate::Home;
use crate::host::{Frame, NoStart, Spec};
use anyhow::{Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::thread;

/// What is heard from a host.
#[derive(Debug)]
pub enum Word {
    /// It is there, and tells all it kept.
    Open(Link),
    NoStart(NoStart),
    Line {
        n: u64,
        at: u64,
        /// Written to the agent, not said by it.
        out: bool,
        line: Vec<u8>,
    },
    /// Nothing more was kept: what comes now is news.
    Now,
    /// The agent ended.
    Gone {
        n: u64,
        at: u64,
        words: String,
    },
    /// The host itself is not there.
    Lost,
}

#[derive(Debug)]
pub struct Link(UnixStream);

impl Link {
    /// An error is told by the thread that listens.
    fn say(&self, command: &str, rest: &[u8]) {
        let mut line = Vec::with_capacity(command.len() + rest.len() + 2);
        line.extend_from_slice(command.as_bytes());
        line.push(b' ');
        line.extend_from_slice(rest);
        line.push(b'\n');
        let _ = (&self.0).write_all(&line);
    }

    pub fn write(&self, line: &[u8]) {
        self.say("write", line);
    }

    pub fn ack(&self, n: u64) {
        self.say("ack", n.to_string().as_bytes());
    }

    pub fn end(&self) {
        self.say("end", b"");
    }

    /// Ends the agent and wants to hear nothing more of it.
    pub fn dismiss(&self) {
        self.end();
        self.ack(u64::MAX);
    }
}

/// Starts a host with its agent.
pub fn start(home: &Home, id: &str, spec: Spec, tell: impl Fn(Word) + Send + 'static) {
    let (home, id) = (home.clone(), id.to_owned());
    thread::spawn(move || match begin(&home, &id, &spec) {
        Ok((Ok(()), mut host)) => {
            listen(&home, &id, 0, &tell);
            let _ = host.wait();
        }
        Ok((Err(why), mut host)) => {
            let _ = host.wait();
            tell(Word::NoStart(why));
        }
        Err(e) => tell(Word::NoStart(NoStart::Other(format!("{e:#}")))),
    });
}

/// Goes on with a host an engine before this one has started.
pub fn find(home: &Home, id: &str, after: u64, tell: impl Fn(Word) + Send + 'static) {
    let (home, id) = (home.clone(), id.to_owned());
    thread::spawn(move || listen(&home, &id, after, &tell));
}

fn begin(home: &Home, id: &str, spec: &Spec) -> Result<(Result<(), NoStart>, std::process::Child)> {
    let mut host = Command::new(std::env::current_exe()?)
        .args(["host", id])
        .env("HERDR_NATIVE_HOME", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdin = host.stdin.take().context("stdin")?;
    stdin.write_all(&serde_json::to_vec(spec)?)?;
    drop(stdin);
    let mut told = String::new();
    BufReader::new(host.stdout.take().context("stdout")?).read_line(&mut told)?;
    let told: Result<(), NoStart> = serde_json::from_str(&told).context("the host is silent")?;
    Ok((told, host))
}

fn listen(home: &Home, id: &str, after: u64, tell: &impl Fn(Word)) {
    let heard = home.host(id).and_then(|socket| {
        let stream = UnixStream::connect(&socket).inspect_err(|_| {
            // Its host crashed: nobody else will take the name away.
            let _ = std::fs::remove_file(&socket);
        })?;
        let link = Link(stream.try_clone()?);
        link.say("after", after.to_string().as_bytes());
        tell(Word::Open(link));
        let mut stream = BufReader::with_capacity(1 << 16, stream);
        let mut line = vec![];
        while stream.read_until(b'\n', &mut line)? > 0 {
            if line.last() == Some(&b'\n') {
                line.pop();
            }
            match Frame::read(&line) {
                Some(Frame::In { n, at, line }) => tell(Word::Line {
                    n,
                    at,
                    out: false,
                    line: line.to_vec(),
                }),
                Some(Frame::Out { n, at, line }) => tell(Word::Line {
                    n,
                    at,
                    out: true,
                    line: line.to_vec(),
                }),
                Some(Frame::Gone { n, at, words }) => tell(Word::Gone { n, at, words }),
                Some(Frame::Now) => tell(Word::Now),
                None => {}
            }
            line.clear();
        }
        Ok(())
    });
    if let Err(e) = heard {
        eprintln!("host {id}: {e:#}");
    }
    tell(Word::Lost);
}
