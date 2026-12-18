---
title: Ajouter la prise en charge d'une puce
layout: default
parent: Accueil
nav_order: 3.5
---

# Ajouter la prise en charge d'une puce

BlueCaster pilote directement l'adaptateur Bluetooth (WinUSB). BlueCaster doit donc faire lui-même ce que fait le pilote Windows du fabricant pour rendre l'adaptateur opérationnel. Pour de nombreuses puces, cela signifie charger un firmware à chaque démarrage.

| Fabricant | Prises en charge | Pas encore testées sur le matériel | Pas encore de chargeur |
|:--|:--|:--|:--|
| Intel, Broadcom, CSR | Toutes | | |
| Realtek | Toutes les autres | | RTL8922D |
| MediaTek | MT7925, MT7921 | MT7927, MT7922, MT7902, MT7663 | Les autres puces MediaTek (plus anciennes) |
| Qualcomm | | QCA61x4, QCA9377, WCN6855, WCN785x, AR30xx | QCA6290 |

Les puces « pas encore testées » ont un chargeur, mais personne ne l'a encore essayé sur un vrai adaptateur.

Les puces sans chargeur ne fonctionnent pas encore, car personne n'en a écrit. Pour une autre puce MediaTek, partez du chargeur des MT79xx dans `app/src/crates/bt-host/src/mediatek.rs`.

Cette page explique comment ajouter un chargeur.

- Il vous faut un adaptateur équipé de cette puce. Les mainteneurs n'en ont pas.
- Même sans écrire de code, vous pouvez aider : les étapes 1 et 2 produisent le rapport dont un contributeur a besoin.

{: .note }
La [note pour les développeurs](../chip-bringup-dev) décrit la conception qui sous-tend tout cela et ce qui reste ouvert.

## Table des matières
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Ce qu'il vous faut

- L'adaptateur, branché sur un PC sous Windows 10 / 11
- BlueCaster 2.0.2 ou ultérieur (les étapes ci-dessous ne demandent que l'application)
- Pour écrire le chargeur : un environnement de compilation comme décrit dans [Compilation](building), et [USBPcap](https://desowin.org/usbpcap/) avec [Wireshark](https://www.wireshark.org/) pour enregistrer ce que fait le pilote de Windows

## Étape 1 : confier l'adaptateur à BlueCaster

1. **Paramètres > Avancé > Mode développeur** : activé
2. **Adaptateur** : sur la carte de l'adaptateur, cliquez sur **Remplacer par le pilote WinUSB** (Windows demande l'autorisation de l'administrateur). Pour une puce que BlueCaster ne sait pas encore utiliser, ce bouton n'est actif qu'en mode développeur.
3. Si la carte indique **Rebranchez ou redémarrez Windows**, faites-le.

{: .warning }
Tant que l'adaptateur utilise WinUSB, le Bluetooth de Windows ne peut pas s'en servir. Sur un portable dont le seul Bluetooth est cette puce, les claviers, souris et casques connectés via Windows cessent de fonctionner. Pour les retrouver, cliquez sur **Restaurer le pilote d'origine** sur la même carte.

## Étape 2 : lire ce que dit la puce (sonde de la puce)

La sonde enregistre un rapport de ce que la puce indique sur elle-même.

1. Dans la section **Firmware** de la carte de l'adaptateur, cliquez sur **Lire les infos de la puce**.
2. La pile Bluetooth s'arrête un instant pendant la sonde.
3. L'Explorateur affiche le rapport : `probe-<date>_<time>.json` dans `logs\probe\`, dans le dossier des paramètres (`%APPDATA%\BlueCaster`). Les 10 rapports les plus récents sont conservés.

### Ce que lit la sonde

La sonde ne fait que lire. Elle n'envoie ni HCI Reset ni commande constructeur.

| Requête | Ce qu'elle indique |
|:--|:--|
| Read Local Version Information | Version HCI / LMP, le fabricant (company ID), la sous-version LMP : souvent la version de la ROM ou du firmware |
| Read BD_ADDR | L'adresse de l'adaptateur (zéro ou une valeur provisoire sur certaines puces tant que leur firmware n'est pas lancé) |
| Read Local Supported Commands / Features, Read Buffer Size | Ce que propose le code en cours d'exécution : une ROM propose souvent bien moins que le firmware |
| Read Local Name | Certaines ROM indiquent leur nom |
| LE Read Local Supported Features, LE Read Buffer Size | La même chose pour LE |
| Descripteur de périphérique USB, chaînes du fabricant et du produit | Requêtes USB standard sur le canal par défaut |

Le rapport enregistre aussi :

- la configuration USB indiquée par Windows (interfaces, points de terminaison)
- tout événement que la puce envoie spontanément
- chaque requête restée sans réponse. Une puce qui ne répond à rien tant que son firmware n'est pas chargé, c'est déjà une information.

### En ligne de commande

Indiquez le VID:PID ou l'ID d'instance de l'adaptateur (la carte de l'adaptateur les affiche) :

```bat
"%LOCALAPPDATA%\BlueCaster\bluecaster-core.exe" --cli -u 0e8d:7961 --probe
```

Quittez d'abord BlueCaster depuis la zone de notification. Un seul programme à la fois peut utiliser l'adaptateur.

### Envoyer un rapport

Après **Lire les infos de la puce**, la carte de l'adaptateur affiche ce qui a été lu et un bouton **Signaler sur GitHub**.

1. Cliquez sur **Signaler sur GitHub**. Une nouvelle issue s'ouvre, déjà remplie avec la version, l'adaptateur, le résumé, votre build de Windows et le rapport lui-même.
2. Indiquez la provenance de l'adaptateur. Pour un adaptateur intégré, indiquez le modèle du portable.

Si le rapport est trop long pour l'issue, le champ **Probe report** reste vide et l'Explorateur affiche le fichier à la place. Faites glisser le fichier dans ce champ : GitHub ne crée pas l'issue sans ce fichier.

- Les rapports se trouvent dans `%APPDATA%\BlueCaster\logs\probe`. Le plus récent porte la date la plus récente dans son nom.
- Un rapport contient l'adresse Bluetooth et le nom de l'adaptateur. Il ne contient rien sur votre casque.
- Un **Paquet de diagnostic** (écran **Diagnostic**) avec les captures HCI contient aussi les rapports de sonde, sous `probe/`.

## Étape 3 : enregistrer ce que fait le pilote de Windows

Une sonde montre l'état de la puce, mais pas comment le modifier. Le pilote Windows du fabricant, lui, sait le faire. Enregistrez une fois ce que fait le pilote, et le chargeur pourra répéter les mêmes étapes.

1. Cliquez sur **Restaurer le pilote d'origine** sur la carte de l'adaptateur, pour que le pilote de Windows reprenne l'adaptateur.
2. Installez USBPcap et Wireshark. Lancez Wireshark en administrateur et capturez l'interface USBPcap sur laquelle se trouve l'adaptateur.
   - `USBPcapCMD.exe` (dans le dossier d'USBPcap) liste les périphériques de chaque concentrateur racine.
   - L'adaptateur intégré d'un portable se trouve sur un concentrateur interne, souvent listé seulement comme « USB Composite Device » ou par son VID:PID.
   - En cas de doute, capturez toutes les interfaces USBPcap à la fois.
3. Faites charger le firmware par le pilote : débranchez et rebranchez l'adaptateur. Pour un adaptateur intégré, cliquez sur **Désactiver l'appareil** puis **Activer l'appareil** dans le Gestionnaire de périphériques. Un firmware qui survit à un redémarrage à chaud peut ne se charger qu'après un arrêt complet.
4. Arrêtez la capture dès que l'adaptateur apparaît dans les paramètres Bluetooth de Windows.
5. Repérez le descripteur de périphérique de l'adaptateur (son VID:PID) parmi les premiers paquets. Filtrez sur son adresse (`usb.bus_id == <bus> && usb.device_address == <address>`) et enregistrez la capture.

### Ce qu'il faut chercher

Dans cet ordre :

- Les **transferts de contrôle** avant toute commande HCI : `bmRequestType` 0x40 / 0xC0 (constructeur, OUT / IN) avec leurs `bRequest`, `wValue`, `wIndex`. Ils lisent souvent un ID de puce ou réinitialisent une partie de la puce.
- Les **commandes HCI** (requêtes de classe, `bmRequestType` 0x20) avec des opcodes de 0xFC00 à 0xFFFF : les commandes constructeur.
  - Une longue suite du même opcode avec de gros paramètres correspond à l'envoi du firmware.
  - Les réponses montrent comment chaque partie est acquittée.
- Les **événements** autres que Command Complete / Status : événements constructeur (code 0xFF, ou un code propre au fabricant comme 0xE4). Par exemple « firmware démarré », ou l'acquittement de chaque partie du firmware à la place d'un Command Complete.
- Des données **Bulk OUT** avant le premier HCI Reset : certaines puces reçoivent le firmware sur le canal ACL.
- **La provenance du fichier** : comparez les données envoyées avec ces fichiers :
  - les fichiers du dossier du pilote (Gestionnaire de périphériques > détails du pilote, ou `C:\Windows\System32\DriverStore\FileRepository\`)
  - les fichiers de la puce dans [linux-firmware](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/) (`mediatek/`, `qca/`). Ces fichiers peuvent être redistribués, et les utilisateurs de BlueCaster peuvent les télécharger.

Notez les délais que le pilote observe entre deux étapes (voir les horodatages de la capture). Une puce encore en cours de réinitialisation ne répond pas.

{: .warning }
Travaillez à partir des captures, des rapports de sonde et de la documentation du fabricant. Ne copiez pas de code GPL et ne le suivez pas de près, par exemple les pilotes `btmtk` ou `btqca` du noyau Linux : BlueCaster est sous licence Apache-2.0 ou MIT, et un chargeur qui en serait dérivé ne pourrait pas être intégré.

## Essayer sans compiler : les scripts de puce {#chip-scripts}

Avant d'écrire un chargeur, essayez la séquence capturée sur l'adaptateur à l'aide d'un **script de puce**. Un script de puce est la séquence sous forme de texte, une requête par ligne, exécutée à la place de la pile Bluetooth.

- Quelqu'un qui n'a pas l'adaptateur peut écrire un script et l'envoyer à quelqu'un qui l'a.
- Le résultat revient sous forme de rapport, sans nouvelle compilation.

### Exécuter un script

1. En mode développeur, ouvrez **Outils > Choisir les outils** et activez **Outils de la puce et adaptateurs non pris en charge**. Ouvrez ensuite **Outils > Puce**.
2. Choisissez l'adaptateur (sous WinUSB).
3. Saisissez le script ou ouvrez un fichier.
4. Cliquez sur **Exécuter**. La réponse à chaque ligne s'affiche en dessous.
5. **Afficher le rapport** ouvre `script-<date>_<time>.json` dans `logs\probe\`. Le rapport contient le script.

En ligne de commande : `bluecaster-core --cli -u <adapter> --script <file>`.

### Lignes d'un script

```text
# une requête par ligne ; nombres en hexadécimal (0x facultatif) sauf wait, timeout= et chunk=
hci 1001                           # une commande HCI : opcode, puis octets de paramètres
hci fc05 ff
bulk fc09 00 01 02                 # la même chose sur le canal bulk OUT
usb in vendor device 63 0 0 4      # contrôle IN : type, destinataire, requête, valeur, index, longueur
usb out vendor device 64 0 0 01    # contrôle OUT : ..., puis les octets de données
wait 100                           # millisecondes
expect e4 02 01 timeout=5000       # un événement : son code et ses premiers octets de paramètres
bootloader off                     # mode bootloader (activé dès le départ)
upload mediatek/patch.bin fc6f 01 01 chunk=240 ack=event:e4:02,01
upload-bulk patch.bin fc09 01      # la même chose sur le canal bulk OUT
```

- `hci` et `bulk` attendent le Command Complete ou le Command Status de la commande (2 s) et l'enregistrent, quel que soit son statut.
- `upload` envoie un fichier du dossier du firmware sous forme de commandes de cet opcode.
  - Chaque commande porte les octets d'en-tête et jusqu'à `chunk` octets du fichier (240 par défaut).
  - `upload` attend chaque acquittement : `ack=complete` (par défaut : un Command Complete ou Command Status de l'opcode avec le statut 0) ou `ack=event:<code>[:<bytes>]`.
  - Un statut d'erreur interrompt l'envoi.
- Le script s'arrête à la première ligne qui échoue (pas de réponse, une erreur, un fichier manquant) et indique laquelle.
- Les événements qui ne répondent à aucune ligne figurent aussi dans le rapport.

### Sécurité

- **S'exécutent sans confirmation** : uniquement les requêtes connues pour être en lecture seule. Ce sont les lectures HCI standard (paramètres d'information et d'état, Read Local Name, les lectures LE), les requêtes USB standard de descripteur, `wait`, `expect` et `bootloader`.
- **Ne s'exécutent que si vous l'autorisez** : les scripts contenant toute autre ligne. Cliquez sur **Les exécuter** sous la liste de ces lignes, ou utilisez `--allow-writes` en ligne de commande.
- **Ne s'exécutent jamais** : les commandes constructeur qui peuvent écrire une mémoire que la puce conserve après une coupure d'alimentation, quoi que vous autorisiez. Elles sont listées dans `denied_opcodes` dans `app/src/crates/bt-host/src/chips.rs` (le BCCMD de CSR pour l'instant).
- Le mode bootloader est activé dès le départ : la fermeture de l'adaptateur n'envoie donc ensuite aucun HCI Reset.
- Un firmware chargé dans la RAM d'une puce disparaît après un rebranchement.

## Étape 4 : écrire le chargeur

À partir d'ici, les chemins sont relatifs à la racine du dépôt. Trois crates sont concernés :

| Crate (paquet) | Dossier | Contenu |
|:--|:--|:--|
| `bt-host` | `app/src/crates/bt-host` | L'hôte Bluetooth : les chargeurs, la sonde, la détection des puces |
| `bluecaster-core` (bibliothèque) | `app/src/crates/core` | Paramètres et adaptateurs : quel chargeur s'exécute |
| `bluecaster-core-exe` | `app/src/core` | L'exécutable du service (`bluecaster-core.exe`) : les requêtes de la fenêtre, les notes des adaptateurs |

Les deux derniers ont tous deux « core » dans leur nom. `cargo -p` attend les noms de paquet ci-dessus.

Un chargeur est une machine à états sans E/S propre :

- Le chargeur reçoit les événements du contrôleur, les résultats de ses requêtes USB et son minuteur.
- Le chargeur renvoie des **actions** que l'application exécute.
- Le chargeur peut ainsi être testé sans la puce, et les détails liés à l'USB et aux threads restent en dehors de son code.

1. Copiez `app/src/crates/bt-host/src/bringup/sample.rs` vers `app/src/crates/bt-host/src/<vendor>.rs` (par exemple `mediatek.rs`). L'exemple est un chargeur complet pour une puce imaginaire, avec ses tests.
2. Ajoutez `pub mod <vendor>;` à `app/src/crates/bt-host/src/lib.rs`, dans l'ordre alphabétique avec les autres modules.
3. Gardez les noms : le type s'appelle `Loader` (utilisé comme `<vendor>::Loader`), et `vendor()` renvoie le nom du fabricant. Gardez les tests dans le fichier, comme le fait l'exemple.
4. Remplacez tout ce que l'exemple marque « made up » par ce que les étapes 2 et 3 ont montré : la vérification de version, la requête USB, le nom du fichier, la commande de téléchargement et la façon dont elle est acquittée, la façon dont le firmware est démarré.
5. Réécrivez le commentaire de module en tête du fichier : ce dont la puce a besoin, les étapes dans l'ordre, et d'où vient chaque information (votre capture du pilote de Windows, la documentation du fabricant, les rapports de sonde). Ne citez pas le code source d'autres pilotes comme source d'une étape.

### L'interface

Tout se trouve dans `app/src/crates/bt-host/src/bringup.rs`.

| Méthode de `ChipLoader` | Appelée |
|:--|:--|
| `vendor()` | Pour les lignes du journal (« MediaTek ») |
| `start()` | Une fois, sur l'adaptateur ouvert, avant l'initialisation HCI |
| `on_event(event)` | Pour chaque événement HCI : code, longueur, paramètres |
| `on_control(result)` | Avec le résultat du dernier `UsbControl` : les octets lus, ou la raison de l'échec |
| `on_timeout()` | Quand le minuteur du dernier `Timer` expire |
| `missing_file_hint(file)` | Pour le journal quand le chargeur s'est terminé par `MissingFile` : quoi mettre où ("x.bin from linux-firmware (mediatek/)") |
| `step()`, `progress()` | Après chaque lot d'actions : le nom de l'étape (« download ») et son avancement (commandes envoyées sur le total), pour l'écran **Adaptateur** pendant le démarrage de l'adaptateur |

Après `Done`, l'application abandonne le chargeur : une réponse tardive ne l'atteint jamais.

| `Action` | Effet |
|:--|:--|
| `Command(bytes)` | Envoie une commande HCI (opcode, longueur, paramètres) sur le canal de contrôle ; enregistrée dans la capture HCI |
| `BulkCommand(bytes)` | Envoie une commande, avec les mêmes octets que pour `Command`, sur le canal bulk OUT, où certains bootloaders reçoivent le firmware |
| `UsbControl(request)` | Un transfert de contrôle sur le canal par défaut (registres constructeur) ; effectué aussitôt, `on_control` reçoit le résultat avant l'action suivante. Enregistré dans la capture HCI sous forme de note |
| `Bootloader(on)` | Pour une puce dont le chargeur répond sur le canal bulk IN, ou qui ne doit pas recevoir de HCI Reset (certaines se bloquent) ; voir les modèles. Une puce en ROM qui répond normalement en HCI n'en a pas besoin |
| `Timer(ms)` | Démarre ou relance l'unique minuteur du chargeur |
| `Done(Ok(outcome))` | Terminé : l'initialisation HCI suit. `AlreadyRunning`, `Loaded { firmware, detail }`, `Rom` (`Probed` est propre à la sonde) |
| `Done(Err(error))` | L'adaptateur ne peut pas être utilisé : `MissingFile(name)`, `BadFile { file, why }`, `Command { opcode, status }`, `Timeout(step)`, `Rejected(code)`, `BadVersion`, `UnsupportedVariant(v)`, `Unsupported(why)`, `Host(why)` |

Des fonctions utilitaires évitent au chargeur d'analyser les octets à la main :

- `hci_command(opcode, params)` construit une commande.
- `parse_event(event)` renvoie l'un de ces cas :
  - `HciEvent::Complete { opcode, status, ret }` (paramètres de retour après le statut)
  - `Status { opcode, status }`
  - `Vendor(params)` (événement 0xFF)
  - `Other { code, params }` (tout autre code, y compris un code propre au fabricant comme 0xE4)

**Fichiers de firmware** : le chargeur reçoit un `FileReader` et lui demande un fichier par son **nom, sans dossier** (`"BT_RAM_CODE_MT7961_1_2_hdr.bin"`). L'application cherche à deux endroits, selon l'organisation de linux-firmware :

- le dossier du firmware (`%APPDATA%\BlueCaster\firmware`)
- le sous-dossier du fabricant qui s'y trouve (`firmware\mediatek\`). L'étape 6 définit ce sous-dossier.

### Modèles

L'exemple montre chacun de ces cas ; retirez ce dont votre puce n'a pas besoin.

#### Acquittements

- **Une commande, un acquittement** : envoyez, démarrez le minuteur et, dans l'état d'attente, n'acceptez que l'acquittement de cet opcode. C'est un Command Complete, ou un Command Status de statut 0 pour une commande dont le résultat arrive plus tard. Tout le reste est ignoré, pour qu'une réponse tardive ne fasse pas avancer le chargeur.
- **Acquittement par un événement constructeur** : certaines puces répondent à chaque partie du firmware par leur propre événement au lieu d'un Command Complete.
  - N'attendez que cet événement (son code et les paramètres qui l'identifient).
  - Dans cet état, ignorez un Command Complete ou un Command Status de statut 0 de cette commande, mais terminez quand même sur un statut d'erreur dans l'un ou l'autre.
  - L'exemple traite un Command Complete et un Command Status comme le même acquittement. Pour ce cas, son `on_event` a donc besoin d'un `match` portant à la fois sur l'état et sur l'événement.
- **Une commande à deux réponses** (un acquittement, puis un événement constructeur comme « firmware démarré ») : utilisez deux états, le second avec son propre minuteur. Les états `Launching` et `Starting` de l'exemple font cela. Quand l'événement porte un code de résultat, un code d'échec termine le chargeur par `Rejected(code)`.
- **Un statut d'erreur** dans un Command Complete ou un Command Status termine le chargeur par `Command { opcode, status }`.

#### Fichiers

- **Plusieurs fichiers** (un correctif, puis une configuration) : chargez-les et vérifiez-les tous avant d'en envoyer un seul, et envoyez-les dans l'ordre. Nommez le dernier dans `Loaded { firmware, .. }` ; les lignes du journal nomment les autres.
- **Vérifiez d'abord le fichier** : analysez et vérifiez le fichier entier avant d'en envoyer quoi que ce soit (`BadFile` avec la raison), et nommez exactement le fichier manquant.

#### Délais et état

- **Une pause volontaire** (le pilote attend 100 ms avant l'étape suivante) : ajoutez un état pour cette pause et envoyez `Timer(100)`. Dans cet état, `on_timeout` envoie l'étape suivante au lieu d'échouer. Dans les tests, `SimRun::timeouts` compte aussi ces pauses.
- **Mode bootloader** : envoyez `Bootloader(true)` avant la première commande, même avant la vérification de version.
  - En cas de succès (`Loaded`, et aussi `AlreadyRunning`), envoyez `Bootloader(false)` juste avant `Done`, pour que l'initialisation HCI se déroule normalement.
  - Après un échec, laissez le mode bootloader actif, car la puce est encore dans son bootloader.
  - La fonction `finish()` de l'exemple fait cela.
- **Déjà en cours d'exécution** : quand la version ou un registre montre le firmware opérationnel, terminez aussitôt par `AlreadyRunning`. L'adaptateur garde son firmware tant qu'il reste alimenté, et un second téléchargement peut échouer.
- **Uniquement votre puce** : quand le chargeur ne couvre qu'une partie des puces d'un fabricant, vérifiez que l'adaptateur en fait partie avant d'envoyer quoi que ce soit. Utilisez le registre d'ID de la puce, ou les ID USB avec `ControlRequest::device_descriptor()`. Sinon, terminez par `Unsupported`.

#### Journal et limites

- **Journalisez** au niveau `info` ce que vous apprenez de la puce (ID de puce, version de la ROM, fichier choisi). Ce sont ces lignes qui apparaissent dans les rapports.
- N'écrivez jamais dans la mémoire flash ou OTP de la puce, et ne lisez des fichiers qu'au travers du `FileReader`.

## Étape 5 : le tester avec un contrôleur simulé

Les tests utilisent `app/src/crates/bt-host/src/bringup/sim.rs`.

1. Écrivez une petite puce simulée (`impl SimController`). La puce simulée répond aux commandes et aux transferts de contrôle comme la vraie l'a fait dans votre capture. Répondez aux commandes bulk dans `bulk_command`.
2. `sim::run(&mut loader, &mut chip)` pilote le chargeur exactement comme le fait l'application, minuteur compris.
3. Vérifiez le résultat (`SimRun`). Il contient :
   - l'issue
   - chaque commande envoyée, avec son canal (`commands[i].bulk`)
   - chaque transfert de contrôle
   - le mode bootloader à la fin (`bootloader`)
   - le nombre d'expirations du minuteur

`sim::command_complete`, `command_status`, `vendor_event`, `event` (n'importe quel code), `opcode` et `params` construisent et lisent les octets.

Couvrez au minimum, comme le fait l'exemple :

- le téléchargement complet, en vérifiant les commandes envoyées (nombre, ordre, tailles, canal)
- le mode bootloader à la fin de chaque cas, si le chargeur l'utilise
- le firmware déjà en cours d'exécution
- un fichier manquant, et un fichier endommagé (dont rien n'est envoyé)
- une commande refusée (statut d'erreur), un contrôleur muet (expiration) et chaque attente qui peut expirer
- un transfert USB en échec, si le chargeur en utilise un

Les octets copiés de votre capture font les meilleures données de test. Lancez les tests avec :

```bat
cargo test -p bt-host
```

## Étape 6 : l'intégrer à l'application

Voici tous les fichiers à modifier, pour un fabricant déjà listé comme non pris en charge (MediaTek, Qualcomm) ou pour un nouveau.

- Pour un nouveau fabricant, le compilateur signale les `match` qui ont besoin de sa variante.
- Pour tout le reste, y compris toutes les modifications pour un fabricant déjà listé, seule cette liste vous guide.

### Une puce ou tout le fabricant ?

Un chargeur ne couvre généralement qu'une partie des puces d'un fabricant (le MT7921 mais pas le MT7925). Seules ces puces peuvent alors perdre le statut « non pris en charge » :

- Listez leurs VID:PID dans `LOADER_CHIPS` dans `app/src/crates/bt-host/src/chips.rs`, et laissez le fabricant dans `listed_chips_only()`.
- `chips::chip_supported(vendor, vid, pid)` et `chip_support_tag()` répondent alors adaptateur par adaptateur.
- En découlent : l'étiquette sur le nom de l'adaptateur, sa note sur l'écran **Adaptateur**, la proposition de WinUSB sur cet écran et l'avertissement « not implemented ».

Ne retirez un fabricant de `listed_chips_only()` que pour un chargeur qui couvre toutes ses puces (comme celui d'Intel).

{: .note }
Conservez les fins de ligne de chaque fichier : certains fichiers source utilisent CRLF, d'autres LF. Certains éditeurs et `sed -i` dans Git Bash les réécrivent sans le dire, et `cargo fmt` ne les rétablit pas. `git diff --stat` le révèle : un fichier modifié à quelques endroits apparaît avec toutes ses lignes modifiées. Reconvertissez alors le fichier (par exemple avec le sélecteur de fin de ligne de la barre d'état de VS Code) avant de valider.

### Détection

Dans `app/src/crates/bt-host/src/chips.rs` :

1. `ChipVendor` : un nouveau fabricant reçoit une variante (avec une ligne de doc) et une branche dans `name()`. Pour tout fabricant, mettez à jour le commentaire de doc de l'enum (quels fabricants ont un chargeur) et la ligne de doc de la variante (« not supported »).
2. Certaines puces : leurs VID:PID dans `LOADER_CHIPS`, et un test dans le module du chargeur vérifiant que sa propre vérification de puce (ID de puce, version) accepte exactement ce que décrivent ces entrées. Tout le fabricant : retirez-le de `listed_chips_only()`.
3. `vendor_for_usb()` : les VID USB du fabricant.
   - Un VID utilisé aussi par d'autres fabricants doit être reconnu sous la forme `VID if pid == PID`, jamais en entier. Cela concerne les modules de portables sous le VID du fabricant du module (AzureWave 0x13D3, Foxconn 0x0489) et les VID partagés comme pid.codes 0x1209.
   - Avec chaque VID listé ici, `is_bluetooth_vendor_vid` traite aussi les périphériques de ce fabricant comme des adaptateurs Bluetooth.
   - Un VID:PID présent dans la table Realtek de BTstack ou dans `OEM_TABLE` (toutes deux dans `resolve_realtek_pid` de ce fichier) est pris pour du Realtek avant que `vendor_for_usb` soit interrogé. Vérifiez que le vôtre ne figure dans aucune des deux.
4. `company_name()` : le company ID du Bluetooth SIG renvoyé par Read Local Version, s'il n'y est pas encore.
5. Tests : `app/src/crates/bt-host/tests/chips.rs` (les VID:PID et l'étiquette).

### Ouverture de l'adaptateur

- Les périphériques de classe Bluetooth (classe E0/01/01) s'ouvrent tels quels.
- Une puce qui annonce une classe constructeur (FF) dans sa ROM a aussi besoin de ses VID:PID dans `BUILTIN_VENDOR_CLASS` dans `app/src/crates/core/src/adapter.rs`. La ligne `usb.interfaces` du rapport de sonde indique la classe.

### Démarrage du chargeur

Faites comme Intel (cherchez `intel_loader`) :

6. `app/src/crates/bt-host/src/lib.rs` :
   - Ajoutez un champ de `HostConfig` comme `intel_loader`, avec sa valeur par défaut dans `HostConfig::new`, la déstructuration dans `BtHost::launch` et la ligne de débogage.
   - Ajoutez la branche de `BtHost::launch` qui installe le transport et appelle la fonction de démarrage de l'application au lieu de `setup_hci_and_power_on`. Ne prenez cette branche que hors H4 (`&& !tcp`, comme pour Intel) : le contrôleur de l'émulateur n'est pas une vraie puce.
   - Un seul chargeur s'exécute par démarrage. Quand les indicateurs de deux fabricants sont activés (deux adaptateurs sous WinUSB), la première branche l'emporte : testez donc avec votre seul adaptateur sous WinUSB.
7. `app/src/crates/bt-host/src/app.rs` : une fonction `start_<vendor>_loader` comme `start_intel_loader` (avec `use crate::<vendor>;`). Elle donne au chargeur `read_firmware_file(&dir, "<vendor>", name)` (nom du sous-dossier comme dans linux-firmware) et appelle `start_loader`.
8. `app/src/crates/core/src/adapter.rs`, `configure()` :
   - Activez le champ quand un adaptateur du fabricant pour lequel `chips::chip_supported(a.vendor, a.device.vid, a.device.pid)` est vrai est sous WinUSB et n'est pas utilisé (comme `config.intel_loader`, avec le message de journal d'Intel « in use by another program » pour les autres).
   - Ajoutez le champ à la ligne de débogage `adapter:` à cet endroit.
   - L'avertissement « firmware loading for this chip is not implemented » juste en dessous suit déjà `chip_supported`.
9. `app/src/crates/core/src/service.rs`, `host_config()` : ajoutez le champ à la ligne de débogage.

### Ce qu'affiche la fenêtre

10. `app/src/core/src/state.rs`, `vendor_note()` : une branche avec une nouvelle clé `firmware.vendor_<vendor>`, sortie de la branche `MediaTek | Qualcomm`, et son test.
    - Avant cette branche, la fonction renvoie `firmware.vendor_unsupported` pour les puces que `chip_supported` refuse : les autres puces du fabricant gardent ainsi cette note.
    - L'écran **Adaptateur** propose WinUSB à tout adaptateur dont la note n'est pas `firmware.vendor_unsupported`.
11. `app/lang/*.json` (les 12 langues, à la même ligne dans chacune) : la nouvelle clé, sur le modèle de celle d'Intel ("Intel adapter. …").
    - Quand le texte nomme un bouton ou un dossier, reprenez les termes de cette langue dans le même fichier (le bouton du dossier du firmware est `firmware.open_folder`).
    - Tout le fabricant : retirez son nom de `firmware.vendor_unsupported`.
    - Certaines puces : laissez le nom, car les autres puces du fabricant affichent encore ce texte.
12. `app/src/crates/ui-model/src/links.rs` : la page de firmware du fabricant (dans `LINKS`, `firmware_url()` et `vendor_firmware_url()`, comme le dossier linux-firmware d'Intel), pour que l'écran **Adaptateur** indique où trouver les fichiers. Ajoutez des tests dans le même fichier.
    - L'écran **Adaptateur** n'affiche la page que pour les adaptateurs dont la note n'est pas `firmware.vendor_unsupported` : les autres puces du fabricant ne la reçoivent donc pas.

### Documentation

13. Le tableau des puces de `docs/setup.md` et `docs/*/setup.md` (toutes les langues) : ajoutez une ligne comme celle d'Intel.
    - La ligne nomme les puces couvertes, les fichiers de firmware et leur emplacement : le dossier du firmware (`%APPDATA%\BlueCaster\firmware`) ou son sous-dossier `<vendor>`.
    - Nommez les boutons de la fenêtre comme les nomme le `app/lang/*.json` de chaque langue : `ui.nav.adapter` pour l'écran **Adaptateur**, `firmware.open_folder` pour le bouton qui ouvre ce dossier.
    - Tout le fabricant : retirez-le de la ligne « Not supported ». Certaines puces : gardez-y le fabricant et nommez les puces toujours non prises en charge.
    - Ajoutez le fabricant à la phrase en tête de la section Firmware (« Les adaptateurs Intel, MediaTek MT79xx, Qualcomm et Broadcom peuvent nécessiter leurs propres fichiers de firmware »).
14. [Verified Hardware](hardware) (`docs/hardware.md`) une fois que quelqu'un a utilisé l'adaptateur.
15. L'introduction de cette page (`docs/chip-support.md`, toutes les langues), qui nomme les fabricants sans chargeur (certaines puces : « the other <vendor> chips »).

## Étape 7 : l'essayer sur l'adaptateur

1. Compilez à la racine du dépôt : `cargo build --release -p bluecaster-core-exe`.
2. Quittez l'application installée (depuis son icône de la zone de notification).
3. Lancez le cœur en ligne de commande avec une capture HCI :

   ```bat
   target\release\bluecaster-core.exe --cli -u 0e8d:7961 --scan 5 --hci-capture loader.pklg
   ```

4. Lisez le journal : il montre chaque étape. `loader.pklg` s'ouvre dans Wireshark avec chaque commande, événement et transfert de contrôle dans l'ordre.
5. Débranchez l'adaptateur (ou éteignez le PC) et recommencez. Le téléchargement doit fonctionner sur une puce à froid, et ne rien faire quand le firmware est déjà en cours d'exécution.

{: .note }
Avec plusieurs adaptateurs sous WinUSB, BlueCaster privilégie un adaptateur Realtek et applique la configuration de sa puce, même avec `-u`. Réglez **Adaptateur > Puce Bluetooth** sur **Pas Realtek**, ou testez avec votre seul adaptateur sous WinUSB.

Testez ensuite avec la fenêtre :

- Diffusez un moment vers un casque.
- Vérifiez que **Redémarrer le Bluetooth** et un rebranchement remettent tous deux l'adaptateur en marche.
- Pendant le démarrage de l'adaptateur, l'écran **Adaptateur** affiche l'état du chargeur sous l'état du Bluetooth (« chargement 42 % », ou un échec). En mode développeur, cet état reste affiché une fois l'adaptateur prêt, avec les noms de vos `step()` et le résultat.

## Étape 8 : ouvrir la pull request

Avant de l'ouvrir, lancez ces vérifications à la racine du dépôt (voir [Compilation](building) pour l'installation). `cargo test` vérifie aussi votre modification de `links.rs` à l'étape 6 (point 12).

```bat
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
python tools/check_lang.py
```

`pwsh ./build.ps1 -Test` lance tout.

- Clippy vérifie aussi les noms : une variante de `State` appelée `PatchState` échoue sur `enum_variant_names` ; appelez-la `Patch`.
- `check_lang.py` peut signaler des « long hints left » qui existaient avant votre modification. Seules les erreurs et les clés manquantes sont à corriger de votre côté.
- D'autres endroits mentionnent au passage MediaTek ou Qualcomm comme non pris en charge (les tests de l'interface, des commentaires dans `view/adapter.rs` et `probe.rs`, le choix « Pas Realtek »). Laissez-les tels quels.

Dans la pull request :

- Basez-la sur la branche `develop-v*` actuelle.
- Indiquez les adaptateurs testés (produit, VID:PID, puce), à froid et à chaud, et joignez un rapport de sonde et la capture HCI d'un téléchargement.
- Indiquez d'où viennent les informations du chargeur.
