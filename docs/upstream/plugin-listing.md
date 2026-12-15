# Draft: listing Meet Links in block/buzz-plugins (posted at v0.1.0; the v0.2.0 text below is not posted yet)

This goes out from the RenatoTadeuFigueiredo account, and only after Renato approves the text.

## 1. Listing pull request

A fork of block/buzz-plugins with one line added to `sources.txt`:

```
https://github.com/RenatoTadeuFigueiredo/buzz-meet-bot v0.2.0 plugin
```

**Title:** `Add Meet Links (Google Meet from the composer)`

**Body:**

> This lists Meet Links. It adds a camera button to the composer that creates a Google Meet in the person's own Google account and sends the link to the conversation as their message, using the same `session.messages.send` and `reply` that the bundled GitHub plugin uses for Resolve. Meet links in messages also get a Join card.
>
> It's listed at the `v0.2.0` tag, folder `plugin`. `pnpm run check-plugin` passes, and its only note is the high access tier.
>
> About that access: the manifest declares five processes, all of them the same program (`buzz-meet create`, `status`, `auth`, `logout` and `settings`), and nothing else: no network origins, files, MCP or agent hooks. The plugin never sees a Google token. `buzz-meet` keeps the sign-in in the macOS Keychain or the Linux Secret Service, much like the GitHub plugin relies on `gh`.
>
> One thing to weigh: from 0.2.0 a meeting starts a transcript and notes by Gemini automatically unless the person turns that off, and video recording stays off unless they turn it on. Each person has three switches in Settings → Meet Links, the first meeting after the update says so once, and Google Meet shows its own notice to everyone in the call. The plugin's description says it too. No new Google permission is involved.
>
> `buzz-meet` is open source in the same repository. It's written in Rust and follows the JSON output and exit code contract of `buzz-cli`. The v0.2.0 release has prebuilt binaries for macOS and Linux, with checksums.
>
> To check the build, run `pnpm install --frozen-lockfile && pnpm build` in `plugin/`. It reproduces the committed `plugin.js`, and CI checks that on every push.
>
> I've tested it on Buzz desktop 1.0.11 on macOS with a Google Workspace account. It's a community plugin and has no connection to Google.

## 2. Verification request, after the listing is merged

Filed through the **Verify a plugin** issue form:

- Listing key: as the directory shows it after the merge.
- Commit: the one `v0.2.0` points to.
- Notes: the same points about access and the build as above.
