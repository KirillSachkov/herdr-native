# Features of today's agent apps, and which we take

Merged on 25.12.2026 from the capability tables of the thirteen pages beside this one: [Orca](orca.md) (O), [T3 Code](t3code.md) (T), [bb](bb.md) (B), [Zed](zed.md) (Z), [OpenCode](opencode.md) (N), [Ghostex](ghostex.md) (G), [Codex app](codex-app.md) (X), [Claude Code desktop](claude-code-desktop.md) (C), [Grok Build](grok-build.md) (K), [Conductor](conductor.md) (D), [Paradev](paradev.md) (R), [Paseo](paseo.md) (S), [Warp](warp.md) (W). The way each one behaves, with links to code, is on the pages. Small variants of one thing share a row.

**Best** is the app whose way we follow or would follow, judged by its page: none of them was run.

**Take**:

| Mark | Meaning |
| --- | --- |
| kit | herdr-kit has it: it comes with [parity](../parity.md), whose rows say how it behaves. The remark names what others do better |
| 1 | Part of the foundation: it shapes the engine or the feed, so it is built in stages 3 and 4 |
| 2 | After parity, first |
| 3 | After parity, when 2 is done |
| ask | It goes against a choice the owner made for herdr-kit, needs a paid or outside service, or changes what the product is. Work goes on without it; the question is in [plan.md](../plan.md) |
| no | Not taken, with the reason |

## Agents and turns

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| Chats over the agent's own protocol | all but R, W | B | kit | bb's split goes into the foundation: a bridge knows the dialect, one state machine owns ids, order and the end of a turn |
| Many agents: Claude Code, Codex, ACP | O T B G S | O | kit | 16 agents there; a dialect per agent as data and optional methods, as in Orca |
| Agent declares what it can do, the UI asks for abilities, not names | O T B | O | 1 | A live session may narrow the declaration, never widen it |
| Agents outlive the window | O G N R S D | G | 1 | herdr-kit's agents live in its engine; here a host process per chat outlives the engine too |
| An answer goes on after the app restarts, nothing lost or repeated | O G | O | 1 | Numbered output, acknowledged when saved |
| A message of unknown fate is marked, never sent twice | O G | O | 1 | |
| Permission modes, approval card, allow for the session | all | O | kit | |
| Say in words why it was refused | O T | O | kit | |
| Questions with choices, several at once, free text | O T B C | O | kit | |
| Files in an answer to a question | T | T | 3 | |
| Plan mode and the plan as a card | O T B C | O | kit | |
| Checklist of the agent | O T B | O | kit | |
| Queue: edit, reorder, delete, send now | O T B Z X | O | kit | |
| A queued message says what it waits for | B W | B | 2 | |
| Send all of the queue as one | O | O | 3 | |
| Steer into a running turn | O T B X | O | kit | |
| Unsend within some seconds | G | G | 3 | |
| Stop a turn; stop one background task | O B | O | kit | |
| Back to a message, the talk only | O T B | O | kit | |
| Back to a message together with the files | O T X | T | 2 | No `git add -A` over the whole tree with a time limit: that is where T3 Code breaks |
| Branch a talk from an answer | O T B X S | O | kit | |
| Question on the side, outside the context | O T B C | B | 2 | Its answer can be sent back into the talk |
| Another agent goes on in the same chat | O T G | G | kit | |
| Hand off to a new thread | O T B X | T | kit | |
| Goals across turns | O T B | O | 3 | Codex, and any agent that reports them |
| `/clear`, `/compact` | O T B | O | kit | |
| Compact before the cache runs out, or in the background | O T B | O | ask | Spends tokens by itself |
| Continue by itself after a usage limit | O T D | T | 2 | Off until switched on for a thread; can be cancelled |
| Resume all broken turns by one button | O D | D | 2 | herdr-kit starts nothing by itself: a button keeps that |
| Retry after an error of the provider | T B | B | kit | |
| Several accounts of one agent | O T B G | O | ask | |
| Usage limits of the subscriptions | O T B G D | O | kit | |
| Cost and tokens by day and model | O T D | T | 3 | |
| Install, update, sign in agents from the app | O T Z | T | 3 | |
| Custom command, arguments, environment, models | O T B | O | 2 | |
| Default agent, order of agents | O B | O | kit | |
| Fast tier, effort, model | O T B | O | kit | |
| Idle agents are stopped, the chat stays | O T B S | O | 1 | 30 minutes, never with work in the background. T3 Code's 2 minutes cost 20–60 s of waiting on a long thread |
| Limit of agents working at once | B | B | 3 | |
| Memory guard: names and stops the heaviest command | G | G | 2 | It asks before stopping |
| Agents run at a lower priority than the window | B | B | 1 | |
| Keep the Mac awake while agents work | O T B Z | O | 2 | |
| Prompt suggestions | O T | O | 3 | Only those the agent itself offers |
| An own agent | B N Z W K | – | no | The app shows agents of others |

## Composer

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| Files and pictures by button, paste, drag | O T B | T | kit | |
| Mention files, skills, commands | O T B | T | kit | |
| Kept draft | O T | T | kit | |
| Put a draft aside, take it later | T B | T | 3 | |
| A large paste becomes a file | T | T | 2 | |
| Quote a piece of an answer | O T B | T | 2 | |
| Up brings earlier prompts; search in all of them | O T B | B | 2 | |
| Markdown styled while typing | T B | T | 3 | |
| Chips at the cursor for files, terminal output, comments, threads | T B | T | 2 | |
| Marks on a picture | O | O | 3 | |
| Dictation | O T B N W | N | ask | Local models are large; the system's own dictation works in any field |
| Read aloud | T | T | no | The system does it |
| One prompt to several agents, compare what came out | T R | R | 3 | |
| Send to several threads at once | B | B | 3 | |
| Send at a time | B | B | 3 | |
| Which key sends | O T | O | 3 | |
| A window of another app as an attachment | T | T | 3 | |
| Secrets asked for in a private card | T B | T | 3 | The agent sees the name only |
| Mention a model to delegate to | T | T | 3 | |

## Feed

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| Only what is on the screen is laid out, at any length | O T G Z N | Z | 1 | GPUI's list; its row is one block of Markdown, not a whole answer |
| A long answer is not parsed again for every word | O N | N | 1 | A settled prefix plus an open tail |
| Words appear evenly with a fade | O Z | Z | kit | |
| Following the end is an intent, not a position | O Z | O | 1 | |
| Steps and thoughts folded into one row | O T B | O | kit | |
| Finished turn folded, the answer open | O B | O | kit | |
| Live output of a command, only in an open row | O T | T | 1 | |
| Long output: both ends shown, the whole on demand | O B | B | 2 | |
| Files changed in a turn, with counts | O N | O | kit | |
| Code with colours and a copy button, tables | all | O | kit | |
| Mermaid, charts, own drawings in a reply | O T N G | N | kit | |
| HTML page of an agent in a reply | O T B G | B | ask | Needs a browser inside a chat |
| MCP apps under their call | O T | O | ask | The same |
| Math | T | T | 3 | |
| Find in a thread, also in what is not loaded | O T | O | 2 | |
| Outline of a long talk with jumps | O B | O | 2 | |
| “New” line where reading stopped | B X | X | 2 | |
| A long final answer is held at its beginning | G T | G | 3 | A setting |
| Jump to the latest | O N | O | kit | |
| Context: how full and with what | O T B | O | kit | What it is filled with is new: 3 |
| Work in the background: agents, shells, their state | O B | O | kit | |
| Inside a sub-agent: its steps and answer | O T | O | kit | |
| A step of a shell command in human words | B | B | kit | Taken from the agent's own description |

## Threads

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| List with state, project, answer | all | T | kit | |
| Pin, group, sort, rename, unread | O T B | T | kit | |
| Order by hand, own sections | T B | T | 3 | |
| Archive, snooze, leaving the list by a timer | O T B Z | T | ask | The owner chose: a thread stays until it is closed |
| Close with undo | T B | T | 2 | |
| Titles made by a model | O T B | T | 3 | Off by default: it spends tokens |
| One place for all that waits for the person, answered there | G O W D | G | 2 | The strongest idea of the field for many agents at once. “Blocked” names its cause |
| Search: titles and text of all sessions | O T B | O | kit | |
| Everything by one key: threads, files, commands | O T B | O | kit | |
| Past sessions of any terminal open as threads | O T Z K | O | kit | |
| Two threads side by side | B T C O | B | 2 | |
| A thread in its own window | T O B C | O | 3 | |
| Worktree for a thread | all | O | kit | |
| Set-up commands and copied files for a worktree | O T B Z C | O | 2 | Copy-on-write where the disk can |
| Worktree deleted with a snapshot, and restored | X Z | Z | 2 | Two steps, unmerged work never goes silently |
| One thread over several repositories | O T Z D | T | 3 | |
| Reference to a thread as a chip | T | T | 3 | |
| Export and import of a thread | B | B | 3 | |
| Kanban board, statuses of workspaces | O R | O | no | A second list to keep in order; the inbox answers the same question |
| Thread without a project | T O | T | 3 | |

## Threads that run threads

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| A command for agents: start, read, message, wait, stop | O T B S C R | B | kit | |
| Children nested, their state seen, their end told to the parent | O T B G | B | kit | |
| Several notices in a short time come as one | B | B | 2 | |
| Requests of a child shown in the parent | O T | O | 2 | |
| A child returns data by a schema | T | T | 3 | |
| A child is never allowed more than its parent | T | T | 1 | |
| Schedules: start a thread by time or event | O T B X C G R | T | 3 | |
| Workflows as scripts | T B | T | no | A language of its own; agents write scripts over the command as it is |
| Bots, memory, chats with Slack and Telegram | O B | O | no | Another product |
| Guests in a thread, shared projects | T K W | T | no | One person uses this app |

## Files, changes, git

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| Tree, quick open, viewer of many formats | O T B | O | kit | |
| Editor that saves; a conflict with the agent keeps both | O T B | T | kit | |
| Find in all files of a project | O T | O | 2 | |
| Definitions, symbols, Vim | O | O | no | An IDE's work; the file opens in the person's editor |
| Open in another editor | O T B | O | kit | There by the system's program for the file; a choice of editors is new: 3 |
| Changes: uncommitted, commits of the branch | O T B X | X | kit | |
| Changes of the last turn, of any turn | T X | X | 2 | |
| Comments on lines, sent together | O T X C D R W | O | kit | |
| Find in changes, viewed marks | T B X | T | 2 | |
| Order of reading made by a model | T | T | 3 | |
| Keep or reject by hunk | Z X | Z | ask | Next to “no commits in the window” |
| Commit, push, pull request | O T B X C D R G | O | ask | The owner excluded it on 23.12.2026: he does not commit by hand |
| Pull request page, checks, issues, Linear, Jira | O T B X C D R | O | ask | The same, and outside services |
| State of the pull request and its checks on the thread | O B D | B | ask | Read only: the smallest useful part |
| Merge conflicts | O | O | 3 | |
| Review by an agent as an action of its own | X C | X | 3 | The agents' own review commands |
| Named commands of a project: run, test, build | T O | T | 3 | |

## Terminals, pages, devices

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| Terminals that outlive the window, splits, search | O T B N G S | O | kit | Herdr's own |
| Agents in terminals beside chats, with their state | O G W R | O | kit | |
| A chat drawn over an agent in a terminal | O | O | no | Two readers of one session; a chat has the protocol |
| Page files of an agent shown live | O T B | O | kit | |
| Browser with tabs, for the person and the agent | O T B N C G R | O | ask | The owner took it out on 24.12.2026: it lagged |
| Point at an element of a page | O T B R | O | ask | Comes with the browser |
| Ports a thread listens on | O T R | T | 3 | |
| Simulators of phones, control of the desktop | O T C | O | no | Tools of the agent, not of the window |

## Machines and phone

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| Phone: threads, answers, approvals | O T B G S D C | T | kit | herdr-kit's own page for the phone |
| Push to the phone | O T G S | O | ask | Needs an outside service |
| Another computer over SSH or a local network | O T B G S K | O | 3 | The engine speaks one protocol to every window from the start: 1 |
| Relay, cloud machines | O T B K R S | S | no | A service to run and to pay for |
| Windows, Linux | O T B N Z G W | N | kit | |

## The app

| Feature | Who has it | Best | Take | Remark |
| --- | --- | --- | --- | --- |
| Sound when an answer or a question comes | O T B | O | kit | |
| Notifications of the system, number on the icon | O T B W | O | 2 | herdr-kit has the sound only; Herdr's own code for both is here (`src/alert.rs`, `src/badge.rs`) |
| Quiet for one thread, or level of notices by thread | O B | B | 3 | |
| Every key can be changed, in a file and in settings | O T B | O | 2 | |
| Settings: search, by project | O T B | T | 3 | |
| Themes, own and imported | O T B | T | kit | Herdr's own |
| Less motion | O T | O | kit | |
| Russian and English | O | – | kit | |
| Updates that leave agents working | O D R T | R | 2 | Terminals and chats pass to the new version |
| Diagnostics: what costs processor and memory | O T Z | O | 2 | |
| Protocol log of an agent | Z | Z | 1 | Recorded talk also feeds the tests, as in bb |
| Sizes on the disk, limits, clean-up | B O | B | 2 | |
| MCP servers and skills in one list for all agents | O T B | B | 3 | |
| Plugins | O T B N | B | ask | Herdr's mods are JavaScript; whether they stay is a question of stage 3 |
| Telemetry | O T B | – | no | Nothing leaves the computer |
| Managed policy, administrators | O T | – | no | One person uses this app |

## What is new beyond herdr-kit

The rows marked 1 are the reasons to design the engine anew. Of those marked 2, by worth:

1. The inbox: every question, permission and finished answer of all threads, answered in place.
2. Going back with the files, and a worktree that can be thrown away and restored.
3. Changes of the last turn.
4. Finding the way in a long talk: search, outline, the line where reading stopped.
5. Going on after a limit or a restart by one button.
6. Two threads side by side, a question on the side.

## Follow-up on starting a thread from an event

28.12.2026. [Orca’s event definitions](https://github.com/stablyai/orca/blob/b6896f59f41884d67dd82e82bd84426e9b30ab55/src/shared/automation-event-triggers.ts#L18-L59) distinguish the source of a trigger. [Its run store](https://github.com/stablyai/orca/blob/b6896f59f41884d67dd82e82bd84426e9b30ab55/src/main/automations/automation-trigger-runs.ts#L201-L246) tracks the claim separately. [T3 Code](https://github.com/pingdotgg/t3code/blob/487b2dc738a5b4d27cc1827031142913a9cc3954/apps/server/src/workflows/triggers.ts#L35-L50) models trigger types. [bb](https://github.com/get-bb/bb/blob/bc862557ef913f1545900763de0d9d9cea38cc85/plugins/automations/src/sweep.ts#L130-L174) separates recovery from scheduling. The [Native queue](../architecture.md#holding-and-combining-messages) uses a one-shot link to a successful local turn, with the claim checked again at delivery.

## Follow-up on another computer

28.12.2026. [Orca](https://github.com/stablyai/orca/blob/f759106d60ad3afe4f3c21397938411289b003af/src/main/ssh/connection/ssh-dial.ts#L72-L91) separates the selected destination from the transport. [BB](https://github.com/get-bb/bb/blob/bc862557ef913f1545900763de0d9d9cea38cc85/packages/bb-app/src/launcher.ts#L1743-L1800) maps an environment to the SSH target. [T3 Code](https://github.com/pingdotgg/t3code/blob/b4ec06cb116b8d1f0a06f57cff8f80b21d75514d/packages/ssh/src/tunnel.ts#L1830-L1855) keeps a remote connection alive and [ties cleanup to its owner](https://github.com/pingdotgg/t3code/blob/b4ec06cb116b8d1f0a06f57cff8f80b21d75514d/apps/desktop/src/ssh/DesktopSshEnvironment.ts#L65-L78). Native uses these as behavioural references. The [desktop panel](../architecture.md#chats-over-ssh) owns the subprocess and uses its two pipes directly. A typed destination never becomes a local command.

## Follow-up on long command results

28.12.2026. A preview is sufficient for a collapsed row. [BB](https://github.com/get-bb/bb/blob/12ebafd436d09bcdb1e5c3643d3ae234ddcde06a/apps/server/src/services/threads/timeline-output-shortening.ts#L55-L91) keeps both ends and identifies results with more text. Its [detail view](https://github.com/get-bb/bb/blob/12ebafd436d09bcdb1e5c3643d3ae234ddcde06a/apps/app/src/components/thread/timeline/useTimelineWorkRowFullOutput.ts#L28-L120) distinguishes a failed read from a retention limit. [T3 Code](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/apps/server/src/orchestration-v2/CommandOutputHub.ts#L119-L154) buffers output per subscriber and [slows delivery](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/apps/server/src/orchestration-v2/CommandOutputHub.ts#L246-L289) when a reader falls behind. Test with the original result from a provider. Starting at the rendered row skips any text lost in the adapter.

## Restoring a terminal reference

29.12.2026. [T3 Code remaps references](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/apps/web/src/components/chat/chatViewSend.ts#L321-L352) when it copies context back from a sent message. It [keeps terminal excerpts](https://github.com/pingdotgg/t3code/blob/0689c5c8ae5b906a1e82901ac50d68612fec6b93/apps/web/src/components/chat/chatViewSend.ts#L386-L396) only when their IDs remain in the restored prompt. The text of the label alone cannot identify an attachment.

In Native, preserve an inline file when its reference moves. Replacing the token with plain text removes its file even when the pasted words match the label byte for byte. An independently attached file stays in the tray.
