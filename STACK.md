# Centre — stack technique

Les réglages du PC en une seule appli : écran, son, micro, jeu (HUD), affichage, énergie. Un seul exe en fond, une seule icône dans la zone de notification, un grand panneau à onglets. Version 0.1.0. Dépôt public : https://github.com/Desarrh/centre. Licence GPL-3.0-or-later. Présentation publique (anglais) : [README.md](README.md).

## 1. But et direction

- Remplacer **Pénombre** (luminosité, teinte), **Mixeur** (volume par appli, sortie audio) et **HUD** (overlay en jeu) par une seule appli, et y ajouter ce qui touche au matériel du PC : micro, résolution, alimentation.
- Demande de l'utilisateur : « regrouper en un seul bloc, une app lançable, en gros sur mon écran, et que ce soit des paramètres différents ».
- On **réutilise** le code des trois applis (copié avec leur historique de tests), on ne le réécrit pas : `src/ecran/` = Pénombre, `src/son/` = Mixeur, `src/hud/` = HUD.
- Les anciennes commandes marchent toujours : de petits **relais** `Penombre.exe`, `Mixeur.exe`, `Hud.exe` restent aux anciens chemins (Stream Deck, préfixe `n` du Lanceur, mode Dodo de Tâches).
- Principes : exe portable sans admin (DIRECTION.md §2), CPU ~0 % au repos, règle §0 pour les tests ; tout ce que le Centre change revient à la fermeture et à l'urgence, et, après un plantage, au lancement suivant (voir §5 et §8).
- Hors périmètre v1 (validé) : Bluetooth (connexion du casque, batteries) et module Réseau (DNS, consommation par appli ; le ping ICMP du HUD existe déjà) → v2. Le **mode jeu** (scène Jeu) ne se déclenche qu'à la main (refus du déclenchement auto) ; les **fiches par jeu**, elles, s'appliquent au premier plan, comme les profils de Pénombre et Mixeur avant.

## 2. Stack

| Domaine | Choix |
|---|---|
| Langage | Rust 2024 |
| UI | egui 0.37 + winit 0.30, rendu CPU (`softbuffer` + `hdrshot-egui-backend`), comme les autres apps |
| Socle | `socle` v0.1.7, features `ui`, `settings`, `crash`, `instance`, `update`, `testmode` ; `i18n` (`tr!`) toujours compilé |
| Win32 | `windows-sys` 0.61 (GDI, DDC/CI `dxva2`, rampe gamma, loupe, `ChangeDisplaySettingsExW`, `powrprof`, ETW, ICMP, PDH, registre, entrée brute) |
| COM / WinRT | `windows` 0.62 : WASAPI (sessions, `IAudioEndpointVolume` sortie et micros, `IMMNotificationClient`), `IPolicyConfig` (sortie par défaut, non documentée), SMTC (`GlobalSystemMediaTransportControlsSessionManager`) |
| GPU (HUD) | NVML chargé dynamiquement, repli PDH |
| Langues | Français (source) et anglais écrit à la main : `lang/en.txt` + une table par module (`en-micro`, `en-affichage`, `en-energie`, `en-hud`) |
| Relais | `relais/{penombre,mixeur,hud}` : trois mini-crates (~290 Ko en debug) qui partagent `relais/commun.rs` et gardent le marqueur CLI de l'ancienne appli (`PenombreCli`, `MixeurCli`, `HudCli`) |

Commandes : `cargo build --release` et `cargo test` couvrent Centre et les trois relais (`default-members`) ; tests 3 fois de suite avant une release. Le dépôt utilise le tag `socle` v0.1.7 ; `.cargo/config.toml` (non versionné) le remplace par `../socle` en développement : vérifier que `../socle` est au tag avant une release.

Release : `Centre.exe` en asset direct et `centre-<version>-windows-x64.zip` (Centre + relais), chacun avec son digest SHA-256 (GitHub). Installation : `dist\Centre.exe`, relais copiés à la place de `<Dev>\penombre\dist\Penombre.exe`, `<Dev>\mixeur\dist\Mixeur.exe`, `<Dev>\hud\dist\Hud.exe` (anciens exe gardés à côté, `*.ancien-<heure>.exe`).

## 3. Architecture

| Fichier | Rôle |
|---|---|
| `src/main.rs` | Boucle winit, rendu CPU, fenêtre centrée 1200 × 760 cachée à la perte du focus, ligne de commande avant toute fenêtre, instance unique, relance détachée |
| `src/app.rs` | Le panneau (colonne d'onglets + contenu), palette Ctrl+K, aide F1, thème, langue, mise à jour ; liens entre modules : raccourcis, menu de l'icône, **scènes**, **fiches par jeu**, **urgence globale** |
| `src/tray.rs` | Thread de la zone de notification : icône, menu (fourni par `app`), molette sur l'icône, raccourcis globaux (liste réglable), touche « parler » (entrée brute), premier plan (`SetWinEventHook`), `WM_DISPLAYCHANGE`, fin de processus, toast GDI, clé `Run` |
| `src/cli.rs` | Commandes du Centre et des anciennes applis (`--de penombre`, `--de mixeur`, `--de hud`) |
| `src/raccourcis.rs` | Actions globales et analyse « Ctrl+Alt+S » (noms français et anglais, flèches, Fin, Pause, boutons de souris) |
| `src/scenes.rs` | Scènes (données, édition), coupure des notifications (WNF), appel à Vigie |
| `src/jeux.rs` | Fiches par jeu : source unique, dont on déduit les profils de l'écran et du son et les listes du HUD ; résolution et alimentation par jeu |
| `src/stockage.rs` | `%APPDATA%\Centre\<module>.json` (`CENTRE_DIR` pour les essais), reprise des réglages des anciennes applis |
| `src/avis.rs` | File de messages déposés par les modules (toast dans le panneau ou près de l'horloge) |
| `src/essai.rs` | Tests : dossier de réglages temporaire, vérification des tables de langue |
| `src/ecran/` | Pénombre : `model.rs` (règles pures), `ecran.rs` (DDC/CI, rampe, loupe, garde-fou), `panneau.rs` (onglet et décision), `cli.rs` |
| `src/son/` | Mixeur : `audio.rs` (WASAPI), `veille.rs` (notifications COM), `model.rs` (mémoire des volumes, profils), `panneau.rs` (onglet, **bascule automatique**), `cli.rs`, `icones.rs` |
| `src/micro.rs` | Micros (WASAPI, tous coupés ensemble), voyant GDI, maintenir pour parler |
| `src/affichage.rs` | Modes d'affichage (`EnumDisplaySettingsW`, `ChangeDisplaySettingsExW` sans écriture au registre), favoris |
| `src/energie.rs`, `src/energie/win.rs` | Plans d'alimentation, minuterie de mise en veille (durée, heure, fin de la vidéo par SMTC) avec alerte annulable, anti-veille |
| `src/hud/` | HUD : `overlay.rs` (fenêtre GDI sur son thread), `etw.rs`, `images.rs`, `capteurs.rs`, `ping.rs`, `jeux.rs`, `reglages.rs` ; `mod.rs` = onglet et commandes |

Écran, son, micros, affichage et énergie sont derrière un trait avec une implémentation réelle (`Win`) et une factice (`Faux`) ; en mode test, ce sont les factices, et le HUD ne démarre pas (pas d'overlay ni d'ETW). Quelques tests lisent le vrai système (WASAPI, plans, modes d'affichage), sans rien changer. Hors test, si WASAPI ou COM échoue au démarrage, le module concerné passe sur un factice vide et un toast rouge le dit.

**Scènes** : activer une scène note l'état d'avant de chaque module touché, puis applique (écran comme un profil global, sortie, micro, notifications, HUD forcé, plan d'alimentation, minuterie, Vigie `--avant-jeu`). Deuxième appui : tout revient. Une seule scène à la fois. Le profil du jeu au premier plan reste prioritaire sur la scène pour l'écran.

**Fiches par jeu** : une fiche (exe) regroupe écran, volumes, résolution, alimentation et HUD. Les profils de l'écran et du son et les listes du HUD en sont déduits à chaque changement. Résolution et alimentation : appliquées au premier passage du jeu au premier plan, rétablies à la fin de son processus (`WaitForSingleObject` sur un thread). Au premier lancement, les profils de Pénombre, Mixeur et HUD sont convertis en fiches.

## 4. Direction artistique

`socle::theme` (crème / bleu nuit, suit Windows par défaut, bascule soleil/lune). Fenêtre sans bordure 1200 × 760 au centre de l'écran principal ; colonne d'onglets de 210 px (fond `side`, onglet actif `soft` + accent, icônes du socle ; le micro est dessiné dans l'app, absent du socle) ; titre 22, contenu dans une zone défilante. Accueil : boutons de scènes (accent quand active) et cartes 2 colonnes (arrondi 12). Toast GDI bleu nuit près de l'horloge ; voyant du micro rouge `#E53B3B`. Logo : carré bleu nuit, trois curseurs ambré, bleu, vert (`assets/make_icon.py`).

## 5. Conventions

- Réglages : `%APPDATA%\Centre\{centre,ecran,son,micro,hud,affichage,energie,scenes,jeux}.json`, plus `etat.json` (écran, pour `Penombre.exe --etat`), `centre-etat.json` et `garde.json` (rétroéclairage d'origine pendant l'assombrissement).
- Reprise au premier lancement : `%APPDATA%\Penombre\settings.json` → `ecran.json`, `Mixeur` → `son.json`, `HUD` → `hud.json`, et `garde.json` de Pénombre.
- `a-retablir.json` : plan d'alimentation d'avant, notifications d'avant, résolution changée. Écrit dès que le Centre change l'un d'eux, effacé quand tout est revenu ; au lancement suivant un plantage ou un arrêt brutal, le Centre remet tout et le dit.
- Instance unique `Centre`, `crash.log`, mise à jour `Desarrh/centre` (asset `windows-x64.zip`), recherchée au plus une fois par 24 h à l'ouverture du panneau.
- Relais : cherchent `<Dev>\centre\dist\Centre.exe` à côté des anciennes applis, ou `CENTRE_EXE` (essais). Vigie : `<Dev>\vigie\dist\Vigie.exe`, appelée seulement si le fichier existe.
- Démarrage avec Windows : `HKCU\…\Run\Centre = "<exe>" --demarrage` ; les valeurs `Penombre`, `Mixeur` et `HUD` sont retirées.
- Mode test (`SOCLE_TEST=1`) : écran, audio, micros, affichage et énergie factices ; ni icône, ni raccourci, ni overlay, ni voyant ; fenêtre invisible. `CENTRE_CAPTURE=x.png` capture puis quitte, `CENTRE_ONGLET=<onglet>` choisit l'onglet. Les tests unitaires écrivent dans un dossier temporaire (jamais `%APPDATA%`).
- Langue : celle de Windows par défaut (réglage dans l'onglet Réglages ou Ctrl+K).

## 6. Fonctionnalités

- **Panneau** : 8 onglets (Ctrl+1…8), palette Ctrl+K, aide F1, Échap ou clic ailleurs pour fermer, thème, langue (français, anglais).
- **Icône** : clic = panneau, molette = volume général, clic droit = niveaux d'écran, scènes, sortie suivante, micro, HUD, urgence, quitter. Infobulle : écran, son, scène, micro.
- **Raccourcis globaux** (réglables, onglet Réglages) : Ctrl+Alt+C panneau, Ctrl+Alt+Fin / ↑ / ↓ écran, Ctrl+Alt+S sortie, Ctrl+Alt+H HUD, Ctrl+Alt+M micro, Ctrl+Alt+G mode jeu, Ctrl+Alt+Pause **urgence globale** (écran remis aussitôt sur le thread de l'icône, puis résolution, alimentation, micro, scène).
- **Écran** (Pénombre) : niveaux avec aperçu au survol, curseur unique, teintes, zéro bleu, automatique (heures ou coucher du soleil), encore 15 min, pause, noir pur ; **réapplication** de la rampe 3 s après le passage d'un jeu à fiche et à chaque changement d'affichage.
- **Son** (Mixeur) : sorties, volume général, une ligne par app avec vumètre, mémoire des volumes, **bascule automatique** casque/repli au branchement.
- **Micro** : tous les micros coupés ensemble, voyant rouge dans un coin, **maintenir pour parler** (touche ou bouton de souris, entrée brute).
- **Jeu** : mode jeu (scène Jeu), HUD (réglages de l'ancien menu), fiches par jeu.
- **Affichage** : mode actuel, favoris en un clic, tous les modes ; changement pour la session (pas au registre), rétabli par « Rétablir », l'urgence, la fin du jeu ou la sortie du Centre.
- **Énergie** : plans (alias français/anglais), minuterie de veille (durée, heure, fin de la vidéo par SMTC) avec alerte annulable 60 s avant, anti-veille (durée, jusqu'à l'arrêt, tant qu'un exe tourne, écran allumé en option).
- **Scènes** : Jeu (écran éclairé, notifications coupées, HUD, Vigie), Film (Soir, notifications coupées), Dodo (Nuit, veille dans 60 min), Travail (écran normal) ; modifiables.

Mesures (release, mode test invisible, 10/12/2026) :

| Mesure | Valeur |
|---|---|
| Exe | 7,2 Mo ; relais 245 Ko chacun |
| Démarrage + 8 images + capture PNG (la fenêtre est utilisable avant) | 464 ms |
| RAM privée / ensemble de travail (panneau ouvert) | 20,1 Mo / 35,6 Mo |
| Temps CPU consommé en 20 s, panneau ouvert sur l'Accueil, mode test (sans HUD) | 0 ms |
| Tests | 66, sur matériel factice (+ lectures seules : WASAPI, plans, modes d'affichage) |

## 7. Intégrations

| Appelant | Comment |
|---|---|
| Stream Deck | anciens boutons inchangés (relais) ; nouveaux : `Centre.exe --scene jeu`, `--micro basculer`, `--urgence`… |
| Lanceur (préfixe `n`) | `C:\Dev\penombre\dist\Penombre.exe` = relais, marqueur `PenombreCli` gardé |
| Tâches (mode Dodo) | `Penombre.exe --niveau nuit` via le relais |
| Vigie | scène Jeu : `Vigie.exe --avant-jeu` / `--apres-jeu` si Vigie est là |
| Ultimate | le HUD lit sa bibliothèque pour reconnaître les jeux |

## 8. Limites connues

- **Non vérifié sur le vrai matériel** (règle §0) : rampe et DDC, sortie et volumes réels, micros coupés, voyant, touche « parler », changement de résolution, plans, mise en veille, anti-veille, coupure des notifications, overlay et ETW du HUD, raccourcis globaux.
- Coupure des notifications : état WNF non documenté de l'assistant de concentration ; sans effet garanti sur « Ne pas déranger » de Windows 11 récent (ignoré en silence).
- Après un plantage, plan, notifications et résolution sont remis **au lancement suivant** (`a-retablir.json`), pas avant. Un micro coupé par le Centre reste coupé (choix : vie privée) ; le voyant le montre au lancement suivant.
- Fin d'un jeu non détectée si `OpenProcess(SYNCHRONIZE)` est refusé (anti-triche) : sa résolution et son plan restent jusqu'à l'urgence ou la fermeture du Centre (limite reprise de Mixeur).
- Images par seconde du HUD : demandent l'admin ou le groupe « Utilisateurs du journal de performances » (le compte de l'utilisateur y est) ; sinon « — (droits ETW) ».
- Le HUD garde une minuterie de 500 ms et un ping toutes les 2 s même caché (comportement repris de HUD) ; la table ETW est bornée (processus muets oubliés).
- L'urgence remet écran, scène, résolution, alimentation et micros (s'ils ont été coupés par le Centre), pas les volumes.
- Langue par défaut = celle de Windows (ici l'anglais) ; le français se choisit dans Réglages.
- Commandes transmises à l'instance ouverte : le relais répond « ok » sans connaître le résultat (comme Pénombre avant). Les commandes du son tournent dans le processus appelant (résultat exact).
- Mode test : le HUD n'a pas de fenêtre, `basculer` y répond toujours « affiché ».

## 9. Pistes (à valider)

- v2 : Bluetooth (casque en un clic, batteries avec alerte à 15 %), Réseau (DNS, appli qui consomme). Le « ping du serveur du jeu » demanderait l'admin (statistiques TCP) et ne voit pas l'UDP : à reformuler.
- Commandes encore à documenter côté README : `--veille-a`, `--profil`, `--pause`, `--noir`, `--report` (anciennes commandes de Pénombre et Mixeur, inchangées).
