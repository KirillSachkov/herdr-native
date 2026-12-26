//! An agent's program asked for something apart from any conversation.

use crate::host::{self, Spec};
use crate::programs;
use agents::Program;
use anyhow::{Context, Result, anyhow, bail};
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// An agent with many plugins takes seconds to start.
const PATIENCE: Duration = Duration::from_secs(20);
/// One that was told to go and stays is ended.
const LEAVES: Duration = Duration::from_secs(2);
/// Of its last complaint.
const WORDS: usize = 300;

/// The program ends with this value, and with it all that it began.
pub struct Aside {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: mpsc::Receiver<Vec<u8>>,
    complaints: Option<thread::JoinHandle<String>>,
    till: Instant,
}

impl Aside {
    pub fn start(program: Program, folder: &str) -> Result<Self> {
        let path = programs::find(&program.name).context("not installed")?;
        let mut child = host::start(&Spec {
            program: path.to_string_lossy().into_owned(),
            args: program.args,
            env: program.env,
            folder: folder.to_owned(),
        })
        .map_err(|e| anyhow!("{e:?}"))?;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        let stderr = child.stderr.take().context("piped")?;
        // A full pipe would stop it.
        let complaints = thread::spawn(move || {
            let mut last = String::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if !line.trim().is_empty() {
                    last = talk::clip(line.trim(), WORDS);
                }
            }
            last
        });
        let (said, lines) = mpsc::channel();
        let mut stdout = BufReader::new(stdout.context("piped")?);
        thread::spawn(move || {
            let mut line = vec![];
            while stdout.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                if said.send(std::mem::take(&mut line)).is_err() {
                    // It may still have something to say on its way out.
                    let _ = std::io::copy(&mut stdout.by_ref(), &mut std::io::sink());
                    return;
                }
            }
        });
        Ok(Self {
            child,
            stdin,
            lines,
            complaints: Some(complaints),
            till: Instant::now() + PATIENCE,
        })
    }

    pub fn say(&mut self, line: &Value) -> Result<()> {
        let written = writeln!(self.stdin.as_mut().context("piped")?, "{line}");
        match written {
            Ok(()) => Ok(()),
            Err(_) => Err(self.ended()),
        }
    }

    pub fn renew(&mut self) {
        self.till = Instant::now() + PATIENCE;
    }

    pub fn more(&self, till: Instant) -> Option<Value> {
        loop {
            let left = till.checked_duration_since(Instant::now())?;
            let next = self.lines.recv_timeout(left).ok()?;
            if let Ok(line) = serde_json::from_slice(&next) {
                return Some(line);
            }
        }
    }

    /// The next line it says that is JSON.
    pub fn hear(&mut self) -> Result<Value> {
        loop {
            let left = self.till.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(line) => {
                    if let Ok(line) = serde_json::from_slice(&line) {
                        return Ok(line);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => bail!("no answer"),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(self.ended()),
            }
        }
    }

    /// Its last words say why it has ended.
    fn ended(&mut self) -> anyhow::Error {
        self.end();
        let words = self.complaints.take().and_then(|c| c.join().ok());
        match words.filter(|w| !w.is_empty()) {
            Some(words) => anyhow!(words),
            None => anyhow!("it ended"),
        }
    }

    fn end(&mut self) {
        self.stdin = None;
        let till = Instant::now() + LEAVES;
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < till {
            thread::sleep(Duration::from_millis(20));
        }
        // It leads a group of its own: whatever it began goes with it.
        unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) };
        let _ = self.child.wait();
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        self.end();
    }
}
