//! A panel can ask for settings for a new thread. Only the panel can start it.
use crate::menu::{self, Do, Line, Lines};
use crate::{Desk, Happened, Model, choices};
use feed::lang::t;
use gpui::Context;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use talk::{Settings, wire::AgentRow};

pub(crate) struct Give {
    ask: Value,
    agent: String,
    changes: BTreeMap<String, Settings>,
    tree: Option<bool>,
}

impl Give {
    pub fn new(row: &Value, desk: &Desk) -> Self {
        Self {
            ask: row["ask"].clone(),
            agent: desk.kept.agent.clone(),
            changes: BTreeMap::new(),
            tree: (row["tree"] == true).then_some(false),
        }
    }

    fn selected<'a>(&self, desk: &'a Desk) -> Option<&'a AgentRow> {
        desk.agent(&self.agent)
            .filter(|a| a.installed)
            .or_else(|| desk.agents.iter().find(|a| a.installed))
    }

    fn settings(&self, desk: &Desk, agent: &str) -> Settings {
        self.changes
            .get(agent)
            .or_else(|| desk.kept.choices.get(agent))
            .cloned()
            .unwrap_or_default()
    }

    pub fn lines(&self, model: &Model, words: &str) -> Lines {
        let desk = &model.desk;
        let Some(agent) = self.selected(desk) else {
            let mut list = vec![Line::Say(
                t("No agent is installed", "Не установлен ни один агент").into(),
            )];
            list.extend(choices::agent_lines(model));
            return list.into();
        };
        let settings = self.settings(desk, &agent.agent);
        let known = Desk::known(agent, settings.model.as_deref());
        let whole = menu::is_whole(model, "give");
        let mut all: Vec<_> = desk
            .agents
            .iter()
            .filter(|a| a.installed)
            .map(|a| {
                Line::pick(
                    a.name.clone(),
                    a.agent == agent.agent,
                    Do::Agent(a.agent.clone()),
                )
                .with(feed::icons::agent_mark(&a.agent))
            })
            .collect();
        all.push(Line::Rule);
        if agent.models.is_empty() {
            all.push(Line::Say(
                t(
                    "The agent chooses the model itself",
                    "Агент выбирает модель сам",
                )
                .into(),
            ));
        }
        choices::models(agent, known, &settings, None, whole, words, &mut all);
        let mut foot = vec![Line::Rule];
        if let Some(tree) = self.tree {
            foot.push(
                Line::pick(
                    t("New worktree", "Новое рабочее дерево"),
                    tree,
                    Do::Separate(!tree),
                )
                .with("worktree"),
            );
        }
        foot.push(Line::pick(
            t("Start thread", "Начать тред"),
            false,
            Do::Give,
        ));
        Lines {
            all,
            foot,
            find: (whole && agent.models.len() > choices::MANY)
                .then(|| t("Find a model", "Найти модель")),
        }
    }

    pub fn choose(&mut self, desk: &Desk, act: Do) {
        let Some(agent) = self.selected(desk) else {
            return;
        };
        let mut settings = self.settings(desk, &agent.agent);
        match act {
            Do::Agent(id) => {
                self.agent = id;
                return;
            }
            Do::Separate(on) => {
                self.tree = self.tree.map(|_| on);
                return;
            }
            Do::Model(id) => {
                settings.model = id;
                if let Some(m) = Desk::known(agent, settings.model.as_deref()) {
                    settings.effort = settings.effort.filter(|e| m.efforts.contains(e));
                    settings.speed = settings
                        .speed
                        .filter(|s| m.speeds.iter().any(|(id, _)| id == s));
                }
            }
            Do::Effort(effort) => settings.effort = effort,
            _ => return,
        }
        self.changes.insert(agent.agent.clone(), settings);
    }

    pub fn submit(&self, model: &mut Model, cx: &mut Context<Model>) {
        let Some(agent) = self.selected(&model.desk).map(|a| a.agent.clone()) else {
            return;
        };
        let settings = self.settings(&model.desk, &agent);
        model.desk.kept.agent = agent.clone();
        if self.changes.contains_key(&agent) {
            model
                .desk
                .kept
                .choices
                .insert(agent.clone(), settings.clone());
        }
        model.save(cx);
        cx.emit(Happened::Given(
            json!({"ask":self.ask,"agent":agent,"model":settings.model,
            "effort":settings.effort,"worktree":self.tree.unwrap_or(false)}),
        ));
    }
}
