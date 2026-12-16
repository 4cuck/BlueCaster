---
title: Integration (IPC)
layout: default
nav_order: 3.7
---

# Integration (IPC)
{: .no_toc }

A third-party tool can talk to the BlueCaster core to:

- show the stream state
- start and stop profiles
- set the volume
- reach the headphones' own services over BlueCaster's Bluetooth link

Tools that do this are listed on [Works With](works-with).

{: .warning }
> The protocol may still change between versions. The source of truth is [`app/src/crates/ipc/src/protocol.rs`](https://github.com/SeiyaFunaokaJP/BlueCaster/blob/main/app/src/crates/ipc/src/protocol.rs) and the TypeScript types generated from it in [`app/src/crates/ipc/bindings`](https://github.com/SeiyaFunaokaJP/BlueCaster/tree/main/app/src/crates/ipc/bindings). This page explains how to use them; it does not list every field.

## Table of contents
{: .no_toc .text-delta }

1. TOC
{:toc}

## Connecting

The core (`bluecaster-core.exe`) runs whenever BlueCaster runs, with or without the window. The core listens on a named pipe for the user it runs as:

```
\\.\pipe\bluecaster-<user SID>
```

- `<user SID>` is the logged-on user's SID string (`S-1-5-21-...`), for example from `whoami /user`.
- Each user has their own core and pipe. The pipe's DACL admits only that user, and remote clients are refused.
- The pipe is in byte mode.
- Several clients can be connected at once (the BlueCaster window is one of them). Each client gets the same state and events.
- To check whether the core is running, look for the pipe, not the core's mutex. If the pipe does not exist, the core is not running.
- Development builds started with `BLUECASTER_INSTANCE=<name>` listen on `\\.\pipe\bluecaster-<SID>-<name>` instead, so they can run alongside the installed version.

{: .note }
Through 2.0.x the pipe was named `\\.\pipe\a2dpwb-<user SID>`. BlueCaster 3.0.0 serves **both** names, and keeps serving the old one for at least 6 months after 3.0.0. A client should try `bluecaster-<user SID>` first and fall back to the old name. The protocol version stays 1.

### The service pipe

The BlueCaster service is a developer-mode prototype that lets Bluetooth keyboards and mice work on the sign-in screen. On a PC with the service installed, the core runs as a Windows service. The per-user pipe does not exist then. Instead, the core serves one pipe for all users:

```
\\.\pipe\bluecaster-service
```

#### Finding and opening the pipe

- Try `bluecaster-<user SID>` first, then `bluecaster-service`.
- The service serves no pipe under the old name.
- Frames, the handshake and requests are the same on both pipes.
- Open the pipe with `GENERIC_READ | FILE_WRITE_DATA` only. Add `FILE_WRITE_ATTRIBUTES` to change the pipe's mode.

{: .warning }
The service pipe refuses clients that ask for `GENERIC_WRITE`, because that access includes creating another instance of the pipe (`FILE_CREATE_PIPE_INSTANCE`). Python's `open(..., "r+b")` asks for `GENERIC_WRITE`, so use `CreateFileW` instead (for example through `ctypes`).

#### Checking the server

To check that the server really is BlueCaster, compare the pipe's server process ID (`GetNamedPipeServerProcessId`) with the process ID of the `BlueCaster` service (`QueryServiceStatusEx`). While the service is stopped, another program could create a pipe with that name.

#### Requests that behave differently

| Error | When | What to do |
|:--|:--|:--|
| `ipc.needs_admin` | Requests that change the whole PC, such as developer mode, adapter drivers or adding keyboards and mice. A tool cannot grant administrator approval | Ask the user to make the change in the BlueCaster window. The window asks Windows for approval |
| `ipc.not_in_service` | Some requests, when the core runs as a service. `app.quit` is one of them, because the service must keep running for keyboards and mice | Use `app.close` instead. `app.close` stops streaming and closes the BlueCaster window and tray icon |

### Frames

Every message in both directions is one frame:

1. the length of the JSON as a **u32 little-endian**
2. the JSON (UTF-8)

Frames over 4 MiB are refused.

### Handshake

1. The client sends `hello` within 5 seconds of connecting:
   ```json
   {"type": "hello", "protocol": 1, "client": "mytool/1.2.0"}
   ```
   `client` is any name and version you choose. The name appears in the core's log.
2. The core answers with `welcome`, or with `reject` and closes the pipe (wrong protocol version, or no hello):
   ```json
   {"type": "welcome", "protocol": 1, "server": "bluecaster-core/2.0.2-beta.12", "features": ["rfcomm"]}
   {"type": "reject", "reason": "protocol 2 not supported (core speaks 1)"}
   ```
3. The core sends a `snapshot` with its whole state, then `event`s.

The protocol version must match exactly. Backward-compatible additions are announced in `features` instead (see [Compatibility](#compatibility)).

```mermaid
sequenceDiagram
    participant C as Client
    participant B as bluecaster-core
    C->>B: hello (protocol 1)
    alt protocol matches
        B-->>C: welcome (features)
        B-->>C: snapshot (whole state, rev)
        loop While connected, in any order
            B-->>C: event (rev + 1)
            C->>B: request (id)
            B-->>C: response (same id)
        end
        B-->>C: bye (core shuts down)
    else wrong protocol, or no hello within 5 s
        B-->>C: reject, pipe closed
    end
```

## State and events

```json
{"type": "snapshot", "rev": 41, "state": {"adapter": {...}, "devices": [...], "stream": {...}, "profiles": [...], "active_profile": "WH-1000XM5", "settings": {...}, ...}}
{"type": "event", "rev": 42, "event": {"kind": "stream", "value": {"state": "streaming", "profile": "WH-1000XM5", "info": {"codec": "ldac", "bitrate_kbps": 990, ...}, "volume": 80, ...}}}
```

A client needs no state of its own. The client keeps the last snapshot and applies each event to it. Each state event **replaces one whole part** of the snapshot:

| Event `kind` | Replaces |
|:--|:--|
| `adapter` | `adapter` |
| `devices` | `devices` |
| `scanning`, `le_scanning` | `scanning`, `le_scanning` |
| `stream` | `stream` (state, message, profile, codec info, volume, battery) |
| `profiles` | `profiles` and `active_profile` |
| `settings` | `settings` |
| `update` | `update` |
| `capture` | `capture` |
| `v1_running`, `verbose`, `crashes` | the field of that name |

- `stream.state` is one of `idle`, `connecting`, `streaming`, `reconnecting`, `error`.
- `stream.message` says why, as a [message key](#errors-and-messages).
- Every client receives the state events without subscribing to them.
- An event is sent only when something changes, so a connection can stay quiet for a long time.

### The active adapter

`adapter.active` is the USB adapter BlueCaster is using. The field is `null` while no adapter is open: before the first scan or connection, and while Bluetooth restarts.

```json
"active": {"display_name": "RTL8761BU (0x2357:0x0604)", "windows_name": "TP-Link UB500 Adapter", "vid": 9047, "pid": 1540, "vendor": "Realtek", "chip": "RTL8761BU", "bt_version": "5.1"}
```

- `vid` and `pid` are numbers.
- `windows_name`, `chip` and `bt_version` can be `null`.
- `chip` is known only for Realtek adapters.

### Revisions

- Every state event carries the next revision (`rev` + 1).
- A gap means an event was lost: send `state.snapshot` for a new one.
- If a client reads too slowly, the core also sends the client a new `snapshot` unprompted.
- Non-state events (`link`, `log`, `receiver`, `rfcomm_data`, `rfcomm_closed`, `gatt_notification`, `gatt_closed`, `media_button`) carry the current revision and do not advance it.

When the core shuts down, it sends the event `bye` and closes the pipe.

## Requests

```json
{"type": "request", "id": 7, "method": "stream.start", "params": {"profile": "WH-1000XM5"}}
{"type": "response", "id": 7, "result": null, "error": null}
```

- `id` is any number the client chooses. The response carries the same `id` back.
- Requests run concurrently, so responses may arrive in a different order.
- `params` is left out for methods without parameters.
- A request that changes state is answered once the change is done. The change also arrives as an event.
- Clients should show the state from the events, not from the response.

### Errors and messages

```json
{"type": "response", "id": 8, "result": null, "error": {"code": "rfcomm.not_connected", "message": {"key": "ipc.error.rfcomm_not_connected", "args": []}}}
```

- `code` is meant for programs (`adapter.driver_missing`, `app.streaming`, ...).
- `message` is a translation key from BlueCaster's language files ([`app/lang`](https://github.com/SeiyaFunaokaJP/BlueCaster/tree/main/app/lang)) with printf-style arguments, like the status texts in the state.
- A tool can look up the key there, or show its own text for the code.

### Methods

Methods for tools:

| Method | Params | Result |
|:--|:--|:--|
| `state.snapshot` | -- | `Snapshot` |
| `stream.start` | `profile` | `null`; stops any running stream first |
| `stream.stop` | -- | `null` |
| `stream.set_volume` | `volume` (AVRCP absolute volume 0-127) | `null` |
| `stream.volume_step` | `delta` (-127 to 127) | the new volume; see [Quick controls](#quick-controls) |
| `profile.set_active` | `name` | `null` |
| `profile.set_headset_mic` | `name` (optional), `mode` (`off`, `auto`, `on`) | `null`; see [Quick controls](#quick-controls) |
| `profile.set_mic_muted` | `name` (optional), `muted` (bool) | `null`; see [Quick controls](#quick-controls) |
| `profile.set_media_eq` | `name` (optional), `enabled` (bool) | `null`; see [Quick controls](#quick-controls) |
| `device.scan` | `seconds` (3-600) | `Device[]`, also as the `devices` event |
| `device.scan_stop` | -- | `null`; the running `device.scan` then returns |
| `audio.devices` | -- | `AudioDevice[]` (capture sources) |
| `diag.subscribe` | `logs` (level or `null`), `link` (bool), `receiver` (bool, optional) | `null`; starts or stops `log` / `link` / `receiver` events for this connection |
| `diag.info` | `{"mask": bool}` (optional) | `DiagInfo` (the "copy diagnostic info" text) |
| `rfcomm.open`, `rfcomm.send`, `rfcomm.close` | see [RFCOMM passthrough](#rfcomm-passthrough) | |
| `gatt.devices`, `gatt.open`, `gatt.read`, `gatt.write`, `gatt.subscribe`, `gatt.close` | see [GATT passthrough](#gatt-passthrough) | |

{: .note }
Send both `logs` and `link` with every `diag.subscribe`. Each call sets both, so leaving out `logs` turns log events off.

To change a single setting, use the [quick controls](#quick-controls) instead of `profile.save` or `settings.set`.

#### Use with care

The BlueCaster window uses these methods. A tool should use them only with care:

- `profile.save` / `profile.delete`
- `settings.set`: replaces **all** settings. Send the latest `settings` with your change, never a partial object.
- `device.forget` / `device.rename`
- `adapter.*`:
  - `adapter.assign_winusb` and `adapter.restore_driver` show a UAC prompt.
  - `adapter.probe` and `adapter.run_script`, developer mode's chip tools, stop the Bluetooth stack.
- `app.quit`

#### Window-only methods

These methods serve the window's own screens and may change without notice:

- `stream.start_custom`
- the other `device.*` methods (`device.import_windows_pairings` shows a UAC prompt)
- `audio.apps`, `audio.input_devices`, `audio.mixer` / `audio.mixer_set`
- `diag.*` beyond the two above
- `receiver.*` and `app.*`

The full list with parameters and results is the `Method` enum in `protocol.rs`.

## RFCOMM passthrough

Available when `welcome.features` contains `"rfcomm"` (2.0.2-beta.10 and later). The passthrough lets a tool reach the headphones' own RFCOMM services (vendor control apps: battery, noise control, EQ) over BlueCaster's existing link. Windows itself does not see headphones connected through BlueCaster.

### Opening a channel

`rfcomm.open {address, uuid}` → `{channel_id, mtu}`

- `address` must be the device being streamed to. The core never connects or pairs for this (`rfcomm.not_connected`).
- `uuid` is a full 128-bit UUID or a 16-bit `"xxxx"` on the Bluetooth base UUID.
- The answer comes within 20 s, even when queued behind other opens, so wait at least 25 s.
- Errors: `rfcomm.not_connected`, `rfcomm.service_not_found`, `rfcomm.service_reserved`, `rfcomm.open_failed`, `rfcomm.busy`.
- The headset and hands-free services (`1108`, `1112`, `111E`, `111F`) are refused with `rfcomm.service_reserved`, in either UUID form. BlueCaster uses them for the headset microphone.
- The passthrough needs a Classic (A2DP) connection. For a device connected over LE Audio, `rfcomm.open` always returns `rfcomm.not_connected`. Use the [GATT passthrough](#gatt-passthrough) for such devices.
- Many headphones accept only one client on their control service. Once a client opens a channel to the headphones, BlueCaster closes its own control channel. BlueCaster reopens that channel when the client's pipe connection ends.
- While the client controls the headphones, BlueCaster shows the noise control, equalizer and multipoint settings that the headphones report to the client. Users can't change them in BlueCaster.

### Sending and receiving

`rfcomm.send {channel_id, data}` → `null`

- `data` is base64 (standard, padded), at most 64 KiB per request.
- The core sends the data in frames of at most `mtu`, in request order.
- Errors: `rfcomm.no_channel`, `rfcomm.busy` (queue full, not sent), `rfcomm.timeout` (unknown whether sent: do not repeat, reopen the channel).
- Received data arrives as `rfcomm_data` events `{channel_id, data}`, only on the connection that opened the channel.

{: .warning }
Send large amounts of data slowly, for example during a firmware update. The channel shares the radio link with the audio, and fast bulk writes can cause dropouts.

### Closing a channel

`rfcomm.close {channel_id}` → `null`, once the data sent before the close has gone out. No `rfcomm_closed` follows.

A channel also closes when the pipe connection ends, or with an `rfcomm_closed` event `{channel_id, reason}`:

| `reason` | Meaning |
|:--|:--|
| `remote` | The device closed the channel, or the link went down |
| `disconnected` | The A2DP connection ended |
| `stopped` | The Bluetooth stack stopped |
| `overflow` | The client left more than 1 MiB of received data unread |

## GATT passthrough

Available when `welcome.features` contains `"gatt"`. The GATT passthrough does for LE devices what the RFCOMM passthrough does for Classic ones. A tool reaches the headphones' own GATT services (for example Qualcomm GAIA, `00001100-d102-11e1-9b23-00025b00a5a5`) over the LE link BlueCaster already has. Windows itself does not see headphones connected through BlueCaster over LE.

Only vendor services are passed through: 128-bit UUIDs, and the member UUIDs `FD00`-`FFFF` (for example Fast Pair, `FE2C`). Standard Bluetooth SIG services (16-bit UUIDs below `FD00`, such as LE Audio, battery and device information) and the hearing aid service (`FDF0`) are reserved for BlueCaster. `gatt.open` rejects them with `gatt.service_reserved`. It also rejects a vendor service that one of BlueCaster's own tools is using at that moment, such as Developer > Tools > GAIA.

UUIDs are given as for `rfcomm.open`: a full 128-bit UUID or a 16-bit `"xxxx"` on the Bluetooth base UUID. The core answers with full lower-case 128-bit UUIDs.

### Finding the device and its services

`gatt.devices` → `GattDevice[]`: the LE devices connected to BlueCaster, each `{address, name, services}`. `services` lists the services `gatt.open` takes, each with its characteristics `{uuid, properties}`. `properties` holds any of `read`, `write`, `write_without_response`, `notify`, `indicate`.

Earbuds connected over LE Audio are two devices, one per earbud. A vendor service may be on one of them or on both.

### Opening a session

`gatt.open {address, service}` → `{session_id, characteristics}`

- `address` must be an LE device connected to BlueCaster (`gatt.devices`). The core never connects or pairs for this (`gatt.not_connected`).
- Errors: `gatt.not_connected`, `gatt.service_not_found`, `gatt.service_reserved`.

### Reading, writing and notifications

`characteristic` is a characteristic's UUID from the session's `characteristics`. Each request is answered once the device has answered. The requests of one connection run in order.

| Method | Parameters | Result |
|:--|:--|:--|
| `gatt.read` | `session_id`, `characteristic` | `{data}`, base64; a long value is read whole |
| `gatt.write` | `session_id`, `characteristic`, `data` (base64, at most 512 bytes), `without_response` (bool, optional) | `null`. A Write Request, which the device answers. With `without_response`, a Write Command (at most the ATT MTU - 3 bytes) |
| `gatt.subscribe` | `session_id`, `characteristic` | `null`. Turns on notifications, or indications for a characteristic that only indicates |
| `gatt.close` | `session_id` | `null`. No `gatt_closed` follows |

- Notifications arrive as `gatt_notification` events `{session_id, characteristic, data}`, only on the connection that opened the session.
- Errors: `gatt.no_session`, `gatt.no_characteristic`, `gatt.failed` (the device's ATT error, for example `0x03` write not permitted), `gatt.timeout` (no answer in time: the request may or may not have completed), `gatt.bad_request`.
- Notifications stay on in the device after `gatt.close`. The core stops passing them on.
- If two clients open the same service, both receive all of its notifications.

{: .warning }
As with RFCOMM, the LE link carries the audio too. Send large amounts of data slowly.

### End of a session

A session also ends when the pipe connection ends, or with a `gatt_closed` event `{session_id, reason}`:

| `reason` | Meaning |
|:--|:--|
| `disconnected` | The LE link to the device went down |
| `stopped` | The Bluetooth stack stopped |
| `overflow` | The client left more than 1 MiB of notifications unread |

## Headphone buttons

Available when `welcome.features` contains `"media_button"`. Every client receives a `media_button` event when a button on the headphones is pressed or released. No subscription is needed.

```json
{"type": "event", "rev": 42, "event": {"kind": "media_button", "value": {"button": "play", "pressed": true, "le_audio": false}}}
```

| Field | Value |
|:--|:--|
| `button` | One of `play`, `pause`, `stop`, `next`, `previous`, `fast_forward`, `rewind`, `volume_up`, `volume_down`, `mute`. Other buttons are not reported |
| `pressed` | `true` when the button is pressed, `false` when it is released. LE Audio headphones report only the press |
| `le_audio` | `true` when the event came from LE Audio headphones |

- Headphones send `play` or `pause` depending on whether they think audio is playing. That guess can be out of date. To toggle playback, treat both the same.
- BlueCaster still passes play/pause, next, previous and stop to Windows as media keys. If your tool handles the buttons itself, ask the user to turn off **Audio Devices > Control playback with the audio device's buttons**. The events still arrive when that setting is off.

## Quick controls

Available when `welcome.features` contains `"tool_controls"`. Each method changes one setting, so a tool never has to send a whole profile.

{: .warning }
**Experimental until BlueCaster 3.1.** The method names and parameters may still change based on feedback. An incompatible change replaces `"tool_controls"` with a new feature name, so a tool can tell which version the core supports.

### For every quick control

- `name` is the name of a saved profile. Leave `name` out to use the profile that is streaming, or the active profile when nothing is streaming.
- An unknown name returns `profile.not_found`.
- The change is saved to the profile and applied to the stream, just like a change made in the BlueCaster window. Every client receives a `profiles` event.
- Sending the current value changes nothing.

### Microphone

- `profile.set_headset_mic` works like the microphone mode buttons in the window:
  - `off` mutes the microphone but keeps the current mode.
  - `auto` and `on` switch to that mode and unmute the microphone.
  - Without developer mode, `on` returns `developer.off`.
- `profile.set_mic_muted` mutes or unmutes the headset microphone without changing the mode.
- Both microphone methods return `profile.no_mic_output` until the headset microphone is set up for the device.
- While the device is connecting, both microphone methods return `stream.busy`.

### EQ and volume

- `profile.set_media_eq` turns the playback EQ on or off without reconnecting the stream. The EQ points are kept.
- `stream.volume_step` changes the headphone volume by `delta` and returns the new volume (0-127).
  - The step starts from the volume the headphones last reported.
  - If nothing is streaming, or the headphones have not reported a volume yet, the method returns `stream.volume_unknown`.
  - A `delta` outside -127 to 127 returns `stream.bad_volume_step`.

## Compatibility

- **Features.** Check `welcome.features` before using an addition. Cores before 2.0.2-beta.10 leave the field out.
- **Unknown requests.** A request the core cannot read (an unknown method, bad parameters) is answered with the error `ipc.bad_request`, and the connection stays open.
  - Cores before 2.0.2-beta.10 close the connection instead.
  - Any other unreadable frame closes the connection.
- **New fields.** The core adds fields to the state and to events over time.
  - Ignore unknown fields; do not reject a message because of them.
  - New event kinds are added the same way: skip an event whose `kind` you do not know.
- **Rename in 3.0.0** ([#193](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/193)):
  - The pipe becomes `\\.\pipe\bluecaster-<SID>`. Try `bluecaster-<SID>` first and fall back to `a2dpwb-<SID>`.
  - The core keeps listening on `\\.\pipe\a2dpwb-<SID>` as well, with the same protocol, for at least 6 months after 3.0.0. The removal is announced in the release notes first.
  - The core's mutex becomes `Local\BlueCaster_Core`. The core keeps holding `Local\A2DPWB_v2_Core` as well for the same period, and both removals are announced together.

## Example

A minimal Python client (standard library only) that prints the stream state and follows its changes:

```python
import json, struct, subprocess

sid = subprocess.run(["whoami", "/user", "/fo", "csv", "/nh"],
                     capture_output=True, text=True).stdout.strip().split(",")[1].strip('"')
pipe = open(rf"\\.\pipe\bluecaster-{sid}", "r+b", buffering=0)

def send(msg):
    b = json.dumps(msg).encode()
    pipe.write(struct.pack("<I", len(b)) + b)

def read_exact(n):
    buf = b""
    while len(buf) < n:
        chunk = pipe.read(n - len(buf))
        if not chunk:
            raise EOFError
        buf += chunk
    return buf

def recv():
    (n,) = struct.unpack("<I", read_exact(4))
    return json.loads(read_exact(n))

send({"type": "hello", "protocol": 1, "client": "example/0.1"})
welcome = recv()
assert welcome["type"] == "welcome", welcome
snap = recv()
print("stream:", snap["state"]["stream"]["state"])
while True:
    m = recv()
    if m["type"] == "event" and m["event"]["kind"] == "stream":
        s = m["event"]["value"]
        print("stream:", s["state"], (s.get("info") or {}).get("codec"))
    elif m["type"] == "event" and m["event"]["kind"] == "bye":
        break
```

To try a tool without touching the installed BlueCaster, run a development build with `BLUECASTER_INSTANCE` and `BLUECASTER_CONFIG_DIR` set (see [Building](building)) and connect to its pipe.
