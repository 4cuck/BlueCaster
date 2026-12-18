---
title: Installation
layout: default
parent: Accueil
nav_order: 1
---

# Installation
{: .no_toc }

## Table des matières
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Prérequis

- **Windows 10 / 11** (x64 ou ARM64)
- **Un adaptateur Bluetooth USB pour BlueCaster.** Un dongle séparé est l'idéal. Un adaptateur USB intégré convient aussi, mais Windows perd alors son propre Bluetooth (voir l'[étape 2](#winusb)).

BlueCaster attribue lui-même le pilote WinUSB : [Zadig](#zadig) n'est donc pas nécessaire.

## Installer BlueCaster

Chaque [version](https://github.com/SeiyaFunaokaJP/BlueCaster/releases) est proposée sous deux formes contenant les mêmes fichiers.

| | Programme d'installation | Portable |
|:--|:--|:--|
| Fichier (x64) | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| Fichier (ARM64) | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| Lancement | Entrée **BlueCaster** du menu Démarrer | Extrayez-le où vous voulez et lancez `bluecaster.exe` |
| Mises à jour | **Paramètres > Mises à jour > Mettre à jour maintenant** | L'application se contente de vous les signaler |
| Emplacement des programmes | `%LOCALAPPDATA%\BlueCaster\` | Là où vous l'avez extrait |

- Le programme d'installation ne demande pas de droits administrateur et ajoute un programme de désinstallation.
- La version portable a besoin de `bluecaster.exe`, `bluecaster-core.exe` et `bluecaster-driver.exe` dans un même dossier.
- Les deux formes enregistrent les paramètres, les profils, les clés de liaison et le firmware dans `%APPDATA%\BlueCaster`. Vous pouvez donc passer de l'une à l'autre.

{: .warning }
La désinstallation supprime `%APPDATA%\BlueCaster`, sauf si vous désactivez **Supprimer les données utilisateur**.

Vous passez de la v1 ou de la 2.0.x (A2DP Windows Bridge) à BlueCaster ? Lancez le programme d'installation par-dessus l'ancienne version. Vos paramètres et vos associations sont repris ([détails](upgrading#from-v1)).

## Étape 1 : configuration au premier lancement {#first-run}

Branchez l'adaptateur Bluetooth USB et lancez BlueCaster. L'**Assistant de configuration** vous mène à une première connexion en quatre étapes.

- L'assistant s'ouvre quand il n'y a encore aucun appareil audio, ou aucun adaptateur avec WinUSB.
- **Configurer plus tard** ignore la suite. **Paramètres > Avancé > Lancer la configuration** rouvre l'assistant.

### 1. Choisir l'adaptateur

- Si votre adaptateur n'apparaît pas, branchez-le et cliquez sur **Actualiser**.
- Les adaptateurs marqués **Non pris en charge** ne peuvent pas être sélectionnés.

### 2. Pilote et firmware

**Configurer cet adaptateur** remplace le pilote de l'adaptateur par WinUSB ([étape 2](#winusb)) et télécharge le firmware Realtek dont il a besoin ([Firmware](#firmware)). Windows demande l'autorisation de l'administrateur.

{: .warning }
Les appareils que Windows a associés par cet adaptateur, comme un clavier ou une souris, cessent de fonctionner dans Windows tant que BlueCaster utilise l'adaptateur. **Configurer cet adaptateur** les liste d'abord, et **Annuler** permet de les garder. Les appareils dotés de leur propre récepteur USB ne sont pas concernés.

### 3. Trouver vos appareils audio

1. Mettez l'appareil audio en mode d'association. La recherche démarre automatiquement.
2. Cliquez sur **Connecter** à côté de l'appareil, ou saisissez son adresse et cliquez sur **Utiliser**.
3. BlueCaster enregistre l'appareil avec le codec réglé sur Auto (le meilleur qu'il prend en charge) et s'y connecte.

- **Ajouter un appareil** déconnecte l'appareil actuel et en recherche un autre.
- **Importer les associations de Windows** reprend les appareils que Windows a associés par cet adaptateur ([étape 3](#headphones)).
- **Suivant** fonctionne aussi sans appareil. Vous pourrez ajouter des appareils plus tard dans **Périphériques audio**.

#### Câbles virtuels

Les nouveaux appareils utilisent comme source le **Hi-Fi Cable** s'il est installé, sinon VB-CABLE.

| Câble | Recommandé pour | Dans l'assistant |
|:--|:--|:--|
| Hi-Fi Cable | Le son (ajoute le moins de latence) | **Télécharger** ouvre la page de VB-Audio |
| VB-CABLE | Le micro du casque | **Installer** télécharge et installe le paquet de VB-Audio (1,3 Mo) |

- Si la demande d'autorisation administrateur pour VB-CABLE n'apparaît pas, redémarrez Windows.
- Quand BlueCaster détecte un nouveau câble, les appareils réglés sur **Périphérique par défaut** passent à ce câble.

{: .note }
Les deux câbles sont des donationwares de VB-Audio ([vb-cable.com](https://vb-cable.com/)). BlueCaster n'inclut pas VB-CABLE, et les dons vont à VB-Audio. Les entreprises et autres organisations ont besoin d'une licence par installation ([licences](https://vb-audio.com/Services/licensing.htm)).

### 4. Paramètres généraux

Choisissez le thème, le démarrage, les notifications et les mises à jour, comme dans Paramètres. La première configuration active **Démarrer avec Windows** et **Démarrer dans la zone de notification**.

## Étape 2 : attribuer WinUSB à l'adaptateur {#winusb}

BlueCaster pilote directement l'adaptateur via WinUSB, le pilote USB générique inclus dans Windows. Avec un **adaptateur dédié**, votre Bluetooth intégré continue de fonctionner dans Windows.

**Configurer cet adaptateur**, dans l'assistant, s'en charge pour vous. Pour le faire à la main :

1. Ouvrez l'écran **Adaptateur**.
2. Cliquez sur **Remplacer par le pilote WinUSB** et confirmez la demande d'autorisation administrateur.
3. La ligne du pilote indique désormais **WinUSB**.

Si la ligne du pilote indique **Rebranchez ou redémarrez Windows**, débranchez l'adaptateur et rebranchez-le (pour un adaptateur intégré, redémarrez Windows). D'ici là, la connexion échoue avec `failed to initialize WinUSB (error 50)`.

{: .warning }
Tant que l'adaptateur a WinUSB, le Bluetooth de Windows ne peut pas l'utiliser. Si vous confiez à BlueCaster un adaptateur intégré, **le PC n'a plus du tout de Bluetooth Windows** (ni souris, ni clavier, ni autre appareil audio) jusqu'à la restauration de son pilote.

### Rendre l'adaptateur à Windows

**Restaurer le pilote d'origine**, sur l'écran **Adaptateur**, rend l'adaptateur au Bluetooth de Windows.

- Windows n'utilise qu'un adaptateur Bluetooth à la fois. Si un autre adaptateur est actif, désactivez-le dans le Gestionnaire de périphériques, puis débranchez et rebranchez celui-ci.
- Les casques que Windows avait associés par cet adaptateur se connectent dans Windows sans nouvelle association. BlueCaster transmet la nouvelle clé à Windows.
- Les appareils LE (LE Audio) doivent être associés de nouveau dans Windows. Le mode développeur permet d'essayer de transmettre aussi les clés LE ([Avancé](advanced#developer-debug)).

### Lors de la désinstallation

| Option | Effet | Par défaut |
|:--|:--|:--|
| **Rétablir le pilote Bluetooth d'origine** | Restaure chaque adaptateur que BlueCaster a passé sous WinUSB | Activée |
| **Supprimer les données utilisateur** | Supprime les paramètres, codecs, associations et firmware dans `%APPDATA%\BlueCaster` | Activée |
| **Supprimer VB-CABLE** | Affichée si VB-CABLE est installé | Désactivée, car d'autres applications peuvent l'utiliser |
| **Supprimer Hi-Fi Cable** | Affichée si le Hi-Fi Cable est installé | Désactivée, car d'autres applications peuvent l'utiliser |

- Pour les adaptateurs configurés avec Zadig, **Rétablir le pilote Bluetooth d'origine** est désactivée par défaut. Si vous l'activez, Windows choisit leur pilote.
- Les mises à jour et une désinstallation silencieuse (`/S`) conservent WinUSB et vos données utilisateur.

### Utiliser Zadig à la place {#zadig}

Un pilote WinUSB installé avec [Zadig](https://zadig.akeo.ie/) fonctionne tout aussi bien :

1. Dans Zadig, choisissez **Options > List All Devices**.
2. Sélectionnez votre adaptateur Bluetooth USB.
3. Sélectionnez **WinUSB** et cliquez sur **Replace Driver**.

### À la main dans le Gestionnaire de périphériques {#device-manager}

Utilisez le Gestionnaire de périphériques (clic droit sur **Démarrer**) si l'adaptateur n'apparaît pas dans la liste de BlueCaster ou si un bouton de l'écran **Adaptateur** échoue. Ces deux opérations demandent des droits d'administrateur.

**Remplacer par le pilote WinUSB**

1. Trouvez l'adaptateur sous **Bluetooth**. **Affichage > Périphériques par connexion** aide à le distinguer du Bluetooth intégré.
2. Clic droit sur l'adaptateur > **Mettre à jour le pilote** > **Parcourir mon poste de travail pour rechercher des pilotes** > **Choisir parmi une liste de pilotes disponibles sur mon ordinateur**.
3. Si Windows demande un type de périphérique, choisissez **Périphériques USB**.
4. Décochez **Afficher les matériels compatibles**, choisissez **Périphérique WinUsb** comme fabricant et comme modèle, cliquez sur **Suivant** et confirmez.
5. Redémarrez BlueCaster, ou rouvrez l'écran **Adaptateur**.

**Restaurer le pilote d'origine**

1. Sous **Périphériques USB**, clic droit sur l'adaptateur > **Désinstaller l'appareil**. Si le pilote vient de Zadig, cochez aussi **Tenter de supprimer le pilote de ce périphérique**.
2. Débranchez l'adaptateur et rebranchez-le. Windows installe son propre pilote.
3. Si l'adaptateur porte alors une marque jaune (par exemple code 31), choisissez **Mettre à jour le pilote** > **Parcourir mon poste de travail pour rechercher des pilotes** > **Choisir parmi une liste de pilotes disponibles sur mon ordinateur** > **Adaptateur Bluetooth générique**.

## Étape 3 : trouver votre casque {#headphones}

Mettez le casque en mode d'association, puis cliquez sur **Rechercher** dans **Périphériques audio**. La recherche dure 30 secondes. Dans l'assistant, la recherche continue jusqu'à ce qu'un appareil se connecte.

### Saisir l'adresse à la main

Si la recherche ne trouve pas le casque, saisissez son adresse Bluetooth sous **Manuel :** et cliquez sur **Utiliser**. Tous les formats courants fonctionnent, comme `AA:BB:CC:DD:EE:FF` ou `AABBCCDDEEFF`.

Pour trouver l'adresse d'un casque associé à Windows, ouvrez **Paramètres > Bluetooth et appareils**, cliquez sur l'appareil, puis sur **Propriétés**.

### Importer les associations de Windows

Les casques que Windows a associés par cet adaptateur peuvent garder cette association.

- **Importer les associations de Windows**, dans l'assistant, les liste. Les appareils importés se connectent sans passer par le mode d'association.
- Windows demande l'autorisation de l'administrateur.
- **Ajouter quand même** associe de nouveau un tel appareil comme un nouvel appareil.

Un nouveau casque démarre avec le codec réglé sur **Auto** et l'audio du système comme source. Voir [Utilisation](usage) pour tout le reste.

---

## Firmware (adaptateurs Realtek) {#firmware}

Les adaptateurs à puce Realtek (comme le TP-Link UB500) ont besoin du firmware de Realtek. Les adaptateurs CSR n'en ont pas besoin. Pour les autres puces, voir [Adaptateurs recommandés](#adapters).

{: .note }
Sans le firmware, un adaptateur Realtek s'ouvre quand même et semble fonctionner, mais la connexion ou la diffusion échoue. Un adaptateur garde le firmware chargé tant qu'il reste alimenté : la suppression des fichiers n'a donc d'effet qu'après un redémarrage ou un rebranchement.

### Dans l'application (téléchargement guidé)

L'écran **Adaptateur** et l'assistant indiquent l'état du firmware :

| État | Signification |
|:--|:--|
| **Firmware OK** | Les fichiers de firmware sont en place |
| **Aucun fichier Realtek requis** | La puce est réglée sur **Pas Realtek** |
| **Firmware introuvable** | Des fichiers manquent. L'état indique leurs noms |

**Télécharger le firmware** télécharge les fichiers depuis linux-firmware (kernel.org), les vérifie et les enregistre dans le dossier du firmware. Les fichiers ne font pas partie de BlueCaster et ne sont téléchargés que si vous le demandez.

### Téléchargement manuel

1. **Ouvrir la page de téléchargement** ouvre [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt). Téléchargez les fichiers `.bin` de firmware et de configuration de votre puce (comme `rtl8761bu_fw.bin` et `rtl8761bu_config.bin`).
2. **Ouvrir le dossier du firmware** ouvre `%APPDATA%\BlueCaster\firmware`. Placez-y les deux fichiers.

{: .note }
Ces fichiers propriétaires de Realtek proviennent du projet linux-firmware. Voir [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE) pour les conditions de redistribution.

### RTL8761B avec le pilote Windows de Realtek

Si le pilote Windows de Realtek est installé, un adaptateur RTL8761B (comme le TP-Link UB500) n'a besoin d'aucun téléchargement. BlueCaster utilise le firmware du pilote.

Pour charger plutôt les fichiers du dossier du firmware, sélectionnez **Utiliser un firmware personnalisé** dans le cadre Firmware de l'adaptateur. **Utiliser le firmware du pilote** permet de revenir en arrière.

### Autres fabricants

Pour les autres fabricants, une étiquette indique d'où vient le firmware :

| Étiquette | Fabricant | Remarques |
|:--|:--|:--|
| **Du pilote de MediaTek** | MediaTek | Gardez le pilote Windows du fabricant installé |
| **Du pilote de Qualcomm** | Qualcomm | Gardez le pilote Windows du fabricant installé |
| **Du pilote Wi-Fi** | Marvell | Laissez le Wi-Fi activé |
| **Du dossier du firmware** | Intel | Voir [Détails Intel](#intel-details) |
| **Facultatif** | Broadcom | Voir [Détails Broadcom](#broadcom-details) |
| **Inutile** | CSR, Barrot, Actions, Realtek RTL8761C | |

Après le chargement, l'étiquette indique **Chargé** ou **Non chargé**.

### Réglage Puce Bluetooth

La liste **Puce Bluetooth** de l'écran **Adaptateur** détermine si BlueCaster envoie le firmware Realtek :

| Choix | Signification |
|:-------|:--------|
| **Auto** (par défaut) | Choisit la puce des adaptateurs Realtek connus. Les autres adaptateurs ne reçoivent pas de firmware Realtek |
| **Pas Realtek** | N'envoie jamais de firmware Realtek |
| **RTL8761BU**, **RTL8822CU**, ... | Pour un adaptateur Realtek qu'Auto ne reconnaît pas, comme un produit OEM |
| **Custom** | Envoie `custom_fw.bin` et `custom_config.bin` du dossier du firmware à la place des fichiers propres à la puce. Uniquement pour les adaptateurs Realtek que reconnaît Auto |

{: .warning }
Ne choisissez pas une puce Realtek ni **Custom** pour un adaptateur non Realtek. L'adaptateur pourrait ne pas démarrer.

---

## Adaptateurs recommandés {#adapters}

Les adaptateurs Bluetooth USB 5.0+ donnent les meilleurs résultats avec les débits élevés comme LDAC. La page [Matériel vérifié](hardware) liste les adaptateurs et casques essayés par des utilisateurs.

| Puce | Exemples de produits | Firmware | Remarques |
|:--------|:-----------------|:---------|:------|
| Realtek | TP-Link UB500, RTL8761BU | Celui du pilote de Realtek, ou [téléchargez-le](#firmware) | Le mieux testé |
| Realtek | RTL8852BD (`0BDA:B853`), RTL8852BT, RTL8922A | Celui du pilote Windows de Realtek, ou le fichier indiqué dans le journal | Pas encore testé sur le matériel |
| Realtek | Dongles RTL8761C (ASUS USB-BT540, USB-BT600, Edimax `7392:F611`) | Aucun | Fonctionne d'emblée |
| Realtek | RTL8922D | – | Non pris en charge ([aider à en ajouter](chip-support)) |
| CSR | Dongles CSR8510 | Aucun | Fonctionne d'emblée |
| Barrot | Dongles Bluetooth 5.3 / 5.4 / 6.0 (`33FA:0001`, `33FA:0010`, `33FA:0012`) | Aucun | Deux retours d'utilisateurs pour l'instant |
| Barrot | Dongles Bluetooth 6.0 (`33FA:0013`, `33FA:0014`) | Aucun | Pas encore testé sur le matériel |
| Marvell | Microsoft Surface Pro / Surface Book (88W8897) | Celui du pilote Wi-Fi : laissez le Wi-Fi activé | Pas encore testé sur le matériel |
| Actions | Dongles ATS2851 (`10D7:B012`) | Aucun | Pas encore testé sur le matériel |
| Broadcom | ASUS BT400 (BCM20702), autres BCM20702 / BCM20703 / BCM43142 | Correctif facultatif ([détails](#broadcom-details)) | Fonctionne sans le correctif |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc` ([détails](#intel-details)) | La lecture des fichiers depuis le pilote Intel n'est pas encore testée sur le matériel |
| MediaTek | MT7925, MT7927, MT7922, MT7921, MT7902 (AMD RZ717, RZ738, RZ616, RZ608) | `BT_RAM_CODE_MT*_hdr.bin` du pilote de MediaTek, ou `mediatek/` dans linux-firmware | Le MT7927 n'est pas encore testé sur le matériel |
| MediaTek | MT7663 | Fichier de correctif du pilote de MediaTek, ou le fichier indiqué dans le journal | Pas encore testé sur le matériel |
| Qualcomm | QCA61x4, QCA9377, WCN6855 (FastConnect 6900), WCN785x (FastConnect 7800) | Celui du pilote de Qualcomm, ou `qca/` dans linux-firmware | Pas encore testé sur le matériel |
| Qualcomm Atheros | AR3012 et autres AR30xx (anciens portables) | Celui du pilote de Qualcomm Atheros, ou les fichiers indiqués dans le journal | Pas encore testé sur le matériel |
| MediaTek, Qualcomm | MT7935, MT7630, MT7650, QCA6290 | – | Non pris en charge ([aider à en ajouter](chip-support)) |

Les fichiers issus de linux-firmware ou indiqués dans le journal vont dans le dossier du firmware.

### Choisir parmi plusieurs adaptateurs

BlueCaster utilise le premier adaptateur avec WinUSB qu'il trouve. Pour en utiliser un autre, cliquez sur **Utiliser cet adaptateur** sur sa carte, sur l'écran **Adaptateur**.

### Détails Broadcom {#broadcom-details}

- BlueCaster envoie le correctif du pilote Windows de Broadcom, s'il est installé. Un fichier PatchRAM `.hcd` placé dans le dossier du firmware est prioritaire.
- Si le correctif échoue, BlueCaster vous demande de rebrancher l'adaptateur, puis n'envoie plus le correctif.
- Le correctif du pilote n'est pas encore testé sur le matériel.

### Détails Intel {#intel-details}

- Après un démarrage à froid, l'adaptateur a besoin des fichiers `ibt-*.sfi` et `ibt-*.ddc` indiqués dans le journal.
- BlueCaster les lit dans le pilote Windows d'Intel, s'il est installé. Sinon, placez dans le dossier du firmware les fichiers de `intel/` dans linux-firmware.
- Les 7260 / 3160 / 7265 / 3165 / 3168 n'ont besoin d'aucun fichier.
