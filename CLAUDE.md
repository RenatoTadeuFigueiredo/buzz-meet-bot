# buzz-meet-bot — notes for Claude

- Personal project of Renato (GitHub: RenatoTadeuFigueiredo). Use `ghp` (not `gh`) for GitHub operations here; `gh` is the company account.
- Remote via SSH alias `github-personal` (see ~/.ssh/config). Commits are DCO-signed automatically by a hook.
- Rust bot modelled on block/buzz `examples/countdown-bot`; `buzz-sdk` is a git dependency pinned to a block/buzz commit.
- Follow block/buzz conventions so Buzz can adopt the code (Renato's explicit wish): same clippy.toml (copied), rust-toolchain pin, `buzz_core::http::client_builder()` for HTTP, buzz-cli CLI contract (clap, JSON out, `{"error","message","retryable"}` on stderr, exit 1/2/3/4), `keyring =3.6.3` (never files), no unwrap/expect in prod, `missing_docs`, DCO, Conventional Commits. README "Following Buzz's conventions" table lists them.
- Two binaries: `meet-bot` (shared-account relay bot) and `buzz-meet` (per-person CLI, phase 1 of docs/design/per-user-meetings.md). Next: phase 2, the Buzz desktop plugin (TypeScript) that runs `buzz-meet create`.
- Testing the Keychain by hand: an item created with `security add-generic-password` makes macOS prompt when `buzz-meet` reads it; items `buzz-meet auth` creates do not.
- Before committing: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`.
- Docs in English. Nothing is posted to block/buzz without Renato's explicit approval; drafts live in docs/upstream/.
- Per-user design: docs/design/per-user-meetings.md. meet-bot stays as mobile/web fallback. Path into Buzz: list in block/buzz-plugins sources.txt. Do NOT build server-side per-user OAuth.
