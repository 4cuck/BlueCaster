---
title: Accueil
layout: default
nav_order: 16
has_children: true
has_toc: false
---

# BlueCaster

Émetteur audio Bluetooth avancé pour Windows, compatible avec tous les codecs.
{: .fs-6 .fw-300 }

BlueCaster diffuse des codecs Hi-Fi comme **LDAC@96 kHz**, **LHDC V5@192 kHz** et **aptX Adaptive** vers votre casque ou vos écouteurs. Windows ne prend en charge nativement aucun de ces codecs.

- **Fonctionne avec le Bluetooth que vous avez déjà.** Utilisez une clé USB bon marché, ou le Bluetooth Intel, Realtek ou MediaTek intégré à de nombreux portables. Un clic suffit pour rendre l'adaptateur à Windows.
- **Un micro de casque qui reste discret.** Le micro ne s'active que lorsqu'une application enregistre. Le reste du temps, votre musique garde sa pleine qualité. La réduction du bruit est intégrée.
- **Aucun outil supplémentaire.** BlueCaster configure l'adaptateur directement dans l'application.

![Écran Codecs de BlueCaster : diffusion LDAC 990 kbps / 96 kHz vers un Sony WH-1000XM4, avec sa carte au-dessus des paramètres rapides de Windows](../images/app_sample.png)

[Commencer](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## Codecs pris en charge

| Codec | Débit | Fréquence d'échantillonnage | Profondeur de bits | Latence |
|:------|:--------|:------------|:----------|:--------|
| LHDC V5 | 400/500/900/1000 kbps, ABR 160--400 kbps | 44.1/48/96/192 kHz | 16/24 bit | -- |
| LDAC | 330/660/990 kbps | 44.1--96 kHz | 16/24/32 bit | ~200 ms |
| aptX Adaptive | 265/427 kbps (96 kHz : 646) | 48/96 kHz | 24 bit | -- |
| Opus | 256 kbps | 48 kHz | 16 bit | -- |
| aptX HD | 576 kbps | 44.1/48 kHz | 24 bit | ~150 ms |
| aptX | 352/384 kbps | 44.1/48 kHz | 16 bit | -- |
| aptX Low Latency | 352 kbps | 44.1/48 kHz | 16 bit | ~32 ms |
| AAC | jusqu'à 256 kbps | 44.1/48 kHz | 16 bit | ~150 ms |
| SBC XQ | ~385/505/552 kbps | 44.1/48 kHz | 16 bit | ~150 ms |
| SBC | jusqu'à ~345 kbps | 44.1/48 kHz | 16 bit | ~150 ms |
| FastStream | 198/216 kbps | 44.1/48 kHz | 16 bit | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bit | -- |
| SSC | 192 kbps (96 kHz : 584), l'ABR descend jusqu'à 88 (96 kHz : 152) | 44.1/48/96 kHz | 16/24 bit | -- |
| LC3 (LE Audio) 🧪 | 32--124 kbps par canal | 16/24/32/48 kHz | 16 bit | ~140 ms |
| LC3 LL (LE Audio GMAP) 🧪 | 64--96 kbps par canal | 32/48 kHz | 16 bit | ~30 ms |

Les latences sont des valeurs typiques, non mesurées avec BlueCaster.

### Codecs pris en charge selon la plateforme (envoi vers le casque)

| Codec | Windows 10 natif | Windows 11 natif | Ubuntu natif (PipeWire) | **BlueCaster** (Windows 10 / 11) |
|:------|:-------------------:|:-------------------:|:--------------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus (Opus A2DP d'Android) | ❌ | ❌ | ✅ PipeWire 1.2+ | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅ (si le casque l'accepte) |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅ (musique uniquement, si vous le choisissez) |
| Opus 05 (Opus propre à PipeWire) | ❌ | ❌ | ✅ (uniquement vers des appareils PipeWire) | ✅ (mode développeur, [détails](advanced#opus-05)) |
| SSC (codec de Samsung pour les Galaxy Buds) | ❌ | ❌ | ❌ | 🧪 (si vous le choisissez, [détails](advanced#ssc)) |
| LC3 (LE Audio) | ❌ | ✅ avec du matériel LE Audio | ✅ | 🧪 ([détails](usage#le-audio)) |

✅ pris en charge · 🧪 expérimental · ❌ non pris en charge. « Natif » désigne l'audio Bluetooth propre au système, sans BlueCaster. La colonne Ubuntu correspond à Ubuntu 26.04.

{: .note }
**Seul l'aptX classique vous intéresse ?** Windows prend déjà en charge l'aptX classique : BlueCaster n'est donc pas nécessaire dans ce cas.

### Remarques sur les codecs

| Codec | Remarques |
|:--|:--|
| LHDC V5 | Confirmé à 1000 kbps / 192 kHz. Avec perte uniquement : ni LHDC V2/V3 ni mode sans perte. Auto le place en premier |
| aptX Adaptive | 48 kHz, 24 bits (l'audio en 44,1 kHz est envoyé en 48 kHz). Le mode Haute utilise 427 kbps avec ABR, le mode Faible latence 265 kbps. 96 kHz (646 kbps) si vous le choisissez et que le casque le prend en charge. Confirmé avec un vrai casque ([détails](usage#aptx-compatibility)) |
| Opus | Opus A2DP d'Android, 48 kHz, 256 kbps en stéréo. Auto le place après aptX Adaptive |
| SBC XQ | Confirmé avec un Sony WH-1000XM4 (552 kbps). Repasse en SBC si le casque le refuse |
| FastStream | Musique uniquement. Auto ne le choisit jamais |
| SSC | Pour les Galaxy Buds. Confirmé avec des Galaxy Buds 2 (48 kHz, 24 bits, 192 kbps). Auto ne le choisit jamais |

{: .warning }
**Opus, Opus 05 et FastStream** n'ont pas encore été testés avec un vrai casque.

## Modes de capture audio

| Mode | Ce que BlueCaster envoie | Utilisation |
|:-----|:------------|:---------|
| **Périphérique par défaut** | Tout le son du périphérique de lecture par défaut | Configuration simple : tous les sons vont vers le casque |
| **Périphérique virtuel** | Un périphérique audio virtuel comme VB-CABLE ou VoiceMeeter | Envoyer certaines applications vers le Bluetooth et garder le reste sur les haut-parleurs |
| **Application** | Le son d'une seule application (Windows 11 / Windows 10 2004+) | Une seule application, ou la sortie d'une application d'égaliseur |

Avec **Périphérique par défaut**, le son continue aussi d'être joué sur les haut-parleurs du PC. Voir [Modes de capture](usage#capture-modes).

## Fonctionnalités

- **Choix automatique du codec**, avec ABR pour les liaisons instables (LDAC, LHDC V5, aptX Adaptive, SBC)
- **Reconnexion automatique** après une perte de liaison et à la sortie de veille
- **Fenêtre, zone de notification et ligne de commande** ([Utilisation](usage))
- **Commandes du casque** : volume synchronisé, boutons lecture/pause et changement de piste ([Utilisation](usage#headphone-buttons))
- **Réglages par appareil** : chaque appareil audio a son propre codec et sa propre source
- **Qualité de liaison et évitement des canaux Wi-Fi** ([Utilisation](usage#link-quality))
- **Mises à jour automatiques**, installées une fois l'appareil audio déconnecté ([Utilisation](usage#updates))
- **Diagnostic** pour les rapports de bug
- **12 langues** : anglais, japonais, chinois simplifié / traditionnel, coréen, allemand, français, espagnol, ukrainien, russe, turc et portugais du Brésil
- **LE Audio** (expérimental) ([Utilisation](usage#le-audio))

## Fonctionnement

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["Bouclage système"]
    s2["Périphérique virtuel"]
    s3["Application (bouclage de processus)"]
    s1 & s2 & s3 --> cap["Capture en bouclage WASAPI (PCM)"]
    cap --> enc["Encodeur audio :<br>LDAC / famille aptX / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack : A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → adaptateur Bluetooth USB"]
    usb -.-> hp["Casque"]
```

BlueCaster contourne la pile Bluetooth de Windows : [BTstack](https://github.com/bluekitchen/btstack) pilote directement l'adaptateur USB via WinUSB. Fermer la fenêtre n'interrompt pas l'audio ([Architecture](architecture)).

## En savoir plus

- **[Matériel vérifié](hardware)** : adaptateurs et casques essayés par des utilisateurs, comme le Sony WH-1000XM4, les EarFun Air Pro 4+, le TP-Link UB500 et le Bluetooth intégré des portables
- **[Coupures et problèmes de connexion](wireless)** : les vérifications à faire avant de signaler un problème
- **[Compatible avec](works-with)** : applications tierces, comme les applications de contrôle d'écouteurs
- **[Options avancées et mode développeur](advanced)** : outils experts, diagnostic et fonctionnalités pour développeurs
