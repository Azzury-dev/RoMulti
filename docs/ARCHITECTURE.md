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
| `accounts/vault.rs` | Format du coffre déchiffré, écrit à la main pour contrôler chaque copie du secret |
| `accounts/login_window.rs` | Fenêtre WebView de connexion, sans aucun accès IPC |
| `launcher.rs` | File de lancement, délai échelonné, ticket → process |
| `instances.rs` | Association compte ↔ PID, détection de fermeture, événements |
| `favorites.rs`, `settings.rs` | Fichiers JSON simples |
| `logging.rs` | Logs fichier + mémoire, filtre de masquage (cookies **et** tickets) |

Le ticket d'authentification est aussi sensible que le cookie (jeton de connexion à usage unique) :
l'URI `roblox-player:` qui le contient n'est jamais journalisée en entier.

### Lancement d'un client

Chaîne complète d'un lancement (`commands/launch.rs`) :

1. le cookie du compte est extrait du coffre dans un `Zeroizing<String>` (verrou relâché avant tout
   appel réseau) ;
2. `roblox/auth.rs` obtient le ticket d'authentification (même flux que le bouton « Jouer » du
   site : `client-assertion` puis `authentication-ticket`) ;
3. `roblox/client_locator.rs` localise `RobloxPlayerBeta.exe` ;
4. `launcher.rs` assemble l'URI `roblox-player:` (URL PlaceLauncher selon le type de serveur) ;
5. `win/process.rs` lance le client avec `CreateProcessW` et renvoie son PID. Notre copie de la
   ligne de commande (qui contient le ticket) est effacée aussitôt après l'appel.

Le ticket et le cookie ne sont jamais journalisés. La version Microsoft Store de Roblox n'est pas
prise en charge (elle n'honore pas `roblox-player:`). Le repli par le protocole `roblox-player:`
(pour les bootstrappers type Bloxstrap/Fishstrap) n'est pas encore implémenté : seul le lancement
direct de l'exe l'est.

### Lien collé → cible de lancement

`links.rs` (fonction pure, testée) reconnaît : un placeId seul, `placeId JobId`, une URL de jeu,
un ancien lien de serveur privé (`?privateServerLinkCode=`), un lien de partage
(`share?code=…&type=Server`) et les deeplinks `roblox://`. Un lien de partage ne contient pas le
placeId : il est résolu par `roblox/api.rs` (`sharelinks/v1/resolve-link`, qui nécessite une
session, donc le cookie d'un compte). `link_resolve` renvoie une `JoinTarget` (opaque côté
frontend), le type de serveur et le nom du jeu, affichés avant lancement puis repassés à `launch`.

### Multi-instance

Au démarrage, un client Roblox (logique du code 2016 rendu public, cohérente avec les objets
observés en 2026) :

1. crée ou ouvre l'**event** `ROBLOX_singletonEvent` ; si cet appel échoue, il saute toute la
   logique d'instance unique ;
2. crée le **mutex** `ROBLOX_singletonMutex` et signale l'event (ce qui ferme le client précédent)
   jusqu'à obtenir le mutex ;
3. attend ensuite l'event, et se ferme quand un client plus récent le signale.

RoMulti crée, dans son propre process et avant tout client :

- un **mutex** nommé `ROBLOX_singletonEvent`. Le `CreateEvent` de Roblox échoue alors
  (`ERROR_INVALID_HANDLE` : un objet d'un autre type porte déjà ce nom), donc l'étape 1 saute.
  Créer un *event* de ce nom serait inutile : Roblox l'ouvrirait normalement ;
- le mutex `ROBLOX_singletonMutex`, détenu, en seconde ligne de défense : aucun client ne peut
  l'obtenir, donc aucun n'atteint l'étape 3.

Les noms et les types d'objet sont configurables (`settings.json`, clé `singletonObjects`).
La propriété d'un mutex appartient à un thread : un thread dédié crée, détient et ferme tous les
handles pendant toute la vie de l'app (`win/singleton.rs`).

Un thread de surveillance vérifie l'état toutes les 2 s. Tant qu'un `RobloxPlayerBeta.exe` tourne,
RoMulti ne tente rien (sauf clic sur « Réessayer »). Dès que Roblox est fermé, il prend les objets.
Il signale aussi en lecture seule :

- un client Roblox déjà ouvert, et en particulier celui lancé en arrière-plan avec
  `--launch-to-tray`. La ligne de commande est lue avec `PROCESS_QUERY_LIMITED_INFORMATION`, le
  droit minimal qu'utilise aussi le Gestionnaire des tâches ;
- l'entrée de démarrage automatique de Roblox (clés `Run` de HKCU/HKLM, état
  activé/désactivé lu dans `StartupApproved`), avec la marche à suivre pour la désactiver.

**Validation manuelle.**

| Date | Client Roblox | Témoin sans RoMulti | Avec RoMulti |
|---|---|---|---|
| 2026-10-24 | 0.744.0.7441080 (`version-9ac8595712b447a7`) | Un seul client à la fois : le second lancement ne laisse pas deux clients ouverts | Deux clients en jeu sur deux comptes différents, stables après 2 min |

Prérequis du test : démarrage automatique de Roblox désactivé et process `--launch-to-tray`
quitté. À refaire à chaque changement de comportement signalé par Roblox.

Observé le même jour : à la fermeture d'une partie, le client lance lui-même un
`RobloxPlayerBeta.exe --launch-to-tray` (process enfant du client), même avec le démarrage
automatique désactivé. Ce process reprend les objets nommés si RoMulti n'est pas ouvert : il faut
le quitter avant de démarrer RoMulti, ou laisser RoMulti ouvert pendant les sessions de test.

**Limites fixées.** RoMulti ne ferme jamais de handle dans un autre process (`DuplicateHandle` /
`DUPLICATE_CLOSE_SOURCE`), ne lit ni n'écrit la mémoire de Roblox et ne modifie pas le registre.
Si cette méthode cesse de fonctionner, on le documente et on s'arrête là.

### Stockage

Tout est dans `%LOCALAPPDATA%\io.github.azzury-dev.romulti\` : local à la machine, jamais
synchronisé par un profil itinérant.

| Fichier | Contenu | Protection |
|---|---|---|
| `accounts.json` | Métadonnées des comptes (id interne, alias, date d'ajout, puis pseudo, notes, tags…) | Aucune : il ne contient aucun secret, il est lisible exprès |
| `vault.dat` | Les cookies, un par compte | Un seul blob DPAPI, portée utilisateur, entropie `RoMulti vault v1`. Supprimé quand il est vide |
| `settings.json` | Réglages (facultatif) | Aucune |

- **Coffre déchiffré à la demande.** Les cookies ne restent pas en mémoire : `vault.dat` est
  déchiffré à chaque besoin, puis le résultat est effacé (`zeroize`). Le contenu déchiffré
  (`RoMulti-vault 1`, puis une ligne `<uuid> <cookie>` par compte) est encodé à la main plutôt
  qu'avec serde, pour qu'aucune copie intermédiaire du secret ne reste non effacée.
- **Ordre des écritures.** À l'ajout, le coffre est écrit d'abord, puis `accounts.json`. À la
  suppression, c'est l'inverse. Si l'app s'interrompt entre les deux, il reste au pire un cookie
  orphelin chiffré, éliminé à la prochaine écriture du coffre.
- **Écritures atomiques** : fichier temporaire, `sync_all`, puis renommage.
- **Lecture seule en cas de doute.** Si `accounts.json` ou `vault.dat` existe mais est illisible
  (par exemple un coffre copié depuis un autre compte Windows), le store refuse toute écriture
  pour ne jamais l'écraser, et l'interface explique pourquoi.

## Commandes Tauri

| Domaine | Commandes |
|---|---|
| Comptes | `accounts_list`, `account_add_login`, `account_add_cookie`, `account_update`, `account_remove`, `accounts_reorder`, `account_revalidate`, `vault_status` |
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
