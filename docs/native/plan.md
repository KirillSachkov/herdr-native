# Herdr Native – parity with herdr-kit 0.24.2

Stages 1–4 passed. The native window runs inside Herdr with `--features native --native`.
The engine survived four restarts during one answer without loss or duplication.
Both real agents completed the flow once. [Evidence by area](delivery.md#delivery-by-ticket) · [Earlier runs](plan-archive.md#journal)

## What works

1,556 of 1,562 behaviours have passed. Run `scripts/parity open` for the six partial ones,
`scripts/parity list` for area codes and `scripts/parity TH` for one area.
Visible changes need a mouse check in both themes. [Twelve source discrepancies](parity.md#open-questions)
and [features marked ask](research/features.md) still need the owner's choice.

## Known gaps

- Beyond 128 evicted views, with an older engine or a deleted anchor, reading can resume at the live tail.
- “Model” stays generic until configured, selected or reported. Only the integrated Mac build restores the login PATH from the Dock.
- GNOME Orca read the settings search, selected editor and draft. VoiceOver, NVDA and third-party panels still need live checks.
- Physical devices, published packages and remote attestation remain open in [#15](https://github.com/KirillSachkov/herdr-native/issues/15).

## Next

[Issues](https://github.com/KirillSachkov/herdr-native/issues) hold the queue. [#14](https://github.com/KirillSachkov/herdr-native/issues/14) checks [six flows across components](delivery.md#checks-across-components)
for tickets 1–8. [#9](https://github.com/KirillSachkov/herdr-native/issues/9) is a day of work in the [separate trial build](delivery.md#trial).
