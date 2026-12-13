---
title: Architecture
layout: default
parent: Accueil
nav_order: 4
---

# Architecture
{: .no_toc }

## Table des matières
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Vue d'ensemble

BlueCaster apporte à Windows des codecs Bluetooth de haute qualité, sans pilote noyau.

- **Codecs** : LHDC V5, LDAC, aptX Adaptive, aptX HD, aptX Low Latency, aptX, Opus, AAC, SBC XQ et SBC, ainsi que LC3 via LE Audio (expérimental).
- **Pile Bluetooth de Windows** : ne prend en charge que SBC, l'aptX classique et AAC (Windows 11 uniquement) pour A2DP. BlueCaster ajoute les autres.
- **Transport** : **BTstack + WinUSB**. Tout s'exécute en mode utilisateur, sans signature de pilote.
- **Langage** : BlueCaster 2.0 est écrit en Rust.
  - Les bibliothèques C qui ne peuvent pas être remplacées (BTstack et les encodeurs des codecs) sont compilées depuis les sources et appelées via de petites crates FFI.
  - Tout le reste est en Rust, y compris l'encodeur SBC.

## Processus

BlueCaster s'exécute sous la forme de trois programmes au plus :

| Programme | S'exécute | Rôle |
|:--------|:-----|:-----|
| `bluecaster-core.exe` | Tant que BlueCaster fonctionne (démarré par la fenêtre, le menu Démarrer ou **Démarrer avec Windows**) | Bluetooth, capture et encodage audio, profils et paramètres, icône de la zone de notification et son menu, serveur IPC. `--cli` exécute ce même cœur depuis une console |
| `bluecaster.exe` | Uniquement tant qu'une fenêtre est ouverte (se termine 3 minutes après la fermeture de la dernière) | La fenêtre principale et le volet de la zone de notification (Rust, GPUI). Ne conserve aucun état propre |
| `bluecaster-driver.exe` | Le temps d'un changement de pilote ou d'une importation de clés, avec les droits administrateur (UAC) | Attribue WinUSB à un adaptateur, restaure le pilote précédent de l'adaptateur, ou lit les clés de liaison que le Bluetooth de Windows conserve pour un adaptateur (`windows-keys`), puis se termine |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TB
    ui["bluecaster.exe :<br>fenêtre et volet de la<br>zone de notification<br>(GPUI)"]
    src["Audio Windows :<br>bouclage système /<br>périphérique virtuel /<br>une application"]
    subgraph core["bluecaster-core.exe"]
        ctl["Menu de la zone de notification /<br>serveur IPC / CLI (--cli)"] --> svc["Service du cœur :<br>machine à états de la connexion,<br>choix du codec, profils,<br>reconnexion"]
        svc --> cap["Capture WASAPI"]
        cap -- PCM --> enc["Pipeline d'encodage :<br>LDAC / famille aptX / LHDC V5 /<br>Opus / AAC / SBC"]
        enc --> bt["BTstack :<br>HCI / L2CAP / AVDTP /<br>A2DP / AVRCP"]
    end
    ui <-->|"canal nommé<br>par utilisateur"| ctl
    src --> cap
    bt -->|"WinUSB (nusb)"| usb["Adaptateur Bluetooth USB<br>(pilote WinUSB)"]
    usb -. Bluetooth .-> hp["Casque / enceintes"]
    usb -.-|SetupAPI| drv["bluecaster-driver.exe (élevé) :<br>attribuer / restaurer WinUSB,<br>lire les clés de liaison de Windows"]
```

- **Le cœur n'est pas un service Windows.**
  - Le cœur s'exécute comme un processus ordinaire de l'utilisateur connecté, car le bouclage WASAPI capture l'audio de la session de cet utilisateur.
  - Un mutex par session limite le cœur à une seule instance. Relancer le cœur ouvre la fenêtre.
- **La zone de notification appartient au cœur.**
  - Le menu du clic droit sur l'icône (ouvrir, les 10 premiers appareils, déconnecter, quitter) s'ouvre immédiatement, sans démarrer la fenêtre.
  - Un clic gauche ouvre le volet ou la fenêtre principale, selon les Paramètres.
- **La fenêtre ne fait qu'afficher l'état.**
  - La fenêtre reçoit un instantané de l'état du cœur, puis chaque modification.
  - La fermeture de la fenêtre, ou son plantage, n'arrête pas l'audio.
  - Fermer la fenêtre ne fait que la masquer : la rouvrir depuis la zone de notification est donc instantané.
- **La ligne de commande utilise le même cœur.** `bluecaster-core.exe --cli` exécute le cœur sans zone de notification ni IPC. Le test avec l'émulateur utilise ce mode.

## Transport : BTstack + WinUSB

BlueCaster contourne entièrement la pile Bluetooth de Windows et communique directement avec un adaptateur Bluetooth USB.

- **WinUSB** : le pilote USB générique signé par Microsoft.
- **BTstack** : une pile Bluetooth à code source disponible (licence non commerciale). BTstack implémente HCI, L2CAP, AVDTP et A2DP en mode utilisateur.

**Avantages** :
- Aucun coût de signature de pilote
- Pas besoin du mode de signature de test
- Pas besoin de désactiver le Secure Boot
- Tout le code s'exécute en mode utilisateur (débogage plus facile)

**Contreparties** :
- Nécessite un adaptateur Bluetooth USB dédié (distinct du Bluetooth intégré de Windows)
- Tant que l'adaptateur utilise WinUSB, le Bluetooth de Windows ne peut pas s'en servir
- L'adaptateur USB trouve les appareils par une recherche (GAP inquiry), ou l'utilisateur saisit l'adresse d'un appareil à la main

**Fonctionnement** :
1. L'utilisateur attribue WinUSB à un adaptateur Bluetooth USB, dans l'application (**Adaptateur > Remplacer par le pilote WinUSB**, voir [Attribution du pilote](#driver-assignment)) ou avec Zadig
2. La crate `hci-transport` ouvre l'adaptateur via WinUSB avec `nusb` et le connecte à BTstack comme transport HCI
3. BTstack envoie des commandes HCI pour initialiser le contrôleur Bluetooth
4. Pour les adaptateurs Realtek, Intel et Broadcom, BlueCaster envoie le firmware si nécessaire
5. BTstack établit une connexion ACL et ouvre des canaux L2CAP (PSM 0x0019)
6. La signalisation AVDTP découvre les SEP distants et négocie les codecs
7. L'audio encodé est envoyé sous forme de paquets média AVDTP sur L2CAP

```mermaid
sequenceDiagram
    participant App as BlueCaster (BTstack)
    participant Ad as Adaptateur USB
    participant Sink as Casque
    App->>Ad: Ouverture via WinUSB,<br>reset / init HCI
    opt Realtek, Intel, Broadcom
        App->>Ad: Envoi du firmware
    end
    App->>Sink: Connexion ACL
    Note over App,Sink: SSP Just Works à la première connexion<br>(clé de liaison enregistrée)
    App->>Sink: Canal L2CAP, PSM 0x0019<br>(signalisation AVDTP)
    App->>Sink: AVDTP DISCOVER / GET_CAPABILITIES
    Sink-->>App: Stream endpoints et codecs
    App->>Sink: SET_CONFIGURATION<br>(codec choisi), OPEN, START
    loop Pendant la diffusion
        App->>Sink: Paquets média AVDTP sur L2CAP
    end
```

### Étapes de récupération USB

Le transport USB conserve les étapes de récupération dont les vrais adaptateurs avaient besoin en v1. La session suivante trouve ainsi un contrôleur au repos :

- Réinitialise les pipes d'événements et ACL à l'ouverture de l'adaptateur
- Retente une lecture d'événement échouée
- Applique un délai d'expiration aux commandes HCI
- Envoie HCI Reset à la fermeture de l'adaptateur, sauf à un contrôleur encore dans son bootloader

## Structure des crates

Le code forme un seul workspace Cargo (`Cargo.toml` à la racine du dépôt) en cinq couches.

- Chaque couche ne dépend que des couches inférieures.
- **Bibliothèques** : `app/src/crates/`.
- **Programmes** : `app/src/core`, `app/src/ui` et `app/src/driver`.
- La crate `aptx-adaptive`, intégrée au dépôt, est une dépendance par chemin de `codec` et reste hors du workspace.
- Seules les crates `*-sys` et `win-sys` peuvent contenir du code `unsafe`. Toutes les autres crates ont `#![forbid(unsafe_code)]`.

| Couche | Crate | Rôle |
|:------|:------|:-----|
| 1. FFI | `btstack-sys` | Compile BTstack avec `cc` (MSVC), déclarations FFI écrites à la main et enveloppes sûres, `btstack_config.h`. BTstack ne peut être appelé que sur le thread de sa boucle d'exécution : le jeton `Stack`, `!Send`, l'impose |
| 1. FFI | `ldac-sys`, `openaptx-sys`, `fdkaac-sys`, `lhdcv5-sys`, `opus-sys`, `lc3-sys` | Compilent les encodeurs C et les exposent ; une crate par bibliothèque, pour que chaque licence reste séparée |
| 1. FFI | `win-sys` | API Win32 sans bibliothèque Rust : MMCSS, le périphérique audio par défaut (IPolicyConfig), l'API WLAN (AFH), les notifications d'alimentation, la clé Run, les touches multimédias, la DACL du canal nommé, l'élévation, l'attribution du pilote WinUSB (SetupAPI) et le Bluetooth propre à Windows (ses radios, ses appareils associés et ses clés de liaison) |
| 2. Composants | `hci-transport` | HCI sur USB (« H2 ») avec `nusb`, et H4 sur TCP vers un contrôleur virtuel (`tools/emu`) |
| 2. Composants | `aptx-adaptive` | L'encodeur aptX Adaptive en Rust (intégré au dépôt depuis AKS-Logic/aptx-adaptive-linux, MIT) |
| 2. Composants | `codec` | Le trait `Encoder`, l'encodeur SBC (portage en Rust de celui de Bluedroid), les enveloppes sûres des encodeurs C, l'analyse des Codec Information et le choix du codec |
| 2. Composants | `audio-capture` | Capture WASAPI (crate `wasapi`) : bouclage système, périphérique virtuel, une application (bouclage de processus) ; listes des périphériques et des applications, signal de test, volume par application (Mélangeur de volume) |
| 2. Composants | `pcm-link` | PCM entre deux processus : un anneau sans verrou en mémoire partagée et un événement de réveil |
| 2. Composants | `voice-link` | Le son du micro du casque (mode développeur) : PCM mono joué sur le périphérique de sortie choisi (WASAPI), la capture mixée en mono pour le sens montant et les codecs vocaux CVSD / mSBC / LC3-SWB sur les charges SCO |
| 2. Composants | `le-audio` | LE Audio : la logique sans BTstack ni Windows (assigned numbers, LTV, PDU PACS / ASCS, préréglages, modèles CSIP / VCP / MCP / CCP) |
| 3. Moteur | `session-host` | Exécute le travail lié à la session (listes de périphériques, capture, lecture) derrière une seule façade, `SessionHost`, soit dans le processus du cœur, soit dans l'agent de session (`--session-agent`) via un canal nommé |
| 3. Moteur | `bt-host` | Exécute BTstack sur son propre thread, piloté par des commandes et des événements typés : GAP, A2DP Source, AVRCP, SDP, canaux RFCOMM pour le relais (`rfcomm.*`), clés de liaison, services SDP d'un appareil, AFH, chargement du firmware et chargeurs de puce (`bringup`), sonde de puce et scripts de puce, capture HCI (`.pklg`), LE Audio (`le/`) |
| 3. Moteur | `pipeline` | Anneaux PCM, conversion de format, downmix, encodage, charges utiles média, cadencement, ABR |
| 4. Cœur | `bluecaster-core` (répertoire `core`) | La machine à états, les reconnexions, la veille / reprise, les profils, les paramètres et la migration depuis la v1, la synchro du volume, la coupure de la sortie, la recherche de mises à jour, le téléchargement du firmware Realtek, le client du test avec récepteur, les statistiques, les protocoles des fabricants (`vendor/`) |
| 4. Cœur | `ipc` | Les types du protocole partagés par le cœur et la fenêtre (serde ; types TypeScript générés avec `ts-rs`) et le découpage en trames sur le canal nommé |
| 4. Cœur | `ui-model` | La logique de la fenêtre sans la fenêtre : l'état du cœur tel que la fenêtre le voit, les traductions, la mise en forme et les règles des écrans. Un simple `cargo test` couvre l'ensemble |
| 4. Cœur | `ui-host` | Le travail du processus de la fenêtre hors interface : la connexion au cœur, les mises à jour depuis l'application (signatures vérifiées avec `minisign-verify`), le module complémentaire de service, la gestion de l'instance unique et le journal |
| 5. Programmes | `bluecaster-core-exe` (`app/src/core`) | `bluecaster-core.exe` : cœur, zone de notification (`tray-icon` sur une boucle d'événements `tao`), serveur IPC, `--cli` |
| 5. Programmes | `bluecaster-ui` (`app/src/ui`) | `bluecaster.exe` : les écrans, les contrôles et le thème, construits sur GPUI (`gpui-kit`), et la fenêtre du volet de la zone de notification |
| 5. Programmes | `bluecaster-driver` (`app/src/driver`) | `bluecaster-driver.exe` : le programme d'aide exécuté avec élévation |

## Trajet audio et threads

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    out["Sortie audio du système<br>(bouclage / périphérique virtuel / une application)"]
    out --> cap["thread capture :<br>WASAPI, piloté par événements<br>(généralement float32, 44.1–96 kHz)"]
    cap -->|"anneau sans verrou (PCM)"| enc["thread encode :<br>conversion, downmix, encodeur,<br>charge utile média + en-tête RTP, ABR"]
    enc -->|"anneau sans<br>verrou (paquets)"| stack["thread bt-runloop : BTstack → AVDTP → L2CAP → HCI"]
    stack --> usb["hci-transport → WinUSB → adaptateur Bluetooth USB → radio"]
    usb -.-> hp["Casque / enceintes"]
```

| Thread | Priorité | Travail |
|:-------|:---------|:-----|
| capture | MMCSS « Audio » | Lit WASAPI ; comble les passages silencieux par du silence |
| encode | MMCSS « Pro Audio » | Convertit le PCM dans le format d'entrée de l'encodeur, encode des blocs d'encodeur complets (le reste attend le tour suivant) et regroupe les trames en charges utiles média, par tours d'environ 10 ms, pour que les paquets partent régulièrement |
| bt-runloop | -- | La boucle d'exécution de BTstack ; envoie un paquet en file d'attente dès que L2CAP le permet. À chaque mise en file d'un paquet, la file d'envoi (64 paquets) abandonne les paquets qui ont attendu 100 ms (350 ms quand l'adaptateur n'abandonne pas de paquets), les plus anciens d'abord. Seuls les paquets du canal média sont abandonnables (flushable) : l'adaptateur abandonne celui qu'il n'a pas pu livrer en 100 ms |
| USB | -- | Transferts WinUSB : trois lectures en cours sur chaque pipe IN (événements, données ACL), un écrivain pour les commandes et un pour les données ACL (jusqu'à 8 transferts en cours) |
| core | Normale | Machine à états, IPC (tokio ; les files du relais RFCOMM par connexion), paramètres, statistiques (4 Hz), recherche de mises à jour |

- **Ni allocation ni verrou** : une fois un flux lancé, le trajet audio n'alloue aucune mémoire et ne prend aucun verrou.
- **Statistiques** : des compteurs atomiques que le cœur lit quatre fois par seconde.
- **Accès à BTstack** : BTstack n'est pas thread-safe. Les autres threads lui envoient donc des commandes, qui s'exécutent sur le thread bt-runloop.

## Cœur et IPC

La fenêtre communique avec le cœur via le canal nommé de l'utilisateur `\\.\pipe\bluecaster-<user SID>`. La DACL du canal n'admet que cet utilisateur. Les messages sont des trames JSON préfixées par leur longueur.

### Séquence de connexion

1. La fenêtre envoie `hello { protocol, client }`.
   - Un cœur avec une autre version de protocole répond `reject`. La fenêtre indique alors que les deux programmes proviennent de versions différentes.
   - Sinon, le cœur répond `welcome { protocol, server, features }`. `features` nomme les ajouts au protocole (`rfcomm`).
2. Le cœur envoie un `snapshot` : son état complet (adaptateur, appareils, flux, profils, paramètres, mise à jour) et un numéro de révision.
3. Le cœur envoie ensuite des `event` avec les modifications. Si la fenêtre manque une révision, la fenêtre récupère un nouvel instantané.
4. Chaque action est une `request { id, method, params }`, à laquelle répond une `response { id, result | error }`. Les groupes de méthodes sont `state.*`, `stream.*`, `device.*`, `profile.*`, `settings.*`, `adapter.*`, `audio.*`, `diag.*`, `receiver.*`, `rfcomm.*` et `app.*`.

### Erreurs, abonnements et autres clients

- **Autres programmes** : ils utilisent le même canal ; voir [Intégration (IPC)](integration).
- **Ancien nom du canal** : les versions antérieures à la 3.0.0 nommaient le canal `\\.\pipe\a2dpwb-<user SID>`. Le cœur sert aussi ce nom pendant au moins 6 mois après la 3.0.0.
- **Erreurs** : ce sont des codes avec paramètres (par exemple `adapter.driver_missing`), et non des textes. La fenêtre les traduit et affiche la correction à côté du message.
- **Données à haut débit** (qualité de liaison, journal) : envoyées uniquement tant qu'un écran y est abonné.

### Machine à états de la connexion

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting: Démarrer
    Connecting --> Streaming: flux démarré
    Connecting --> Idle: arrêté
    Connecting --> Error: échec init /<br>connexion / codec
    Streaming --> Reconnecting: connexion perdue
    Reconnecting --> Streaming: reconnecté
    Reconnecting --> Error: échec de la reconnexion
    Streaming --> Idle: Arrêter
    Error --> Connecting: Relancer
```

| Situation | Tentatives |
|:----------|:-----------|
| Connexion échouée | Jusqu'à 3 |
| Liaison perdue | Jusqu'à 3 |
| Liaison perdue après un redémarrage de la pile (après une veille, ou après qu'un adaptateur a cessé de fonctionner) | Jusqu'à 10 |

Lorsque le PC se met en veille, le cœur arrête BTstack sans compter la liaison perdue comme un échec. Le cœur se reconnecte à la sortie de veille.

## Attribution du pilote {#driver-assignment}

Windows 8 et ultérieur incluent le pilote WinUSB signé par Microsoft (`winusb.inf`). `bluecaster-driver.exe` fait, via SetupAPI, ce que fait « Mettre à jour le pilote > Choisir parmi une liste > WinUsb Device » dans le Gestionnaire de périphériques :

1. Ouvrir l'adaptateur par son identifiant d'instance de périphérique.
2. Écrire une valeur `DeviceInterfaceGUIDs` dans ses `Device Parameters`, afin que WinUSB enregistre une interface de périphérique pour lui.
3. Sélectionner le modèle « WinUsb Device » de `%SystemRoot%\INF\winusb.inf` et l'installer avec `DiInstallDevice`.
   - Le pilote intégré à Windows est signé : aucun certificat n'est donc installé.
   - Zadig / libwdi, au contraire, signent un INF généré avec un certificat auto-signé.
4. **Restauration** : supprimer le périphérique (`DiUninstallDevice`) et le réénumérer.
   - Windows choisit alors de nouveau le pilote le mieux classé (normalement `BthUSB` ou le pilote du fabricant).
   - Le pilote précédent de l'adaptateur est consigné dans le dossier des paramètres (`driver\`) et comparé au résultat après la restauration.
   - `restore --records <folder>` restaure tous les adaptateurs consignés en une seule exécution élevée. Le programme de désinstallation l'utilise après avoir demandé l'accord de l'utilisateur.

**Élévation** :
- Le cœur ne s'exécute jamais en administrateur.
- Pour une attribution ou une restauration, le cœur démarre le programme d'aide avec une invite UAC (`ShellExecuteEx` "runas") et lit le résultat JSON du programme d'aide.
- Lister les adaptateurs et leur pilote ne nécessite aucune élévation.

```mermaid
sequenceDiagram
    participant Core as bluecaster-core
    participant Drv as bluecaster-driver (élevé)
    participant Win as Windows (SetupAPI)
    Core->>Drv: lancement avec une invite UAC
    alt Attribuer
        Drv->>Win: DeviceInterfaceGUIDs<br>dans Device Parameters
        Drv->>Win: installer winusb.inf<br>(WinUsb Device)
    else Restaurer
        Drv->>Win: supprimer le périphérique<br>et le réénumérer
        Win->>Win: choisit de nouveau<br>son meilleur pilote
    end
    Drv-->>Core: résultat (JSON)
```

## Modules principaux

### Choix du codec (`codec::caps`)

`codec::caps` lit ce que propose l'appareil distant et décide du codec, de la fréquence d'échantillonnage et de la qualité de la diffusion.

- **Capacités de l'appareil distant** : analyse les éléments standard SBC et AAC et les codecs constructeur.
  - L'aptX LL est reconnu sous ses deux Vendor IDs.
  - L'aptX Adaptive est reconnu pour les récepteurs R1 et R2, et n'est utilisable qu'en 48 kHz stéréo.
- **Choix du codec** : Auto prend le codec de meilleure qualité sonore que propose l'appareil distant.
  - Si l'appareil distant ne propose pas un codec demandé, le codec que prendrait Auto le remplace. Les profils se replient toujours ainsi (depuis l'issue #86). La ligne de commande ne se replie qu'avec `--fallback` et signale sinon une erreur.
  - Un codec choisi sur sa carte alors que l'appareil distant ne le propose pas (le `codec_forced` du profil) est demandé quand même, sans repli (`RemoteCaps::forcing`).
  - Un codec dont la carte propose plus que ce qu'annonce l'appareil distant (`unlisted_options`) est configuré à partir de `RemoteCaps::unlisted`.
- **Réglage de sélection automatique** (`auto_codec`, Codecs > Sélectionner automatiquement le codec pris en charge de meilleure qualité) : tant que ce réglage est activé, chaque profil A2DP diffuse en Auto, avec les réglages par défaut d'Auto.
  - Un seul réglage pour tous les appareils depuis le schéma 5.
  - Le profil de l'appareil garde le codec choisi pour le moment où ce réglage sera désactivé.
- **Ordre des codecs** : suit l'ordre que l'utilisateur a défini en faisant glisser les cartes de l'appareil (le `codec_order` du profil ; `codec::AutoOrder`, vide pour la meilleure qualité sonore d'abord).
  - L'ordre s'applique au choix d'Auto et au repli d'un codec choisi, y compris avec la sélection automatique.
  - FastStream, Opus 05 et SSC ne sont jamais choisis par Auto ni utilisés comme repli.
- **Fréquence d'échantillonnage de la famille aptX** : 44,1 ou 48 kHz, parmi les fréquences annoncées par l'appareil distant. WASAPI rééchantillonne la capture.
  - L'aptX Adaptive utilise 48 kHz. Il utilise 96 kHz quand 96 kHz est choisi, que la qualité est Haute et que le récepteur est R2 et annonce 96 kHz.
- **Fréquence d'échantillonnage réglée sur Auto** (sélection automatique comprise) : demande 48 kHz. Si le récepteur n'annonce pas 48 kHz, le sélecteur de chaque codec prend la meilleure fréquence annoncée (issue #86 : ni la plus élevée annoncée, ni la fréquence de mixage de Windows).
- **Qualité** : la qualité du profil correspond aux niveaux que propose le codec (`Quality::for_codec`, issue #86) :

  | Codec | Qualités |
  |:------|:---------|
  | LDAC | Haute / Moyenne (`sq`) / Basse (`mq`) |
  | LHDC V5 | Haute / Moyenne-haute (`mhq`) / Moyenne (`sq`) / Basse (`mq`) |
  | aptX Adaptive | Haute / Faible latence |
  | Tous les autres codecs | Haute (le débit le plus élevé que l'appareil accepte) |

  Une qualité que le codec n'a plus (Standard / Mobile d'aptX Adaptive, niveaux inférieurs d'AAC) fonctionne comme Haute.
- **Capacités consignées** : pour chaque codec proposé par l'appareil, `codec::caps` consigne ce que l'appareil annonce (`KnownCodecs.caps` : fréquences d'échantillonnage, profondeurs de bits, débit maximal ; `RemoteCaps::listed_*`). Les réglages du codec ne proposent alors que ces valeurs. La plage de bitpool de SBC était déjà consignée.

<details markdown="1">
<summary>Mise à niveau depuis les bêtas de la 2.0.2</summary>

Les bêtas de la 2.0.2 avaient un seul ordre des codecs pour tous les appareils, l'`auto_order` de settings.json. Ce réglage est désormais ignoré.

</details>

### Hôte Bluetooth (`bt-host`)

**Responsabilités** :

- **Pile**
  - Exécuter BTstack avec le transport HCI USB (ou TCP) sur son propre thread
  - Enregistrer les stream endpoints : codecs constructeur (LDAC, aptX HD, aptX, aptX LL, LHDC V5, FastStream, Opus, Opus 05, aptX Adaptive, SSC) plus SBC (également utilisé par SBC XQ) et AAC : 12 en tout (`MAX_NR_AVDTP_STREAM_ENDPOINTS` de BTstack)
  - Enregistrer les enregistrements SDP : A2DP Source, AVRCP Controller, AVRCP Target et HFP Audio Gateway (uniquement pour le niveau de batterie, tant que ce réglage est activé)
- **Connexions**
  - Gérer l'association SSP (Just Works, General Bonding ; clés de liaison conservées)
  - Fermer une connexion à moitié ouverte après un dépassement du délai de connexion, pour que les nouvelles tentatives fonctionnent
  - Retenter une connexion échouée (jusqu'à 3 tentatives) et distinguer les causes : pas de réponse, liaison muette, liaison fermée par l'appareil distant, authentification
  - Supprimer une clé de liaison que l'appareil ne connaît plus et refaire l'association
  - GAP inquiry pour la recherche d'appareils
- **Contrôle audio et qualité de liaison**
  - Volume absolu AVRCP et boutons du casque
  - Classification des canaux AFH par l'hôte et lectures RSSI / AFH pour la vue Qualité de liaison
- **Chargement du firmware**
  - Realtek et Broadcom via les pilotes de chipset de BTstack
  - Intel (bootloaders legacy et TLV) en Rust sur l'interface commune des chargeurs de puce (`bringup`)
  - L'écran Adaptateur affiche la progression du chargement pendant le démarrage de l'adaptateur
- **Mode développeur**
  - La sonde de puce : ce qu'un adaptateur répond à des commandes de lecture standard, sous forme de rapport JSON dans `logs\probe\`
  - Les scripts de puce : des requêtes écrites sous forme de texte, exécutées sur un adaptateur sous WinUSB
  - Les services SDP qu'annonce un appareil connecté
- **Capture HCI** (`.pklg`), y compris l'établissement de la connexion lorsque la capture démarre en cours de connexion

**Principales API BTstack utilisées** :
- `a2dp_source_create_stream_endpoint()` — Enregistrer les endpoints des codecs
- `a2dp_source_establish_stream()` — Se connecter au récepteur A2DP
- `a2dp_source_set_config_other()` — Configurer un codec propre à un constructeur
- `a2dp_source_stream_send_media_payload_rtp()` — Envoyer l'audio encodé avec un en-tête RTP (LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus)
- `a2dp_source_stream_send_media_packet()` — Envoyer des paquets média bruts sans en-tête RTP (aptX, aptX LL, FastStream), ou avec l'en-tête RTP propre à BlueCaster (aptX Adaptive)

### Capture audio (`audio-capture`)

Capture l'audio en temps réel avec Windows Audio Session API (WASAPI).

- **Sources** : bouclage système du périphérique de sortie par défaut, bouclage d'un périphérique (virtuel) choisi, ou bouclage de processus d'une application et de ses processus enfants (Windows 10 build 19041 ou ultérieur)
- **Format** : fournit le format de mixage du mode partagé du périphérique (généralement float32). Le pipeline le convertit pour l'encodeur.
- **Mode Application** : attend le démarrage de l'application et reprend sa capture après un redémarrage
- **Volume des applications** (`mixer`) : règle le volume et la coupure du son d'une application sur la sortie par défaut, comme le fait le mélangeur de volume de Windows.
  - Le volume d'une session se répercute sur la capture en bouclage.
  - C'est vrai même pendant que le cœur coupe cette sortie lors d'un flux en Bouclage système (`bluecaster-core::mute_output`).

### Protocoles des fabricants (`bluecaster-core::vendor`)

Certains écouteurs ne proposent un codec ou un débit qu'une fois que l'application du fabricant a activé un mode via le propre service RFCOMM des écouteurs. Un module par fabricant fait de même par la liaison de BlueCaster et reconnaît les écouteurs à l'identifiant du fabricant dans leur enregistrement Device ID. Sans cet enregistrement, le module les reconnaît à un service que seuls les écouteurs de ce fabricant proposent. Le module ne se fie jamais au nom de l'appareil, car l'utilisateur peut le modifier.

| Fabricant | S'exécute quand | Ce que fait le module |
|:-------|:----------|:---------------------|
| **Huawei / Honor** | Un profil demande LDAC et les écouteurs ne l'annoncent pas. Jamais pour Auto | Active le mode « priorité à la qualité sonore » des écouteurs, puis se reconnecte. Si LDAC n'apparaît toujours pas, le module désactive de nouveau ce mode sur les écouteurs où il l'était |
| **OPPO** | LHDC V5 diffuse (choisi ou par Auto) | Demande une fois le Hi-Res aux écouteurs et se reconnecte une fois pour lire ce qu'ils annoncent alors. Le résultat est enregistré avec les codecs de l'appareil (`device_codecs.json`) jusqu'à ce que `device.forget_codecs` l'efface |

Développeur > Flux > Fabricants détermine quand chaque module s'exécute (Automatique, Toujours, Jamais) et propose les options propres au fabricant.

### Associations (`link_keys`, `win-sys::bt_keys`)

- **Clés de liaison** : enregistrées dans `link_keys.txt`.
- **Importation depuis Windows** : lors de l'ajout d'appareils, le cœur peut importer les clés que le Bluetooth de Windows a enregistrées pour l'adaptateur qu'utilise désormais BlueCaster.
  - `bluecaster-driver.exe windows-keys` les lit (une seule invite UAC).
  - Les clés que BlueCaster possède déjà sont conservées.
  - Les appareils audio importés sont enregistrés sous leur nom dans Windows.
- **Mode développeur** : affiche la clé de liaison d'un appareil et les services SDP que l'appareil annonce.

#### Chiffrement des fichiers de clés

- Les fichiers de clés de `pairing\` (clés de liaison, liaisons LE, ensembles coordonnés, clés LE reprises de Windows, clés de Windows remplacées) sont chiffrés avec DPAPI pour l'utilisateur Windows (`win-sys::dpapi`).
- Les autres utilisateurs ne peuvent pas les lire, pas plus qu'un autre PC si les fichiers y sont copiés.
- Les fichiers en clair des versions précédentes sont lus puis réécrits chiffrés.
- Un fichier impossible à déchiffrer est conservé sous `<nom>.undecryptable`, et ses appareils sont associés de nouveau.
- BlueCaster gère lui-même le TLV LE de BTstack (le `TlvStore` de `btstack-sys`, avec le contenu qu'écrivait `btstack_tlv_windows`).
- `keys_for_windows.json`, que le programme d'aide lancé en administrateur lit pendant une restauration, reste en clair, car ce programme peut s'exécuter sous un autre compte administrateur. Le fichier est supprimé quand le programme d'aide se termine.

### Encodeurs audio

| Encodeur | Bibliothèque | Débit | Caractéristiques |
|---------|---------|---------|----------|
| LHDC V5 | lhdcv5-enc (portage en C de l'encodeur AOSP) | 400/500/900/1000 kbps (Basse/Moyenne/Moyenne-haute/Haute), au plus le maximum annoncé par le récepteur, ABR 160–400 kbps | 16/24 bits, trames de 5 ms, en-tête de charge utile média de 2 octets, en-tête RTP ; faible latence si le récepteur l'annonce (encode toutes les 10 ms au lieu de 20 ; avec ABR désactivé, ajoute la protection de file ci-dessous) |
| LDAC | libldac (AOSP) | 330/660/990 kbps | Modes Haute/Moyenne/Basse (HQ/SQ/MQ), ABR |
| aptX Adaptive | aptx-adaptive (encodeur en Rust pur d'AKS-Logic/aptx-adaptive-linux, MIT) | 427 kbps en Haute, 265 kbps en Faible latence (récepteurs R2 : 270) ; l'ABR descend à 364/318 (R2 : 270/204) | 48 kHz stéréo (96 kHz en Haute si vous le choisissez, vers un récepteur R2 qui l'annonce : 646/340/255 kbps), 24 bits ; un paquet codec par paquet média derrière l'en-tête RTP propre à BlueCaster ; ABR en Haute ; Auto le classe après LHDC V5 et LDAC |
| Opus | libopus 1.6.1 | 256 kbps (stéréo ; mono : moitié) | Opus A2DP d'Android : 48 kHz, trames de 20 ms (10 ms si le récepteur ne propose que cela), VBR contraint plafonné à la charge utile média, une trame par paquet, en-tête de charge utile média de 1 octet, en-tête RTP |
| SSC | ssc-enc (encodeur SSC open source, basé sur le CELT de libopus 1.1) | 192 kbps (96 kHz : 584) ; l'ABR descend à 128/88 (96 kHz : 291/152) ; 128 au plus vers un récepteur sans l'indicateur de débit illimité | Samsung Scalable / Seamless Codec : 44.1/48 kHz 16 bits, 48 kHz 24 bits, 96 kHz 24 bits, stéréo ; trames de 864 échantillons avec un en-tête de 4 octets qui indique le débit ; une trame par paquet (deux à 291 et 152 kbps), sans en-tête de charge utile média, en-tête RTP dont l'horodatage compte les paquets |
| aptX HD | libopenaptx | 576 kbps | Entrée 24 bits, débit fixe, en-tête RTP |
| aptX | libopenaptx | 352/384 kbps (44.1/48 kHz) | Stéréo 16 bits, sans en-tête RTP |
| aptX LL | libopenaptx | 352 kbps | Latence ~32 ms, sans en-tête RTP, paquets ≤ ~7,5 ms |
| AAC | fdk-aac | jusqu'à 256 kbps (au plus le débit annoncé par le récepteur) | AAC-LC, transport LATM |
| SBC XQ | le même encodeur SBC | ~385/505/552 kbps | Dual channel, bitpool 47 / 43 à 44,1 / 48 kHz (Haute) ; uniquement si le SBC du récepteur autorise le dual channel et un bitpool d'au moins 29 (le bitpool est alors plafonné au maximum du récepteur, comme PipeWire) ; partage le stream endpoint, l'en-tête de charge utile média et l'en-tête RTP de SBC |
| SBC | Portage en Rust de l'encodeur Bluedroid | jusqu'à ~345 kbps | Base A2DP obligatoire ; identique bit à bit à l'encodeur C (testé sur toutes les configurations) |
| FastStream | le même encodeur SBC | 198/216 kbps (44.1/48 kHz) | Codec constructeur CSR, sens musique uniquement (pas de voie retour vocale) : SBC joint stereo bitpool 29, trames complétées à 72 octets, 3 par paquet, sans en-tête de charge utile média ni en-tête RTP (comme PipeWire) ; jamais choisi par Auto |

#### Protection de file LHDC V5

S'applique quand la faible latence est activée et l'ABR désactivé.

- **Descente** : tant que la file d'envoi contient en moyenne 12 paquets ou plus sur une seconde, l'encodeur descend d'un niveau (1000, 900, puis 500 kbps), à au moins 2 s d'intervalle.
- **Remontée** : après une minute calme, l'encodeur remonte d'un niveau.
- **Temporisation** : si une remontée ne tient pas 30 s, l'attente double, jusqu'à 10 minutes.

#### ABR LHDC V5

- **Paliers** : ceux d'Android, de 160 à 400 kbps (de 256 à 400 à 96 et 192 kHz).
- **Baisse** : comme Android. Tous les 4 paquets envoyés, si la file d'envoi moyenne dépasse 0, le débit tombe au palier le plus bas.
- **Début du flux** : pendant les 3 premières secondes d'un flux, le débit ne baisse que si la file contient en moyenne 4 paquets ou plus.
- **Montée** : propre à BlueCaster. Android attend 3000 paquets par palier (environ une minute). BlueCaster monte d'un palier toutes les 5 s de file vide.
- **Nouvel essai** : un palier où la file s'est engorgée est retenté après la même attente que pour SBC : 10 s, doublées à chaque nouveau blocage à ce palier, jusqu'à 2 minutes.

#### ABR étendu

Mode développeur, `abr_extended`.

- **LHDC V5** :
  - Obtient des paliers supplémentaires au-dessus de 400 kbps, aux débits de l'encodeur (480 / 500, 900, 1000 kbps), plafonnés par le maximum du récepteur et la MTU.
  - L'ABR démarre toujours à 400 kbps.
  - Au-dessus de 400 kbps, une file qui contient en moyenne 12 paquets ou plus sur une seconde fait descendre d'un palier, et la baisse suivante attend 1 s.
  - Au-dessus de 400 kbps, une montée tolère jusqu'à 3 paquets en file.
  - À ces débits, des rafales plus courtes sont normales et ne comptent pas comme un blocage.
  - À 400 kbps et en dessous, la chute d'Android au palier le plus bas s'applique toujours.
- **LDAC** : garde l'ABR de libldac et y ajoute sa propre montée.
  - Un échelon de plus sur l'échelle (MQ, 396, 492 kbps, SQ, HQ) pour chaque seconde où la file reste vide.
  - Retient les blocages de la même façon que SBC.

#### Interface des encodeurs

- Tous les encodeurs implémentent le trait `codec::Encoder`. Un encodeur indique le format PCM et le nombre de trames consommées par appel, et renvoie des trames codec.
- libopenaptx attend des groupes de 4 échantillons stéréo en PCM 24 bits little-endian compacté.
  - Les enveloppes aptX convertissent les échantillons 16 bits ou 32 bits dans ce format.
  - Une entrée mono est dupliquée sur les deux canaux.

## Information Elements des codecs constructeur

Les codecs non standard sont enregistrés comme Vendor Specific dans AVDTP :

| Codec | Vendor ID | Codec ID |
|-------|-----------|----------|
| LHDC V5 | Savitech (0x0000053A) | 0x4C35 |
| LDAC | Sony (0x0000012D) | 0x00AA |
| aptX Adaptive | Qualcomm (0x000000D7) | 0x00AD |
| Opus | Google (0x000000E0) | 0x0001 |
| aptX HD | Qualcomm (0x000000D7) | 0x0024 |
| aptX | APT (0x0000004F) | 0x0001 |
| aptX Low Latency | CSR (0x0000000A) ou Qualcomm (0x000000D7) | 0x0002 |
| FastStream | CSR (0x0000000A) | 0x0001 |
| Opus 05 | The Linux Foundation (0x000005F1, PipeWire) | 0x1005 |
| SSC | Samsung (0x00000075) | 0x0103 |

AAC et SBC utilisent les Codec IDs A2DP standard définis dans la spécification A2DP.

### Tailles et structure des éléments

Tailles des Information Elements des codecs (y compris les 6 octets de Vendor ID/Codec ID) :

- **aptX** : 7 octets (octet 6 = fréquence d'échantillonnage / mode de canal)
- **aptX HD** : 11 octets (octet 6 comme pour l'aptX, plus 4 octets réservés) ; la stéréo est obligatoire
- **aptX LL** : 8 octets, ou 17 octets lorsque le récepteur active l'indicateur étendu (« new caps »).
  - BlueCaster enregistre un seul endpoint aptX LL et configure le flux avec le Vendor ID utilisé par le récepteur.
- **LHDC V5** : 11 octets (Android `a2dp_vendor_lhdcv5_constants.h`). Stéréo uniquement.
  - Octet 6 : fréquences d'échantillonnage (0x20 44.1k, 0x10 48k, 0x04 96k, 0x01 192k)
  - Octet 7 : profondeur de bits (0x04 16 bits, 0x02 24 bits) et limites de débit min/max du récepteur
  - Octet 8 : sous-version du codec (0x01 = V5 ver.1) et 0x10 = trames de 5 ms
  - Octets 9-10 : fonctions optionnelles (low latency, lossless, JAS, AR, META)
  - BlueCaster demande la faible latence (octet 9, 0x40) quand Faible latence est activé dans les réglages LHDC V5 et que le récepteur l'annonce. BlueCaster ne propose aucune des autres fonctions.
  - Les limites de débit du récepteur sont renvoyées dans la configuration et appliquées à l'encodeur, comme le fait Android.
  - Les paquets média portent un en-tête de charge utile de 2 octets : nombre de trames << 2 (bits de latence à 0) et un numéro de séquence.
- **FastStream** : 8 octets (PipeWire `a2dp_faststream_t`).
  - Octet 6 : sens (0x01 sink = musique, 0x02 source = voix)
  - Octet 7 : quartet bas les fréquences du récepteur (0x2 44.1k, 0x1 48k), quartet haut la fréquence de la source (0x2 16k)
  - BlueCaster ne propose et ne configure que le sens musique.
- **Opus** : 7 octets (Android `a2dp_vendor_opus_constants.h`).
  - Octet 6 : bits 2..0 mode de canal (0x01 mono, 0x02 stéréo, 0x04 dual mono), bits 4..3 durée de trame (0x08 10 ms, 0x10 20 ms), bit 7 48 kHz
  - BlueCaster propose mono et stéréo, 10 et 20 ms, et configure 20 ms en stéréo (mono uniquement pour une entrée mono vers un récepteur qui le propose).
  - Les paquets média portent un paquet Opus derrière un en-tête de charge utile de 1 octet (nombre de trames 1 dans les 4 bits de poids faible).
- **aptX Adaptive** : 40 octets.
  - L'événement de capacités de BTstack tronque les informations de codec du récepteur à 30 octets, qui contiennent encore tout ce que BlueCaster utilise.
  - SET_CONFIGURATION : 48 kHz avec le type de source 2 (encodeur hôte : le récepteur cadence lui-même la lecture), stéréo.
  - Un récepteur R1 reçoit en retour ses propres octets de latence cible, avec LL0 porté à au moins 80 ms et une latence HQ nulle remplacée par 200 ms.
  - Un récepteur R2 reçoit le bloc R2 propre à la source.

### En-tête RTP

**RTP ou non** :

| En-tête RTP | Codecs |
|:-----------|:-------|
| En-tête RTP de 12 octets | LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus |
| **Sans** en-tête RTP (comme le font Android et PipeWire), si bien que toute la MTU L2CAP est disponible pour les trames aptX | aptX, aptX LL, FastStream |
| En-tête RTP de 12 octets propre à BlueCaster (BTstack n'en ajoute pas) | aptX Adaptive |

**aptX Adaptive** envoie un paquet codec par paquet média derrière l'en-tête RTP propre à BlueCaster :

- Type de charge utile 96
- Numéro de séquence +1 par paquet
- Horodatage = nombre d'échantillons par canal dans le paquet (pas une horloge)
- SSRC = mode de latence du récepteur (0x000000A3 HQ, 0x000000A1 LL)
- La charge utile est permutée octet par octet par mots de 16 bits.
- Les paquets HQ font 656 octets (12 ms), les paquets LL 348 octets (10 ms).
- Auto classe l'aptX Adaptive avant l'aptX classique, Opus et AAC, et après LHDC V5 et LDAC (l'ordre de l'issue #86).

## Paramètres et fichiers {#settings-and-files}

Tout est enregistré dans le dossier des paramètres, `%APPDATA%\BlueCaster`, ou dans le dossier indiqué par la variable d'environnement `BLUECASTER_CONFIG_DIR`.

| Chemin | Contenu |
|:-----|:---------|
| `settings.json` | Paramètres de l'application, avec un `schema_version` ; les clés inconnues sont conservées |
| `ui-state.json` | État de la fenêtre conservé d'un démarrage à l'autre : la mise à jour reportée avec **Plus tard**, le choix **Afficher uniquement les codecs pris en charge** et un avis masqué |
| `profiles.json` | Profils |
| `devices\devices.txt` | Appareils connus |
| `devices\le_audio_devices.txt` | LE Audio : les entrées LE Audio de la liste des appareils |
| `devices\le_audio_sets.txt` | LE Audio : les ensembles coordonnés des appareils enregistrés (seulement les adresses des membres ; les deux écouteurs d'une paire forment un seul appareil) |
| `devices\device_codecs.json` | Ce que chaque appareil classique a proposé lors de sa dernière connexion (et si des écouteurs OPPO se sont vu demander le Hi-Res) |
| `pairing\link_keys.txt` | Clés de liaison : les casques associés avec la v1 ou la 2.0.x se reconnectent sans nouvelle association |
| `pairing\le_audio_bonds.tlv`, `pairing\le_audio_csip.txt` | LE Audio : les liaisons LE (avec les valeurs CCC persistantes du serveur GATT) et les ensembles coordonnés |
| `pairing\windows_le_keys.txt`, `pairing\replaced_windows_keys.json` | Clés LE reprises de Windows, jusqu'à ce qu'une pile les ajoute ; les clés de Windows que **Restaurer le pilote d'origine** a remplacées |
| `adapters\adapter_caps.json` | Ce que la pile a appris de chaque adaptateur (prise en charge de LE Audio, adresse, version HCI, nom que lui donne Windows) |
| `adapters\driver\<instance id>.json` | Le pilote précédent de chaque adaptateur auquel WinUSB a été attribué |
| `firmware\` | Fichiers de firmware (`*.bin`, `*.hcd`, `ibt-*` ; ceux d'Intel aussi dans `firmware\intel\`, selon l'organisation de linux-firmware) ; les fichiers que les versions précédentes gardaient en vrac dans le dossier des paramètres y sont déplacés |
| `logs\<YYYY-MM-DD>\core.log`, `ui.log`, `driver.log` | Les journaux du cœur, de la fenêtre et du programme d'aide pour le pilote, un dossier par jour (UTC) ; non masqués |
| `hci_<date>_<time>.pklg` | Captures HCI que vous lancez vous-même (Diagnostic). Elles contiennent les clés d'appairage, donc les paquets de diagnostic ne les incluent pas |
| `logs\hci\*.pklg` | Captures HCI : celles de l'enregistreur HCI permanent, écrites quand un flux échoue ou qu'une connexion est perdue (les 10 plus récentes) |
| `logs\probe\` | Rapports de la sonde de puce et des scripts de puce (les 10 plus récents) |
| `logs\crash\` | Rapports de plantage : un minidump (`*.dmp`) et un fichier texte par plantage (les 5 plus récents par programme) |
| `logs\bundles\*.zip` | Paquets de diagnostic (les 3 plus récents) |
| `backup\v1\` | Une copie des paramètres de la v1, faite une seule fois au premier démarrage de la v2 |
| `backup\v2\` | Une copie des paramètres et des associations de la 2.0.x, faite une seule fois au premier démarrage de la 3.0.0 |
| `backup\profiles-before-codecs.json` | `profiles.json` tel qu'il était avant que l'écran Codecs ne fusionne plusieurs profils d'un même appareil en un seul (écrit une seule fois) |

### Autres dossiers

- **Dossier du programme** : `%LOCALAPPDATA%\BlueCaster\`. Contient les trois programmes, le programme de désinstallation et `licenses\` (`licenses\README.txt`, `licenses\bluecaster\LICENSE...`, `licenses\third-party\...`).
- **Cache des téléchargements de firmware** : `%TEMP%\bluecaster-cache`.

### Mise à niveau depuis les versions précédentes

- Les fichiers de la v1 et de la 2.0.x gardent leurs formats.
- La 2.0.x utilisait `%APPDATA%\A2DPWB`. La 3.0.0 renomme ce dossier à son premier démarrage et range les fichiers dans les dossiers ci-dessus.

## Système de compilation

- **Cargo** compile les programmes ; ils n'ont pas besoin de CMake.
  - Chaque crate `-sys` compile sa bibliothèque C depuis le sous-module git dans `extern/` avec MSVC dans `build.rs`.
  - Seul l'outil de développement `tools/a2dp_decode` est compilé avec CMake.
- **La fenêtre** est écrite en Rust comme le reste. Cargo suffit donc à compiler `bluecaster.exe`.
- **Types TypeScript** pour les outils tiers : `cargo test -p ipc export_bindings` génère les types TypeScript du protocole IPC à partir des types Rust dans `app/src/crates/ipc/bindings`.
- **Fichiers de langue** (`app/lang/*.json`) : utilisés par la fenêtre et par le menu de la zone de notification du cœur.
- **Publication** : `installer/build-release.ps1` produit le programme d'installation (Inno Setup, `installer/BlueCaster.iss`), le zip portable et le manifeste de mise à jour. Voir [Compilation](building).

## Points importants

- **Compatibilité des adaptateurs** : Realtek (les mieux testés), CSR, Intel, Broadcom, MediaTek et d'autres ([Matériel vérifié](hardware)).
  - Les adaptateurs Realtek, ainsi que les adaptateurs Intel en mode bootloader, nécessitent l'envoi du firmware au démarrage.
  - Le firmware de certains adaptateurs limite le débit atteignable.
  - Les adaptateurs Bluetooth USB 5.0+ fonctionnent généralement bien pour LDAC.
- **Association** : BlueCaster utilise SSP Just Works avec General Bonding. Les clés de liaison sont conservées dans un fichier local, ou reprises du Bluetooth de Windows pour l'adaptateur.
- **Second adaptateur recommandé** : gardez le Bluetooth intégré pour Windows et utilisez un adaptateur USB dédié pour BlueCaster.
- **Priorité du choix automatique du codec** (par qualité sonore, issue #86) : LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
  - FastStream, Opus 05 et SSC ne sont utilisés que s'ils sont choisis.
  - Un codec choisi que l'appareil ne propose plus est remplacé par le premier codec de l'ordre de l'appareil que celui-ci propose.
  - Un codec choisi sur sa carte alors que l'appareil ne le propose pas est demandé quand même (`codec_forced`, sans repli).
