# Draft: list Meet Links in block/buzz-plugins (not yet posted)

Posted from RenatoTadeuFigueiredo only after Renato approves this text.

## 1. Listing pull request

**Branch:** fork of block/buzz-plugins, one line added to `sources.txt`:

```
https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot v0.1.0 plugin
```

**Title:** `Add Meet Links (Google Meet from the composer)`

**Body:**

> Lists **Meet Links**, a composer button that creates a Google Meet in the person's own Google account and puts the link in their draft. Meet links in messages get a Join card.
>
> - Listed at tag `v0.1.0`, folder `plugin`. `pnpm run check-plugin` passes; the only note is the high access tier.
> - **Access:** four processes, all the same program: `buzz-meet create`, `status`, `auth`, `logout`. No network origins, files, MCP or agent hooks. The plugin holds no Google token: `buzz-meet` keeps the sign-in in the macOS Keychain or the Linux Secret Service, the way the bundled GitHub plugin relies on `gh`.
> - **`buzz-meet`** is open source in the same repository (Rust, follows buzz-cli's JSON and exit-code contract). Prebuilt for macOS and Linux in the v0.1.0 release, with checksums.
> - **Build:** `pnpm install --frozen-lockfile && pnpm build` in `plugin/` reproduces the committed `plugin.js`; CI checks this on every push.
> - Tested on Buzz desktop 1.0.11 (macOS) with a Google Workspace account.
> - Community plugin, not made or endorsed by Google.

## 2. Verification request (after the listing is merged)

Through the **Verify a plugin** issue form:

- **Listing key:** as the directory shows it after the merge.
- **Commit:** the commit `v0.1.0` points to.
- **Notes:** the same access and build points as above.
