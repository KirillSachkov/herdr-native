# Warp

Research page on [warpdotdev/warp](https://github.com/warpdotdev/warp), checked on 25.12.2026 at commit `b17ced7`. **AGPL-3.0: ideas only.** The exception is its UI framework, crates `warpui` and `warpui_core`, under MIT ([README:52](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/README.md?plain=1#L52-L56)). Rust, own GPU framework. Not run; the code was read in part.

A terminal that turned to agents. 66.4k stars, 22,121 Homebrew installs in 30 days, 5.2% of agent users in the [Stack Overflow survey of 2026](https://survey.stackoverflow.co/2026/ai/data). macOS, Windows, Linux. Free; Build $20, Max $200, Business from $50 a seat ([pricing](https://www.warp.dev/pricing)).

## 1. Agents and processes

- Its own agent, and 18 named others, or any command, as programs in its terminal ([cli_agent.rs:162](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/app/src/terminal/cli_agent.rs#L162-L185)). ACP is asked for, not there ([#7326](https://github.com/warpdotdev/warp/issues/7326), title, open).
- **State comes through the terminal itself**: a plugin in the agent writes an escape sequence (OSC 777) with structured events. The states are: running, success, failed, cancelled, and blocked by a permission, a question or a need for input ([mod.rs:26](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/app/src/terminal/cli_agent_sessions/mod.rs#L26-L52)). It works over SSH without another channel.
- **It knows how far to trust a state.** Codex without the plugin sends only “stopped”, so such a session is never shown with a fine state ([mod.rs:174](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/app/src/terminal/cli_agent_sessions/mod.rs#L174-L192)).
- Ctrl-C gives an agent two seconds to answer before the session counts as cancelled ([mod.rs:18](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/app/src/terminal/cli_agent_sessions/mod.rs#L18-L21)).

## 2. Feed

A list of blocks with their heights in a sum tree, and views marked dirty are measured again on the next layout ([blocks.rs:263](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/app/src/terminal/model/blocks.rs#L263-L275)). It is the same idea as GPUI's list, reached apart from it. An agent's own full-screen interface stays a terminal, so Warp cannot restyle or search it as a chat. No figures were found for long agent sessions.

## 3. What it adds to other agents

From [the announcement of 14.04.2026](https://www.warp.dev/blog/universal-agent-support-level-up-coding-agent-warp) (vendor):

- vertical tabs with branch, worktree and pull request;
- notifications in the app and in the system, gathered in one centre;
- a real multi-line editor for the prompt, with voice and saved prompts;
- review comments sent into a running session of another agent;
- a session published to be watched and steered from elsewhere.

A draft typed in that editor is kept when it closes ([mod.rs:167](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/app/src/terminal/cli_agent_sessions/mod.rs#L167-L169)).

## 4. Complaints

By reactions the top open requests are about local models ([#4339](https://github.com/warpdotdev/warp/issues/4339)) and the shell's own completion ([#1811](https://github.com/warpdotdev/warp/issues/1811)); titles only. I did not find complaints about long agent sessions, which may only mean that my search did not reach them.

## Take

1. The state “blocked” with its cause: permission, question, input.
2. Marking whether an agent's state is known exactly or only guessed.
3. An escape sequence as a channel of state for terminal agents, over SSH too.
4. Review comments for any agent, terminal ones included.

## Avoid

1. Being tied to the look of a foreign terminal interface when a protocol exists.

## Capabilities

| Capability | How it behaves | Link |
| --- | --- | --- |
| Agents | Its own, others in the terminal | [README](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/README.md?plain=1#L33-L35) |
| Exact state | Through a plugin and OSC 777 | [code](https://github.com/warpdotdev/warp/blob/b17ced75ba567a2467a57a2cdcafa4534608c949/app/src/terminal/cli_agent_sessions/mod.rs#L174-L192) |
| Notifications | App, system, one centre | [blog](https://www.warp.dev/blog/universal-agent-support-level-up-coding-agent-warp) |
| Vertical tabs | Branch, worktree, pull request | [blog](https://www.warp.dev/blog/universal-agent-support-level-up-coding-agent-warp) |
| Rich input | Multi-line, voice, saved prompts; keeps a draft | [blog](https://www.warp.dev/blog/universal-agent-support-level-up-coding-agent-warp) |
| Review to the agent | Inline comments go to a running session | [blog](https://www.warp.dev/blog/universal-agent-support-level-up-coding-agent-warp) |
| Remote control | A session is published and steered elsewhere | [blog](https://www.warp.dev/blog/universal-agent-support-level-up-coding-agent-warp) |
