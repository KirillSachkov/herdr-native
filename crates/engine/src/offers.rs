//! What an agent offers in a folder: asked of its program apart from any
//! conversation, since skills belong to folders and a new thread has no agent yet.

use crate::aside::Aside;
use agents::{Agent, Begin, Heard, Want};
use anyhow::Result;
use talk::Offers;

/// Blocks until the program has told all of it.
pub fn ask(agent: Agent, folder: &str) -> Result<Offers> {
    // ACP only advertises session options after opening a real session.
    if agent.acp().is_some() {
        return Ok(Offers::default());
    }
    let begin = Begin::New(uuid::Uuid::new_v4().to_string());
    let (program, mut bridge) = agent.begin(&begin, &Default::default(), folder, vec![]);
    let mut aside = Aside::start(program, folder)?;
    let want = Want {
        offers_only: true,
        ..Want::default()
    };
    let mut offers = Offers::default();
    while !bridge.has_offered() {
        for line in bridge.next(&want) {
            aside.say(&line)?;
            bridge.wrote(&line, 0, &mut Heard::default());
        }
        let mut heard = Heard::default();
        bridge.heard(&aside.hear()?, &Default::default(), 0, &mut heard);
        offers = heard.offers.unwrap_or(offers);
    }
    Ok(offers)
}
