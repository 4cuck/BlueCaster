---
title: Architecture
layout: default
nav_order: 5
---

# Architecture
{: .no_toc }

## Table of contents
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Overview

BlueCaster brings high-quality Bluetooth codecs to Windows without a kernel driver.

- **Codecs**: LHDC V5, LDAC, aptX Adaptive, aptX HD, aptX Low Latency, aptX, Opus, AAC, SBC XQ and SBC, plus LC3 over LE Audio (experimental).
- **Windows' own Bluetooth stack**: supports only SBC, classic aptX and AAC (Windows 11 only) for A2DP. BlueCaster adds the others.
- **Transport**: **BTstack + WinUSB**. Everything runs in user mode, so no driver signing is needed.
- **Language**: BlueCaster 2.0 is written in Rust.
  - The C libraries that cannot be replaced (BTstack and the codec encoders) are compiled from source and called through small FFI crates.
  - Everything else is Rust, the SBC encoder included.

## Processes

BlueCaster runs as up to three programs:

| Program | Runs | Does |
|:--------|:-----|:-----|
| `bluecaster-core.exe` | While BlueCaster is running (started by the window, the Start menu or **Start with Windows**) | Bluetooth, audio capture and encoding, profiles and settings, the tray icon and its menu, the IPC server. `--cli` runs the same core from a console instead |
| `bluecaster.exe` | Only while a window is open (exits 3 minutes after the last one was closed) | The main window and the tray flyout (Rust, GPUI). Holds no state of its own |
| `bluecaster-driver.exe` | Briefly, with administrator rights (UAC), for a driver change or key import | Assigns WinUSB to an adapter, restores the adapter's previous driver, or reads the link keys that Windows' Bluetooth stores for an adapter (`windows-keys`), then exits |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TB
    ui["bluecaster.exe:<br>window and tray flyout<br>(GPUI)"]
    src["Windows audio:<br>system loopback / virtual device /<br>one app"]
    subgraph core["bluecaster-core.exe"]
        ctl["Tray menu / IPC server /<br>CLI (--cli)"] --> svc["Core service: connection<br>state machine, codec selection,<br>profiles, reconnect"]
        svc --> cap["WASAPI capture"]
        cap -- PCM --> enc["Encoder pipeline:<br>LDAC / aptX family / LHDC V5 /<br>Opus / AAC / SBC"]
        enc --> bt["BTstack:<br>HCI / L2CAP / AVDTP /<br>A2DP / AVRCP"]
    end
    ui <-->|"per-user named pipe"| ctl
    src --> cap
    bt -->|"WinUSB (nusb)"| usb["USB Bluetooth adapter<br>(WinUSB driver)"]
    usb -. Bluetooth .-> hp["Headphones / speakers"]
    usb -.-|SetupAPI| drv["bluecaster-driver.exe (elevated):<br>assign / restore WinUSB,<br>read Windows' link keys"]
```

- **The core is not a Windows service.**
  - The core runs as an ordinary process of the signed-in user, because WASAPI loopback captures that user's session audio.
  - A per-session mutex allows only one instance. Starting the core again opens the window.
- **The tray belongs to the core.**
  - The tray icon's right-click menu (open, the first 10 devices, disconnect, exit) opens instantly, without starting the window.
  - A left click opens the flyout or the main window, depending on Settings.
- **The window only displays state.**
  - The window receives a snapshot of the core's state, then each change.
  - Closing the window, or a window crash, does not stop the audio.
  - Closing only hides the window, so reopening it from the tray is instant.
- **The command line uses the same core.** `bluecaster-core.exe --cli` runs the core without the tray or IPC. The emulator test uses this mode.

## Transport: BTstack + WinUSB

BlueCaster bypasses the Windows Bluetooth stack entirely and talks directly to a USB Bluetooth adapter.

- **WinUSB**: Microsoft's signed generic USB driver.
- **BTstack**: a source-available Bluetooth stack (non-commercial license). BTstack implements HCI, L2CAP, AVDTP and A2DP in user mode.

**Advantages**:
- No driver signing cost
- No test signing mode required
- No Secure Boot disabling
- All code runs in user-mode (easier debugging)

**Trade-offs**:
- Requires a dedicated USB Bluetooth adapter (separate from Windows' built-in Bluetooth)
- While the adapter uses WinUSB, Windows' own Bluetooth cannot use it
- The USB adapter finds devices with a scan (GAP inquiry), or the user enters a device's address manually

**How it works**:
1. The user assigns WinUSB to a USB Bluetooth adapter, in the app (**Adapter > Replace with WinUSB driver**, see [Driver Assignment](#driver-assignment)) or with Zadig
2. The `hci-transport` crate opens the adapter through WinUSB with `nusb` and connects it to BTstack as its HCI transport
3. BTstack sends HCI commands to initialize the Bluetooth controller
4. For Realtek, Intel and Broadcom adapters, BlueCaster uploads firmware if needed
5. BTstack establishes an ACL connection and opens L2CAP channels (PSM 0x0019)
6. AVDTP signaling discovers remote SEPs and negotiates codecs
7. Encoded audio is sent as AVDTP media packets over L2CAP

```mermaid
sequenceDiagram
    participant App as BlueCaster (BTstack)
    participant Ad as USB adapter
    participant Sink as Headphones
    App->>Ad: Open via WinUSB, HCI reset / init
    opt Realtek, Intel, Broadcom
        App->>Ad: Firmware upload
    end
    App->>Sink: ACL connection
    Note over App,Sink: SSP Just Works on first connect<br>(link key saved)
    App->>Sink: L2CAP channel, PSM 0x0019<br>(AVDTP signaling)
    App->>Sink: AVDTP DISCOVER / GET_CAPABILITIES
    Sink-->>App: Stream endpoints and codecs
    App->>Sink: SET_CONFIGURATION<br>(selected codec), OPEN, START
    loop While streaming
        App->>Sink: AVDTP media packets over L2CAP
    end
```

### USB recovery steps

The USB transport keeps the recovery steps that real adapters needed in v1, so the next session finds an idle controller:

- Resets the event and ACL pipes when it opens the adapter
- Retries a failed event read
- Times out HCI commands
- Sends HCI Reset when it closes the adapter, except to a controller still in its bootloader

## Crate Structure

The code is one Cargo workspace (`Cargo.toml` at the repository root) in five layers.

- Each layer depends only on the layers below it.
- **Libraries**: `app/src/crates/`.
- **Programs**: `app/src/core`, `app/src/ui` and `app/src/driver`.
- The vendored `aptx-adaptive` crate is a path dependency of `codec` and stays out of the workspace.
- Only the `*-sys` crates and `win-sys` may contain `unsafe` code. All other crates have `#![forbid(unsafe_code)]`.

| Layer | Crate | Does |
|:------|:------|:-----|
| 1. FFI | `btstack-sys` | Builds BTstack with `cc` (MSVC), hand-written FFI declarations and safe wrappers, `btstack_config.h`. BTstack may only be called on its run loop thread, which the `!Send` `Stack` token enforces |
| 1. FFI | `ldac-sys`, `openaptx-sys`, `fdkaac-sys`, `lhdcv5-sys`, `opus-sys`, `lc3-sys` | Build the C encoders and expose them; one crate per library, so each license stays separate |
| 1. FFI | `win-sys` | Win32 APIs without a Rust library: MMCSS, the default audio device (IPolicyConfig), the WLAN API (AFH), power notifications, the Run key, media keys, the pipe's DACL, elevation, the WinUSB driver assignment (SetupAPI), and Windows' own Bluetooth (its radios, paired devices and link keys) |
| 2. Parts | `hci-transport` | HCI over USB ("H2") with `nusb`, and H4 over TCP to a virtual controller (`tools/emu`) |
| 2. Parts | `aptx-adaptive` | The aptX Adaptive encoder in Rust (vendored from AKS-Logic/aptx-adaptive-linux, MIT) |
| 2. Parts | `codec` | The `Encoder` trait, the SBC encoder (Rust port of Bluedroid's), safe wrappers of the C encoders, Codec Information parsing and the codec choice |
| 2. Parts | `audio-capture` | WASAPI capture (`wasapi` crate): system loopback, virtual device, one application (process loopback); device and app lists, test tone, per-app volume (Volume Mixer) |
| 2. Parts | `pcm-link` | PCM between two processes: a lock-free ring in shared memory and a wake event |
| 2. Parts | `voice-link` | The headset microphone's audio (developer mode): mono PCM rendered to the chosen output device (WASAPI), the capture downmixed for the uplink, and the CVSD / mSBC / LC3-SWB voice codecs over SCO payloads |
| 2. Parts | `le-audio` | LE Audio: the logic without BTstack or Windows (assigned numbers, LTV, PACS / ASCS PDUs, presets, the CSIP / VCP / MCP / CCP models) |
| 3. Engine | `session-host` | Runs the session-bound work (device lists, capture, playback) behind one facade, `SessionHost`, either in the core's process or in the session agent (`--session-agent`) over a named pipe |
| 3. Engine | `bt-host` | Runs BTstack on its own thread, driven by commands and typed events: GAP, A2DP Source, AVRCP, SDP, RFCOMM channels for the passthrough (`rfcomm.*`), link keys, a device's SDP services, AFH, firmware loading and chip loaders (`bringup`), the chip probe and chip scripts, HCI capture (`.pklg`), LE Audio (`le/`) |
| 3. Engine | `pipeline` | PCM rings, format conversion, downmix, encoding, media payloads, pacing, ABR |
| 4. Core | `bluecaster-core` (directory `core`) | The state machine, reconnects, sleep / resume, profiles, settings and the v1 migration, volume sync, the output mute, update check, Realtek firmware download, the receiver test client, statistics, vendor protocols (`vendor/`) |
| 4. Core | `ipc` | The protocol types shared by core and window (serde; TypeScript types generated with `ts-rs`) and the pipe framing |
| 4. Core | `ui-model` | The window's logic without the window: the core's state as the window sees it, translations, formatting and the screens' rules; plain `cargo test` covers all of it |
| 4. Core | `ui-host` | The window process's non-UI work: the connection to the core, in-app updates (signatures checked with `minisign-verify`), the service add-on, single-instance handling and the log |
| 5. Programs | `bluecaster-core-exe` (`app/src/core`) | `bluecaster-core.exe`: core, tray (`tray-icon` on a `tao` event loop), IPC server, `--cli` |
| 5. Programs | `bluecaster-ui` (`app/src/ui`) | `bluecaster.exe`: the screens, controls and theme, built on GPUI (`gpui-kit`), and the tray flyout window |
| 5. Programs | `bluecaster-driver` (`app/src/driver`) | `bluecaster-driver.exe`: the elevated helper |

## Audio Path and Threads

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    out["System audio output (loopback / virtual device / one app)"]
    out --> cap["capture thread:<br>WASAPI, event-driven (usually float32, 44.1–96 kHz)"]
    cap -->|"lock-free ring (PCM)"| enc["encode thread:<br>conversion, downmix, encoder,<br>media payload + RTP header, ABR"]
    enc -->|"lock-free ring (packets)"| stack["bt-runloop thread: BTstack → AVDTP → L2CAP → HCI"]
    stack --> usb["hci-transport → WinUSB → USB Bluetooth adapter → radio"]
    usb -.-> hp["Headphones / speakers"]
```

| Thread | Priority | Work |
|:-------|:---------|:-----|
| capture | MMCSS "Audio" | Reads WASAPI; fills silent stretches with silence |
| encode | MMCSS "Pro Audio" | Converts PCM to the encoder's input format, encodes whole encoder blocks (the remainder waits for the next round) and packs frames into media payloads, in rounds of about 10 ms so packets go out evenly |
| bt-runloop | -- | BTstack's run loop; sends a queued packet whenever L2CAP can send. Each time a packet is queued, the send queue (64 packets) drops packets that have waited 100 ms (350 ms when the adapter does not drop packets), oldest first. Only the media channel's packets are flushable: the adapter drops one it could not deliver within 100 ms |
| USB | -- | WinUSB transfers: three reads in flight on each IN pipe (events, ACL data), a writer for commands and one for ACL data (up to 8 transfers in flight) |
| core | Normal | State machine, IPC (tokio; the RFCOMM passthrough's queues per connection), settings, statistics (4 Hz), update check |

- **No allocation, no locks**: once a stream runs, the audio path allocates no memory and takes no lock.
- **Statistics**: atomic counters that the core reads four times a second.
- **BTstack access**: BTstack is not thread-safe, so other threads send it commands that run on the bt-runloop thread.

## Core and IPC

The window talks to the core over the user's named pipe `\\.\pipe\bluecaster-<user SID>`. The pipe's DACL admits only that user. Messages are length-prefixed JSON frames.

### Connection sequence

1. The window sends `hello { protocol, client }`.
   - A core with another protocol version answers `reject`. The window then reports that the two programs are from different versions.
   - Otherwise the core answers `welcome { protocol, server, features }`. `features` names additions to the protocol (`rfcomm`).
2. The core sends a `snapshot`: its whole state (adapter, devices, stream, profiles, settings, update) and a revision number.
3. From then on the core sends `event`s with the changes. If the window misses a revision, the window fetches a new snapshot.
4. Each action is a `request { id, method, params }`, answered with a `response { id, result | error }`. The method groups are `state.*`, `stream.*`, `device.*`, `profile.*`, `settings.*`, `adapter.*`, `audio.*`, `diag.*`, `receiver.*`, `rfcomm.*` and `app.*`.

### Errors, subscriptions and other clients

- **Other programs** use the same pipe; see [Integration (IPC)](integration).
- **Old pipe name**: versions before 3.0.0 named the pipe `\\.\pipe\a2dpwb-<user SID>`. The core also serves that name for at least 6 months after 3.0.0.
- **Errors** are codes with parameters (for example `adapter.driver_missing`), not text. The window translates them and shows the fix next to the message.
- **High-rate data** (link quality, the log) is sent only while a screen subscribes to it.

### Connection state machine

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting: Start
    Connecting --> Streaming: stream started
    Connecting --> Idle: stopped
    Connecting --> Error: init / connect /<br>codec failure
    Streaming --> Reconnecting: connection lost
    Reconnecting --> Streaming: reconnected
    Reconnecting --> Error: reconnect failed
    Streaming --> Idle: Stop
    Error --> Connecting: Start again
```

| Situation | Attempts |
|:----------|:---------|
| Failed connection | Up to 3 |
| Lost link | Up to 3 |
| Lost link after a stack restart (after sleep, or after an adapter stopped working) | Up to 10 |

When the PC goes to sleep, the core stops BTstack without counting the lost link as a failure. The core reconnects after the PC resumes.

## Driver Assignment {#driver-assignment}

Windows 8 and later include the Microsoft-signed WinUSB driver (`winusb.inf`). `bluecaster-driver.exe` does what Device Manager's "Update driver > Let me pick > WinUsb Device" does, through SetupAPI:

1. Open the adapter by its device instance ID.
2. Write a `DeviceInterfaceGUIDs` value to its `Device Parameters`, so that WinUSB registers a device interface for it.
3. Select the "WinUsb Device" model of `%SystemRoot%\INF\winusb.inf` and install it with `DiInstallDevice`.
   - The inbox driver is signed, so no certificate is installed.
   - Zadig / libwdi, by contrast, sign a generated INF with a self-signed certificate.
4. **Restore**: remove the device (`DiUninstallDevice`) and re-enumerate it.
   - Windows then picks the best-ranked driver again (normally `BthUSB` or the vendor's driver).
   - The adapter's previous driver is recorded in the settings folder (`driver\`) and checked against the result after the restore.
   - `restore --records <folder>` restores every recorded adapter in one elevated run. The uninstaller uses it after asking the user.

**Elevation**:
- The core never runs as administrator.
- For an assignment or a restore, the core starts the helper with a UAC prompt (`ShellExecuteEx` "runas") and reads the helper's JSON result.
- Listing adapters and their drivers needs no elevation.

```mermaid
sequenceDiagram
    participant Core as bluecaster-core
    participant Drv as bluecaster-driver (elevated)
    participant Win as Windows (SetupAPI)
    Core->>Drv: start with a UAC prompt
    alt Assign
        Drv->>Win: DeviceInterfaceGUIDs<br>in Device Parameters
        Drv->>Win: install winusb.inf (WinUsb Device)
    else Restore
        Drv->>Win: remove the device and re-enumerate
        Win->>Win: picks its best driver again
    end
    Drv-->>Core: result (JSON)
```

## Key Modules

### Codec choice (`codec::caps`)

`codec::caps` reads what the remote offers and decides which codec, sample rate and quality to stream.

- **Remote capabilities**: parses the standard SBC and AAC elements and the vendor codecs.
  - aptX LL is recognized under both vendor IDs.
  - aptX Adaptive is recognized for R1 and R2 sinks, and is usable only with 48 kHz stereo.
- **Picking the codec**: Auto takes the codec with the highest sound quality that the remote offers.
  - If the remote does not offer a requested codec, the codec Auto would take replaces it. Profiles always fall back this way (since issue #86). The command line falls back only with `--fallback` and otherwise reports an error.
  - A codec chosen on its card although the remote does not offer it (the profile's `codec_forced`) is requested anyway, with no fallback (`RemoteCaps::forcing`).
  - A codec whose card offers more than the remote lists (`unlisted_options`) is configured from `RemoteCaps::unlisted`.
- **Auto-select setting** (`auto_codec`, Codecs > Auto-select the codec with the highest quality): while the setting is on, every A2DP profile streams as Auto with Auto's default settings.
  - One setting for all devices since schema 5.
  - The device's profile keeps its chosen codec for when the setting is turned off.
- **Codec order**: follows the order the user set by dragging the device's cards (the profile's `codec_order`; `codec::AutoOrder`, empty for highest sound quality first).
  - The order applies to Auto's pick and to a chosen codec's fallback, including under Auto-select.
  - FastStream, Opus 05 and SSC are never Auto's pick or a fallback.
- **aptX-family sample rate**: 44.1 or 48 kHz, from the rates the remote advertises. WASAPI resamples the capture.
  - aptX Adaptive uses 48 kHz. It uses 96 kHz when 96 kHz is chosen, the quality is High, and the sink is R2 and lists 96 kHz.
- **Sample rate set to Auto** (also under Auto-select): requests 48 kHz. If the sink does not list 48 kHz, each codec's picker takes the best rate the sink lists (issue #86: not the highest listed rate, nor the Windows mix rate).
- **Quality**: the profile's quality maps to the levels the codec offers (`Quality::for_codec`, issue #86):

  | Codec | Qualities |
  |:------|:----------|
  | LDAC | High / Medium (`sq`) / Low (`mq`) |
  | LHDC V5 | High / Medium-High (`mhq`) / Medium (`sq`) / Low (`mq`) |
  | aptX Adaptive | High / Low Latency |
  | Every other codec | High (the highest bit rate the device accepts) |

  A quality the codec no longer has (aptX Adaptive's Standard / Mobile, AAC's lower levels) runs as High.
- **Recorded capabilities**: for each codec the device offered, `codec::caps` records what the device lists (`KnownCodecs.caps`: sample rates, bit depths, maximum bit rate; `RemoteCaps::listed_*`). The codec settings then offer only those values. SBC's bitpool range was already recorded.

<details markdown="1">
<summary>Upgrading from the 2.0.2 betas</summary>

The 2.0.2 betas had one codec order for all devices, `auto_order` in settings.json. That setting is now ignored.

</details>

### Bluetooth host (`bt-host`)

**Responsibilities**:

- **Stack**
  - Run BTstack with the USB (or TCP) HCI transport on its own thread
  - Register stream endpoints: vendor codecs (LDAC, aptX HD, aptX, aptX LL, LHDC V5, FastStream, Opus, Opus 05, aptX Adaptive, SSC) plus SBC (also used by SBC XQ) and AAC: 12 in all (BTstack's `MAX_NR_AVDTP_STREAM_ENDPOINTS`)
  - Register SDP records: A2DP Source, AVRCP Controller, AVRCP Target, and HFP Audio Gateway (for the battery level only, while that setting is on)
- **Connections**
  - Manage SSP pairing (Just Works, General Bonding; link keys persisted)
  - Tear down a half-open connection after a connect timeout so retries work
  - Retry a failed connection (up to 3 attempts) and tell the causes apart: no answer, silent link, remote ended the link, authentication
  - Drop a link key the device no longer knows and pair again
  - GAP inquiry for the device scan
- **Audio control and link quality**
  - AVRCP absolute volume and the headphones' buttons
  - AFH host channel classification and RSSI / AFH readings for the link quality view
- **Firmware loading**
  - Realtek and Broadcom through BTstack's chipset drivers
  - Intel (legacy and TLV bootloaders) in Rust on the common chip loader interface (`bringup`)
  - The Adapters screen shows the loading progress while the adapter starts
- **Developer mode**
  - The chip probe: what an adapter answers to standard read commands, as a JSON report in `logs\probe\`
  - Chip scripts: requests written as text, run on a WinUSB adapter
  - The SDP services a connected device lists
- **HCI capture** (`.pklg`), including the connection setup when the capture starts mid-connection

**Key BTstack APIs used**:
- `a2dp_source_create_stream_endpoint()` — Register codec endpoints
- `a2dp_source_establish_stream()` — Connect to A2DP sink
- `a2dp_source_set_config_other()` — Configure vendor-specific codec
- `a2dp_source_stream_send_media_payload_rtp()` — Send encoded audio with an RTP header (LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus)
- `a2dp_source_stream_send_media_packet()` — Send raw media packets without an RTP header (aptX, aptX LL, FastStream), or with BlueCaster's own RTP header (aptX Adaptive)

### Audio capture (`audio-capture`)

Captures audio in real time using the Windows Audio Session API.

- **Sources**: system loopback of the default output device, loopback of a chosen (virtual) device, or process loopback of one application and its child processes (Windows 10 build 19041 or later)
- **Format**: delivers the device's shared-mode mix format (usually float32). The pipeline converts it for the encoder.
- **Application mode**: waits for the application to start, and resumes capturing it after a restart
- **App volume** (`mixer`): sets an app's volume and mute on the default output, as Windows' volume mixer does.
  - A session's volume applies to loopback capture.
  - This holds even while the core mutes that output during a System Loopback stream (`bluecaster-core::mute_output`).

### Vendor protocols (`bluecaster-core::vendor`)

Some earbuds offer a codec or bit rate only after the vendor's app switches on a mode through the earbuds' own RFCOMM service. Each vendor module does the same over BlueCaster's link and recognizes the earbuds by the maker's ID in their Device ID record. Earbuds without that record count as the vendor's when they list a service that only that vendor's earbuds offer. Some earbuds put their chip maker's ID in the record instead, so for vivo, Sony, Nothing, Soundcore and Edifier that service counts whatever maker the Device ID names (`Vendor::service_over_device_id`, `Vendor::claim`). OPPO goes by the Device ID whenever there is one. Detection never uses the device name, because the user can change it. FiiO, SoundPEATS, QCY and Moondrop have no known ID, so only **Always** on Developer > Stream > Vendors claims a device for them. Their modules then check the device's own answers before any write. The core logs the Device ID on every connection (`vendor::device_id_text`, which marks a chip maker's ID), along with the makers whose own services the device lists (`vendor::makers_by_service`), and developer mode shows it on the Radio tab's device card (`RemoteChip.device_id`), so that users can report IDs that are not known yet.

| Vendor | Runs when | What the module does |
|:-------|:----------|:---------------------|
| **Huawei / Honor** | A profile asks for LDAC and the earbuds do not list it. Never for Auto | Turns on the earbuds' "sound quality first" mode and connects again. If LDAC still does not appear, the module turns the mode off again on earbuds that had it off |
| **OPPO** | LHDC V5 streams (chosen or by Auto) | Asks the earbuds for Hi-Res once and reconnects once to read what they then list. The result is recorded with the device's codecs (`device_codecs.json`) until `device.forget_codecs` clears it |
| **vivo / iQOO** | Once per device, on a classic connection, when the adapter can stream LE Audio. vivo's own service counts even when the Device ID names another maker (the TWS 5 Pro's names its chip maker, Bestechnic) | Turns on game mode, then checks whether the earbuds advertise LE Audio or list PACS / ASCS / CAS in their GATT services. If not, the module turns game mode off again on earbuds that had it off. A device that turns out not to be vivo's is not checked again. Both results (checked, not a vivo device) are recorded in `device_codecs.json` |
| **Sony** (developer mode only, not tried with real headphones) | A profile asks for LDAC and the headphones do not list it. Never for Auto | Sets the connection mode to sound quality priority and connects again, for up to 15 s, as headphones may restart for the change. If LDAC still does not appear, the module sets the earlier mode back. Generic codec switch: see below |
| **Nothing / CMF** (developer mode only, not tried with real earbuds) | A profile asks for LDAC or LHDC V5 and the earbuds do not list it. Never for Auto | Sets the hi-res codec setting to that codec and connects again, for up to 15 s, as the earbuds may restart for the change. Models known to lack the codec are left alone. If the codec still does not appear, the module sets the earlier value back. Generic codec switch: see below |
| **Soundcore** (developer mode only, not tried with real earbuds) | A profile asks for LDAC and the earbuds do not list it. Never for Auto | Turns on the earbuds' LDAC setting and reconnects, like the Sony module. If LDAC still does not appear, the module turns the setting off again. The last digits of the service UUID differ per model, so the module matches only the UUID prefix and opens the UUID listed in the earbuds' SDP records. Generic codec switch |
| **EarFun** (developer mode only, not tried with real earbuds) | A profile asks for LDAC, aptX, aptX HD or aptX Adaptive and the earbuds do not list it. Never for Auto | Reads the earbuds' codec setting over their serial port service and writes the value that makes them offer that codec (LDAC, or the aptX family). The earbuds restart for the change. As for Sony, the stream connects again, and the module sets the earlier value back if the codec still does not appear. Many devices have a serial port service, so a device that does not answer the read in EarFun's format gets no write |
| **Technics** (developer mode only, not tried with real earbuds) | A profile asks for LDAC and the earbuds do not list it. Never for Auto | Reads the model the earbuds report and continues only for known Technics models. The control service belongs to their chip maker, and other makers' earbuds use the same commands for other things. Then sets the connection mode to one with LDAC. The multipoint setting is only read: with three devices allowed, the module writes nothing. Generic codec switch |
| **Edifier** (developer mode only, not tried with real headphones) | A profile asks for LDAC and the headphones do not list it. Never for Auto | Turns on the LDAC setting over Edifier's own service (or the serial port service), in either of Edifier's two packet formats. The headphones may then accept only LDAC, so the module turns the setting off again if LDAC does not appear. Generic codec switch |
| **Audio-Technica** (developer mode only, not tried with real headphones) | A profile asks for LDAC and the headphones do not list it. Never for Auto | Sets the codec preference to LDAC on models built on a Realtek chip. If LDAC still does not appear, the module restores the earlier preference. On models with other chips, the module only reads. Generic codec switch |
| **UGREEN** (developer mode only, not tried with real headphones) | A profile asks for LDAC and the headphones do not list it. Never for Auto | Turns on the Hi-Res setting over the serial port service, but only after a state read with a valid checksum. When the module sets the setting back, it turns dual connection and game mode on again if the headphones turned them off |
| **Cambridge Audio** (developer mode only, not tried with real earbuds) | A profile asks for LDAC and the earbuds do not list it. Never for Auto | Adds LDAC to the earbuds' list of enabled codecs under Cambridge Audio's own GAIA vendor id, after reading the list. Never removes a codec. Turning LDAC on turns multipoint off on these earbuds; the module does not write multipoint. When LDAC does not appear, the module removes only LDAC again. Generic codec switch |
| **FiiO** (developer mode only, not tried with real receivers) | A profile asks for LDAC, aptX, aptX HD or AAC and the receiver does not list it. Never for Auto | FiiO Control turns off every codec that is not ticked, so the module adds the codec to the receiver's codec list. It never removes a codec, and puts the earlier list back if the codec still does not appear. Only receivers whose device type the module knows are changed; others are only read. Generic codec switch |
| **SoundPEATS** (developer mode only, not tried with real earbuds) | A profile asks for LDAC and the earbuds do not list it. No known ID: **Always** only | Turns on the LDAC setting over the serial port service, but only when the firmware string the earbuds report has SoundPEATS' form. With multipoint on, the module writes nothing. Generic codec switch |
| **QCY** (developer mode only, not tried with real earbuds) | A profile asks for LDAC and the earbuds do not list it. No known ID: **Always** only. Needs the adapter's LE side (LE Audio or hearing aids on) | Finds the earbuds by their LE advertisement, which carries their classic address, and turns on the LDAC setting over GATT. Generic codec switch |
| **Moondrop** (developer mode only, not tried with real earbuds) | A profile asks for LDAC and the earbuds do not list it. No known ID: **Always** only | Turns on LDAC with the app's codec setting, but only when the earbuds' feature list has Moondrop's codec feature. Generic codec switch |

Developer > Stream > Vendors sets when each module runs (Auto, Always, Never) and offers the vendor's own options.

Newer modules plug into one generic step instead of code of their own in the stream: a `Vendor` entry with a `CodecSwitch` (the codecs its setting brings, `ask`, `set_back`). The stream asks the first maker whose switch covers the codec the profile chose, and records a codec that the setting did not bring, or that it had already (`switch_asked` in `device_codecs.json`), so that the headphones are not asked on every connection. A module marked `untested` runs only in developer mode.

When the chosen codec falls back and the Device ID names a maker whose app may hide that codec (`vendor::APP_HINTS`), Home shows which app to check while that stream plays. On other pages, the codec's warning mark names the app. The hint needs no vendor protocol and works for every user.

### Pairings (`link_keys`, `win-sys::bt_keys`)

- **Link keys** are stored in `link_keys.txt`.
- **Import from Windows**: when devices are added, the core can import the keys that Windows' Bluetooth stack stored for the adapter BlueCaster now uses.
  - `bluecaster-driver.exe windows-keys` reads them (one UAC prompt).
  - Keys BlueCaster already has are kept.
  - Imported audio devices are saved under their Windows names.
- **Developer mode** shows a device's link key and the SDP services the device lists.

#### Key file encryption

- The key files in `pairing\` (link keys, LE bonds, coordinated sets, LE keys taken from Windows, Windows' replaced keys) are encrypted for the Windows user with DPAPI (`win-sys::dpapi`).
- Other users cannot read them, and neither can another PC if the files are copied there.
- Plain-text files from earlier versions are read and rewritten encrypted.
- A file that cannot be decrypted is kept as `<name>.undecryptable`, and its devices are paired again.
- BlueCaster keeps BTstack's LE TLV itself (the `TlvStore` of `btstack-sys`, with the content `btstack_tlv_windows` wrote).
- `keys_for_windows.json`, which the elevated helper reads during a restore, stays plain text, because the helper may run as another administrator. The file is deleted when the helper exits.

### Audio Encoders

| Encoder | Library | Bitrate | Features |
|---------|---------|---------|----------|
| LHDC V5 | lhdcv5-enc (C port of the AOSP encoder) | 400/500/900/1000 kbps (Low/Medium/Medium-High/High), at most the sink's listed maximum, ABR 160–400 kbps | 16/24-bit, 5 ms frames, 2-byte media payload header, RTP header; low latency where the sink lists it (encodes every 10 ms instead of 20; with ABR off, adds the queue guard below) |
| LDAC | libldac (AOSP) | 330/660/990 kbps | High/Medium/Low (HQ/SQ/MQ) modes, ABR |
| aptX Adaptive | aptx-adaptive (pure-Rust encoder of AKS-Logic/aptx-adaptive-linux, MIT) | 427 kbps High, 265 kbps Low Latency (R2 sinks: 270); ABR steps down to 364/318 (R2: 270/204) | 48 kHz stereo (96 kHz in High when chosen, to an R2 sink that lists it: 646/340/255 kbps), 24-bit; one codec packet per media packet behind BlueCaster's own RTP header; ABR in High; Auto takes it after LHDC V5 and LDAC |
| Opus | libopus 1.6.1 | 256 kbps (stereo; mono half) | Android's A2DP Opus: 48 kHz, 20 ms frames (10 ms if the sink has only that), constrained VBR capped to the media payload, one frame per packet, 1-byte media payload header, RTP header |
| SSC | ssc-enc (open-source SSC encoder, built on libopus 1.1's CELT) | 192 kbps (96 kHz: 584); ABR steps down to 128/88 (96 kHz: 291/152); at most 128 to a sink without the unlimited flag | Samsung Scalable / Seamless Codec: 44.1/48 kHz 16-bit, 48 kHz 24-bit, 96 kHz 24-bit, stereo; 864-sample frames with a 4-byte header that states the bit rate; one frame per packet (two at 291 and 152 kbps), no media payload header, RTP header whose timestamp counts packets |
| aptX HD | libopenaptx | 576 kbps | 24-bit input, fixed rate, RTP header |
| aptX | libopenaptx | 352/384 kbps (44.1/48 kHz) | 16-bit stereo, no RTP header |
| aptX LL | libopenaptx | 352 kbps | ~32 ms latency, no RTP header, packets ≤ ~7.5 ms |
| AAC | fdk-aac | up to 256 kbps (at most the sink's listed bit rate) | AAC-LC, LATM transport |
| SBC XQ | the same SBC encoder | ~385/505/552 kbps | Dual channel, bitpool 47 / 43 at 44.1 / 48 kHz (High); only when the sink's SBC allows dual channel and a bitpool of at least 29 (the bitpool is then capped at the sink's maximum, as PipeWire); shares SBC's stream endpoint, media payload header and RTP header |
| SBC | Rust port of the Bluedroid encoder | up to ~345 kbps | Mandatory A2DP baseline; bit-exact with the C encoder (tested over all configurations) |
| FastStream | the same SBC encoder | 198/216 kbps (44.1/48 kHz) | CSR vendor codec, music direction only (no voice backchannel): SBC joint stereo bitpool 29, frames padded to 72 bytes, 3 per packet, no media payload header and no RTP header (as PipeWire); never chosen by Auto |

#### LHDC V5 queue guard

Applies when low latency is on and ABR is off.

- **Step down**: while the send queue averages 12 packets or more over a second, the encoder steps down one level (1000, 900, then 500 kbps), at least 2 s apart.
- **Step up**: after a calm minute, the encoder steps back up one level.
- **Back-off**: if a step up does not hold for 30 s, the wait doubles, up to 10 minutes.

#### LHDC V5 ABR

- **Stages**: Android's stages, 160 to 400 kbps (256 to 400 at 96 and 192 kHz).
- **Drop**: same as Android. Every 4 packets sent, if the average send queue is above 0, the bit rate drops to the lowest stage.
- **Stream start**: in the first 3 s of a stream, the bit rate drops only when the queue averages 4 packets or more.
- **Climb**: BlueCaster's own. Android waits 3000 packets per stage (about a minute). BlueCaster climbs one stage per 5 s of an empty queue.
- **Retry**: a stage where the queue backed up is retried after the same wait as SBC's: 10 s, doubled for each new stall there, up to 2 minutes.

#### Extended ABR

Developer mode, `abr_extended`.

- **LHDC V5**:
  - Gets more stages above 400 kbps at the encoder's rates (480 / 500, 900, 1000 kbps), capped by the sink's maximum and the MTU.
  - ABR still starts at 400 kbps.
  - Above 400 kbps, a queue that averages 12 packets or more over a second drops one stage, and the next drop waits 1 s.
  - Above 400 kbps, a climb tolerates up to 3 queued packets.
  - Shorter bursts are normal at these rates and do not count as a stall.
  - At 400 kbps and below, Android's drop to the lowest stage still applies.
- **LDAC**: keeps libldac's ABR and adds its own climb.
  - One step up the ladder (MQ, 396, 492 kbps, SQ, HQ) for each second the queue stays drained.
  - Remembers stalls the same way as SBC.

#### Encoder interface

- All encoders implement the `codec::Encoder` trait. An encoder states the PCM format and the number of frames one call consumes, and returns codec frames.
- libopenaptx expects groups of 4 stereo samples as packed 24-bit little-endian PCM.
  - The aptX wrappers convert the 16-bit or 32-bit samples into that format.
  - Mono input is duplicated to both channels.

## Vendor Codec Information Elements

Non-standard codecs are registered as Vendor Specific in AVDTP:

| Codec | Vendor ID | Codec ID |
|-------|-----------|----------|
| LHDC V5 | Savitech (0x0000053A) | 0x4C35 |
| LDAC | Sony (0x0000012D) | 0x00AA |
| aptX Adaptive | Qualcomm (0x000000D7) | 0x00AD |
| Opus | Google (0x000000E0) | 0x0001 |
| aptX HD | Qualcomm (0x000000D7) | 0x0024 |
| aptX | APT (0x0000004F) | 0x0001 |
| aptX Low Latency | CSR (0x0000000A) or Qualcomm (0x000000D7) | 0x0002 |
| FastStream | CSR (0x0000000A) | 0x0001 |
| Opus 05 | The Linux Foundation (0x000005F1, PipeWire) | 0x1005 |
| SSC | Samsung (0x00000075) | 0x0103 |

AAC and SBC use standard A2DP codec IDs defined in the A2DP specification.

### Element sizes and layout

Codec information element sizes (including the 6-byte vendor/codec ID):

- **aptX**: 7 bytes (byte 6 = sample rate / channel mode)
- **aptX HD**: 11 bytes (byte 6 as aptX, plus 4 reserved bytes); stereo is required
- **aptX LL**: 8 bytes, or 17 bytes when the sink sets the extended ("new caps") flag.
  - BlueCaster registers one aptX LL endpoint and configures the stream with the vendor ID the sink used.
- **LHDC V5**: 11 bytes (Android `a2dp_vendor_lhdcv5_constants.h`). Stereo only.
  - Byte 6: sample rates (0x20 44.1k, 0x10 48k, 0x04 96k, 0x01 192k)
  - Byte 7: bit depth (0x04 16-bit, 0x02 24-bit) and the sink's min/max bit rate limits
  - Byte 8: codec sub-version (0x01 = V5 ver.1) and 0x10 = 5 ms frames
  - Bytes 9-10: optional features (low latency, lossless, JAS, AR, META)
  - BlueCaster asks for low latency (byte 9, 0x40) when low latency is on in the LHDC V5 settings and the sink lists it. BlueCaster offers none of the other features.
  - The sink's bit rate limits are echoed back in the configuration and applied to the encoder, as Android does.
  - Media packets carry a 2-byte payload header: frame count << 2 (latency bits 0) and a sequence number.
- **FastStream**: 8 bytes (PipeWire `a2dp_faststream_t`).
  - Byte 6: direction (0x01 sink = music, 0x02 source = voice)
  - Byte 7: low nibble the sink rates (0x2 44.1k, 0x1 48k), high nibble the source rate (0x2 16k)
  - BlueCaster offers and configures the music direction only.
- **Opus**: 7 bytes (Android `a2dp_vendor_opus_constants.h`).
  - Byte 6: bits 2..0 channel mode (0x01 mono, 0x02 stereo, 0x04 dual mono), bits 4..3 frame duration (0x08 10 ms, 0x10 20 ms), bit 7 48 kHz
  - BlueCaster offers mono and stereo, 10 and 20 ms, and configures 20 ms stereo (mono only for mono input to a sink that has it).
  - Media packets carry one Opus packet behind a 1-byte payload header (frame count 1 in the low 4 bits).
- **aptX Adaptive**: 40 bytes.
  - BTstack's capability event cuts the sink's codec information to 30 bytes, which still hold everything BlueCaster uses.
  - SET_CONFIGURATION: 48 kHz with source type 2 (host encoder: the sink times playback itself), stereo.
  - An R1 sink gets its own target-latency bytes back, with LL0 raised to at least 80 ms and a zero HQ latency replaced by 200 ms.
  - An R2 sink gets the source's own R2 block.

### RTP header

**RTP vs no RTP**:

| RTP header | Codecs |
|:-----------|:-------|
| 12-byte RTP header | LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus |
| **Without** an RTP header (as Android and PipeWire do), so the whole L2CAP MTU is available for aptX frames | aptX, aptX LL, FastStream |
| BlueCaster's own 12-byte RTP header (BTstack adds none) | aptX Adaptive |

**aptX Adaptive** sends one codec packet per media packet behind BlueCaster's own RTP header:

- Payload type 96
- Sequence number +1 per packet
- Timestamp = the samples per channel in the packet (not a clock)
- SSRC = the sink's latency mode (0x000000A3 HQ, 0x000000A1 LL)
- The payload is byte-swapped in 16-bit words.
- HQ packets are 656 bytes (12 ms), LL packets 348 bytes (10 ms).
- Auto ranks aptX Adaptive above classic aptX, Opus and AAC and below LHDC V5 and LDAC (issue #86's order).

## Settings and Files

Everything is stored in the settings folder, `%APPDATA%\BlueCaster`, or the folder named by the `BLUECASTER_CONFIG_DIR` environment variable.

| Path | Contents |
|:-----|:---------|
| `settings.json` | App settings, with a `schema_version`; unknown keys are kept |
| `ui-state.json` | Window state kept between starts: the update put off with **Later**, the **Show only supported codecs** choice and a dismissed notice |
| `profiles.json` | Profiles |
| `devices\devices.txt` | Known devices |
| `devices\le_audio_devices.txt` | LE Audio: the LE Audio entries of the device list |
| `devices\le_audio_sets.txt` | LE Audio: the coordinated sets of the saved devices (member addresses only; both earbuds of a pair are one device) |
| `devices\device_codecs.json` | What each classic device offered when it last connected (and whether OPPO earbuds were asked for Hi-Res, vivo earbuds checked for LE Audio, and which codecs a maker's setting did not bring) |
| `pairing\link_keys.txt` | Link keys: headphones paired with v1 or 2.0.x reconnect without pairing again |
| `pairing\le_audio_bonds.tlv`, `pairing\le_audio_csip.txt` | LE Audio: LE bonds (with the GATT server's persistent CCC values) and coordinated sets |
| `pairing\windows_le_keys.txt`, `pairing\replaced_windows_keys.json` | LE keys taken from Windows until a stack adds them; Windows' keys that **Restore original driver** replaced |
| `adapters\adapter_caps.json` | What the stack learned about each adapter (LE Audio support, address, HCI version, Windows' name for it) |
| `adapters\driver\<instance id>.json` | The previous driver of each adapter WinUSB was assigned to |
| `firmware\` | Firmware files (`*.bin`, `*.hcd`, `ibt-*`; Intel's also in `firmware\intel\`, as linux-firmware lays them out); files earlier versions kept loose in the settings folder are moved there |
| `logs\<YYYY-MM-DD>\core.log`, `ui.log`, `driver.log` | The logs of the core, the window and the driver helper, one folder per day (UTC); not masked |
| `hci_<date>_<time>.pklg` | HCI captures you start yourself (Diagnostics). They keep the pairing keys, so diagnostic bundles leave them out |
| `logs\hci\*.pklg` | HCI captures: the flight recorder's, written when a stream fails or a connection is lost (the newest 10) |
| `logs\probe\` | Chip probe and chip script reports (the newest 10) |
| `logs\crash\` | Crash reports: a minidump (`*.dmp`) and a text file per crash (the newest 5 per program) |
| `logs\bundles\*.zip` | Diagnostic bundles (the newest 3) |
| `backup\v1\` | A copy of the v1 settings, made once at the first v2 start |
| `backup\v2\` | A copy of the 2.0.x settings and pairings, made once at the first 3.0.0 start |
| `backup\profiles-before-codecs.json` | `profiles.json` as it was before the Codecs screen folded several profiles of a device into one (written once) |

### Other folders

- **Program folder**: `%LOCALAPPDATA%\BlueCaster\`. Holds the three programs, the uninstaller and `licenses\` (`licenses\README.txt`, `licenses\bluecaster\LICENSE...`, `licenses\third-party\...`).
- **Firmware download cache**: `%TEMP%\bluecaster-cache`.

### Upgrading from earlier versions

- Files from v1 and 2.0.x keep their formats.
- 2.0.x used `%APPDATA%\A2DPWB`. 3.0.0 renames that folder on its first start and sorts the files into the folders above.

## Build System

- **Cargo** builds the programs; they need no CMake.
  - Each `-sys` crate compiles its C library from the git submodule in `extern/` with MSVC in `build.rs`.
  - Only the developer tool `tools/a2dp_decode` is built with CMake.
- **The window** is written in Rust like the rest, so Cargo alone builds `bluecaster.exe`.
- **TypeScript types** for third-party tools: `cargo test -p ipc export_bindings` generates TypeScript types of the IPC protocol from the Rust types into `app/src/crates/ipc/bindings`.
- **Language files** (`app/lang/*.json`): the window and the core's tray menu both use them.
- **Release**: `installer/build-release.ps1` makes the installer (Inno Setup, `installer/BlueCaster.iss`), the portable zip and the updater manifest. See [Building](building).

## Important Considerations

- **Adapter compatibility**: Realtek (best tested), CSR, Intel, Broadcom, MediaTek and others ([Verified Hardware](hardware)).
  - Realtek adapters, and Intel adapters in bootloader mode, need a firmware upload at startup.
  - The firmware of some adapters limits the achievable bit rate.
  - USB Bluetooth 5.0+ adapters generally work well for LDAC.
- **Pairing**: BlueCaster uses SSP Just Works with General Bonding. Link keys are saved to a local file or imported from Windows' Bluetooth for the adapter.
- **Second adapter recommended**: Keep the built-in Bluetooth for Windows and use a dedicated USB adapter for BlueCaster.
- **Auto codec selection priority** (by sound quality, issue #86): LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
  - FastStream, Opus 05 and SSC are used only when chosen.
  - A chosen codec that the device no longer offers falls back to the first codec in the device's order that the device offers.
  - A codec chosen on its card although the device does not offer it is requested anyway (`codec_forced`, no fallback).
