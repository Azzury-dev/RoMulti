# RoMulti architecture

RoMulti launches several Roblox clients in parallel, each signed in to a different account, so you
can test your own games under real conditions. The project is built on **trust**: readable code,
no telemetry, encrypted cookies, verifiable builds.

Target: Windows 10/11 x64 only. Stack: Rust + Tauri v2, frontend Svelte 5 + TypeScript (Vite).

## Overview

```
┌──────────── Frontend (Svelte 5 + TS) ────────────┐
│ only ever handles AccountIds (UUIDs)             │
│ no network request (CSP: IPC only)               │
└─────────────┬───────────────────────▲────────────┘
       invoke(commands)            events
┌─────────────▼───────────────────────┴────────────┐
│ commands/   thin layer: validation + call        │
├──────────────────────────────────────────────────┤
│ launcher · instances · accounts · links          │
├──────────────┬──────────────────┬────────────────┤
│ roblox/      │ win/ (the only   │ storage        │
│ filtered     │ unsafe code):    │ accounts.json  │
│ HTTP,        │ mutexes, DPAPI,  │ vault.dat      │
│ endpoints    │ processes        │                │
└──────────────┴──────────────────┴────────────────┘
```

## Rust modules (`src-tauri/src/`)

| Module | Role |
|---|---|
| `lib.rs`, `error.rs` | Tauri builder, shared state, serializable `AppError` (messages carry no sensitive data) |
| `win/singleton.rs` | The named objects that make multi-instance possible, held for as long as the app runs |
| `win/dpapi.rs` | `CryptProtectData` / `CryptUnprotectData` (user scope) |
| `win/process.rs` | Launching (`CreateProcessW`), listing processes and their command lines, terminating a client (`TerminateProcess`, the equivalent of "End task"), efficiency mode (low priority + EcoQoS, like Task Manager) |
| `win/window.rs` | A client's main window: finding it (`EnumWindows`), knowing whether it is minimized, minimizing it without activating it or restoring it (`ShowWindowAsync`, like the taskbar) |
| `win/version.rs` | **Read-only**: an exe's `FileVersion` string (`GetFileVersionInfoW`) |
| `win/registry.rs` | **Read-only**: the `roblox-player` handler, the autostart Run key |
| `roblox/endpoints.rs` | **The only place that holds Roblox URLs**: PlaceLauncher, the `roblox-player:` URI, the API. Pure, tested functions |
| `roblox/http.rs` | A single reqwest client (rustls), a domain allowlist checked on every request and every redirect, CSRF 403 handling |
| `roblox/auth.rs` | client-assertion -> authentication-ticket |
| `roblox/api.rs` | users (cookie validation), sharelinks, games (game name) |
| `roblox/client_locator.rs` | Finds `RobloxPlayerBeta.exe` (the setting always wins and is refused when invalid or when it does not point at `RobloxPlayerBeta.exe` > `%LOCALAPPDATA%\Roblox\Versions\` > the registry handler) |
| `roblox/client_version.rs` | Before launching: refuses when `RobloxPlayerInstaller.exe` is running, or when the exe is older than the current version published by Roblox |
| `links.rs` | `parse(&str) -> ParsedLink`, pure and tested, then network resolution |
| `accounts/secret.rs` | The `RobloxCookie` type: masked `Debug`, neither `Serialize` nor `Display`, wiped from memory on drop |
| `accounts/store.rs` | `accounts.json` (metadata, no secret) + `vault.dat` (one DPAPI blob: id -> cookie) |
| `accounts/vault.rs` | Format of the decrypted vault, written by hand to account for every copy of the secret |
| `login.rs` | The login WebView window (the real Roblox page), with no IPC access at all; reads the session cookie |
| `launcher.rs` | Assembles the `roblox-player:` URI (ticket + PlaceLauncher URL) from `endpoints` |
| `instances.rs` | **In-memory** account <-> PID registry of the clients RoMulti launched; list of running clients; closing a client and eco mode (both refuse any PID that is not a Roblox client) |
| `tray.rs` | Notification-area icon; the main window's close button hides it instead of quitting |
| `settings.rs` | `settings.json` (named objects, locale, client path, staggered launch delay, close to notification area) |

The authentication ticket is as sensitive as the cookie (a single-use login token): the
`roblox-player:` URI that carries it is never logged in full.

### Launching a client

The full chain of a launch (`commands/launch.rs`):

1. the account's cookie is pulled from the vault into a `Zeroizing<String>` (the lock is released
   before any network call);
2. `roblox/client_locator.rs` locates `RobloxPlayerBeta.exe`;
3. `roblox/client_version.rs` checks that no update is in progress and that the exe is not older
   than the current version. Otherwise the client would close at startup to run
   `RobloxPlayerInstaller.exe`, and several launches would produce duplicate installers. When a
   version cannot be read (network, resource), we let it through. With a path forced in the
   options, the version is not compared; only the running installer is checked for;
4. `roblox/auth.rs` obtains the authentication ticket (the same flow as the site's "Play" button:
   `client-assertion` then `authentication-ticket`);
5. `launcher.rs` assembles the `roblox-player:` URI (the PlaceLauncher URL depends on the server
   type);
6. `win/process.rs` launches the client with `CreateProcessW` and returns its PID. Our copy of the
   command line (which carries the ticket) is wiped right after the call.

The ticket and the cookie are never logged. The Microsoft Store version of Roblox is not supported
(it does not honor `roblox-player:`). Falling back to the `roblox-player:` protocol (for
bootstrappers such as Bloxstrap/Fishstrap) is not implemented yet: only launching the exe directly
is.

### Pasted link -> launch target

`links.rs` (a pure, tested function) recognizes: a bare placeId, `placeId JobId`, a game URL, an
old private-server link (`?privateServerLinkCode=`), a share link (`share?code=...&type=Server`)
and `roblox://` deeplinks. A share link does not carry the placeId: it is resolved by
`roblox/api.rs` (`sharelinks/v1/resolve-link`, which needs a session, hence an account's cookie).
`link_resolve` returns a `JoinTarget` (opaque to the frontend), the server type and the game name,
all shown before launching and then passed back to `launch`.

### Instances view and closing

`instances.rs` keeps an **in-memory** registry (for the duration of the session) of the clients
RoMulti launched itself: on every successful launch, the PID returned by `CreateProcessW` is
associated with the account and the target. `instances_list` lists every running
`RobloxPlayerBeta.exe` (the frontend polls it every 3 s): the ones launched by RoMulti are
annotated (account, time), the others are marked "external". PIDs that are no longer running are
pruned from the registry.

`instance_close` closes a client with `TerminateProcess` - exactly what Task Manager's "End task"
does (no memory read or write, no injection). As a safeguard, the command **refuses** any PID that
is not, at that moment, a `RobloxPlayerBeta.exe`: the frontend cannot make it terminate another
process.

### Eco mode (a client's rendering)

There is no official way to turn off a client's 3D rendering from the outside:
`RunService:Set3dRenderingEnabled` is reserved for CoreScripts, local FFlags are limited to an
allowlist (2025) that contains nothing of the sort, and writing into the client's memory is out of
scope (see the fixed limits). `instance_set_eco` therefore combines two things Windows already
offers:

- **minimized window without activating it** (`ShowWindowAsync(SW_SHOWMINNOACTIVE)`, restored with
  `SW_RESTORE`). Windows stops displaying the client and Direct3D tells it its window is not
  visible; Roblox decides whether it keeps drawing;
- **efficiency mode**, like Task Manager's green leaf: base priority "Low" and EcoQoS
  (`SetProcessInformation(ProcessPowerThrottling)`), so less CPU and therefore fewer frames per
  second. The process is only opened with `PROCESS_SET_INFORMATION`.

`instances_list` re-reads the real state on every poll (`IsIconic`, `GetPriorityClass`): a window
reopened by hand shows up as "Partial". The real gain is measured in Task Manager's GPU column,
client by client.

### Notification area

With `closeToTray` (on by default), the main window's close button **hides** it instead of
quitting: RoMulti keeps holding the multi-instance named objects while the clients are running.
Clicking the icon brings the window back; the icon's menu offers Show / Quit. You can also quit
through File > Quit (`app_quit`). The Roblox login window is not affected.

The official `tauri-plugin-single-instance` plugin prevents a second RoMulti: starting the app
again brings the existing window back, instead of opening a second process that would fight over
the named objects with the first. That plugin exposes no command to the frontend.

### Account management

`accounts.json` stores, per account, editable metadata: alias, group, color (a key from a fixed
palette, not a free-form CSS value - no injection possible), tags, notes. `account_update` cleans
and bounds these fields (lengths, duplicate tags, color within the palette). `accounts_reorder`
changes the display order without ever losing an account (unknown ids are ignored, accounts that
are not listed are kept). The Roblox identity (username, userId) and the cookie are never modified
by these commands. The frontend groups accounts by `group` and lets you reorder them within their
group.

Launching several accounts applies a **staggered delay** (`settings.launch_stagger_ms`, 4 s by
default) between two launches, so the clients do not get in each other's way at startup.

### Multi-instance

At startup, a Roblox client (the logic of the 2016 source code made public, consistent with the
objects observed in 2026):

1. creates or opens the **event** `ROBLOX_singletonEvent`; if that call fails, it skips the whole
   single-instance logic;
2. creates the **mutex** `ROBLOX_singletonMutex` and signals the event (which closes the previous
   client) until it obtains the mutex;
3. then waits on the event, and closes itself when a newer client signals it.

RoMulti creates, in its own process and before any client:

- a **mutex** named `ROBLOX_singletonEvent`. Roblox's `CreateEvent` then fails
  (`ERROR_INVALID_HANDLE`: an object of a different type already carries that name), so step 1 is
  skipped. Creating an *event* with that name would be pointless: Roblox would simply open it;
- the mutex `ROBLOX_singletonMutex`, held, as a second line of defense: no client can obtain it,
  so none reaches step 3.

The names and object types are configurable (`settings.json`, key `singletonObjects`).
Mutex ownership belongs to a thread: a dedicated thread creates, holds and closes every handle for
the whole life of the app (`win/singleton.rs`).

A monitoring thread checks the state every 2 s. As long as a `RobloxPlayerBeta.exe` is running,
RoMulti attempts nothing (unless you click "Retry"). As soon as Roblox is closed, it claims the
objects. It also reports, read-only:

- a Roblox client already open, in particular one started in the background with
  `--launch-to-tray`. The command line is read with `PROCESS_QUERY_LIMITED_INFORMATION`, the
  minimal right Task Manager also uses;
- Roblox's autostart entry (the `Run` keys of HKCU/HKLM, enabled/disabled state read from
  `StartupApproved`), along with the steps to disable it.

**Manual validation.**

| Date | Roblox client | Control, without RoMulti | With RoMulti |
|---|---|---|---|
| 2026-10-24 | 0.744.0.7441080 (`version-9ac8595712b447a7`) | One client at a time: the second launch does not leave two clients open | Two clients in game on two different accounts, stable after 2 min |

Test prerequisites: Roblox autostart disabled and the `--launch-to-tray` process quit. To be
redone whenever Roblox changes this behavior.

Observed the same day: when you leave a game, the client starts a
`RobloxPlayerBeta.exe --launch-to-tray` itself (a child process of the client), even with autostart
disabled. That process takes the named objects back when RoMulti is not running: quit it before
starting RoMulti, or leave RoMulti running during your test sessions.

**Fixed limits.** To achieve multi-instance, RoMulti never closes a handle inside another process
(`DuplicateHandle` / `DUPLICATE_CLOSE_SOURCE`), never reads or writes Roblox's memory, and does not
modify the registry. If this method stops working, we document that and stop there. On a Roblox
client, RoMulti only does things Task Manager or the taskbar also offer, and only on explicit
request: **termination** (`TerminateProcess`, the "Close" button), **efficiency mode** and
**minimizing / restoring its window** (the "Eco mode" button). Never a memory read or write, never
an injection.

### Storage

Everything lives in `%LOCALAPPDATA%\io.github.azzury-dev.romulti\`: local to the machine, never
synced by a roaming profile.

| File | Contents | Protection |
|---|---|---|
| `accounts.json` | Account metadata (internal id, alias, date added, then username, notes, tags...) | None: it holds no secret, it is readable on purpose |
| `vault.dat` | The cookies, one per account | A single DPAPI blob, user scope, entropy `RoMulti vault v1`. Deleted when empty |
| `settings.json` | Settings (optional) | None |

- **The vault is decrypted on demand.** Cookies do not stay in memory: `vault.dat` is decrypted
  whenever needed, then the result is wiped (`zeroize`). The decrypted content (`RoMulti-vault 1`,
  then one `<uuid> <cookie>` line per account) is encoded by hand rather than with serde, so that
  no intermediate copy of the secret is left un-wiped.
- **Write order.** On add, the vault is written first, then `accounts.json`. On removal, the other
  way round. If the app is interrupted in between, the worst case is an orphan encrypted cookie,
  dropped on the next vault write.
- **Atomic writes**: temporary file, `sync_all`, then rename.
- **Read-only when in doubt.** If `accounts.json` or `vault.dat` exists but cannot be read (for
  instance a vault copied from another Windows account), the store refuses every write so it never
  overwrites it, and the UI explains why.

## Tauri commands

| Area | Commands |
|---|---|
| Accounts | `accounts_list`, `account_add_cookie`, `account_add_login`, `account_update`, `accounts_reorder`, `account_revalidate`, `account_remove`, `vault_status` |
| Launching | `link_resolve`, `launch`, `client_check` |
| Instances | `instances_list`, `instance_close`, `instance_set_eco` |
| System | `settings_get`, `settings_set`, `multi_status`, `multi_retry`, `app_quit` |

Events towards the frontend: `multi-status`. Instances are polled (`instances_list` every 3 s)
rather than pushed through events, for now.

Every command is declared in `build.rs` and granted only to the `main` window
(`capabilities/main.json`). `account_add_cookie` is the only case where a cookie travels through
the frontend (the user pastes it): the field is cleared immediately and nothing is kept on the JS
side.

## Frontend (`src/`)

```
lib/api.ts        the only file that calls invoke(), typed
lib/events.ts     subscription to the multi-status event
lib/types.ts      mirror of the Rust DTOs
lib/colors.ts     account color palette (key <-> CSS class)
App.svelte        controller: global state, menus, toolbar, tabs, dialogs
components/       MenuBar, NoticesBar, StatusBar, AccountsTab, InstancesTab,
                  Dialog, EditAccountDialog, OptionsDialog, AboutDialog
styles/tokens.css "classic Windows application" theme, black & red variant: Segoe UI,
                  sharp edges, group boxes, tabs, status bar
```

The UI imitates a classic Windows desktop application (the spirit of WinForms/WPF under VS 2019):
menu bar and toolbar, Accounts / Instances tabs, status bar. Account colors are rendered through
**CSS classes** (never an inline style), which satisfies the `style-src 'self'` CSP in production.

## Security

- **CSP**: `default-src 'self'`, `connect-src` limited to IPC, `img-src 'self' data:`.
- **Tauri permissions**: no `shell`, `fs`, `http` or `updater` plugin on the JS side.
- **Prototype freezing**: Tauri's `freezePrototype` option is disabled, because Tauri injects it
  into **every** window (including the login window that displays roblox.com, whose rendering it
  would break). The main frontend freezes `Object.prototype` itself at startup (`src/main.ts`):
  the hardening stays in place for our page, not for Roblox's site.
- **Network**: `*.roblox.com` and `*.rbxcdn.com` only, through a single HTTP client.
- **Updates**: no automatic check.
- **Login window** (`login.rs`): it is Roblox's site; it loads what Roblox loads (including a
  third-party captcha). Its `roblox-login` label is granted in no capability: the page cannot call
  any command. RoMulti clears the session before the login and again on close
  (`clear_all_browsing_data`), reads the `.ROBLOSECURITY` cookie (`cookies_for_url`, from an async
  command so the UI thread is not blocked), encrypts it, then closes the window. No incognito
  mode: WebView2 allows only one environment per process (an incognito window would stay blank).
  The network allowlist applies to the app's HTTP client, not to the site's content. The "paste
  the cookie" method remains available.

## Builds

Locally:

| Command | Produces |
|---|---|
| `npm run build:exe` | `src-tauri/target/release/romulti.exe`, a portable executable (no installer; WebView2, present on Windows 10/11, is required) |
| `npm run build:setup` | `src-tauri/target/release/bundle/nsis/RoMulti_<version>_x64-setup.exe`, an NSIS installer |
| `npm run tauri build` | Both configured installers (MSI and NSIS) |

`Cargo.lock` and `package-lock.json` are committed, npm versions are exact (`.npmrc`) and the Rust
toolchain is pinned (`rust-toolchain.toml`).

In CI (`.github/workflows/`), every action is pinned by commit SHA and both workflows run on
`windows-latest`, since `win/*` calls Win32 directly and the tests exercise real mutexes, DPAPI
and the process list:

| Workflow | Trigger | Does |
|---|---|---|
| `ci.yml` | push and PR on `main` | `npm ci`, `npm run check`, then `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked` |
| `release.yml` | a `v*` tag | checks the tag against the versions in `tauri.conf.json` and `package.json`, runs the tests, builds the portable exe and the NSIS installer, writes `SHA256SUMS.txt`, attests the provenance, then creates the release |

Releases are built only by `release.yml`, never by hand: `actions/attest-build-provenance` ties
each binary to the workflow run and to the tagged commit, so anyone can check it with
`gh attestation verify <file> -R Azzury-dev/RoMulti`. The frontend is built before any cargo
command, because `tauri::generate_context!` embeds `dist/` at compile time.

## Steps

1. Multi-instance (feasibility test with two real clients)
2. DPAPI storage
3. Authentication ticket + launching an account
4. Link parsing
5. Simple-mode UI
6. Account management
7. Advanced mode
8. CI and releases
