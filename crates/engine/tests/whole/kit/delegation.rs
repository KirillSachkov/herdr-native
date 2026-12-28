//! Use the same private CLI as a child. Every program is a stand-in.
use super::*;

fn parent(rig: &Rig, access: Access) -> View {
    let mut view = rig.view();
    view.begin(rig, "claude");
    view.set(Settings {
        access: Some(access),
        ..Default::default()
    });
    view
}

#[test]
fn an_agent_cannot_turn_a_plan_only_assignment_into_permission_to_edit() {
    let rig = Rig::new("delegate-plan", USUAL);
    rig.install_acp(".local/bin", "grok");
    let view = parent(&rig, Access::Plan);
    for mode in ["--report", "--handoff"] {
        let reply = run(&rig, CHAT, &["new", mode, "--agent", "grok", "shop"]);
        assert!(reply.unwrap_err().contains("cannot inherit"), "{mode}");
        assert_eq!(view.now().rows.len(), 1);
    }
    assert!(!rig.root.join("agent/words").exists());
    let reply = run(
        &rig,
        CHAT,
        &["new", "--report", "--agent", "codex", "question"],
    )
    .unwrap();
    let child = reply.split_whitespace().next().unwrap();
    let list = view.till("delegation", |s| s.rows.iter().any(|r| r.chat == child));
    assert_eq!(
        list.rows
            .iter()
            .find(|r| r.chat == child)
            .unwrap()
            .settings
            .access,
        Some(Access::Plan)
    );
}

#[test]
fn the_next_task_checks_the_current_permission_of_each_thread() {
    let rig = Rig::new("delegate-next", USUAL);
    let mut view = parent(&rig, Access::Edits);
    let reply = run(&rig, CHAT, &["new", "--report", "question"]).unwrap();
    let child = reply.split_whitespace().next().unwrap();
    let mut other = rig.view();
    other.turn_to(child);
    other.till("question", |s| s.head.status == Status::Blocked);
    view.set(Settings {
        access: Some(Access::Plan),
        ..Default::default()
    });
    let follow = || run(&rig, CHAT, &["send", child, "inspect"]);
    assert!(follow().unwrap_err().contains("broader access"));
    assert!(other.now().head.queue.is_empty());
    other.set(Settings {
        access: Some(Access::Plan),
        ..Default::default()
    });
    assert!(follow().is_ok());
    other.till("accepted in the queue", |s| s.head.queue.len() == 1);
}
