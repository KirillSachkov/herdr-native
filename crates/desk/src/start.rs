//! What is done before the person asks for it, or while they look: the agent of
//! the next thread starts, the output of a job is read again and again.

use crate::composer::Composer;
use crate::model::Model;
use gpui::Context;
use std::time::Duration;
use talk::wire::Request;

/// The person goes on writing: what they choose may change with the first letters.
const PAUSE: Duration = Duration::from_millis(250);
const ACP_PAUSE: Duration = Duration::from_millis(400);
/// Between two looks at what a job has printed.
const LOOK: Duration = Duration::from_millis(1_500);

impl Model {
    /// The agent of the next new thread starts while its first message is written.
    pub(crate) fn start_ahead(&mut self, cx: &mut Context<Self>) {
        if self.desk.page.chat().is_some()
            || self.desk.draft().is_empty()
            || self.places.new
            || self.places.starting()
        {
            self.starts = None;
            return;
        }
        let Some(row) = self.desk.agent_here().filter(|row| row.installed) else {
            self.starts = None;
            return;
        };
        if self
            .starts
            .as_ref()
            .is_some_and(|(agent, _)| agent == &row.agent)
        {
            return;
        }
        let delay = if row.acp.is_some() { ACP_PAUSE } else { PAUSE };
        self.starts = Some((
            row.agent.clone(),
            cx.spawn(async move |model, cx| {
                cx.background_executor().timer(delay).await;
                let _ = model.update(cx, |model, _| {
                    model.starts = None;
                    if let Some(ahead) = model.desk.ahead(|| uuid::Uuid::new_v4().to_string()) {
                        model.ask(ahead);
                    }
                });
            }),
        ));
    }
}

impl Composer {
    /// Shows the end of what a job prints, or no longer.
    pub(crate) fn watch_job(&mut self, job: Option<String>, cx: &mut Context<Self>) {
        self.job = job.clone();
        self.watches = job.map(|job| {
            cx.spawn(async move |composer, cx| {
                loop {
                    let goes_on = composer.update(cx, |composer, cx| {
                        let model = composer.model.read(cx);
                        let jobs = model.here().map(|o| &o.head.jobs);
                        let goes_on = jobs.is_some_and(|all| all.iter().any(|j| j.id == job));
                        if let Some(chat) = model.desk.page.chat().filter(|_| goes_on) {
                            let (chat, job) = (chat.to_owned(), job.clone());
                            model.ask(Request::Job { chat, job });
                        }
                        goes_on
                    });
                    if !matches!(goes_on, Ok(true)) {
                        return;
                    }
                    cx.background_executor().timer(LOOK).await;
                }
            })
        });
        cx.notify();
    }
}
