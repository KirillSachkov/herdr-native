use super::*;

fn setup(agent: &str) -> (Rig, View) {
    let rig = Rig::new(agent, USUAL);
    let row = agents::Agent::find(agent).unwrap().acp().unwrap();
    rig.install_acp(
        row.dirs.iter().find_map(|s| s.strip_prefix("~/")).unwrap(),
        row.bin,
    );
    let mut view = rig.view();
    view.begin(&rig, agent);
    (rig, view)
}

#[test]
fn all_fourteen_acp_programs_open_and_answer() {
    assert_eq!(agents::ACP.len(), 14);
    for row in agents::ACP {
        eprintln!("{}", row.id);
        let (rig, mut view) = setup(row.id);
        let info = view.agents(row.id);
        assert!(info.installed);
        assert_eq!(info.acp.unwrap().modes, row.allowed());
        view.send("u1", "hello", false);
        view.answered("hello");
        // The transcript and the sidebar are separate notifications.
        let seen = view.till("session in the sidebar", |s| s.row().session.is_some());
        assert_eq!(seen.row().session.as_deref(), Some("shop"));
        assert_eq!(view.agents(row.id).models.len(), 2);
        if !row.compact.is_empty() {
            view.send("u2", talk::COMPACT, false);
            view.answered(row.compact);
        }
        assert_eq!(
            std::fs::read_to_string(rig.root.join("agent/opens")).unwrap(),
            "session/new\n"
        );
    }
}

#[test]
fn permission_outlives_engine_and_cancel_frees_queue() {
    let (mut rig, mut view) = setup("grok");
    view.send("u1", "ask", false);
    view.till("permission", |s| !s.head.asks.is_empty());
    rig.crash();
    rig.again();
    let mut view = rig.view();
    view.watch();
    view.till("permission again", |s| !s.head.asks.is_empty());
    assert_eq!(view.agents("grok").models.len(), 2);
    view.answer(Answer::Deny(String::new()));
    view.answered("no");
    view.send("u2", "hang", false);
    view.till("running", |s| {
        s.head.status == Status::Working
            && s.said("u2").is_some()
            && s.row().turn == 2
            && s.row().status == Status::Working
    });
    view.stop();
    view.till("stopped", |s| s.head.status == Status::Idle);
    view.send("u3", "next", false);
    view.answered("next");
    assert_eq!(
        std::fs::read_to_string(rig.root.join("agent/words")).unwrap(),
        "ask\nhang\nnext\n"
    );
}

#[test]
fn acp_changed_sandbox_loads_the_same_session() {
    let (rig, mut view) = setup("dsh");
    view.send("u1", "hello", false);
    view.answered("hello");
    view.set(Settings {
        access: Some(Access::Plan),
        model: Some("big".into()),
        ..Settings::default()
    });
    view.send("u2", "again", false);
    view.answered("again");
    assert_eq!(
        std::fs::read_to_string(rig.root.join("agent/opens")).unwrap(),
        "session/new\nsession/load\n"
    );
    assert!(
        std::fs::read_to_string(rig.root.join("agent/settings"))
            .unwrap()
            .contains("big")
    );
}

#[test]
fn newly_installed_agent_appears_without_a_restart() {
    let rig = Rig::new("new-agent", USUAL);
    let mut view = rig.view();
    assert!(!view.agents("kilo").installed);
    rig.install_acp(".kilo/bin", "kilo");
    assert_eq!(view.ask(Request::Agents), None);
    assert!(view.agents("kilo").installed);
    assert!(!rig.root.join("agent/pid").exists());
    assert_eq!(
        view.now()
            .agents
            .iter()
            .map(|a| a.agent.as_str())
            .collect::<Vec<_>>(),
        agents::Agent::ALL.map(|a| a.id())
    );
}
