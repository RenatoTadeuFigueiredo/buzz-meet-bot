# buzz-meet-bot — notes for Claude

- Personal project of Renato (GitHub: RenatoTadeuFigueiredo). Use `ghp` (not `gh`) for GitHub operations here; `gh` is the company account.
- Remote via SSH alias `github-personal` (see ~/.ssh/config). Commits are DCO-signed automatically by a hook.
- Rust bot modelled on block/buzz `examples/countdown-bot`; `buzz-sdk` is a git dependency pinned to a block/buzz commit.
- Before committing: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.
- Docs in English. Nothing is posted to block/buzz without Renato's explicit approval; drafts live in docs/upstream/.
- Planned v2 (see docs/design/per-user-meetings.md): `buzz-meet` CLI (per-user OAuth, token in OS keychain) + Buzz desktop plugin calling it, like the bundled GitHub plugin uses `gh`. meet-bot stays as mobile/web fallback. Path into Buzz: list in block/buzz-plugins sources.txt. Do NOT build server-side per-user OAuth.
