# RoMulti security

This document describes exactly what RoMulti stores, where, and who it talks to. It is updated at
every development step. If it does not match the code, that is a bug: please report it.

## In short

- No telemetry, no usage statistics, no automatic updates.
- `.ROBLOSECURITY` cookies are encrypted with DPAPI. They are never written to disk in the clear,
  never logged, and never sent back to the UI.
- RoMulti never writes to the registry and never interacts with the Roblox process's memory.

## What RoMulti stores, and where

Everything lives in a single folder: `%LOCALAPPDATA%\io.github.azzury-dev.romulti\`. It stays
local to the machine and is never synced by a roaming profile.

| File | Contents | Protection |
|---|---|---|
| `accounts.json` | For each account: internal id, alias, group, color (a palette key, not a free-form value), tags, notes, date added and - once the cookie has been validated - userId and username | None. It holds no secret and can be opened in a text editor |
| `vault.dat` | The `.ROBLOSECURITY` cookies, one per account | DPAPI, Windows user scope. The file is deleted when no account is left |
| `settings.json` | Settings: named-object names, locale, client path, staggered launch delay, close to notification area. No secret | None |
| `EBWebView\` | The UI's WebView2 profile (rendering-engine cache) | Managed by Microsoft Edge WebView2 |

To delete all of RoMulti's data, close the app then delete that folder.

## What DPAPI protects, and what it does not

DPAPI (`CryptProtectData`) encrypts with a key Windows derives from your session.

**Protected:**
- a `vault.dat` copied to another PC or opened from another Windows account is unreadable;
- a backup, or a read of the disk from outside your session, does not reveal the cookies.

**Not protected:**
- any program running under **your** Windows session can decrypt `vault.dat`, just as it could
  read your browser's cookies. Malware running in your session therefore remains a threat;
- the entropy used (`RoMulti vault v1`) is not a secret, since it appears in the source code. Its
  only purpose is to stop a generic DPAPI call from decrypting the file by accident.

If `vault.dat` cannot be decrypted (copied from another account, or corrupted), RoMulti switches to
read-only and never overwrites it. To start over, close RoMulti and rename the file.

## In memory

- Cookies do not stay in memory: the vault is decrypted whenever needed, then wiped (`zeroize`).
  The authentication ticket obtained at launch is a single-use login token, treated like the
  cookie: kept in a `Zeroizing<String>`, never logged, and wiped from the command line as soon as
  the client has started.
- In the code, a cookie is a `RobloxCookie` type that can be neither serialized, nor displayed,
  nor copied, and whose debug output is masked. These guarantees are checked at compile time
  (`src-tauri/src/accounts/secret.rs`).
- **Limitation:** a cookie added through the "paste the cookie" method passes once through the UI
  (WebView2) and through Tauri's IPC. The field is cleared immediately, but a JavaScript string
  cannot be wiped explicitly: it disappears when the garbage collector runs.

## Signing in (adding an account)

Two methods, your choice:

- **Roblox login** (recommended): RoMulti opens a window that displays the **real Roblox page**.
  You enter your username, password and 2FA there - Roblox's site receives them, **never**
  RoMulti. That window:
  - carries a label (`roblox-login`) granted in **no** capability, and `withGlobalTauri` is
    disabled: the Roblox page cannot call any RoMulti command;
  - starts from a blank session: before showing the login page, RoMulti clears the window's
    browsing data. Once signed in, it reads the `.ROBLOSECURITY` cookie, encrypts it immediately
    (DPAPI), then closes the window and clears its browsing data again (no session survives).
    WebView2 also encrypts the profile's cookies with DPAPI, like Edge does.
- **Paste the cookie**: you supply the `.ROBLOSECURITY` value yourself. This is the only case
  where a cookie travels through the frontend; the field is cleared immediately (see the
  limitation above).

In both cases, the cookie is validated against Roblox then stored in the vault; it never
reappears in the UI.

## Interactions with Windows and Roblox

**What RoMulti does:**
- creates two named mutexes (`ROBLOX_singletonMutex`, `ROBLOX_singletonEvent`) **in its own
  process**, to allow several Roblox clients. See `docs/ARCHITECTURE.md`;
- reads the process list and the command line of the `RobloxPlayerBeta.exe` processes. It uses
  the `PROCESS_QUERY_LIMITED_INFORMATION` right for that, the same one Task Manager uses;
- reads the `...\CurrentVersion\Run` and `...\Explorer\StartupApproved\Run` registry keys, in
  order to report Roblox's autostart;
- **on explicit request** (the "Close" button in the instances view), terminates a Roblox client
  with `TerminateProcess` - exactly like Task Manager's "End task". RoMulti then opens the
  process with the `PROCESS_TERMINATE` right only, and **refuses** to terminate a PID that is
  not, at that moment, a `RobloxPlayerBeta.exe`;
- **on explicit request** (the "Eco mode" button), minimizes a client's window without activating
  it and switches the process to efficiency mode (low priority + EcoQoS) - what the taskbar and
  Task Manager's green leaf do. The process is opened with the `PROCESS_SET_INFORMATION` right
  only, with the same refusal for any PID that is not a Roblox client. "Normal" restores the
  window and normal priority.

**What RoMulti never does:**
- write to the registry;
- read or write the Roblox process's memory, or inject code into it;
- close handles inside another process;
- manipulate a Roblox process in any way other than the termination and eco mode described above.

## Network

Every request goes through a single HTTP client (`roblox/http.rs`, rustls) that **refuses any host
other than `*.roblox.com` and `*.rbxcdn.com`**, including on a redirect. The host is re-checked
right before each send.

Endpoints called:

| Endpoint | When | Cookie sent |
|---|---|---|
| `GET users.roblox.com/v1/users/authenticated` | Adding / revalidating an account | yes (that account's) |
| `GET clientsettingscdn.roblox.com/v2/client-version/WindowsPlayer` | Launch (is the client up to date?) | no |
| `GET auth.roblox.com/v1/client-assertion` | Launch | yes |
| `POST auth.roblox.com/v1/authentication-ticket/` | Launch | yes |
| `POST apis.roblox.com/sharelinks/v1/resolve-link` | Resolving a share link | yes |
| `GET apis.roblox.com/universes/v1/places/<id>/universe` | Displaying the game name | no |
| `GET games.roblox.com/v1/games?universeIds=<id>` | Displaying the game name | no |

The cookie is only ever sent to Roblox, in the `Cookie` header, and is never logged. The
authentication ticket obtained is treated as a secret, just like the cookie.

The UI (WebView) only loads local files and makes **no** network request: the Content Security
Policy forbids it. All networking happens on the Rust side.

## Reporting a vulnerability

Use "Report a vulnerability" in the repository's **Security** tab on GitHub (private reporting).
Please do not publish details in a public issue before a fix is available.
