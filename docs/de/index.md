---
title: Startseite
layout: default
nav_order: 15
has_children: true
has_toc: false
---

# BlueCaster

Leistungsstarker Bluetooth-Audiosender für Windows mit voller Codec-Unterstützung.
{: .fs-6 .fw-300 }

BlueCaster streamt Hi-Fi-Codecs wie **LDAC@96 kHz**, **LHDC V5@192 kHz** und **aptX Adaptive** an Ihre Kopfhörer und Ohrhörer. Windows selbst unterstützt keinen dieser Codecs.

- **Funktioniert mit dem Bluetooth, das Sie schon haben.** Verwenden Sie einen günstigen USB-Dongle oder das eingebaute Bluetooth von Intel, Realtek oder MediaTek in vielen Notebooks. Mit einem Klick geben Sie den Adapter an Windows zurück.
- **Ein Headset-Mikrofon, das nicht stört.** Das Mikrofon schaltet sich nur ein, während eine App aufnimmt. Den Rest der Zeit hören Sie Musik in voller Qualität. Rauschunterdrückung ist eingebaut.
- **Keine zusätzlichen Tools nötig.** BlueCaster richtet den Adapter direkt in der App ein.

![Codecs-Seite von BlueCaster: LDAC 990 kbps / 96 kHz an Sony WH-1000XM4, mit der BlueCaster-Karte über den Windows-Schnelleinstellungen](../images/app_sample.png)

[Erste Schritte](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## Unterstützte Codecs

| Codec | Bitrate | Abtastrate | Bittiefe | Latenz |
|:------|:--------|:-----------|:---------|:-------|
| LHDC V5 | 400/500/900/1000 kbps, ABR 160--400 kbps | 44,1/48/96/192 kHz | 16/24 Bit | -- |
| LDAC | 330/660/990 kbps | 44,1--96 kHz | 16/24/32 Bit | ~200 ms |
| aptX Adaptive | 265/427 kbps (96 kHz: 646) | 48/96 kHz | 24 Bit | -- |
| Opus | 256 kbps | 48 kHz | 16 Bit | -- |
| aptX HD | 576 kbps | 44,1/48 kHz | 24 Bit | ~150 ms |
| aptX | 352/384 kbps | 44,1/48 kHz | 16 Bit | -- |
| aptX Low Latency | 352 kbps | 44,1/48 kHz | 16 Bit | ~32 ms |
| AAC | bis 256 kbps | 44,1/48 kHz | 16 Bit | ~150 ms |
| SBC XQ | ca. 385/505/552 kbps | 44,1/48 kHz | 16 Bit | ~150 ms |
| SBC | bis ca. 345 kbps | 44,1/48 kHz | 16 Bit | ~150 ms |
| FastStream | 198/216 kbps | 44,1/48 kHz | 16 Bit | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 Bit | -- |
| SSC | 192 kbps (96 kHz: 584), mit ABR herunter bis 88 (96 kHz: 152) | 44,1/48/96 kHz | 16/24 Bit | -- |
| LC3 (LE Audio) 🧪 | 32--124 kbps pro Kanal | 16/24/32/48 kHz | 16 Bit | ~140 ms |
| LC3 LL (LE Audio GMAP) 🧪 | 64--96 kbps pro Kanal | 32/48 kHz | 16 Bit | ~30 ms |

Die Latenzwerte sind typische Werte und wurden nicht mit BlueCaster gemessen.

### Codec-Unterstützung nach Plattform (Senden an Kopfhörer)

| Codec | Windows 10 integriert | Windows 11 integriert | Ubuntu integriert (PipeWire) | **BlueCaster** (Windows 10 / 11) |
|:------|:---------------------:|:---------------------:|:----------------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus (A2DP-Opus von Android) | ❌ | ❌ | ✅ PipeWire 1.2+ | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅ (wenn die Kopfhörer es erlauben) |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅ (nur Musik, nur bei ausdrücklicher Auswahl) |
| Opus 05 (eigenes Opus von PipeWire) | ❌ | ❌ | ✅ (nur zu PipeWire-Geräten) | ✅ (Entwicklermodus, [Details](advanced#opus-05)) |
| SSC (Codec von Samsung für Galaxy Buds) | ❌ | ❌ | ❌ | 🧪 (nur bei ausdrücklicher Auswahl, [Details](advanced#ssc)) |
| LC3 (LE Audio) | ❌ | ✅ mit LE-Audio-Hardware | ✅ | 🧪 ([Details](usage#le-audio)) |

✅ unterstützt · 🧪 experimentell · ❌ nicht unterstützt. „Integriert“ bedeutet das Bluetooth-Audio des Betriebssystems ohne BlueCaster. Die Ubuntu-Spalte zeigt Ubuntu 26.04.

{: .note }
**Brauchen Sie nur klassisches aptX?** Windows unterstützt klassisches aptX bereits. Dafür brauchen Sie BlueCaster also nicht.

### Hinweise zu den Codecs

| Codec | Hinweise |
|:--|:--|
| LHDC V5 | Bei 1000 kbps / 192 kHz bestätigt. Nur verlustbehaftet: kein LHDC V2/V3 und kein verlustfreier Modus. Bei automatischer Auswahl an erster Stelle |
| aptX Adaptive | 48 kHz, 24 Bit (44,1-kHz-Audio wird mit 48 kHz gesendet). Hoch verwendet 427 kbps mit ABR, Niedrige Latenz 265 kbps. 96 kHz (646 kbps), wenn Sie es wählen und die Kopfhörer es unterstützen. Mit echten Kopfhörern bestätigt ([Details](usage#aptx-compatibility)) |
| Opus | A2DP-Opus von Android, 48 kHz, 256 kbps Stereo. Bei automatischer Auswahl hinter aptX Adaptive |
| SBC XQ | Mit einem Sony WH-1000XM4 bestätigt (552 kbps). Lehnen die Kopfhörer es ab, verwendet BlueCaster normales SBC |
| FastStream | Nur Musik. Die automatische Auswahl wählt es nie |
| SSC | Für Galaxy Buds. Mit Galaxy Buds 2 bestätigt (48 kHz, 24 Bit, 192 kbps). Die automatische Auswahl wählt es nie |

{: .warning }
**Opus, Opus 05 und FastStream** sind noch nicht mit echten Kopfhörern geprüft.

## Aufnahmemodi

| Modus | Was BlueCaster sendet | Anwendungsfall |
|:------|:-------------|:---------------|
| **Standardgerät** | Den gesamten Ton des Standardwiedergabegeräts | Einfache Einrichtung: Jeder Ton geht an die Kopfhörer |
| **Virtuelles Gerät** | Ein virtuelles Audiogerät wie VB-CABLE oder VoiceMeeter | Einige Apps an Bluetooth senden, den übrigen Ton auf den Lautsprechern lassen |
| **Anwendung** | Den Ton einer einzelnen App (Windows 11 / Windows 10 2004+) | Eine einzelne App oder die Ausgabe einer Equalizer-App |

Mit **Standardgerät** spielt der Ton auch weiter über die Lautsprecher des PCs. Siehe [Aufnahmemodi](usage#capture-modes).

## Funktionen

- **Automatische Codec-Wahl** mit ABR für instabile Verbindungen (LDAC, LHDC V5, aptX Adaptive, SBC)
- **Automatische Neuverbindung** nach einem Verbindungsabbruch und nach dem Energiesparmodus
- **Fenster, Infobereich und Befehlszeile** ([Verwendung](usage))
- **Kopfhörersteuerung**: synchrone Lautstärke sowie Tasten für Wiedergabe/Pause und Titelwechsel ([Verwendung](usage#headphone-buttons))
- **Einstellungen pro Gerät**: Jedes Audiogerät hat einen eigenen Codec und eine eigene Quelle
- **Verbindungsqualität und Meiden von WLAN-Kanälen** ([Verwendung](usage#link-quality))
- **Automatische Updates**, die warten, bis das Audiogerät getrennt ist ([Verwendung](usage#updates))
- **Diagnose** für Fehlerberichte
- **12 Sprachen**: Englisch, Japanisch, vereinfachtes / traditionelles Chinesisch, Koreanisch, Deutsch, Französisch, Spanisch, Ukrainisch, Russisch, Türkisch und brasilianisches Portugiesisch
- **LE Audio** (experimentell) ([Verwendung](usage#le-audio))

## Funktionsweise

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["System-Loopback"]
    s2["Virtuelles Gerät"]
    s3["Anwendung (Prozess-Loopback)"]
    s1 & s2 & s3 --> cap["WASAPI-Loopback-Aufnahme (PCM)"]
    cap --> enc["Audio-Encoder:<br>LDAC / aptX-Familie / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack: A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → USB-Bluetooth-Adapter"]
    usb -.-> hp["Kopfhörer"]
```

BlueCaster umgeht den Bluetooth-Stack von Windows: [BTstack](https://github.com/bluekitchen/btstack) steuert den USB-Adapter über WinUSB direkt an. Wenn Sie das Fenster schließen, läuft der Ton weiter ([Architektur](architecture)).

## Mehr

- **[Geprüfte Hardware](hardware)**: Adapter und Kopfhörer, die Nutzer ausprobiert haben, etwa Sony WH-1000XM4, EarFun Air Pro 4+, TP-Link UB500 und das eingebaute Bluetooth von Notebooks
- **[Aussetzer und Verbindungsprobleme](wireless)**: was Sie prüfen sollten, bevor Sie ein Problem melden
- **[Funktioniert mit](works-with)**: Apps anderer Anbieter, etwa zur Steuerung von Ohrhörern
- **[Erweiterte Funktionen und Entwicklermodus](advanced)**: Werkzeuge für Fortgeschrittene, Diagnose und Entwicklerfunktionen
