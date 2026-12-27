//! Shared read marks, following docs/labels.md. A label changed on another
//! screen must not be overwritten by every repaint of this one.
use super::*;
use desk::TerminalAgent;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Reading {
    pub page: Option<String>,
    looked: HashMap<String, u64>,
    pending: HashMap<String, u64>,
}

impl Reading {
    pub fn forget(&mut self, id: &str) {
        self.looked.remove(id);
        self.pending.remove(id);
    }

    /// The highest label in a burst acknowledges our raise even when the
    /// last event in the same burst was a deliberate lower from a phone.
    pub fn received(&mut self, (highest, reset): (HashMap<String, u64>, bool)) {
        self.pending
            .retain(|id, n| !reset && highest.get(id).is_none_or(|s| s < n));
    }

    pub fn apply(&self, id: &str, agent: &mut TerminalAgent) {
        if let Some(&n) = self.pending.get(id) {
            agent.seen = agent.seen.max(Some(n));
            if let Some(turn) = agent.turn {
                agent.unread = agent.seen.is_some_and(|s| s < turn);
            }
        }
    }

    fn raises(
        &mut self,
        visible: &[String],
        agents: &mut HashMap<String, TerminalAgent>,
    ) -> Vec<(String, u64)> {
        self.looked
            .retain(|id, _| visible.contains(id) && agents.contains_key(id));
        let mut writes = Vec::new();
        for id in visible {
            let Some(agent) = agents.get_mut(id) else {
                continue;
            };
            let Some(turn) = agent.turn else { continue };
            if self.looked.get(id) == Some(&turn) {
                continue;
            }
            self.looked.insert(id.clone(), turn);
            if agent.seen.is_some_and(|s| s >= turn) {
                continue;
            }
            self.pending.insert(id.clone(), turn);
            self.apply(id, agent);
            writes.push((id.clone(), turn));
        }
        writes
    }
}

fn label(core: &Core, id: &str, turn: u64) -> anyhow::Result<()> {
    core.call(
        "terminal.label",
        json!({"terminal":id,"labels":{"herdr.seen":turn.to_string()}}),
    )?;
    Ok(())
}

fn lower(core: &Core, agent: &TerminalAgent, turn: u64) -> anyhow::Result<()> {
    let id = &agent.probe.key;
    let row = core.call("terminal.get", json!({"terminal":id}))?;
    anyhow::ensure!(
        turn > 0
            && agent.turn == Some(turn)
            && row["turn"] == turn
            && agents::can_close(&row, agent),
        "{}",
        t("The terminal changed", "Терминал изменился")
    );
    label(core, id, turn - 1)
}

impl Terminals {
    pub(super) fn share_seen(&mut self, cx: &mut Context<Self>) {
        let Some(core) = self.main_core.clone() else {
            return;
        };
        let group = self.reading.page.as_ref().and_then(|k| self.groups.get(k));
        let visible = match group {
            Some(g) if self.zoom.is_some() && self.zoom == self.reading.page => {
                vec![g.active.clone()]
            }
            Some(g) => g.leaves(),
            None => Vec::new(),
        };
        let writes = self.reading.raises(&visible, &mut self.agents);
        if writes.is_empty() {
            return;
        }
        if let Some(page) = &self.reading.page {
            self.sync_group(page, cx);
        }
        for (id, turn) in writes {
            let core = core.clone();
            cx.spawn(async move |owner, cx| {
                let address = id.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { label(&core, &address, turn) })
                    .await;
                if result.is_err() {
                    let _ = owner.update(cx, |p, _| {
                        if p.reading.pending.get(&id) == Some(&turn) {
                            p.reading.forget(&id);
                        }
                    });
                }
            })
            .detach();
        }
    }

    pub(super) fn mark_unread(
        &mut self,
        target: &desk::ReturnConsole,
        turn: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(core) = self.main_core.clone() else {
            return;
        };
        let Some(agent) = self
            .groups
            .get(&target.key)
            .and_then(|g| self.group_agent(g))
        else {
            return;
        };
        if agent.turn != Some(turn) || agent.probe.agent != target.agent || turn == 0 {
            return;
        }
        let Some(model) = self.model.as_ref().and_then(gpui::WeakEntity::upgrade) else {
            return;
        };
        if model.read(cx).unread_target(&target.key).as_ref() != Some(&(target.clone(), turn)) {
            return;
        }
        let id = agent.probe.key.clone();
        let write = cx
            .background_executor()
            .spawn(async move { lower(&core, &agent, turn) });
        cx.spawn(async move |owner, cx| {
            let result = write.await;
            let _ = owner.update(cx, |p, cx| match result {
                Err(e) => model.update(cx, |m, cx| m.say(e.to_string(), cx)),
                Ok(()) => {
                    if p.reading.pending.get(&id) == Some(&turn) {
                        p.reading.pending.remove(&id);
                    }
                }
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hc::with_test_rpc;

    fn row(turn: u64) -> serde_json::Value {
        json!({"address":"t1","state":"live","labels":{"native":"main","herdr.seen":"1"},"turn":turn,"status":"done","foreground":{"argv":["codex"],"pid":4}})
    }

    #[test]
    fn one_write_per_visit_and_turn_even_if_a_phone_marks_it_unread() {
        let mut reading = Reading::default();
        let mut agents = HashMap::from([
            ("t1".into(), agents::activity(&row(2)).unwrap()),
            ("t2".into(), agents::activity(&row(2)).unwrap()),
        ]);
        let visible = ["t1".to_string()];
        assert_eq!(reading.raises(&visible, &mut agents), [("t1".into(), 2)]);
        assert!(!agents["t1"].unread);
        assert!(agents["t2"].unread);
        let mut before_ack = agents::activity(&row(2)).unwrap();
        reading.apply("t1", &mut before_ack);
        assert!(!before_ack.unread);
        reading.received((HashMap::from([("t1".into(), 2)]), false));
        let mut lowered = agents::activity(&row(2)).unwrap();
        reading.apply("t1", &mut lowered);
        agents.insert("t1".into(), lowered);
        assert!(reading.raises(&visible, &mut agents).is_empty());
        assert!(agents["t1"].unread);
        assert!(reading.raises(&[], &mut agents).is_empty());
        assert_eq!(reading.raises(&visible, &mut agents), [("t1".into(), 2)]);
        agents.insert("t1".into(), agents::activity(&row(3)).unwrap());
        assert_eq!(reading.raises(&visible, &mut agents), [("t1".into(), 3)]);
        reading.received((HashMap::new(), true));
        assert!(reading.pending.is_empty());
    }

    #[test]
    fn only_a_current_idle_agent_allows_a_lower_write() {
        let (send, recv) = std::sync::mpsc::channel();
        let mut current = row(3);
        let core = with_test_rpc(move |request| {
            if request["method"] == "terminal.get" {
                let report = current.clone();
                current["turn"] = json!(4);
                return Some(Ok(report));
            }
            send.send(request).unwrap();
            Some(Ok(json!({})))
        });
        let agent = agents::activity(&row(3)).unwrap();
        lower(&core, &agent, 3).unwrap();
        assert!(lower(&core, &agent, 3).is_err());
        let request = recv.try_recv().unwrap();
        assert_eq!(request["method"], "terminal.label");
        assert_eq!(
            request["params"],
            json!({"terminal":"t1","labels":{"herdr.seen":"2"}})
        );
        assert!(recv.try_recv().is_err());
    }
}
