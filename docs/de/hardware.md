---
title: Geprüfte Hardware
layout: default
parent: Startseite
nav_order: 2.5
---

# Geprüfte Hardware
{: .no_toc }

Adapter und Kopfhörer, die mit BlueCaster im Einsatz waren – aus den Tests des Maintainers und aus Nutzerberichten.

| Zeichen | Bedeutung |
|:--|:--|
| ✅ | Funktioniert |
| ⚠️ | Funktioniert mit Einschränkungen oder teilweise |
| ❌ | Funktioniert nicht |
| ❓ | Nicht bestätigt |

{: .note }
Haben Sie andere Hardware ausprobiert? Berichten Sie bitte in einem [Issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues) davon (bei Codecs in [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11)) und fügen Sie den Text aus **Diagnose > Diagnose kopieren** ein.

## Inhalt
{: .no_toc .text-delta }

1. TOC
{:toc}

## Bluetooth-Adapter

| Adapter | Chip | USB-ID | Art | Ergebnis | Hinweise | Quelle |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | USB-Dongle | ✅ Am besten getestet | Firmware `rtl8761bu`. Kein LE Audio | Maintainer; [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Generischer RTL8761B-Dongle | Realtek RTL8761BU | 0BDA:A729 | USB-Dongle | ✅ | Firmware `rtl8761bu`. Kein LE Audio | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66), [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Realtek RTL8852BE (Notebook) | Realtek RTL8852BU | 0BDA:4853 | Eingebaut | ✅ | Firmware `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | USB-Dongle | ✅ | Keine Firmware-Dateien nötig | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek | 0B05:1D70 | USB-Dongle | ✅ | LE Audio und Auracast (bis zu zwei Broadcasts gleichzeitig) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek | 0B05:1BEF | USB-Dongle | ✅ | LE Audio, auch mit Mikrofon | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| Dongle „Realtek Bluetooth 6.0“ | Realtek RTL8761B | 0BDA:A760 | USB-Dongle | ✅ | Noch nicht automatisch erkannt. Kein LE Audio | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek | 7392:F611 | USB-Dongle | ✅ | Keine Firmware-Dateien nötig. LE Audio und Auracast (nur öffentliche Broadcasts getestet) | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| CSR8510-A10-Dongle | CSR8510 | 0A12:0001 | USB-Dongle | ✅ | Keine Firmware-Dateien nötig | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | Eingebaut | ✅ | AAC und LDAC. Firmware `ibt-0180-0041` oder `ibt-1040-0041` aus `intel/` von linux-firmware (das Protokoll nennt die Datei) | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261), [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | Eingebaut | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | Eingebaut | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | Eingebaut | ✅ | Firmware aus dem Windows-Treiber von MediaTek. LE Audio noch nicht zuverlässig | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | Eingebaut | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| Adapter „MA530“ | Nicht angegeben | – | USB-Dongle | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3), [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| UGREEN-Dongles Bluetooth 5.4 und 6.0 | Nicht angegeben | – | USB-Dongle | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

Solange BlueCaster einen eingebauten Adapter verwendet, hat Windows kein Bluetooth. Zu Qualcomm-Adaptern gibt es noch keine Berichte. Siehe [Empfohlene Adapter](setup#adapters).

## Kopfhörer {#headphones}

| Kopfhörer | Adapter | Codecs | Hinweise | Version | Quelle |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps (bis 96 kHz) · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | Kein aptX bei diesem Modell. Kein LDAC bei eingeschaltetem Multipoint | 1.0 – 2.0 | Maintainer |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps, 48 kHz / 24 Bit | Windows 10 22H2 | 1.0.12, 1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | Eingebauter RTL8852BU | ✅ LDAC 990 kbps, 48 kHz / 24 Bit (in 5 Minuten keine Pakete verloren) | LE Audio an den Kopfhörern ausschalten. Für die erste Verbindung den Kopplungsmodus verwenden | 2.0.1, 2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | Eingebauter Intel 9560 | ✅ LDAC 990 kbps, 48 kHz / 24 Bit | ABR aus | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | Eingebauter Intel AX211 | ✅ SSC 192 kbps, 48 kHz / 24 Bit · ✅ AAC · ✅ SBC | Die Ohrhörer führen keinen 96-kHz-Modus auf | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1, 2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | „MA530“ | ✅ aptX | aptX Adaptive noch nicht getestet | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| LHDC-V5-Kopfhörer (Modell nicht angegeben) | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | In der App der Kopfhörer den 192-kHz-Modus wählen. Der 96-kHz-Modus erlaubt nur 400 kbps | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz (in 10 Minuten keine Pakete verloren) | BlueCaster schaltet Hi-Res ein und verbindet sich neu. Ohne Hi-Res erlauben die Ohrhörer nur 48 kHz und 400 kbps | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | Hi-Res in der App der Ohrhörer einschalten. Bei 1000 kbps gingen Pakete verloren, wahrscheinlich wegen WLAN in der Nähe | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC (stumm) | Die AAC-Korrektur ([#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)) ist an diesem Modell noch nicht bestätigt | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43), [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | LDAC im Profil wählen (automatische Auswahl aus): BlueCaster schaltet die Ohrhörer dann auf „Klangqualität zuerst“. Noch nicht bestätigt. Kein L2HC (proprietär) | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC nur bei manchen Verbindungen. Kein Huawei-Codec (0x027D/0x4C36) | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC im Profil wählen (automatische Auswahl aus). In stark belegtem 2,4-GHz-WLAN AFH auf Manuell mit dem Kanal des Routers stellen | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB (Dual Gold Label) | CSR8510 A10 | ✅ SBC · ❓ LDAC | LDAC-Korrektur noch nicht bestätigt | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | LDAC lief am stabilsten. LHDC V5 kann sporadisch aussetzen | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | Nicht angegeben | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | Nicht angegeben | ✅ Funktioniert (Codec nicht angegeben) | Keine Geräuschkontrolle in BlueCaster | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | Nicht angegeben | ✅ LDAC · ❌ LHDC V3 | Alle anderen Codecs funktionieren ebenfalls. LDAC erfordert die Beta-Firmware von FiiO. Kein LHDC V3, da es keinen Open-Source-Encoder gibt | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ Spielmodus (48 kHz, 6,25 ms, 138 kbps pro Kanal) | Geräuschkontrolle funktioniert. Nur kurz getestet | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ Spielmodus | Bei gewähltem Spielmodus verbinden sich die Ohrhörer mit normalen 10-ms-Frames. Nur kurz getestet | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | LE Audio an den Ohrhörern einschalten. Kurze Aussetzer. LE Audio ist bei diesen Ohrhörern generell fehlerhaft | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## Noch nicht geprüft

- **Codecs an echten Kopfhörern**: Opus, Opus 05, FastStream
- **LE Audio** (experimentell): auf echten Adaptern noch nicht zuverlässig
- **Windows auf ARM64** und **Windows 10 mit v2 oder neuer**

Siehe auch [So wird BlueCaster getestet](advanced#test-equipment).
