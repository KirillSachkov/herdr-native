//! What is left of the person's plans, asked of the agents' own programs.

use crate::aside::Aside;
use crate::codex_reads::Reads;
use crate::{now, programs};
use agents::Agent;
use anyhow::{Result, anyhow};
use std::thread;
use talk::{Limit, Plan};

/// Blocks until all of them have answered or failed; they are asked beside each
/// other. `old`: what is known so far. One that is not installed has no plan.
pub fn ask(old: Vec<(String, Plan)>, reads: Reads) -> Vec<(String, Plan)> {
    let installed = Agent::PRIMARY
        .into_iter()
        .filter(|a| programs::find(a.id()).is_some());
    let asked: Vec<_> = installed
        .map(|a| {
            let reads = reads.clone();
            (a, thread::spawn(move || one(a, &reads)))
        })
        .collect();
    let told = asked.into_iter().map(|(agent, told)| {
        let told = told.join().unwrap_or_else(|_| Err(anyhow!("it failed")));
        let plan = match told {
            Ok(limits) => Plan {
                limits,
                at: now(),
                error: None,
            },
            // The old numbers stay, with the reason beside them.
            Err(e) => {
                let old = old.iter().find(|o| o.0 == agent.id());
                Plan {
                    error: Some(format!("{e:#}")),
                    ..old.map(|o| o.1.clone()).unwrap_or_default()
                }
            }
        };
        (agent.id().to_owned(), plan)
    });
    told.collect()
}

fn one(agent: Agent, reads: &Reads) -> Result<Vec<Limit>> {
    let asks = agent.asks_limits();
    if agent == Agent::Codex {
        let reply = reads.begin().first(asks)?;
        return agent
            .limits(&reply)
            .ok_or_else(|| anyhow!("unexpected limits reply"))?
            .map_err(|e| anyhow!(e));
    }
    let home = crate::wsl::agent_home().unwrap_or_default();
    let mut aside = Aside::start(asks.program, &home.to_string_lossy())?;
    for line in &asks.lines {
        aside.say(line)?;
    }
    loop {
        if let Some(limits) = agent.limits(&aside.hear()?) {
            return limits.map_err(|e| anyhow!(e));
        }
    }
}
