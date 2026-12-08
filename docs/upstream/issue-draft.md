# Draft issue for block/buzz (not yet posted)

**Title:** `Proposal: examples/meet-bot — post a Google Meet link with !meet or /meet`

---

**Motivation**

Teams adopting Buzz still need video calls with screen sharing for demos, pairing and design reviews. Until huddles get video (#6384), the common workaround is an external meeting tool, and people paste links by hand. A small bot that answers `!meet` (or `/meet`) with a fresh Google Meet link keeps that flow inside the channel.

**Proposal**

Add `examples/meet-bot/`, built the same way as `examples/countdown-bot/`:

- direct WebSocket + NIP-42, `standalone` and `owner-attested` auth paths;
- listens to one or more channels for `!meet` / `/meet [topic]` and `@Meet Bot meet`;
- calls the Google Meet REST API `spaces.create` with a stored OAuth refresh token and posts the `meetingUri` back to the channel;
- reuses the last link for a short window so two quick requests land in one room;
- includes a `google-auth` subcommand (loopback OAuth with PKCE) to obtain the refresh token.

A working implementation lives at https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot (Apache-2.0, unit tested). If an in-tree example is not a good fit, a link from `examples/README.md` would also help people find it.

**Related**

- #6785 / #6786 — user-defined slash command workflows. With #6786 merged, `/meet` could also be a workflow calling a webhook.
- #10008 — agent media sessions: a future native way to announce external audio/video rooms in a channel.
- #6384 — video in huddles.

**Questions for maintainers**

1. Is an example that depends on a third-party API (Google) acceptable under `examples/`, or would you prefer a link only?
2. Should it live in the workspace (path dependency on `buzz-sdk`) like `countdown-bot`?
