---
title: Home
layout: default
nav_order: 1
---

# BlueCaster

Advanced Bluetooth Audio Transmitter for Windows, with full codec support.
{: .fs-6 .fw-300 }

BlueCaster streams Hi-Fi codecs like **LDAC@96 kHz**, **LHDC V5@192 kHz** and **aptX Adaptive** to your headphones and earbuds. Windows doesn't support any of these codecs on its own.

- **Works with the Bluetooth you already have.** Use an inexpensive USB dongle, or the built-in Intel, Realtek or MediaTek Bluetooth on many laptops. One click gives the adapter back to Windows.
- **A headset mic that stays out of the way.** The mic turns on only while an app is recording, so music keeps full quality the rest of the time. Noise suppression is built in.
- **No extra tools needed.** BlueCaster sets up the adapter right in the app.

![BlueCaster's Codecs screen, streaming LDAC 990 kbps / 96 kHz to Sony WH-1000XM4, with its card above Windows Quick Settings](images/app_sample.png)

[Get Started](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## Supported Codecs

| Codec | Bitrate | Sample Rate | Bit Depth | Latency |
|:------|:--------|:------------|:----------|:--------|
| LHDC V5 | 400/500/900/1000 kbps, ABR 160--400 kbps | 44.1/48/96/192 kHz | 16/24 bit | -- |
| LDAC | 330/660/990 kbps | 44.1--96 kHz | 16/24/32 bit | ~200 ms |
| aptX Adaptive | 265/427 kbps (96 kHz: 646) | 48/96 kHz | 24 bit | -- |
| Opus | 256 kbps | 48 kHz | 16 bit | -- |
| aptX HD | 576 kbps | 44.1/48 kHz | 24 bit | ~150 ms |
| aptX | 352/384 kbps | 44.1/48 kHz | 16 bit | -- |
| aptX Low Latency | 352 kbps | 44.1/48 kHz | 16 bit | ~32 ms |
| AAC | up to 256 kbps | 44.1/48 kHz | 16 bit | ~150 ms |
| SBC XQ | ~385/505/552 kbps | 44.1/48 kHz | 16 bit | ~150 ms |
| SBC | up to ~345 kbps | 44.1/48 kHz | 16 bit | ~150 ms |
| FastStream | 198/216 kbps | 44.1/48 kHz | 16 bit | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bit | -- |
| SSC | 192 kbps (96 kHz: 584), ABR down to 88 (96 kHz: 152) | 44.1/48/96 kHz | 16/24 bit | -- |
| LC3 (LE Audio) 🧪 | 32--124 kbps per channel | 16/24/32/48 kHz | 16 bit | ~140 ms |
| LC3 LL (LE Audio GMAP) 🧪 | 64--96 kbps per channel | 32/48 kHz | 16 bit | ~30 ms |

Latency values are typical figures, not measured with BlueCaster.

### Codec Support by Platform (Sending to Headphones)

| Codec | Windows 10 built-in | Windows 11 built-in | Ubuntu built-in (PipeWire) | **BlueCaster** (Windows 10 / 11) |
|:------|:-------------------:|:-------------------:|:--------------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus (Android's A2DP Opus) | ❌ | ❌ | ✅ PipeWire 1.2+ | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅ (if the headphones allow it) |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅ (music only, when you choose it) |
| Opus 05 (PipeWire's own Opus) | ❌ | ❌ | ✅ (to PipeWire devices only) | ✅ (developer mode, [details](advanced#opus-05)) |
| SSC (Samsung's codec for Galaxy Buds) | ❌ | ❌ | ❌ | 🧪 (when you choose it, [details](advanced#ssc)) |
| LC3 (LE Audio) | ❌ | ✅ with LE Audio hardware | ✅ | 🧪 ([details](usage#le-audio)) |

✅ supported · 🧪 experimental · ❌ not supported. "Built-in" means the OS's own Bluetooth audio, without BlueCaster. The Ubuntu column shows Ubuntu 26.04.

{: .note }
**Only need classic aptX?** Windows already supports classic aptX, so you don't need BlueCaster for it.

### Codec notes

| Codec | Notes |
|:--|:--|
| LHDC V5 | Confirmed at 1000 kbps / 192 kHz. Lossy only: no LHDC V2/V3 or lossless mode. Auto ranks it first |
| aptX Adaptive | 48 kHz, 24-bit (44.1 kHz audio is sent at 48 kHz). High mode uses 427 kbps with ABR, Low Latency mode 265 kbps. 96 kHz (646 kbps) when you choose it and the headphones support it. Confirmed on real headphones ([details](usage#aptx-compatibility)) |
| Opus | Android's A2DP Opus, 48 kHz, 256 kbps stereo. Auto ranks it below aptX Adaptive |
| SBC XQ | Confirmed with a Sony WH-1000XM4 (552 kbps). Falls back to SBC if the headphones refuse it |
| FastStream | Music only. Auto never picks it |
| SSC | For Galaxy Buds. Confirmed with Galaxy Buds 2 (48 kHz, 24-bit, 192 kbps). Auto never picks it |

{: .warning }
**Opus, Opus 05 and FastStream** have not yet been tested with real headphones.

## Audio Capture Modes

| Mode | What BlueCaster sends | Use Case |
|:-----|:------------|:---------|
| **Default device** | All sound from the default playback device | Simple setup: every sound goes to the headphones |
| **Virtual Device** | A virtual audio device such as VB-CABLE or VoiceMeeter | Send some apps to Bluetooth and keep the rest on speakers |
| **Application** | One app's sound (Windows 11 / Windows 10 2004+) | One app, or the output of an equalizer app |

With **Default device**, the sound also keeps playing on the PC's speakers. See [Capture Modes](usage#capture-modes).

## Features

- **Auto codec choice** with ABR for unstable links (LDAC, LHDC V5, aptX Adaptive, SBC)
- **Auto-reconnect** after a lost link and after sleep
- **Window, tray and command line** ([Usage](usage))
- **Headphone controls**: synced volume, and play/pause and track buttons ([Usage](usage#headphone-buttons))
- **Per-device settings**: each audio device has its own codec and source
- **Link quality and Wi-Fi channel avoidance** ([Usage](usage#link-quality))
- **Automatic updates** that wait until the audio device disconnects ([Usage](usage#updates))
- **Diagnostics** for bug reports
- **12 languages**: English, Japanese, Simplified / Traditional Chinese, Korean, German, French, Spanish, Ukrainian, Russian, Turkish and Brazilian Portuguese
- **LE Audio** (experimental) ([Usage](usage#le-audio))

## How It Works

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["System loopback"]
    s2["Virtual device"]
    s3["Application (process loopback)"]
    s1 & s2 & s3 --> cap["WASAPI loopback capture (PCM)"]
    cap --> enc["Audio encoder:<br>LDAC / aptX family / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack: A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → USB Bluetooth adapter"]
    usb -.-> hp["Headphones"]
```

BlueCaster bypasses the Windows Bluetooth stack: [BTstack](https://github.com/bluekitchen/btstack) controls the USB adapter directly through WinUSB. Closing the window does not stop the audio ([Architecture](architecture)).

## More

- **[Verified Hardware](hardware)**: adapters and headphones users have tried, such as the Sony WH-1000XM4, EarFun Air Pro 4+, TP-Link UB500 and laptops' built-in Bluetooth
- **[Dropouts and Connection Problems](wireless)**: checks to run before you report a problem
- **[Works With](works-with)**: third-party apps, such as earbud control apps
- **[Advanced and Developer Mode](advanced)**: expert tools, diagnostics and developer features
