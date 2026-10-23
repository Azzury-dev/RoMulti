# Architecture de RoMulti

RoMulti lance plusieurs clients Roblox en parallèle, chacun connecté à un compte différent,
pour tester ses propres jeux en conditions réelles. Le projet repose sur la **confiance** :
code lisible, aucune télémétrie, cookies chiffrés, builds vérifiables.

Cible : Windows 10/11 x64 uniquement. Stack : Rust + Tauri v2, frontend Svelte 5 + TypeScript (Vite).

## Vue d'ensemble

```
┌──────────── Frontend (Svelte 5 + TS) ────────────┐
│ ne manipule que des AccountId (UUID)             │
│ aucune requête réseau (CSP : IPC uniquement)     │
└─────────────┬───────────────────────▲────────────┘
       invoke(commandes)       événements (instances, logs)
┌─────────────▼───────────────────────┴────────────┐
│ commands/   couche fine : validation + appel     │
├──────────────────────────────────────────────────┤
│ launcher · instances · accounts · links · favs   │
├──────────────┬──────────────────┬────────────────┤
│ roblox/      │ win/ (seul code  │ stockage       │
│ HTTP filtré, │ unsafe) : mutex, │ accounts.json  │
│ endpoints    │ DPAPI, process   │ vault.dat      │
└──────────────┴──────────────────┴────────────────┘
```

## Modules Rust (`src-tauri/src/`)

| Module | Rôle |
|---|---|
| `lib.rs`, `error.rs` | Builder Tauri, état partagé, `AppError` sérialisable (messages sans données sensibles) |
| `win/singleton.rs` | Objets nommés qui permettent le multi-instance, détenus tant que l'app tourne |
| `win/dpapi.rs` | `CryptProtectData` / `CryptUnprotectData` (portée utilisateur) |
| `win/process.rs` | Lancement, liste des process, attente de fin, fermeture des clients lancés par RoMulti |
| `win/registry.rs` | **Lecture seule** : handler `roblox-player`, clé Run de démarrage automatique |
| `roblox/endpoints.rs` | **Seul endroit contenant des URLs Roblox** : PlaceLauncher, URI `roblox-player:`, API. Fonctions pures, testées |
| `roblox/http.rs` | Client reqwest unique (rustls), liste blanche de domaines vérifiée à chaque requête et à chaque redirection, gestion du 403 CSRF |
| `roblox/auth.rs` | client-assertion → authentication-ticket |
| `roblox/api.rs` | users, thumbnails, games, presence, sharelinks |
| `roblox/client_locator.rs` | Trouve `RobloxPlayerBeta.exe` (réglage > `%LOCALAPPDATA%\Roblox\Versions\` > handler du registre) |
| `links/` | `parse(&str) -> ParsedLink` pur + tests, puis résolution réseau |
| `accounts/secret.rs` | Type `RobloxCookie` : `Debug` masqué, ni `Serialize` ni `Display`, effacé en mémoire à la libération |
| `accounts/store.rs` | `accounts.json` (métadonnées, aucun secret) + `vault.dat` (un blob DPAPI : id → cookie) |
| `accounts/login_window.rs` | Fenêtre WebView de connexion, sans aucun accès IPC |
| `launcher.rs` | File de lancement, délai échelonné, ticket → process |
| `instances.rs` | Association compte ↔ PID, détection de fermeture, événements |
| `favorites.rs`, `settings.rs` | Fichiers JSON simples |
| `logging.rs` | Logs fichier + mémoire, filtre de masquage (cookies **et** tickets) |

Le ticket d'authentification est aussi sensible que le cookie (jeton de connexion à usage unique) :
l'URI `roblox-player:` qui le contient n'est jamais journalisée en entier.

### Lancement d'un client

Par défaut, `CreateProcessW` sur `RobloxPlayerBeta.exe` avec l'URI en argument (PID connu
immédiatement). En secours, le protocole `roblox-player:` (compatible Bloxstrap/Fishstrap), PID
retrouvé par différence de la liste des process. La version Microsoft Store de Roblox n'est pas
prise en charge (elle n'honore pas `roblox-player:`).

### Multi-instance : limites fixées

RoMulti crée des objets nommés **dans son propre process** avant que Roblox ne démarre, et c'est
tout. Il ne ferme jamais de handle dans un autre process (`DuplicateHandle` /
`DUPLICATE_CLOSE_SOURCE`), n'écrit pas dans la mémoire de Roblox et ne modifie pas le registre.
Si cette méthode cesse de fonctionner, on le documente et on s'arrête là.

## Commandes Tauri

| Domaine | Commandes |
|---|---|
| Comptes | `accounts_list`, `account_add_login`, `account_add_cookie`, `account_update`, `account_remove`, `accounts_reorder`, `account_revalidate` |
| Lancement | `link_resolve`, `launch`, `launch_cancel` |
| Instances | `instances_list`, `instance_kill` |
| Favoris | `favorites_list`, `favorite_save`, `favorite_remove` |
| Système | `settings_get`, `settings_set`, `multi_status`, `multi_retry`, `logs_tail`, `logs_export` |

Événements vers le frontend : `instance-changed`, `launch-progress`, `log-line`, `multi-status`.

Chaque commande est déclarée dans `build.rs` et accordée uniquement à la fenêtre `main`
(`capabilities/main.json`). `account_add_cookie` est le seul cas où un cookie transite par le
frontend (l'utilisateur le colle) : le champ est vidé aussitôt, rien n'est conservé côté JS.

## Frontend (`src/`)

```
lib/api.ts        seul fichier qui appelle invoke(), typé
lib/events.ts     abonnements aux événements
lib/types.ts      miroir des DTO Rust
lib/stores/       accounts, instances, settings
components/       TopBar, AccountCard, AccountList, JoinBar, AddAccountDialog, AccountEditor
components/advanced/  InstancesTable, Favorites, JoinTypePicker, Settings, LogViewer
styles/tokens.css thème sombre par défaut
```

## Sécurité

- **CSP** : `default-src 'self'`, `connect-src` limité à l'IPC, `img-src 'self' data:`. Les images
  Roblox sont téléchargées par Rust (liste blanche) et transmises en `data:`.
- **Permissions Tauri** : aucun plugin `shell`, `fs`, `http` ni `updater` côté JS.
- **Réseau** : uniquement `*.roblox.com` et `*.rbxcdn.com`, via un client HTTP unique.
- **Mises à jour** : aucune vérification automatique.
- **Fenêtre de connexion** : c'est le site de Roblox ; elle charge ce que Roblox charge (dont un
  captcha tiers). La liste blanche s'applique au client HTTP de l'app, pas au contenu du site.
  Documenté dans `SECURITY.md` ; la méthode « coller le cookie » permet de l'éviter.

## Builds

`Cargo.lock` et `package-lock.json` versionnés, versions npm exactes (`.npmrc`), toolchain Rust
épinglée (`rust-toolchain.toml`), `cargo build --locked` et `npm ci` en CI, actions GitHub épinglées
par SHA. Releases construites uniquement par GitHub Actions sur tag, avec SHA256 et attestation de
provenance (`actions/attest-build-provenance`).

## Étapes

1. Multi-instance (test de faisabilité avec deux vrais clients)
2. Stockage DPAPI
3. Ticket d'authentification + lancement d'un compte
4. Parsing des liens
5. UI mode simple
6. Gestion des comptes
7. Mode avancé
8. CI et releases
