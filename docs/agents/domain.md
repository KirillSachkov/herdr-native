# Domain documents

| Question | Where |
| --- | --- |
| What the owner asked for, what counts as done, the quality asked | [brief.md](../native/brief.md) |
| What was chosen and why, by the owner and by agents | [decisions.md](../native/decisions.md). It stands in place of `docs/adr/` |
| How the app is built: processes, journal, wire, budgets | [architecture.md](../native/architecture.md), 900 lines: find the heading with `grep -n '^#'` |
| One behaviour of herdr-kit and the test that holds it here | `scripts/parity list` for codes, then `scripts/parity TH` for the chosen area |
| Which abilities of other apps are taken, `ask` or `no` | [research/features.md](../native/research/features.md) |

The words of the program, such as host, bridge, journal, turn, item, are explained where architecture.md introduces them. There is no `GLOSSARY.md` yet: `domain-modeling` writes it when the first word is disputed and settled.

Read the part about your area before design work. A settled word goes to the glossary, a lasting trade-off to the decisions, an open question to its Issue. When a task contradicts a decision, say so before building.
