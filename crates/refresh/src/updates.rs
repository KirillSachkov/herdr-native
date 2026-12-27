// Adapted from KirillSachkov/herdr-kit@fceaae27b3f0d7435d512a1f23f1cd91d58eeb40
// (src/update.rs, MIT, see licenses/herdr-kit-MIT.txt).
use crate::{
    Build, Change, Channel, Layout, Problem, Result, Settings, State, apply::Install,
    network::Network,
};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub enum Action {
    Tick,
    Check,
    Preferences(Settings),
    Later(Build),
    Skip(Build),
    Cancel(Build),
    Fetch(Build),
    Queue(Build),
    Install(Build),
    Local(Build, PathBuf),
    Restore(Build),
    /// A direct installer invocation, never an action of the running window.
    Bootstrap {
        tag: Option<String>,
        now: bool,
        file: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Checking,
    Fetching,
    Verifying,
    Installing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Available(Build),
    Installed(Build),
    Failed(Build, Problem),
}

#[derive(Clone, Debug)]
pub struct Report {
    pub state: State,
    pub notice: Option<Notice>,
}

impl Layout {
    pub fn run(&self, action: Action, now: u64, phase: impl Fn(Phase)) -> Result<Report> {
        self.perform(&Network::default(), action, now, &phase)
    }

    pub(crate) fn perform(
        &self,
        net: &Network,
        action: Action,
        now: u64,
        phase: &dyn Fn(Phase),
    ) -> Result<Report> {
        let guard = self.lock()?;
        self.perform_locked(&guard, net, action, now, phase)
    }

    pub(crate) fn perform_locked(
        &self,
        _guard: &crate::layout::Guard,
        net: &Network,
        action: Action,
        now: u64,
        phase: &dyn Fn(Phase),
    ) -> Result<Report> {
        let mut state = self.state()?;
        self.recover(&state)?;
        let root = self.updates();
        let install = Install {
            layout: self,
            net,
            now,
            phase,
        };
        let mut notice = None;
        let before = state.clone();
        let background = matches!(action, Action::Tick);
        match action {
            Action::Tick | Action::Check => {
                if !background || state.due(now) {
                    phase(Phase::Checking);
                    let found = net.find(&root, &state.settings.channel, None);
                    match found {
                        Ok(offer) => state.found(offer, now)?,
                        Err(Problem::Download) if background => {}
                        Err(error) => return Err(error),
                    }
                    if let Some(pending) = before.pending.as_ref()
                        && state.pending.is_none()
                    {
                        notice = Some(Notice::Failed(pending.clone(), Problem::Changed));
                    }
                }
                if let Some(build) = state.pending.clone() {
                    match install.apply(&mut state, &build, Change::Installed, None, true) {
                        Ok(()) => notice = Some(Notice::Installed(build)),
                        Err(Problem::Busy(_) | Problem::Preparing | Problem::Window) => {}
                        Err(Problem::Download) if background => {}
                        Err(error) => {
                            state.pending = None;
                            notice = Some(Notice::Failed(build, error));
                        }
                    }
                } else if state.settings.prefetch
                    && state.settings.channel != Channel::Off
                    && let Some(build) = state.offer().cloned()
                    && state.cached.as_ref() != Some(&build)
                    && state.visible(now)
                {
                    phase(Phase::Fetching);
                    match net.cache(&root, &build) {
                        Ok(()) => state.cached = Some(build),
                        Err(_) if background => {}
                        Err(error) => {
                            self.save(&state)?;
                            return Err(error);
                        }
                    }
                }
                if background && notice.is_none() {
                    notice = state.announce(now).map(Notice::Available);
                }
            }
            Action::Preferences(settings) => {
                state.configure(settings)?;
            }
            Action::Later(build) => state.later(&build, now)?,
            Action::Skip(build) => state.skip(&build)?,
            Action::Cancel(build) => state.cancel(&build)?,
            Action::Queue(build) => state.queue(&build)?,
            Action::Fetch(build) => {
                state.confirm(&build)?;
                phase(Phase::Fetching);
                net.cache(&root, &build)?;
                state.cached = Some(build);
            }
            Action::Install(build) => {
                install.apply(&mut state, &build, Change::Installed, None, false)?
            }
            Action::Local(build, file) => {
                install.apply(&mut state, &build, Change::Installed, Some(&file), false)?
            }
            Action::Restore(build) => {
                install.apply(&mut state, &build, Change::Restored, None, true)?
            }
            Action::Bootstrap {
                tag,
                now: force,
                file,
            } => {
                phase(Phase::Checking);
                let channel = if tag.as_ref().is_some_and(|tag| tag.contains('-')) {
                    Channel::Preview
                } else {
                    Channel::Release
                };
                let offer = net.find(&root, &channel, tag.as_deref())?;
                if state.installed.as_ref() != Some(&offer.build) {
                    if tag.is_none()
                        && state
                            .installed
                            .as_ref()
                            .is_some_and(|old| offer.build.older_than(old))
                    {
                        return Err(Problem::Changed);
                    }
                    let build = offer.build.clone();
                    state.configure(Settings {
                        channel,
                        ..state.settings.clone()
                    })?;
                    state.available = Some(offer);
                    install.apply(
                        &mut state,
                        &build,
                        Change::Installed,
                        file.as_deref(),
                        !force,
                    )?;
                }
            }
        }
        // A successful installation already exchanged the state file.
        if before != state && before.installed == state.installed {
            self.save(&state)?;
            if before.settings.channel != state.settings.channel {
                Network::clear(&root);
            }
        }
        Ok(Report { state, notice })
    }
}
