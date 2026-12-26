//! What an agent offers in a folder: asked of its program apart from any
//! conversation, since skills belong to folders and a new thread has no agent yet.

use crate::host::{self, Spec};
use crate::programs;
use agents::{Agent, Begin, Heard, Want};
use anyhow::{Context, Result, anyhow, bail};
use std::io::{BufRead, BufReader, Read, Write};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use talk::Offers;

/// An agent with many plugins takes seconds to start.
const PATIENCE: Duration = Duration::from_secs(20);
/// One that was told to go and stays is ended.
const LEAVES: Duration = Duration::from_secs(2);

/// Blocks until the program has told all of it.
pub fn ask(agent: Agent, folder: &str) -> Result<Offers> {
    let begin = Begin::New(uuid::Uuid::new_v4().to_string());
    let (program, mut bridge) = agent.begin(&begin, &Default::default(), folder, vec![]);
    let path = programs::find(&program.name).context("not installed")?;
    let mut child = host::start(&Spec {
        program: path.to_string_lossy().into_owned(),
        args: program.args,
        env: program.env,
        folder: folder.to_owned(),
    })
    .map_err(|e| anyhow!("{e:?}"))?;
    let (mut stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let mut complaints = child.stderr.take().context("piped")?;
    // Nobody reads them, but a full pipe would stop it.
    thread::spawn(move || std::io::copy(&mut complaints, &mut std::io::sink()));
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
    let want = Want {
        offers_only: true,
        ..Want::default()
    };
    let mut asks = || -> Result<Offers> {
        let (till, mut offers) = (Instant::now() + PATIENCE, Offers::default());
        while !bridge.has_offered() {
            for line in bridge.next(&want) {
                writeln!(stdin.as_mut().context("piped")?, "{line}")?;
                bridge.wrote(&line, 0, &mut Heard::default());
            }
            let left = till.saturating_duration_since(Instant::now());
            let line = match lines.recv_timeout(left) {
                Ok(line) => line,
                Err(mpsc::RecvTimeoutError::Timeout) => bail!("no answer"),
                Err(mpsc::RecvTimeoutError::Disconnected) => bail!("it ended"),
            };
            if let Ok(line) = serde_json::from_slice(&line) {
                let mut heard = Heard::default();
                bridge.heard(&line, &Default::default(), 0, &mut heard);
                offers = heard.offers.unwrap_or(offers);
            }
        }
        Ok(offers)
    };
    let offers = asks();
    drop(stdin);
    let till = Instant::now() + LEAVES;
    while child.try_wait()?.is_none() && Instant::now() < till {
        thread::sleep(Duration::from_millis(20));
    }
    // It leads a group of its own: whatever it began goes with it.
    unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
    child.wait()?;
    offers
}
