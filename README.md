# RoMulti

An open-source multi-instance Roblox launcher for Windows, built to test your own games with your
own accounts: several Roblox clients side by side, each signed in to a different account, all
joining the same server from one window.

Rust + Tauri v2 backend, Svelte 5 + TypeScript frontend. Windows 10/11 x64 only.

> [!WARNING]
> **Read this before using RoMulti.**
>
> RoMulti is an unofficial tool. It is **not affiliated with, endorsed by, or connected to Roblox
> Corporation** in any way.
>
> It works by bypassing the Roblox client's single-instance lock and by using Roblox's private
> authentication endpoints with your account cookie. **This very likely violates the Roblox Terms
> of Use, and using it may get your accounts suspended or terminated.** Roblox changes these
> mechanisms without notice, so RoMulti can stop working at any time.
>
> Use it at your own risk, on accounts you own and are willing to lose. If that is not acceptable
> to you, do not use RoMulti.

## What it does

- **Multi-instance** — run several Roblox clients at the same time, by holding the named kernel
  objects Roblox uses to enforce a single instance. No code injection, no memory access: see
  [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- **Account manager** — add accounts through the real Roblox login page (RoMulti never sees your
  password) or by pasting a `.ROBLOSECURITY` cookie. Cookies are encrypted with Windows DPAPI and
  never shown again.
- **Launch from a link** — paste a private-server link, a share link, a game URL, a placeId or a
  `roblox://` deeplink, then launch one account or all of them into that exact server, with a
  configurable delay between launches.
- **Instances view** — see every running client, which account it belongs to, and close it or
  switch it to "eco mode" (minimized window + Windows efficiency mode) to free up resources.
- **Organization** — group accounts, color-code them, tag them, add notes, reorder them.

## What it deliberately does not do

- No automation, macros, auto-rejoin, farming or botting of any kind.
- No reading or writing of the Roblox process's memory, no code injection, no handle manipulation
  inside another process.
- No registry writes.
- No telemetry, no usage statistics, no automatic updates.
- No bundled Roblox binaries or assets.

These are hard limits, not a to-do list. On a Roblox client, RoMulti only does things Task Manager
or the taskbar also offer, and only when you explicitly ask for them.

## Security and privacy

Everything RoMulti stores, where it stores it, and every endpoint it talks to is documented in
[SECURITY.md](SECURITY.md) — including what DPAPI protects and what it does not. Read it before
you hand the app a cookie.

Short version: all data stays in `%LOCALAPPDATA%\io.github.azzury-dev.romulti\`, cookies live in a
single DPAPI-encrypted blob, and the HTTP client refuses any host other than `*.roblox.com` and
`*.rbxcdn.com`.

## Requirements

- Windows 10 or 11, x64
- Roblox installed through the normal desktop installer (the Microsoft Store version is **not**
  supported: it does not honor the `roblox-player:` protocol)
- WebView2, which ships with Windows 10/11

## Usage

1. Start RoMulti **before** any Roblox client. If Roblox is already running — including in the
   background, from the `--launch-to-tray` autostart — RoMulti cannot claim the locks and will
   tell you how to fix that.
2. Add your accounts in the **Accounts** tab.
3. Paste a server link and click **Parse**.
4. Launch one account, or all of them.
5. **Leave RoMulti running** while you test. Closing it releases the locks, and the next client
   launched would close the others.

RoMulti keeps running in the notification area when you close its window (configurable in
Tools > Options). Quit it for real with File > Quit.

## Building from source

```sh
npm ci
npm run tauri dev        # development
npm run build:exe        # portable romulti.exe, no installer
npm run build:setup      # NSIS installer
```

Checks:

```sh
npm run check            # svelte-check
cd src-tauri && cargo test
```

`Cargo.lock` and `package-lock.json` are committed, npm versions are exact, and the Rust toolchain
is pinned in `rust-toolchain.toml`.

## Reporting a vulnerability

Use "Report a vulnerability" in this repository's **Security** tab. Please do not open a public
issue with exploit details before a fix is available.

## License

MIT — see [LICENSE](LICENSE).
