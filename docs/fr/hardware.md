---
title: Matériel vérifié
layout: default
parent: Accueil
nav_order: 2.5
---

# Matériel vérifié
{: .no_toc }

Adaptateurs et casques utilisés avec BlueCaster, d'après les tests du mainteneur et les rapports des utilisateurs.

| Symbole | Signification |
|:--|:--|
| ✅ | Fonctionne |
| ⚠️ | Fonctionne avec des limites, ou en partie |
| ❌ | Ne fonctionne pas |
| ❓ | Non confirmé |

{: .note }
Vous avez essayé un autre matériel ? Dites-le-nous dans une [issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues) (ou dans [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11) pour les codecs), avec le texte de **Diagnostic > Copier le diagnostic**.

## Table des matières
{: .no_toc .text-delta }

1. TOC
{:toc}

## Adaptateurs Bluetooth

| Adaptateur | Puce | ID USB | Type | Résultat | Remarques | Source |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | Dongle USB | ✅ Le mieux testé | Firmware `rtl8761bu`. Pas de LE Audio | Mainteneur ; [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Dongle RTL8761B générique | Realtek RTL8761BU | 0BDA:A729 | Dongle USB | ✅ | Firmware `rtl8761bu`. Pas de LE Audio | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66), [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Realtek RTL8852BE (portable) | Realtek RTL8852BU | 0BDA:4853 | Intégré | ✅ | Firmware `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | Dongle USB | ✅ | Aucun fichier de firmware nécessaire | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek | 0B05:1D70 | Dongle USB | ✅ | LE Audio et Auracast (jusqu'à deux diffusions simultanées) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek | 0B05:1BEF | Dongle USB | ✅ | LE Audio, micro compris | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| Dongle « Realtek Bluetooth 6.0 » | Realtek RTL8761B | 0BDA:A760 | Dongle USB | ✅ | Pas encore détecté automatiquement. Pas de LE Audio | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek | 7392:F611 | Dongle USB | ✅ | Aucun fichier de firmware nécessaire. LE Audio et Auracast (testé uniquement avec des diffusions publiques) | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Dongle CSR8510 A10 | CSR8510 | 0A12:0001 | Dongle USB | ✅ | Aucun fichier de firmware nécessaire | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | Intégré | ✅ | AAC et LDAC. Firmware `ibt-0180-0041` ou `ibt-1040-0041`, issu de `intel/` dans linux-firmware (le journal indique lequel) | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261), [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | Intégré | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | Intégré | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | Intégré | ✅ | Firmware issu du pilote Windows de MediaTek. LE Audio pas encore fiable | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | Intégré | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| Adaptateur « MA530 » | Non indiquée | – | Dongle USB | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3), [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Dongles UGREEN Bluetooth 5.4 et 6.0 | Non indiquée | – | Dongle USB | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

Tant que BlueCaster utilise un adaptateur intégré, Windows n'a plus de Bluetooth. Les adaptateurs Qualcomm n'ont encore fait l'objet d'aucun rapport. Voir [Adaptateurs recommandés](setup#adapters).

## Casques {#headphones}

| Casque | Adaptateur | Codecs | Remarques | Version | Source |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps (jusqu'à 96 kHz) · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | Pas d'aptX sur ce modèle. Pas de LDAC tant que le multipoint est activé | 1.0 – 2.0 | Mainteneur |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps, 48 kHz / 24 bit | Windows 10 22H2 | 1.0.12, 1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | RTL8852BU intégré | ✅ LDAC 990 kbps, 48 kHz / 24 bit (aucun paquet perdu en 5 minutes) | Désactivez LE Audio sur le casque. Utilisez le mode d'association pour la première connexion | 2.0.1, 2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | Intel 9560 intégré | ✅ LDAC 990 kbps, 48 kHz / 24 bit | ABR désactivé | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | Intel AX211 intégré | ✅ SSC 192 kbps, 48 kHz / 24 bit · ✅ AAC · ✅ SBC | Les écouteurs n'annoncent pas de mode 96 kHz | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1, 2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | « MA530 » | ✅ aptX | aptX Adaptive pas encore testé | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Casque LHDC V5 (modèle non indiqué) | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | Réglez l'application du casque sur le mode 192 kHz. Le mode 96 kHz n'accepte que 400 kbps | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz (aucun paquet perdu en 10 minutes) | BlueCaster active le Hi-Res et se reconnecte. Sans Hi-Res, les écouteurs n'acceptent que 48 kHz et 400 kbps | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | Activez le Hi-Res dans l'application des écouteurs. Paquets perdus à 1000 kbps, probablement à cause d'un Wi-Fi proche | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC (muet) | La correction AAC ([#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)) n'est pas encore confirmée sur ce modèle | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43), [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | Choisissez LDAC dans le profil (sélection automatique désactivée) : BlueCaster passe alors les écouteurs en mode « priorité à la qualité sonore ». Pas encore confirmé. Pas de L2HC (propriétaire) | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC sur certaines connexions seulement. Pas de codec Huawei (0x027D/0x4C36) | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | Choisissez LDAC dans le profil (sélection automatique désactivée). Sur un Wi-Fi 2,4 GHz chargé, réglez l'AFH sur Manuel avec le canal du routeur | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB (dual gold label) | CSR8510 A10 | ✅ SBC · ❓ LDAC | Correction LDAC pas encore confirmée | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | LDAC était le plus stable. LHDC V5 peut se couper de façon aléatoire | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | Non indiqué | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | Non indiqué | ✅ Fonctionne (codec non indiqué) | Pas de contrôle du bruit dans BlueCaster | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | Non indiqué | ✅ LDAC · ❌ LHDC V3 | Tous les autres codecs fonctionnent aussi. LDAC nécessite le firmware bêta de FiiO. Pas de LHDC V3, faute d'encodeur open source | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ Mode jeu (48 kHz, 6,25 ms, 138 kbps par canal) | Le contrôle du bruit fonctionne. Testé brièvement seulement | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ Mode jeu | Avec le Mode jeu choisi, les écouteurs se connectent en trames normales de 10 ms. Testé brièvement seulement | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | Activez LE Audio sur les écouteurs. Brèves coupures. Le LE Audio de ces écouteurs est instable en général | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## Pas encore vérifié

- **Codecs sur de vrais casques** : Opus, Opus 05, FastStream
- **LE Audio** (expérimental) : pas encore fiable sur les adaptateurs physiques
- **Windows sur ARM64**, et **Windows 10 avec la v2 ou ultérieure**

Voir aussi [Comment BlueCaster est testé](advanced#test-equipment).
