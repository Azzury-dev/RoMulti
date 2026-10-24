# Sécurité de RoMulti

Ce document décrit exactement ce que RoMulti stocke, où, et à qui il parle. Il est mis à jour à
chaque étape du développement. S'il ne correspond pas au code, c'est un bug : signalez-le.

## En bref

- Aucune télémétrie, aucune statistique d'usage, aucune mise à jour automatique.
- Les cookies `.ROBLOSECURITY` sont chiffrés avec DPAPI. Ils ne sont jamais écrits en clair sur
  le disque, jamais journalisés, et jamais renvoyés à l'interface.
- RoMulti n'écrit jamais dans le registre et n'interagit pas avec la mémoire du process Roblox.

## Ce que RoMulti stocke, et où

Tout est dans un seul dossier : `%LOCALAPPDATA%\io.github.azzury-dev.romulti\`. Il reste local à
la machine et n'est jamais synchronisé par un profil itinérant.

| Fichier | Contenu | Protection |
|---|---|---|
| `accounts.json` | Pour chaque compte : identifiant interne, alias, date d'ajout. Plus tard : userId, pseudo, notes, couleur, tags | Aucune. Il ne contient aucun secret et peut être ouvert dans un éditeur de texte |
| `vault.dat` | Les cookies `.ROBLOSECURITY`, un par compte | DPAPI, portée utilisateur Windows. Le fichier est supprimé quand il n'y a plus de compte |
| `settings.json` | Réglages (facultatif) | Aucune |
| `EBWebView\` | Profil WebView2 de l'interface (cache du moteur d'affichage) | Géré par Microsoft Edge WebView2 |

Pour supprimer toutes les données de RoMulti, fermez l'app puis supprimez ce dossier.

## Ce que DPAPI protège, et ce qu'il ne protège pas

DPAPI (`CryptProtectData`) chiffre avec une clé que Windows dérive de votre session.

**Protégé :**
- un `vault.dat` copié sur un autre PC ou ouvert depuis un autre compte Windows est illisible ;
- une sauvegarde ou une lecture du disque hors de votre session ne révèle pas les cookies.

**Non protégé :**
- tout programme qui s'exécute sous **votre** session Windows peut déchiffrer `vault.dat`, comme
  il pourrait lire les cookies de votre navigateur. Un logiciel malveillant sur votre session
  reste donc une menace ;
- l'entropie utilisée (`RoMulti vault v1`) n'est pas un secret, puisqu'elle figure dans le code
  source. Elle sert seulement à ce qu'un appel DPAPI générique ne déchiffre pas le fichier par
  accident.

Si `vault.dat` ne peut pas être déchiffré (copié depuis un autre compte, ou corrompu), RoMulti
passe en lecture seule et ne l'écrase jamais. Pour repartir de zéro, fermez RoMulti et renommez
le fichier.

## En mémoire

- Les cookies ne restent pas en mémoire : le coffre est déchiffré à chaque besoin, puis effacé
  (`zeroize`). Le ticket d'authentification obtenu au lancement est un jeton de connexion à usage
  unique, traité comme le cookie : gardé dans un `Zeroizing<String>`, jamais journalisé, et effacé
  de la ligne de commande dès le client lancé.
- Dans le code, un cookie est un type `RobloxCookie` qui ne peut être ni sérialisé, ni affiché,
  ni copié, et dont l'affichage de débogage est masqué. Ces garanties sont vérifiées à la
  compilation (`src-tauri/src/accounts/secret.rs`).
- **Limite :** un cookie ajouté avec la méthode « coller le cookie » passe une fois par
  l'interface (WebView2) et par l'IPC de Tauri. Le champ est vidé aussitôt, mais une chaîne
  JavaScript ne peut pas être effacée explicitement : elle disparaît au passage du ramasse-miettes.

## Interactions avec Windows et Roblox

**Ce que fait RoMulti :**
- crée deux mutex nommés (`ROBLOX_singletonMutex`, `ROBLOX_singletonEvent`) **dans son propre
  process**, pour permettre plusieurs clients Roblox. Voir `docs/ARCHITECTURE.md` ;
- lit la liste des process et la ligne de commande des `RobloxPlayerBeta.exe`. Il utilise pour
  cela le droit `PROCESS_QUERY_LIMITED_INFORMATION`, le même que le Gestionnaire des tâches ;
- lit les clés de registre `...\CurrentVersion\Run` et `...\Explorer\StartupApproved\Run`, pour
  signaler le démarrage automatique de Roblox.

**Ce que RoMulti ne fait jamais :**
- écrire dans le registre ;
- lire ou écrire la mémoire du process Roblox, ou y injecter du code ;
- fermer des handles dans un autre process.

## Réseau

Toutes les requêtes passent par un client HTTP unique (`roblox/http.rs`, rustls) qui **refuse tout
hôte autre que `*.roblox.com` et `*.rbxcdn.com`**, y compris sur une redirection. L'hôte est
revérifié juste avant chaque envoi.

Endpoints appelés :

| Endpoint | Quand | Cookie envoyé |
|---|---|---|
| `GET users.roblox.com/v1/users/authenticated` | Ajout / revalidation d'un compte | oui (celui du compte) |
| `GET auth.roblox.com/v1/client-assertion` | Lancement | oui |
| `POST auth.roblox.com/v1/authentication-ticket/` | Lancement | oui |
| `POST apis.roblox.com/sharelinks/v1/resolve-link` | Résolution d'un lien de partage | oui |
| `GET apis.roblox.com/universes/v1/places/<id>/universe` | Affichage du nom du jeu | non |
| `GET games.roblox.com/v1/games?universeIds=<id>` | Affichage du nom du jeu | non |

Le cookie n'est envoyé qu'à Roblox, dans l'en-tête `Cookie`, et jamais journalisé. Le ticket
d'authentification obtenu est traité comme un secret au même titre que le cookie.

L'interface (WebView) ne charge que des fichiers locaux et ne fait **aucune** requête réseau : la
Content Security Policy l'interdit. Tout le réseau est fait côté Rust.

## Signaler une vulnérabilité

Utilisez « Report a vulnerability » dans l'onglet **Security** du dépôt GitHub
(signalement privé). Ne publiez pas de détails dans une issue publique avant qu'un correctif soit
disponible.
