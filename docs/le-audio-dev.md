---
title: LE Audio (developer note)
layout: default
nav_exclude: true
english_only: true
---

# LE Audio (experimental) - developer note

BlueCaster can stream to LE Audio devices as a **BAP unicast client** (audio
source). It sends LC3 over Connected Isochronous Streams (CIS), on the same
BTstack session and WinUSB adapter as A2DP.

- **Experimental**: used only for a device's LE Audio entry, or with
  `--le-audio` in CLI mode.
- **Mode per device.** Adapters has no Classic / LE Audio / Both setting
  any more: the global mode is always Both (`Settings::le_mode_chosen`). A
  device with a classic and an LE Audio side has one entry, and its Codecs
  header has a **Classic** / **LE Audio** / **Both** selector
  (`Settings::device_modes`, `classic_off` / `le_off`). With **Both**, the
  default, the device's first codec card decides which side connects first,
  and the other side is the fallback. **Classic** or **LE Audio** uses only
  that side, and Codecs hides the other side's cards.
- On an adapter known to have no LE Audio (`adapter.le_audio ==
  Some(false)`), starting a device's LE Audio side starts its classic side at
  once instead of waiting for the LE Audio attempt to fail
  (`CoreState::other_mode_of`).
- `Settings::le_audio` is on unless Windows sharing is set up
  (`Settings::shared_radio`, see [Windows BLE sharing](shared-radio-dev)).
- **Off**: only while Windows sharing is set up. `le_audio_experimental` in
  `settings.json` is written on and no longer read. With LE Audio off, only SM
  and the bonds file are set up, to hold the LE keys of classic devices (see
  [LE Audio off](#le-audio-off)).
- **Verified** only against the Bumble emulator (`tools/emu`), not yet with
  real headphones or a real 5.2 controller.

The code was ported from v1 (C++, branch `feat/le-audio`, commit `b819893`)
on 2026-10-18. The port keeps v1's behaviour, constants and log lines. The v1
sources remain in git for reference
(`git show b819893:app/src/le_audio/<file>`).

{: .note }
The emulator's checks parse the log lines, so do not reword them.

## Where the code is

| Path | What |
|------|------|
| `app/src/crates/le-audio/` | Pure logic, no BTstack, `#![forbid(unsafe_code)]`. Modules: see [below](#the-le-audio-crate) |
| `app/src/crates/lc3-sys/` | liblc3 (`extern/btstack/3rd-party/lc3-google`, Apache-2.0) built with `cc`; `Lc3Encoder` |
| `app/src/crates/codec/src/lc3.rs` | LC3 behind the `codec` crate's `lc3` feature (not a `CodecKind`) |
| `app/src/crates/btstack-sys/` | The LE configuration and the Stack's LE API: see [below](#le-parts-of-btstack-sys) |
| `app/src/crates/hci-transport/src/usb.rs` | HCI ISO data on the ACL bulk endpoints, as in v1 and Linux btusb. OUT: the bulk ACL slot. IN: passed up as ACL; `hci.c` reclassifies by CIS handle |
| `app/src/crates/bt-host/src/le/` | The LE core: see [below](#the-le-core-in-bt-host) |
| `app/src/crates/bt-host/src/le/modules/` | The profiles: `csip.rs`, `vcp.rs`, `mcp.rs`, `ccp.rs`, `tmap_gmap.rs`, `bas.rs`. `mod.rs` registers them in v1's order: CSIP, VCP, MCP, CCP, TMAP / GMAP, then BAS |
| `app/src/crates/pipeline/src/le.rs` | The LE encode thread: capture -> stereo downmix -> linear resampling to the LC3 rate -> LC3 per channel -> SDU set per frame into the `LeSduSink` |
| `app/src/crates/pipeline/src/le_rx.rs` | The headset microphone: the "le-decode" thread (jitter buffer by sequence number, LC3 decoding with PLC, mono mix) and its output trait `PcmOut` |
| `app/src/crates/core/src/le_stream.rs` | The session of an LE Audio profile (v1 `a2dp_service_le_audio.cpp`): connect, start, VolumeSync, re-setup after a loss (3 times), the `error.le_audio_*` messages. Also the headset microphone (`LeMicPath`) into the output that `voice.rs` resolves |
| `app/src/crates/session-host/src/host/media/smtc.rs` | MCP's Windows backend (System Media Transport Controls, media keys). `host/media.rs` runs it in the session agent with `--session-agent` |
| `app/src/crates/core/src/service.rs` | `HostConfig.le_audio` from the setting or the CLI; the deferred toggle; `scan_devices` (classic + LE entries; also the CLI's `--scan` with `--le-audio`); `le_stream()` |
| `app/src/crates/core/src/devices.rs` | `le_audio_devices.txt` (`load_le` / `save_le` / `remove_le`) |
| `app/src/core/src/cli.rs` | `--le-audio`, `--le-device`, `--le-preset`, `--le-low-latency`, `--le-scan`, `--le-sim-volume`, `--mcp-dry-run`, `--ccp-sim`, `--ccp-console` (v1 `le_audio_cli.cpp`'s flow and lines); `--headset-mic`, `--mic-output` (the microphone) |
| `app/src/core/src/state.rs`, `resident.rs` | The UI's state: LE settings, LE devices, `le_scanning`, `StreamInfo.le`, `LinkSample.iso`, `settings.set`'s `le_audio_deferred`. Diagnostics section `[LE Audio (experimental)]` (`crates/core/src/diag.rs`) |
| `app/src/ui/src/`, `app/src/crates/ui-model/src/` | The LE parts of the window: see [below](#ui) |
| `tools/a2dp_decode/le_audio_decode.cpp` | `bluecaster_decode --le-audio` |
| `tools/emu/emu_le_audio_sink.py`, `tools/emu/le_audio/` | Bumble LE Audio sink(s). `le_audio/<profile>.py` = the sink side of each profile; `le_audio/mic.py` + `mic_frames.py` = the headset microphone (`--mic`) |
| `tools/emu/lea_probe.py` | Research probe on a real WinUSB adapter (not the emulator): poses as a real headset (its PACS records, Qualcomm vendor PACs included) and logs what a source configures (ASE Control Point writes decoded, CIS parameters, SDU sizes; the first SDUs of each CIS saved). For vendor codecs over LE (aptX Lite / Adaptive) |
| `tools/emu/le_audio_tests/` | `run_test.py --le-audio` cases and checks, one file per profile (`core.py`, `privacy.py`, `csip.py`, `vcp.py`, `mcp.py`, `ccp.py`, `tmap_gmap.py`, `bas.py`, `mic.py`, `gatt_cache.py`) |

### The `le-audio` crate

- `defs`: UUIDs, LTV types, contexts, locations, ASE states
- `ltv`
- `pacs_ascs`: PAC records, ASE values, Control Point PDUs
- `presets`: BAP / GMAP configurations
- `plan`: `plan_stream` (preset, ASEs, CIS, channels; the source direction of
  a conversational stream)
- `csip_crypto`: AES-128, AES-CMAC, s1 / k1 / sef / sdf / sih, RSI
- `vcp_scale`
- `ccp_model`: call model, simulation
- `mcp_model`: media state, `SimulatedPlayer`
- `db_hash`: Database Hash
- `sdu_queue`: jitter buffer, send guard, counters and their log lines

### LE parts of `btstack-sys`

- **`btstack_config.h` LE block**: `ENABLE_BLE`, LE central / peripheral, LE
  Secure Connections with micro-ecc, extended advertising,
  `ENABLE_LE_ISOCHRONOUS_STREAMS`, `MAX_NR_CIS 4`, `HCI_ISO_PAYLOAD_SIZE 400`,
  `NVM_NUM_DEVICE_DB_ENTRIES 64` LE bonds, `NVN_NUM_GATT_SERVER_CCC` for all
  23 CCCs of each.
- **`build.rs`** adds `src/ble` and micro-ecc.
- **`src/le.rs`**: the Stack's LE API. Scan, connect, SM, LE device DB, TLV
  through a `TlvStore` (bt-host's `le_bond_file::TlvFile`, encrypted at rest),
  GATT client, att_db_util, att_server, CIG / CIS, ISO send.
- **`src/le_bonds.rs`**: what the TLV keeps beside a bond. With a full bond
  list, the oldest bond not in use goes, with a warning.
- **`src/att.rs`**: ATT read / write callbacks, notification queue.
- **`src/events.rs`**: event readers.
- **`src/transport.rs`**: LE hidden (see [LE Audio off](#le-audio-off)).
- **`src/timer_resolution.rs`**: `HighTimerResolution`.

### The LE core in `bt-host`

Files in `app/src/crates/bt-host/src/le/`:

- `mod.rs`: public types
- `api.rs`: `BtHost::le_*`, worker side
- `core.rs`: `LeCore`, `LeCtx`, scan / connect / SM / discovery, module
  dispatch
- `gatt_client.rs`: per-connection queue
- `gatt_server.rs`: the PC's GATT server
- `bap.rs`: PACS / ASCS client, `Unicast` state machine
- `iso_send.rs`: `IsoSender`
- `iso_recv.rs`: ISO data of source ASEs (parser, `IsoRx`, `LeRxHandle`)
- `module.rs`: hook traits

### UI

- **Codecs screen**: the LC3 and LC3 LL cards (LC3 LL = the profile's
  `le_low_latency`).
- **Device picker**: the LE tags.
- **Diagnostics**: ISO counters and estimated latency
  (`ui_model::linkstats::le_latency`). The estimate is LC3's frame and
  look-ahead + prefill x frame + the CIS transport latency + the presentation
  delay.
- **Audio Devices**: the channels of an LE Audio device (`ui/le_channels.rs`).
- **Tools > TWS** (`screens/tws.rs`).

### Files in the config folder

The formats are the same as in v1. [Settings and
Files](architecture#settings-and-files) lists the paths.

| File | Holds |
|------|-------|
| `pairing\le_audio_bonds_<adapter address>.tlv` | LE bonds and the GATT server's persistent CCC values, one file per adapter |
| `pairing\le_audio_bonds.tlv` | The shared bonds file of earlier builds: an adapter without its own file starts from a copy |
| `pairing\le_audio_csip.txt` | Coordinated sets |
| `pairing\le_gatt_cache.txt` | Each bonded device's GATT services with its Database Hash (`le/gatt_cache.rs`); also what the Services tag lists |
| `devices\le_audio_devices.txt` | LE Audio entries of the device list |

## Threads - the one rule that matters

{: .note }
BTstack is single-threaded. Everything that touches BTstack, an `LeDevice`,
the GATT client or the GATT server runs on the **BTstack thread**, through an
`LeCtx`.

### On the BTstack thread

- These get `&mut LeCtx`: all `LeModule` hooks, GATT client callbacks
  (`GattValue`, `GattDone`, `GattNotify`, `GattDiscovered`), timers
  (`LeCtx::run_after`) and posted closures.
- They must not block.
- A callback reaches its module with `ctx.module_mut::<XModule>()`. This
  returns None for the module whose hook is running, because the core takes a
  module out of its registry while its hook runs.
- `LeCore::run` "settles" after every entry:
  - it starts queued GATT operations;
  - it runs finished callbacks (never inside the call that queued them);
  - it passes GATT server notifications to `att_server_send`;
  - it arms the LE timer.

### On the worker

- The worker side (`BtHost::le_*`, `LeGroupHooks::prepare_group` /
  `adjust_stream_request`) blocks with timeouts.
- The worker reaches the BTstack thread with:
  - `BtHost::le_run(timeout, f)`: run and wait for the result;
  - `BtHost::le_call(timeout, f(ctx, done))`: `f` calls `done(ok)` later,
    e.g. from a GATT callback.
- A user stop ends these waits (the host's cancel), except the teardown ones
  (`le_stop_stream`, `le_disconnect(_all)`).
- Closures for `le_run` must capture only owned data, because they may still
  run after a timeout.

### From any thread

- `LePoster::post(f)`. The module gets its poster in `LeModuleSetup`.
- `LeGroupHooks::remote_volume` / `request_volume` keep their state in atomics
  or a mutex and post the GATT work.

{: .warning }
Never call `le_run` / `le_call` or the blocking `BtHost::le_*` from the
BTstack thread: they wait for that thread and would time out.

## Lifecycle

Hooks that modules implement are in bold.

1. **Configuration.** `HostConfig.le_audio = Some(LeConfig { bond_dir, media,
   ccp_sim, ccp_console })`.
   - The service sets it from the setting, or from `--le-audio`.
   - None = no LE Audio. `HostConfig.le_keys` then sets up only SM and the
     bonds file.
   - LE is unhidden before `hci_init`.
2. **Stack init** (BTstack thread, after the classic endpoints), in this
   order:
   1. LE bond TLV, `le_device_db_tlv`
   2. SM (Secure Connections, bonding, Just Works)
   3. GATT client, HCI / SM / ISO handlers
   4. the modules (`modules::create_all`, once per BtHost), **`on_stack_init`**
   5. the GATT server (GAP, GATT with Service Changed and Database Hash,
      **`add_gatt_services`**)
   6. `att_server_init`
3. **HCI working.** `le_ready()`; ISO buffers (LE Read Buffer Size v2) in
   `le_iso_buffers()`.
   - If either is 0, the adapter has no ISO support.
   - `le_start_stream` then refuses ("adapter does not support LE Audio (no
     ISO buffers)"): BTstack's ISO send would loop forever.
4. **`le_connect(addr, name, timeout)`**:
   1. `gap_connect` -> **`on_connected`**.
   2. SM pairing / re-encryption -> **`on_encrypted`**. If the device lost the
      bond, the bond is deleted and pairing is repeated once.
   3. GATT discovery into `LeDevice::services`. Discovery is skipped when the
      device's Database Hash matches the one cached with its services in
      `le_gatt_cache.txt`, or when the device has no usable Database Hash but
      has Service Changed. A Service Changed indication or a failed setup
      drops the cached list.
   4. PACS / ASCS reads and notifications -> **`on_gatt_ready`** -> the
      device id.

   On a timeout or cancel, the connect is cancelled. A link that still comes
   up afterwards is disconnected.
5. **`le_start_stream(devices, request, silence)`**:
   1. **`prepare_group`** (worker) -> **`adjust_stream_request`** (worker) ->
      `plan_stream`.
   2. `Unicast`: Config Codec -> LE Set CIG Parameters -> Config QoS ->
      Enable (contexts + CCID list; waits for an available context) -> LE
      Create CIS (all CIS at once).
   3. Sink ASEs go Streaming. Source ASEs: Receiver Start Ready, see
      [Headset microphone](#headset-microphone-source-ases).
   4. `IsoSender` starts -> **`on_stream_state(status, true)`**.

   The call returns the `LeSduSink` that the encode thread pushes to. When
   the plan has a source direction, it also returns `rx` (the microphone's
   SDUs).
6. **`le_stop_stream()`**: Disable -> HCI_Disconnect of the CIS -> Release ->
   remove the CIG -> **`on_stream_state(status, false)`**. Devices stay
   connected; `le_disconnect_all()` drops them.
7. **A link or CIS lost while streaming**: `le_stream_lost()` becomes true
   once. The session stops and sets up the stream again (3 tries).
   **`on_disconnected(dev, reason)`** is called for every LE link that goes
   down.
8. **Stack deinit** (run loop stopped): **`on_stack_deinit`**, no BTstack
   calls. Device ids restart from 0 with the next BtHost.

## Module hooks (`le/module.rs`)

A module file has `pub fn create(setup: &mut LeModuleSetup) -> LeModuleEntry`.
It returns the module's `LeModule` and, if the module has worker / volume
hooks, an `Arc<dyn LeGroupHooks>` sharing state with it.

| Hook | Thread | When / what for |
|------|--------|-----------------|
| `name()` | - | log name |
| `on_stack_init(ctx)` | BTstack | session start, before HCI power on |
| `add_gatt_services(builder)` | BTstack | the PC-side services of the profile (only here) |
| `on_stack_deinit()` | BTstack (loop stopped) | drop all state |
| `on_scan_result(ctx, result, ad)` | BTstack | every advertising report while a scan / find runs; may set `le_audio`, `set_id`, `note` |
| `on_connected` / `on_encrypted` / `on_gatt_ready(ctx, id)` | BTstack | link up / encrypted / services and PACS / ASCS read (queue your reads and subscriptions here) |
| `on_disconnected(ctx, id, reason)` | BTstack | link down; the device still has its last data |
| `on_stream_state(ctx, status, streaming)` | BTstack | audio flows (true) / stopped or lost (false) |
| `add_ccids(contexts, ccids)` | BTstack | CCIDs for the Enable metadata (MCP: `CCID_GMCS` for every context but pure Conversational; CCP: `CCID_GTBS` for Conversational) |
| `on_att_read(ctx, read)` / `on_att_write(ctx, write)` | BTstack | reads / writes of this module's characteristics (whole value; the server serves offsets and assembles prepared writes) |
| `prepare_group(host, ids, cancelled)` | **worker** | CSIP: append the other set members (may scan / connect) |
| `adjust_stream_request(host, ids, request)` | **worker** | GMAP: low-latency presets first, the Game context |
| `remote_volume()` | any | headset volume 0-127, None unknown; the first `Some` wins |
| `request_volume(level)` | any | set the headset volume; true if handled |

`LeDevice` (`le/core.rs`) has:

- `id`
- `addr`: the identity once known
- `peer_addr`: the address of the current link, maybe an RPA
- `name`, `acl`, `encrypted`, `ready`
- `services`: `find_service`, `find_char`, `find_chars`. Secondary / included
  services have `primary == false` and `included_by`.
- PACS: `sink_pacs`, `sink_locations`, available / supported contexts,
  `source_pacs`, `source_locations`
- ASCS: `ases`, `ase_cp_handle`

In callbacks, check that the device is still on the same link
(`LeCtx::device_on(id, con)`), as the BAP client does.

### Addresses and privacy

Devices are keyed by identity, so a device keeps its id across reconnects
with new RPAs.

- `addr` becomes the identity on SM's identity events (pairing, or a
  reconnect with a resolvable private address).
- While scanning, BlueCaster looks up every RPA
  (`sm_address_resolution_lookup`). `LeScanResult::identity` holds the result.
- `le_find(addr)` matches any of these:
  - the address;
  - an advertiser whose RPA resolves to it;
  - an advertiser resolving to the same identity as a saved RPA.
- `le_connect` uses the RPA the device was last seen with (within 5 minutes).
- Resolution is done in software only (no controller resolving list), so it
  works with any 5.2 controller.
- Not covered: RPAs without a bond, RSIs that change with the RPA.
- Emulator case: `privacy-rpa`.

## GATT client: always through the queue

BTstack's `gatt_client` allows one query per connection. Never call it
directly: use `ctx.gatt()` (`le/gatt_client.rs`):

```rust
fn on_gatt_ready(&mut self, ctx: &mut LeCtx<'_>, id: LeDeviceId) {
    let Some(dev) = ctx.device(id) else { return };
    let Some(state) = dev.find_char(UUID_SERVICE_VCS, UUID_VOLUME_STATE).cloned() else { return };
    let con = dev.acl;
    ctx.gatt().listen(con, state.value_handle, Box::new(move |ctx, value| { /* notifications */ }));
    ctx.gatt().read(con, state.value_handle, Box::new(move |ctx, status, value| {
        if let Some(m) = ctx.module_mut::<VcpModule>() { /* status 0: value */ }
    }));
    ctx.gatt().subscribe(con, &state, false, None);
}
```

Operations:

- `read`, long reads included
- `write` with response; a long write when the value does not fit the MTU
- `subscribe`: writes the CCC
- `discover_all`, `listen`

Behaviour:

- Operations run in order per connection.
- Callbacks get status 0, or an ATT error / BTstack status.
- When the link goes down, everything pending completes with
  `ATT_ERROR_HCI_DISCONNECT_RECEIVED` (0x1F) and listeners are dropped.
- A busy `gatt_client` (BTstack's own MTU exchange) is retried.

## GATT server: services of the PC

Modules add services only in `add_gatt_services(builder)`, because the
database is fixed once att_server runs.

- **Builder**: `begin_service(AttUuid, primary)`,
  `add_characteristic(uuid, properties, read_security, write_security)` ->
  value handle (CCC at + 1 with NOTIFY / INDICATE), `end_service()`.
- **Reads and writes** come to the module's `on_att_read` / `on_att_write`
  synchronously. btstack-sys's ATT callbacks reach the app through a
  thread-local handler. A request that arrives while the app is busy is
  answered "pending", and BTstack repeats it.
- **Notifications**: `ctx.gatt_server().notify(con, handle, value)` /
  `indicate(...)`.
  - They go only to clients that enabled them (`client_config(con, handle)`).
  - They queue until ATT can send.
  - btstack-sys truncates them to ATT_MTU - 3. Modules that must truncate at
    a UTF-8 boundary or per the spec do so themselves (MCP, CCP).
- **CCC values of bonded clients** persist in `le_audio_bonds.tlv` (BTstack's
  `BTC` tags). They are replayed when the link is encrypted again (emulator
  case `mcp-resume`).
- **Database Hash**: the GATT service has Service Changed and a Database Hash
  (0x2B2A, AES-CMAC over the DB, `le_audio::db_hash`; `mcp-read` checks it).
  - When the stored hash (`BTDB`) differs, the stored CCC values are dropped.
  - Bonded clients with Service Changed indications enabled then receive one
    (0x0001-0xFFFF) on their next encrypted link (`AWS` tag until then).
  - No Robust Caching.
- **Prepared writes** are executed for all handles of the connection. BTstack
  passes handle 0 to EXECUTE; v1 dropped them.

## Stream configuration

### Presets

- `PresetTable::new()` (`le_audio::presets`) holds:
  - BAP Table 5.2 by name (`16_1_1` ... `48_6_2`);
  - GMAP's `_gr` presets;
  - for a gaming headset's microphone, GMAP's `_gs` presets (`32_1_gs` ...
    `48_2_gs`, presentation delay 60 ms; written from memory, see the TODO).
- `StreamRequest::preset_order` is tried in order. Default: `48_6_2, 48_4_2,
  48_2_2, 32_2_2, 24_2_2, 16_2_2`.
- The first preset wins if every device's sink PAC records allow it and its
  SDU fits in one HCI ISO data packet (SDU + 4 <= ISO_Data_Packet_Length).

### Channels

| Device | ASEs |
|--------|------|
| Front Left + Right | One 2-channel ASE when its PAC allows 2 channels and the SDU fits; otherwise two 1-channel ASEs; otherwise one mono ASE |
| One location | One ASE for that location |
| No location | Mono |

- Left / right audio go to FL / FR only when the group has both. Otherwise
  every channel carries the downmix.
- Two CIS to one device that fail (`BtHost::le_split_failed`): when the
  device has a 2-channel ASE and only the SDU did not fit the adapter's
  ISO packets, the stream is set up again on a new link with
  `one_cis_per_device`, which takes the first preset whose two channels
  fit one packet (`48_4_2` with 251 bytes). Two CIS to a WH-CH530 failed
  with 0x3E on a Realtek adapter. Each start tries two CIS first: the
  result is not saved.
- One CIG: id 1, or another id while BTstack still holds id 1.
- CIS in plan order, at most `MAX_CIS` (4).
- The presentation delay is clamped to every ASE's range. With LC3 LL, a
  low-latency preset (Target_Latency low, such as `48_6_1`) asks its sinks
  for at most 10 ms, GMAP's value, where BAP's presets name 40 ms, and not
  less than the lowest delay its sink ASEs prefer. A preset chosen by hand
  (the LC3 cards' developer override) keeps its own delay.
- The max transport latency is capped by the servers' preference.
- Framed ISO is used when an ASE cannot do unframed.

### Developer overrides

Developer > Stream > LE Audio stream (developer mode, issue #86) overrides
some of these values. Use it to see how a controller behaves with other
values, without a new build. The values are read when the next stream is set
up.

| Override | Details |
|----------|---------|
| Max transport latency C->P / P->C, RTN C->P / P->C | `bt_host::CigOverrides`, `bap.rs` `apply_overrides`. Set CIG Parameters and Config QoS get the same values, and no server preference caps them. Clamped to 5-4000 ms and RTN 0-15 |
| Interleaved packing | |
| Microphone preset | `StreamRequest::source_preset_exact`: no high-reliability twin, no GMAP order |
| Retry without the microphone | On the same link instead of a new one (`le_stream.rs`) |

- The log lists them ("LE Audio: Developer > Debug CIG: ...", "LE Audio:
  Developer > Debug: ..."). The diagnostics' settings.json includes them.
- The ISO interval, NSE, BN and FT are the controller's choice. LE Set CIG
  Parameters Test would set them, but BTstack's CIG handling
  (`gap_cig_create`) sends only Set CIG Parameters, and extern/btstack is not
  patched.

### Streaming Audio Contexts (Enable)

- Enable asks for the requested contexts that are available on every device;
  otherwise Unspecified, if available.
- The contexts are evaluated again right before Enable.
- When nothing is available, Enable waits for an Available Audio Contexts
  notification ("no audio context available for Enable"). With a microphone,
  Enable also waits for an available source context.
- The CCID list comes from the modules' `add_ccids` (log: "Enable metadata:
  contexts 0x0004, CCID list 1").

## Headset microphone (source ASEs)

`LeRequest::headset_mic` (`--headset-mic` on an `--le-audio` run) sets
`StreamRequest::conversational`. `plan_stream` then keeps the sink layout and
preset (C->P) and adds a source direction (P->C) to the CIS plan
(`CisPlan::source_ase: Option<SourceDir>`, `StreamPlan::source`).

### The plan

- **Per device**: every device with a source ASE gets one mono source
  direction on its first sink CIS. The direction uses the device's first
  source ASE, with the Source Audio Location if there is exactly one,
  otherwise mono.
- **Source-only CIS**: a set member with only source ASEs gets its own CIS
  that carries P->C only. That CIS gets no SDUs from the encode thread and is
  not sent on.
- **Source preset**: the first of `source_preset_order` that every such
  device's Source PAC records allow.
  - Default order: `32_2_1, 32_1_1, 24_2_1, 24_1_1, 16_2_1, 16_1_1`.
  - Presets with the sink preset's frame duration come first.
  - With a high-reliability sink preset, the high-reliability preset of the
    same rate, frame and octets is used instead of a low-latency one.
  - GMAP low latency with UGTs that all have the Source feature puts the
    `_gs` presets first.
  - `source_rate` (the rate chosen, `--mic-rate`) takes the first of those at
    that rate, or the first at any rate if there is none.
  - `SourcePlan::rates` lists the rates that fit, Auto's first.
- **Source contexts**: Conversational (GMAP: Game + Conversational), chosen
  from the Available Source Contexts. The sink ASEs also ask for
  Conversational alongside Media where available. CCP's `add_ccids` then adds
  GTBS's CCID.
- **No microphone**: with no source ASE, no Source PAC match or no CIS left,
  the plan has no source direction and `source_note` gives the reason.
  Playback continues ("LE Audio: streaming without the microphone: ...").

### BAP

- Config Codec / QoS / Enable carry both kinds of ASE.
- LE Set CIG Parameters gets `max_sdu_p_to_c`, `rtn_p_to_c`, the P->C SDU
  interval and latency. BTstack then sets up the controller -> host data
  path.
- Once all CIS are up, the client (the receiver) writes Receiver Start Ready
  for the source ASEs and starts receiving.
- `IsoSender` gets only the CIS with a sink ASE.
- Stopping: Disable puts a source ASE in Disabling -> the client writes
  Receiver Stop Ready -> the ASE goes to QoS Configured -> Release as before.

### Receiving (`le/iso_recv.rs`)

- The ISO handler gets HCI ISO data as HCI_ISO_DATA_PACKET. Routing is on the
  packet type first, because a data packet's first byte is the handle's low
  byte.
- `IsoRx` parses each packet (time stamp if flagged, sequence number, SDU
  length, packet status). It pushes `RxSdu`s (fixed size) into an `rtrb`
  ring.
- `LeStreamStarted::rx` (`LeRxHandle`) is the consumer.

Decoding runs in `pipeline::le_rx` ("le-decode" thread, polled every 2 ms):

- **Jitter buffer**: one per source CIS, 16 sequence numbers. It releases an
  SDU once two newer ones have arrived.
  - Out-of-order SDUs are put back in order.
  - liblc3's PLC conceals a missing or invalid SDU.
  - A jump past the buffer resets it.
- **Decoding**: one LC3 decoder per channel.
- **Mix**: all channels of all streams are mixed to mono, frame by frame,
  into a `PcmOut`.
- No allocation per frame.
- At the end: "LE Audio: microphone: N frames out (D decoded, C concealed),
  S SDUs, L late, R resyncs, E errors".

### Output (`LeMicPath`)

In core `le_stream.rs`, the `PcmOut` pushes into one of these:

- **Renderer**: the queue of voice-link's `Renderer`, for the render endpoint
  the request names. It is opened at the source rate with 40 ms prefill. Its
  drift control absorbs the headset's clock difference, since the decode
  thread has no clock.
- **WAV file**: `WavSink` (`--mic-output x.wav`). A stream set up again
  writes `x-2.wav`, ...

Before the stream asks for the conversational configuration, the output is
resolved and checked as for a classic device (`crates/core/src/voice.rs`:
`resolve_mic_output`, `mic_conflict`):

- With no output device, or one that the stream captures (feedback loop),
  the stream plays without the microphone.
- The status is then `status.headset_mic_output_failed` /
  `error.headset_mic_loop`.

Status and profile:

- While the microphone runs, the session reports `VoiceStatus { codec:
  "lc3", link: "le", rate, mic_device_id }` (`StreamStatus::voice`), and None
  when it stops.
- A profile's request gets `LeRequest::headset_mic` / `mic_output` from the
  same decision as a classic one (developer mode, the profile's switch, an
  output chosen).
- Changing them restarts the LE stream.

## Audio path

### Encoding

- `le_stream.rs` requests the plan's LC3 rate from the capture.
- `pipeline::le` downmixes any PCM to stereo, resamples linearly if needed,
  and encodes LC3 per channel.
- It pushes one SDU set per frame (10 or 7.5 ms) into the jitter buffer
  (`le_audio::sdu_queue::SduQueue`):
  - prefill: base + 3 sets. For headphones, the base is the CIS sender's
    lead (2 sets), or fewer when the controller queues fewer SDUs per CIS.
    For Auracast, the base is the number of SDUs the controller queues per
    BIS;
  - one more per underrun, up to 4 more;
  - 16 at most, dropping the oldest beyond that.
- Developer > Stream > LE Audio stream's jitter buffer margin (0-7 frames) replaces the 3 for the
  next stream, through `bt_host::set_buffer_margin`. Each frame adds one frame
  of latency.
- Developer > Stream > LE Audio stream's "Shrink the jitter buffer back after dropouts"
  (`bt_host::set_buffer_trim`) is off by default and applies from the next
  stream. Once the queue has held at least the first prefill for 6000 sets
  in a row, the queue drops its oldest set and buffers one set fewer. This
  undoes what underruns added and clears what builds up when the audio clock
  runs ahead of the controller's clock.
- Developer > Stream > LE Audio stream's "Frames sent ahead" (1 to 4, `bt_host::set_send_lead`)
  replaces the CIS sender's lead of 2 sets. Each set less is one frame less
  delay and one frame less room for a late timer. A running stream follows the
  new lead; the queue depth and the prefill are sized when a stream starts.
- No allocation per frame: sets are recycled through the queue's pool.

### Clock drift during stereo playback

Every ten seconds the unicast sender compares the median completion delays
of the active CIS. When at least two CIS have enough samples, no late SDUs
and less than one frame of difference, the shorter median guides the common
send rate. The delay held is the stream's own: the first such median after
a start, an underrun, a realignment or a trim (the report with that event
in it is left out). How long a completion takes differs by controller and
follows the send lead, so no fixed delay fits all. Only a first median
below the lead (or one burst of SDUs, if that is more) is raised to it.
Within half a frame of the delay held nothing changes. A shorter delay
speeds up sending and a longer one slows it down, by at most 200 ppm
either way.

The encoder follows the same rate through the SDU queue. Its resampler
keeps the fractional sample position across rate changes and uses one
position for all channels. With the rate back at nominal and the capture
rate equal to the LC3 rate, the position moves on to the nearer input
sample (50 ppm, 0.2 s at most) and the input is passed through unchanged
again: interpolating between two samples costs treble. The sender logs
rate changes as `CIS pacing`.
Insufficient samples, stalls and asymmetric delays restore the nominal
rate. Completion delay measures time in the controller, not acoustic delay.

### Channels of a stream to a device

Each LE Audio profile has its own channel settings (`le_swap_channels` /
`le_alone_channel`, Audio Devices). Every LC3 channel of the plan takes its
source through `pipeline::channels::Channels::source`.

- **Swapped**: left and right (and rear left and right) exchange; mono stays.
- **Earbud alone**: the other earbud of its set left the stream
  (`LeAudioPath::set_alone`). The earbud then plays one of these:
  - the left or right channel;
  - the mono mix (the default, saved as none);
  - Auto: its own planned side, as if nothing had changed. What the earbud
    does with it is its business.
- The core keeps one `ChannelsHandle` (`le_channels.rs`).
  - The profile that starts streaming sets it.
  - A save of the streaming profile updates it from the next frame, without
    reconnecting (`Profile::only_live_processing_differs`).
- Broadcasts do not use it.
- Audio Devices shows the earbud-alone setting only for a member of a set
  (`Device.le_audio_set` or `set_addresses`).

### TWS matrix mixer

- Developer mode, Tools > TWS. IPC: `tws.mix`, `tws.mix_set`,
  `tws.mix_preset_save`, `tws.mix_preset_delete`.
- It is the Auracast [matrix mixer](#matrix-mixer) for the two outputs FL FR
  of a stream to a device.
- Saved in `tws_mix.json` with its own presets (`matrix_mix.rs`,
  `Target::Tws`).
- Off by default. Once turned on (`tws.mix_set` with `enabled`), a stream
  started from then on takes it instead of the fixed downmix.
- While the stream runs, changes to its cells, delays and polarity apply.
- The channel settings above apply after it.

### Sending unicast audio

The BTstack thread sends unicast audio paced by the SDU interval
(`le/iso_send.rs`, run loop timer `TIMER_ISO`), 2 intervals ahead of real
time.

- Each interval, the sender takes the next set and gives every CIS its SDU
  with that interval's sequence number.
- SDUs are complete, with **no time stamp**. The sequence number counts SDU
  intervals, so a dropped SDU leaves a gap.
- Each CIS then sends on its own while it has fewer SDUs in the controller
  than its depth. The count comes from our sends and Number Of Completed
  Packets. Both HCI events reach `IsoSender::on_hci_event` through
  `LeCore::on_hci`.

Details:

- **No CIS can-send-now.** BTstack's CIS can-send-now is used only to learn
  that the CIG is active, not for sending.
  - `hci_iso_notify_can_send_now` grants the CIS of a CIG in lockstep and
    stops at the first CIS whose queue is full ("wait for next round").
  - So one CIS whose completions came late or never stopped the others.
  - `bluecaster_iso_send` (shim.c) sends without it. BTstack itself does not
    check controller space for ISO.
- **Depth per CIS**: the CIS's share of the controller's ISO buffers (at most
  16).
  - It is narrowed to what the flush timeout of LE CIS Established needs: FT
    x ISO interval in SDU intervals + 5, at least 4.
  - A controller holds a PDU the peer did not acknowledge until its flush
    point, so with FT 10 an SDU can stay ~100 ms.
  - MediaTek controllers keep 12, or Developer > Adapters "ISO packets queued
    per CIS".
  - MediaTek controllers get vendor command FD98 56 01 after HCI init
    (Developer > Adapters' typed command replaces it). An MT7922 and an
    MT7925 completed no ISO packet without it; another MT7925 played either
    way (issues #674, #86).
- **Standing queue**: a controller that starts sending late finds the queue
  full and then keeps it full, one completion per SDU sent.
  - On an MT7925 (issue #86) that held 12 SDUs, about 100 ms, for the rest
    of the stream.
  - Every 2 s each CIS's fewest SDUs ahead after a completion (in the
    controller and waiting for room there) are compared with what the
    stream needs: the lead (2), the burst number and one more.
  - 3 or more above it on every CIS in 2 windows in a row: every CIS leaves
    out the excess from the next SDU on, by sequence number, so they stay
    in line ("SDUs stood in the controller or waited"). Waiting SDUs go
    first, then ones not made yet. After 3 trims, two consecutive windows
    below the threshold on every CIS renew the budget. If loss occurred
    during the episode, three clean 2 s windows with every queue still
    backlogged and at least depth minus one SDUs outstanding after every
    completion also allow another round of trims.
  - Counting only the controller's queue and leaving out SDUs not made yet
    kept the delay: the SDUs waiting behind a full queue refilled it (issue
    #86, beta.12: 120 ms after the first trim).
- **Waiting SDUs**: a CIS without room keeps its SDUs waiting and sends them
  once completions make room.
  - An SDU is dropped ("late") only when its interval plus a wait budget has
    passed. The budget is the CIG's max transport latency C->P, 40 to 200 ms
    (100 ms if unknown).
  - So completions held up for a few intervals cost no audio. A controller
    does this with a PDU the peer did not acknowledge; the emulator does it
    during a 50-100 ms pause.
  - A CIS that never completes keeps at most budget / interval + 3 SDUs
    waiting.
  - An SDU that another CIS sent already is not dropped: it goes late, for
    another budget at most. The controller plays SDUs as they come, so a
    CIS that drops one SDU more than the others plays a frame ahead of them
    for the rest of the stream. On an MT7925 that started late, left and
    right ended up 3 to 4 frames apart (issue #86).
  - A late run loop timer makes the missed intervals at once, skipping only
    those already past the budget.
- **Refused sends**: BTstack's single HCI packet buffer is often taken (the
  previous ISO packet, a GATT write). The send is then refused with 0x57
  (`BTSTACK_ACL_BUFFERS_FULL`). The same SDU, with the same sequence number,
  goes again on `HCI_EVENT_TRANSPORT_PACKET_SENT`.
- **Watchdog**: a CIS without a completion for 2 s while SDUs wait in the
  controller is stalled ("CIS 0x....: no SDU completed for 2 s").
  - On a MediaTek controller, a CIS waits up to 10 s for its first
    completion. An MT7925 completed the first SDU of a stream without a
    microphone 0.1 to 2 s after the first send, and the starts that
    reached 2 s were set up again, which cost more than the wait (issue
    #86). With a 6 s wait, 7 of 16 such starts took 0.7 to 7.8 s, and the
    three given up at 6 s completed 0.9 to 1.8 s later. Streams with a
    microphone (a CIS with both directions) completed at once every time.
  - All CIS stalled: the stream is reported lost and set up again.
  - Some CIS stalled: the others play on, with `LeStreamStats::cis_stalled`
    and `status.le_no_audio`.
  - A CIS stalled from the start (within 12 s) has the session set the
    stream up again once.
- **Logs**:
  - every LE CIS Established: "CIS 0x.... parameters: NSE, BN, FT, max PDU,
    ISO interval, transport latency, PHY";
  - every 10 s, "LE stream health": per CIS, SDUs/s, late, completion delay
    p50 / p90, queue peak;
  - at the end, each CIS's counters before "LE Audio: stopped sending: ...".
  - The counters are published about once a second, so the live bit rate is
    what was really sent.

### Underruns and timer resolution

- Underrun -> encoded silence ("LE Audio: no audio for SDU set N ...").
- While sending, the system timer resolution is 1 ms
  (`btstack_sys::HighTimerResolution`, like v1's `timeBeginPeriod(1)`).
  Otherwise BTstack's Windows run loop and its clock move in 15.6 ms steps.

### Sending a broadcast (BIG)

- A broadcast (BIG) is still sent in rounds on `HCI_EVENT_BIS_CAN_SEND_NOW`.
- A send guard keeps the rounds at most queue + 2 intervals ahead.
- A BIS send refused with 0x57 waits in the round. The packet buffer is
  taken, typically for the second BIS of the first round. The send goes again
  with the same SDU and sequence number on `HCI_EVENT_TRANSPORT_PACKET_SENT`.
- On a stop, a round that is only partly sent finishes first
  (`IsoSender::finish_round`, 2 intervals at most, no further round), so every
  BIS ends on the same SDU. LE Terminate BIG follows once the round is out or
  the time has run out.

### UI counters

The UI's ISO counters (`LinkSample.iso`) come from `BtHost::le_stream_stats()`:
sets, silence, underruns, dropped, prefill.

## Emulator (`tools/emu`)

`emu_le_audio_sink.py --port P --capture sink.pklg --layout L` runs
BlueCaster's controller (H4 over TCP) and one or two sinks on a Bumble
`LocalLink`. It prints `READY 127.0.0.1:P sinks=<addr>[,<addr>]`.

| Layout | Sinks |
|--------|-------|
| `stereo` | 1 sink `00:A2:D0:00:00:12`, FL+FR, 2 sink ASEs, 1 or 2 channels per ASE |
| `two-ase` | 1 sink, FL+FR, 2 sink ASEs of 1 channel |
| `earbuds` | 2 sinks (`...:12` FL, `...:13` FR), 1 ASE each |
| `mono` | 1 sink, no location, 1 ASE |

### Options

- `--ascs-release-waits-for-cis`, `--drop-link-after S`, `--privacy`,
  `--no-iso-buffers`
- `--refuse-cis N`: the controller refuses the Nth CIS of LE Create CIS with
  0x1E; the others come up.
- `--cis-up-after S`: with `--refuse-cis`, the others come up only S seconds
  later.
- `--iso-buffers N`: ISO buffers of BlueCaster's controller.
- `--iso-packet-length BYTES`: the ISO packet length that controller reports.
- `--completion-delay-ms MS`: Number Of Completed Packets MS after delivery,
  with the matching FT in LE CIS Established.
- `--withhold-completions N`: the Nth CIS never completes while up.
- `--reject-enable`: every Enable is rejected with 0x0E after the CIG is set.
- `--mic [SINKS]` / `--mic-rates`: a microphone. Source PAC 16 / 32 kHz
  10 ms, a source ASE, and a 1 kHz tone sent from pre-encoded LC3 frames in
  `le_audio/mic_frames.py` once BlueCaster has written Receiver Start Ready.
- Each profile's own options (`--csip-set`, `--vcp`, `--mcp-client`,
  `--ccp`, `--tmap-role`, `--gmap-role`, ...; see each
  `le_audio/<profile>.py`).

### Emulator facts to know

- **Advertising**: legacy, 31 bytes. The name gets whatever space flags +
  ASCS + CAS service data (and a CSIP RSI) leave.
- **ISO data**: `LeEmuController` (`le_audio/controller.py`) carries ISO data
  between the controllers, one SDU per interval per CIS, both ways. P->C uses
  the CIG's P->C interval.
  - A late SDU from the emulated headset's own sender is logged as "late
    microphone SDU" and does not fail a case.
  - An SDU that arrives more than 2 ms after its interval began is logged as
    `late SDU` and fails the case: a real controller's queue would have run
    empty.
  - Stalls in the emulator's own event loop are not counted.
  - The emulator runs asyncio on the performance counter with 1 ms timers.
- **HCI**: every HCI command gets an answer (unknown ones: Unknown HCI
  Command).
- **Bumble**: Bumble's ASCS goes to Streaming right after the CIS is up.
  Pairing is Just Works with an in-memory key store.
- **Keys**: the controller does not check LTKs, so the "device lost its bond"
  path is not covered.
- **Link loss**: when an LE link drops, the CISes are reported down first, as
  real controllers do.
- **Encoding**: the sink writes UTF-8. `run_test.py` sets `PYTHONIOENCODING`
  / `PYTHONUTF8` for it; on Japanese Windows it would otherwise write cp932.

## Running the LE cases

1. Once: `python tools/emu/setup_env.py` (Bumble venv in `tools/emu/.venv`).
2. Build the decoder and the core:

   ```
   pwsh ./build.ps1 -Decoder                       # bluecaster_decode -> build/a2dp_decode/Release
   cargo build --release -p bluecaster-core-exe        # target/release/bluecaster-core.exe
   ```

3. Run the cases:

   ```
   tools\emu\.venv\Scripts\python.exe tools\emu\run_test.py --le-audio
   tools\emu\.venv\Scripts\python.exe tools\emu\run_test.py --le-audio stereo earbuds --base-port 10200 --out $env:TEMP\le
   tools\emu\.venv\Scripts\python.exe tools\emu\run_test.py          # the A2DP codecs: must keep passing
   ```

- `--le-audio` without names runs all 51 cases.
- CI runs them after the A2DP set (`.github/workflows/ci.yml`, emulator job).
- Each case gets its own config folder
  (`BLUECASTER_CONFIG_DIR=<out>/le-<case>/config`), so nothing touches
  `%APPDATA%\BlueCaster`.
- Parallel runs need distinct `--base-port`s. Each case uses its own port,
  counting from there.
- For each case, `<out>/le-<case>/` contains `bluecaster.log`, `sink.log`,
  the captures, and `sent_report.txt` / `received_report.txt` from
  `bluecaster_decode --le-audio`.

### Cases

| File | Cases |
|------|-------|
| `core.py` | `stereo`, `two-ase`, `earbuds`, `mono-16k`, `link-loss`, `release-cis`, `contexts-later`, `afh`, `no-iso-buffers`, `cis-refused`, `cis-refused-late`, `two-cis-refused`, `enable-rejected`, `slow-completions`, `cis-stalled` |
| `privacy.py` | `privacy-rpa` |
| `csip.py` | `csip-set`, `csip-encrypted-sirk`, `csip-missing-member`, `csip-both-named`, `csip-link-loss`, `csip-lock-denied`, `csip-no-lock` |
| `vcp.py` | `vcp-set`, `vcp-remote`, `vcp-change-counter`, `vcp-earbuds`, `vcp-press-during-write`, `vcp-press-before-write` |
| `mcp.py` | `mcp-read`, `mcp-control`, `mcp-unsupported`, `mcp-ccid`, `mcp-long-read`, `mcp-resume` |
| `ccp.py` | `ccp-read`, `ccp-incoming-accept`, `ccp-terminate`, `ccp-invalid` |
| `tmap_gmap.py` | `tmap-role`, `gmap-low-latency`, `gmap-earbuds`, `gmap-off`, `gmap-not-ugt`, `gmap-not-ugt-10ms`, `gmap-media-context` |
| `bas.py` | `bas-level`, `bas-earbuds` |
| `mic.py` | `mic-stereo`, `mic-earbuds`, `mic-mono-16k`. Run with `--headset-mic --mic-output <out>/le-<case>/mic.wav`. Checks the planned microphone preset, Receiver Start / Stop Ready, the headset's SDUs in BlueCaster's capture, mic.wav's frame count and the 1 kHz tone in every 100 ms |

### What each case checks

- BlueCaster exits 0.
- One stream of the expected configuration, on both sides.
- No decoder problems: consecutive SDU sequence numbers, lengths, LC3
  decoding.
- The sinks received every SDU BlueCaster sent.
- Decoded audio is identical on both sides.
- The test tone (1 kHz left, 1.5 kHz right; mono: both) is in every 100 ms of
  every stream, except a short gap at its start and end.
- No `late SDU`.
- No underrun in BlueCaster's "stopped sending" counters (one when the tone
  stops is allowed), and most of the duration sent as audio.
- Each CIS's channel allocation is within the PACS locations of its sink.
- The teardown steps are in the log.
- Then the checks in every `le_audio_tests/<profile>.py`.

`Case` fields: `le_audio_tests/case.py`.

A case runs `bluecaster-core.exe --cli --hci-tcp 127.0.0.1:<port> --le-audio
-d <first sink> --le-device <other sinks> --test-tone --duration N
--hci-capture ...` plus its `bluecaster_args`. `--hci-tcp` implies
`--mcp-dry-run`, so MCP never controls the PC's real players.

### Unit tests

- `cargo test -p le-audio -p lc3-sys -p bt-host -p pipeline -p
  bluecaster-core`: BAP phases, GATT queue and server, ISO rounds, each module
  against a scripted peer, the CLI's parsing.
- btstack-sys's `tests/le_emulator.rs` is ignored by default. It runs against
  a sink specified in `BLUECASTER_EMU_LE=host:port`.

## The profiles

### CSIP (Set Coordinator, `csip.rs`)

- **Set membership**: reads SIRK, size, rank and lock of a CSIS. The SIRK is
  plaintext, or encrypted and decrypted with sdf and the bond's LTK. Devices
  with equal SIRKs form a set.
- **RSIs**: resolves RSIs in scan results (cache of 256).
- **Members without an RSI**: an advertiser without an RSI whose RPA resolves
  to a bonded member of a known set counts as that set's member too.
  WF-1000XM6 advertises no RSI at all: without this, its second earbud waited
  for the stream's rejoin scan, 15-20 s.
- **`prepare_group`**:
  1. waits up to 6 s for the reads;
  2. adds connected members;
  3. scans up to 10 s for the missing ones;
  4. connects them one at a time;
  5. orders the set by rank ("CSIP: streaming to coordinated set N, k of n
     members: ..."; "only k of n" otherwise).
- **Locks**: the members are locked in rank order before the stream. On Lock
  Denied: back-off, 5 attempts, then without the lock. The locks are released
  in reverse order once the stream is running or has stopped (after 50 s at
  the latest).
- Sets of bonded devices persist in `le_audio_csip.txt`.
- The crypto self-check (CSIS appendix A) runs at stack init.

### VCP (Volume Controller, `vcp.rs`)

- Volume State read and notifications.
- Set Absolute Volume / Unmute with the Change Counter (one retry after 0x80).
- One group volume for all connected VCS devices; later members are aligned
  to it.
- Button presses during BlueCaster's own write are applied afterwards.
- 0-127 <-> 0-255 with `vcp_scale`.
- `remote_volume` / `request_volume` feed VolumeSync, so the profile's volume
  sync applies as for A2DP.
- `--le-sim-volume` runs VolumeSync against a simulated Windows volume in the
  CLI.

### MCP (GMCS server, `mcp.rs`, Windows side in `session-host/src/host/media/smtc.rs`)

- GMCS with v1's 11 characteristics, CCID 1.
- The control point goes to the current SMTC session, otherwise to media
  keys.
- With "Control playback with the audio device's buttons" off, the control
  point answers Command Cannot Be Completed.
- `--mcp-dry-run` (always with `--hci-tcp`): a simulated player; commands are
  only logged ("MCP: dry run: PLAY ...").
- With `--session-agent`, the player (Windows' or the simulated one) runs in
  the session agent. The core answers reads from a copy that the agent's
  events update, and sends commands without blocking the BTstack thread.
- Long reads of changing text return 0x80.
- Notifications are truncated to ATT_MTU - 3 at a UTF-8 boundary.

### CCP (GTBS server, `ccp.rs`)

- A spec-correct GTBS (16 characteristics, CCID 2) around
  `ccp_model::CallModel` with the simulation backend. BlueCaster has no
  telephony.
- `--ccp-sim "<t>:<cmd>;..."` runs commands after the first client subscribes
  to Call State. `--ccp-console` reads them from stdin.
- The notification order follows Zephyr's `tbs.c`.
- Call indices restart at 1 with each BTstack session (v1 kept counting).

### TMAP / GMAP (`tmap_gmap.rs`)

- **The PC serves**:
  - TMAS: CG + UMS, the conversational configuration with source ASEs
    alongside CCP's GTBS;
  - GMAS: UGG, features 0x07 (Multiplex, 96 kbps Source, Multisink).
- **The headset's roles** are read and logged ("LE Audio: <addr>: TMAP: UMR,
  GMAP: UGT (UGT features 0x3C: ...)"); also in the diagnostics.
- **Low latency**: the profile's low-latency setting (`le_low_latency` in
  `profiles.json`, on by default; the "LC3 LL" card on the Codecs screen;
  `--le-low-latency` in the CLI). With it and a group of UGTs with the Sink
  feature, `adjust_stream_request` puts `48_3_gr, 48_4_gr, 48_1_gr, 48_2_gr,
  32_1_gr, 32_2_gr` first, with the Game context (Media when Game is not
  available). When a device has no GMAP role (or is not a UGT with the Sink
  feature), the BAP low-latency presets go first instead (`48_6_1, 48_4_1,
  48_2_1, 32_2_1, 24_2_1, 16_2_1`, at most 20 ms on the radio), with the
  Media context. Without the microphone, the 48 kHz presets with 7.5 ms
  frames come first (`48_5_1, 48_3_1, 48_1_1`,
  `presets::short_frames_first`, issue #828). With 7.5 ms frames, audio
  plays about one frame sooner, because the jitter buffer counts in
  frames. RTN stays at BAP's 5. Under LC3 LL, RTN 1 is the only difference
  between a `_gr` preset and its `_1` twin. A sink whose PAC records lack
  7.5 ms frames still gets 48_6_1. If a stream with 7.5 ms frames fails to
  start ("the stream with 7.5 ms frames failed"), BlueCaster restarts the
  stream on a new link and puts 48_6_1 first for the rest of the session
  (`short_frames_refused`). This fallback does not cover a stall after the
  stream starts. Emulator cases: `gmap-not-ugt`, `gmap-not-ugt-10ms`
  (`--reject-7500-enable`).
- **Game context next to the microphone, chosen by hand** (issue #743): in
  developer mode, the LC3 and LC3 LL settings' Developer tab has a media
  preset, a microphone preset and **Game audio with the microphone**.
  With both presets set and the switch on, a stream with the microphone
  asks for the media preset with the Game context and the microphone
  preset with Conversational (`le_stream::manual_game_duplex`, the same as
  the CLI's `--le-preset` with `--le-game-mic`). If a sink lacks Game or
  refuses the combination, the usual configuration follows. Emulator case:
  `mic-manual-game` (CLI). The profile switch `le_call_game` applies
  whenever the profile's two presets are used
  (`le_stream::profile_game_duplex`). LC3 LL keeps the duplex sinks that
  this switch requests (`game_duplex_open`).
- **A profile's presets that fail with the microphone**
  (`le_stream::automatic_call_request`): when the Game attempt and the
  usual configuration both fail with the profile's presets, BlueCaster
  retries once with the automatic presets and the microphone ("trying the
  automatic ones"). Only if that also fails does the stream continue
  without the microphone. An EchoBeatz on an Intel adapter refuses
  48_5_1 + 32_1_1 over 2 CIS (Create CIS 0x0D) and streams
  32_2_2 + 32_2_2.
- **A silent microphone with the Game context**
  (`le_stream::game_mic_silent`): with duplex sinks planned, BlueCaster
  sets the stream up again the usual way, once, if 150 microphone SDUs
  arrive without one decoded frame. A WH-1000XM6 sends every microphone
  SDU with a bad status while its sink ASE has Game. The microphone works
  with Conversational.
- **Game context next to the microphone without low latency** (issue #799):
  single-device Qualcomm headsets play only the left channel when the
  2-channel sink ASE has the Conversational context. With low latency off
  and the microphone on, `adjust_stream_request` asks for `48_5_1, 48_3_1`
  with the Game context next to the 16 kHz microphone (as LC3 LL does)
  when the group is one device with both front locations, Game available,
  and a Qualcomm controller (company 0x001D). The company comes from Read
  Remote Version on the LE link (`LeDevice::remote_company`, "LE Audio:
  device N: remote controller company ..."). A stream that fails this way
  is retried the usual way (`duplex_refused`). In developer mode, the
  Developer tab's **Game audio with the microphone on all chips** drops
  the Qualcomm condition (`bt_host::set_mic_game_any_chip`). The plan
  keeps it only with both channels over one CIS (`DuplexSinks::one_cis`):
  a headset with one channel per ASE needs two CIS next to the microphone
  (Create CIS 0x0D on an Intel adapter) and plays both channels the usual
  way. Airoha headsets differ, so they stay behind the switch: a WH-CH530
  plays stereo this way, a WH-1000XM6's microphone stays silent next to
  the Game context and works with Conversational (PR #809).
- **Config Codec waits for every ASE's new value** (`codec_pending`): a
  server that kept the last stream's configuration has its ASEs Codec
  Configured from the start, with that configuration's preferred latency
  and RTN. The first ASE's notification alone used to move on to Set CIG
  Parameters with the other ASEs' old preferences (15 / 8 ms of a 7.5 ms
  attempt for 10 ms frames: 0x11). A server that sends no new value goes
  on at the step timeout.

### BAS (Battery Service client, `bas.rs`)

- Reads each device's Battery Level and follows its notifications.
- With a set of earbuds, the lowest level is reported (`HostEvent::Battery`,
  "BAS: device N: battery X% (reported Y%)").
- Emulator options: `--bas L[,L2]`, `--bas-change S:L`.

## Broadcast (Auracast source, developer mode)

BlueCaster can also broadcast instead of streaming to a device. Any LE Audio
receiver nearby can pick the broadcast up: earbuds, a speaker, a phone acting
as an assistant.

### Starting a broadcast

- **Window**: Tools > Auracast. It sets the name, password,
  high / medium / standard quality, the channels, the source and the volume.
  IPC: `stream.start_broadcast`, refused with `developer.off` unless developer
  mode is on.
- **CLI**: `--cli --auracast <name> [--auracast-code <code>] [--auracast-mono
  | --auracast-split] [--le-preset 24_2_2]`. This goes through the same
  service path (`state::broadcast_request`, `le_stream::run_broadcast`).
- **Requirements**: LE Audio on (`Settings::le_audio`, off only while
  Windows sharing is set up, else error.le_audio_disabled), and an adapter
  with ISO buffers and the
  Isochronous Broadcaster feature.
- Home does not show a running broadcast. Starting a device's stream replaces
  it.

### Where the broadcast code is

- **`le_audio::broadcast`** (pure):
  - The presets: BAP 1.0.1 Table 6.4, high reliability, written from memory.
    RTN 4; 60 ms for 16 / 24 / 32 kHz, 65 ms for 48 kHz; 10 ms frames; 40 ms
    presentation delay. "high" = 48_4_2, "standard" = 24_2_2.
  - The extended advertising data: Broadcast Audio Announcement 0x1852 with a
    24-bit Broadcast_ID that stays the same for the same PC, name, code and
    layout (a hash of them: receivers and phone assistants find the broadcast
    again after a restart or a change of quality); Public Broadcast Announcement 0x1856 with the
    encrypted / standard / high quality bits; Broadcast Name 0x30.
  - The BASE (0x1851, periodic advertising): one subgroup, LC3, Media. BIS 1
    Front Left and BIS 2 Front Right, or one mono BIS without a location.
  - A `StreamPlan` with one entry per BIS, so the encode thread and the ISO
    sender are the same as for unicast.
- **btstack-sys**: `ENABLE_LE_PERIODIC_ADVERTISING`, `MAX_NR_BIS 2`. The shim
  holds the advertising set, its data and the BIG in static storage
  (`bluecaster_broadcast_advertise`, `bluecaster_big_create`,
  `bluecaster_big_terminate`, `bluecaster_broadcast_advertise_stop`).
- **bt-host `le/broadcast.rs`**: `BtHost::le_start_broadcast` /
  `le_stop_broadcast`.
  - Start: advertising + LE Create BIG -> GAP_SUBEVENT_BIG_CREATED ->
    `IsoSender::start_big`.
  - Stop: the round going on finishes -> LE Terminate BIG ->
    GAP_SUBEVENT_BIG_TERMINATED -> advertising removed ("Auracast: stopped").
  - A BIG the controller ends counts as a lost stream (error.auracast).
- **core `le_stream::run_broadcast`**: no device; capture as for unicast.
  - An adapter that stops working under the broadcast (reset, unplugged,
    sleep: `BtHost::stalled`, a stale stack) ends no BIG that the stack hears
    of, so the session checks for it.
  - With reconnecting on, the state goes to Reconnecting and the broadcast is
    set up again on a new stack: up to 5 attempts, 3 s apart, same name,
    Broadcast_ID and source.
  - Otherwise, or when the adapter does not come back: error.auracast.

### Layouts

The layout (`le_audio::broadcast::BroadcastLayout`) is set by
`--auracast-layout`, the Auracast tab's channel choice, or
`stream.start_broadcast`'s `layout`. Values: stereo, mono, split and
`matrix_<front>_<rear>`. Some of those have older names: quad, front_rear,
pairs, rear_subgroups, subgroups. Split comes first below, then the matrix
layouts built on it.

| Layout | Broadcasts | BIGs |
|--------|------------|------|
| `split` | "<name> L", "<name> R" (one mono BIS each) | 2 |
| `split_located` | As `split`, each BIS located Front Left / Front Right | 2 |
| `quad` | "<name> FL" / "FR" / "RL" / "RR" (one mono BIS each) | 4 |
| `front_rear` | "<name> Front" (stereo) + two mono rear broadcasts | 3 |
| `pairs` | "<name> Front", "<name> Rear" (stereo each) | 2 |
| `rear_subgroups` | Front in stereo + "<name> Rear" with two mono subgroups | 2 |
| `subgroups` | Front and rear each in mono subgroups | 2 |
| `single*` | One broadcast, four BIS | 1 |

#### Split

Split (`--auracast-split`, the Auracast tab's "Left / right separately",
layout `split`) sends left and right as two broadcasts of their own: "<name>
L" and "<name> R". It is for a pair of speakers that each tune to one
broadcast (as FlooGoo's "true wireless stereo" firmware does).

`split_located` (the tab's "Mark left and right" under "Left / right
separately") is the same with BIS 1 of "<name> L" located Front Left and that
of "<name> R" Front Right. A receiver that hears both (lea-receiver, a phone)
then knows the side; a speaker whose sink locations do not include it may
refuse the BIS, which is why it is not the default.

- **Broadcasts**: Broadcast_ID + 1 for R. Each has an advertising set (SID 1 /
  2) and a BIG (handle 0 / 1) of one mono BIS without a location.
- **Code**: `le_audio::broadcast::groups` lists the broadcasts. `group_plan` /
  `group_adv_data` give each its BASE and announcements.
- **Shim**: `BLUECASTER_BROADCASTS` (4) slots; a slot's index is its BIG
  handle.
- **Sending**: bt-host creates every BIG and starts sending once all are up
  (`IsoSender::start_bigs`).
  - One SDU set per interval across the BIGs.
  - Each BIG is asked for BIS can-send-now.
  - The round ends when every BIS got its SDU.
- A BIG that fails or ends takes the others with it.
- **Addresses**: every slot after the first advertises from a static random
  address of its own (derived from the public one). Android lists
  broadcasters by address, and showed two sets from one address as one
  broadcast whose name kept changing.
- **Mono and split exclude each other**: `--auracast-mono` with
  `--auracast-split` is an argument error. `stream.start_broadcast` with both
  `mono` and `split` true is refused as a bad request
  (`stream.bad_channels`).
- **Tried on 2026-11-20**: ASUS BT600 (Realtek, 0B05:1D70) with two JBL GO 4,
  one on L and one on R, at 24_2_2 and 48_4_2.
  - A good stereo image, no audible offset between the two speakers.
  - Now and then a short stutter; on the whole it works fairly well.
  - Open: the cause of the stutters, and how far apart in time the BIGs'
    anchors are on other controllers (each receiver renders relative to its
    own BIG).

#### Quad, front + rear and pairs

- **Quad** (layout `quad`, `matrix_separate_separate`): the four speakers of a
  multichannel source, each a mono broadcast of its own: "<name> FL" / "FR" /
  "RL" / "RR" (BIG 0-3, SID 1-4, all four shim slots).
- **Front + rear** (`front_rear`): the front as one stereo broadcast "<name>
  Front" (two BIS, Front Left / Right) and the rear as two mono ones.
- **Rear channels in the plan**: the plan marks the rear BIS
  `ChannelSource::RearLeft` / `RearRight`. The encoder then takes the source's
  speakers instead of the stereo downmix.
  - `audio_capture::Capture::channel_mask` (the mix format's dwChannelMask)
    goes through `LePipelineConfig::channel_mask`.
  - The interleaved channels are mapped by their mask bits to four lanes:
    front left / right and rear left / right.
  - A matrix layout gets the lanes from the [matrix mixer](#matrix-mixer).
  - `pipeline::le::speaker_matrix` is the fixed mapping of a plan with rear
    channels and no mixer: the centre at -3 dB and the LFE at -6 dB in both
    fronts; back and side in the rear, -3 dB each when a source has both.
  - No mask, or one that does not fit the channel count: the usual mask of
    the count.
  - A source without rear speakers (stereo) plays its front on the rear too.
  - The EQ runs on all four lanes.
- **More than two BIS**: RTN 2 instead of the presets' 4 (`RTN_MANY_BIS`).
  Four BIS at RTN 4 and their advertising hardly fit a 10 ms interval.
- The rear may run at another preset than the front (see [Matrix
  mixer](#matrix-mixer)).
- **Source**: an output device set to 5.1 / 7.1 (e.g. VB-Audio Hi-Fi Cable,
  with its speaker setup in the Windows sound settings). Use it as the default
  output, captured as the system audio (the tab's source), or choose it as the
  virtual / output device.
- **Tried on 2026-11-20 on the ASUS BT600**: quad and front_rear do not start.
  Two BIGs come up, and the third LE Create BIG gets 0x0D (Connection
  Rejected, Limited Resources) from the controller, at 24 and 48 kHz alike.
- **Pairs** (layout `pairs`): "<name> Front" / "<name> Rear", two stereo
  broadcasts, four BIS in two BIGs. Pairs shows whether the limit is two BIGs
  or two BIS. It started at 24 and 48 kHz: the limit is two BIGs.

#### Rear subgroups

- **Rear subgroups** (layout `rear_subgroups`): the front in stereo, and the
  rear as one broadcast "<name> Rear".
  - The rear's BASE has two subgroups of one mono BIS each, labelled by
    Program_Info (0x03) "Rear left" / "Rear right". Multi-language broadcasts
    offer their languages the same way (`base_with`, `group_base_ad`).
  - Three streams in two BIGs. The layout tests whether a receiver lets the
    listener pick the subgroup.
  - On 2026-11-20 (BT600, a phone and JBL GO 4): the broadcast starts and
    Front joins as stereo. The receiver shows "Rear left" or "Rear right"
    seemingly at random, so a subgroup cannot be picked reliably.
- **Subgroups** (layout `subgroups`): puts the front in subgroups too (mono
  BIS, "Front left" / "Front right"). It runs, but the receiver always takes
  the left (first) subgroup.
- Both are left as they are for now: other receivers may let one pick.

#### One BIG of four BIS

Layout `single`, the Auracast tab's "1 BIG, 4 BIS": the matrix mixer's four
outputs in one broadcast. It is for controllers that run few BIGs. The BT600
runs two, and two BIGs drop about a quarter of the SDUs at 48 kHz; one BIG
drops none.

`le_audio::broadcast::SingleMode` marks the BIS for receivers that pick by
location:

| Mode | BIS |
|------|-----|
| `single` | FL FR, and the rear without a location. A speaker set to FL\|FR refuses BL / BR, as the HomeBuddy did |
| `single_located` | FL FR BL BR |
| `single_pairs` | Two subgroups of FL FR ("Front" / "Rear") |
| `single_per_bis` | A subgroup per mono BIS |

On the BT600, four BIS at 48_2_2 dropped about 60 %. At 32_2_2 (the tab's
"Medium (32 kHz)", `quality` "mq") and 24_2_2, none.

The tab's **Quality** list holds the six broadcast settings of BAP Table
6.4 (10 ms frames, high reliability), each with its bitrate per channel.
`quality` (and `rear_quality`) of `stream.start_broadcast` takes the
value in the table.

| Quality | `quality` | Setting | Per channel |
|---------|-----------|---------|-------------|
| Highest (48 kHz) | `48_6` | 48_6_2, 155 octets | 124 kbps |
| High (48 kHz), the default | `hq` | 48_4_2, 120 octets | 96 kbps |
| Lighter (48 kHz) | `48_2` | 48_2_2, 100 octets | 80 kbps |
| Medium (32 kHz) | `mq` | 32_2_2, 80 octets | 64 kbps |
| Standard (24 kHz) | `sq` | 24_2_2, 60 octets | 48 kbps |
| Low (16 kHz) | `16_2` | 16_2_2, 40 octets | 32 kbps |

Many transmitters send 48_2 (160 kbps for stereo). Shorter BIS PDUs leave
more air for retransmissions and for a receiver that syncs two broadcasts
at once.

The tab's **Latency** (`latency` of `stream.start_broadcast`,
`--auracast-latency`; `le_audio::broadcast::BroadcastLatency`) changes the
configuration of every BIG of the broadcast:

| Latency | `latency` | Presentation delay | Max_Transport_Latency | RTN |
|---------|-----------|--------------------|-----------------------|-----|
| Normal, the default | `normal` (or absent) | 40 ms | the setting's (60-65 ms) | 4 (2 with more than two BIS) |
| Low | `low` | 20 ms | 20 ms | at most 2 |
| Lowest | `lowest` | 10 ms | 10 ms | 1 |

The presentation delay goes in the BASE: receivers play that long after the
SDU's reference point. Fewer retransmissions lose more SDUs on a weak link.
A receiver that keeps a buffer of its own may not play sooner.

#### Changing the quality or latency while broadcasting

Quality and latency stay open while a broadcast streams; a change goes out
as `auracast.set_quality` (`quality`, `rear_quality`, `latency` as for
`stream.start_broadcast`; false when none streams, and the tab puts the
choice back). Name, code and layout still need a new broadcast.

- `Service::change_broadcast` sets them in the running LE request and hands
  it to the broadcast loop.
- The loop stops the capture and calls `BtHost::le_reconfigure_broadcast`:
  each BASE is replaced in the periodic advertising
  (`Stack::broadcast_set_pa_data`), the BIGs are terminated and created
  again with the new parameters (as after slow sending), the advertising
  and the periodic train stay. Then the capture starts again into the new
  queue.
- The Broadcast_ID does not change. Receivers synchronized to the periodic
  advertising find the new BIGInfo there instead of looking for the
  broadcast again (a restart left the old PA for about 6 s without BIGInfo,
  then the receiver searched anew: about 10 s of silence).
- The assistant's receivers that lose their BIS are told again
  (`auracast_assist::Resync`).
- A change asked for while the BIGs are set up again after slow sending
  waits until they send.
- A change refused before anything was replaced (the SDUs do not fit the
  adapter's ISO packets) leaves the broadcast as it was; the log says why.
- A BIG that does not come back ends the broadcast (error.auracast).

### Receivers

The Auracast tab's **Receivers** (`stream.start_broadcast`'s `receivers`:
address, name, the channels each plays) make BlueCaster an Auracast assistant
(`core::auracast_assist`).

1. BlueCaster connects to each saved LE Audio device with BASS (0x184F).
2. It waits until all are connected.
3. It tells each the broadcast and its BIS (Add Source, BIS_Sync per
   subgroup).
4. It sends the Broadcast_Code when asked.
5. Once a receiver plays (3 s, or 10 s when it reports other BIS than
   asked), its link is slowed to a 300 ms connection interval with a 20 s
   supervision timeout (`le_set_link_interval`; 5 s lost links while the
   BIGs were set up again), and the log says the interval it got 5 s later.
   An ASUS BT600 sent its BIGs at half the rate for minutes while assistant
   links stayed open at 30-50 ms. The link stays for step 6.
   `BLUECASTER_AURACAST_ASSIST_FAST=1` keeps the interval.
   Some receivers close the slow link themselves (0x13), or it times out:
   a link down at two checks a second apart is connected again (every
   10 s until it is), so that a receiver can still be told after the BIG
   is set up again. One that lost the source is sent Add Source again; one
   that lost the BIS with or without the PA is told again as before.
6. At the stop, it takes the source off again (Modify, Remove: about 2 s at
   the slow interval). A receiver whose link is down is connected again
   after the stop for up to 60 s (the stop does not wait), and the source
   is taken off it then; otherwise it kept waiting for the broadcast. A new
   broadcast started meanwhile ends that: its assistant has the receiver.

"Disconnect once playing" (`leave_receivers`) closes the link instead of
slowing it: the receiver plays on, but is not told when the broadcast ends.

- `auracast.receivers` lists the devices to choose. BASS comes from the GATT
  cache: yes, no or not yet known.
- It also lists what each receiver does: waiting, looking, connecting, ready,
  added, synced, playing, done, not found, no BASS, failed.
- Choices the tab offers per channel layout:
  - stereo: one receiver, or left + right;
  - split: left + right;
  - the matrix and one BIG: 4 mono, 1 stereo + 2 mono, or 2 stereo.
- One receiver per place for now. `receivers` already lets several play the
  same channels.
- Earbuds pick their BIS by their own location and ignore BIS_Sync for the
  rear.
- A coordinated set is told only at its saved address.

### Adapter

The Auracast tab's **Adapter** (`Settings::auracast_adapter_id`, shown once
two adapters have WinUSB) is the adapter broadcasts go on. Developer mode
off: not used.

Why a separate choice: adapters differ here.

- Some cannot broadcast: on the Intel AX211 the broadcast setup timed out.
- Some only broadcast, with no classic Bluetooth, but run more BIGs than the
  others: an nRF5340 DK runs four, the ASUS BT600 two.
- So the adapter for everything else and the one for Auracast are chosen
  apart.

Empty, **Use the current adapter**: the adapter everything else uses.

How switching works:

- A process holds one BTstack, so the two adapters never run at once.
- `run_broadcast` holds `Inner::broadcast_wanted` while it runs.
  `adapter::adapter_for` then names the Auracast adapter.
- `ensure_host` restarts the stack when the running one was started for
  another adapter (`Inner::host_adapter`): on the Auracast adapter for a
  broadcast, back on `Settings::adapter_id` for the next scan or connection.
- When a broadcast on its own adapter ends, BlueCaster shuts that stack down,
  which frees the Auracast adapter.
- A broadcast does not start while the Auracast adapter is missing
  (`Inner::auracast_adapter_missing`): the first other adapter found might
  not support broadcasting.
- A broadcast set up again after its adapter stopped working waits until
  that adapter is back (`Inner::wanted_adapter_present`). It opens the same
  adapter, even when none is chosen (`Inner::broadcast_adapter`): a stack
  started in the meantime would open the first other adapter found.
- The list names each adapter with its MAC address, as two can share a name
  ("Bluetooth Controller").

### BTstack 1.8.1 pitfalls

- `HCI_EVENT_BIS_CAN_SEND_NOW` is emitted only 4 bytes long, so the BIS
  handle it should carry is cut off. The sender maps the BIS by its index.
- LE Create BIG takes the Broadcast_Code in BTstack's `K` format (reversed on
  the wire). A code is the UTF-8 string with its first character in the first
  HCI octet, zero padded (as Android and Bumble send it). So
  `Stack::big_create` passes it to BTstack reversed.

### Broadcast in the emulator

`emu_le_audio_sink.py --layout auracast [--broadcast-code CODE]`:

- `le_audio/broadcast.py`: BIG source and synchronized receiver in the
  emulated controllers.
- `le_audio/broadcast_sink.py`: a Bumble host as the broadcast sink. It parses
  the announcements and the BASE with Bumble's own code.

Checked by hand on 2026-11-05:

- open: all SDUs on both BIS, no late SDU;
- encrypted with the right code (synced) and a wrong one (MIC failure, no
  audio);
- mono 24_2_2.

`run_test.py --auracast` runs the cases in `le_audio_tests/auracast.py`:

- Cases: stereo, mono, encrypted, split, the matrix layouts, and a rear at
  its own rate (`--auracast-rear-preset`).
- Each broadcast gets its own sink (`--layout auracast --follow <suffix>
  ...`).
- The cases check BlueCaster's log and the sinks' log: names, Broadcast_IDs,
  BASE, the requested BIGs, and the SDUs of every BIS (count, length,
  sequence, left differs from right).
- Not done yet: `bluecaster_decode` support for BIS (the decoder change in
  `tools/a2dp_decode` is unfinished), so the cases do not decode the audio.

`--layout auracast-split` starts two sinks, one following "<name> L" and one
"<name> R" (for `--auracast-split`). Checked by hand on 2026-11-21:

- Both BIGs up; each sink got every SDU of its BIS.
- A refused LE Create BIG for either broadcast ends the other and removes
  both advertising sets.
- After a stop, both sinks have received the same number of SDUs. Before the
  stop let the last round finish, R ended one SDU short in 3 of 3 runs.

Real hardware: not tried.

### Matrix mixer

A broadcast's outputs (FL FR RL RR) come from the source's speakers (FL FR FC
LFE BL BR SL SR, by the capture's dwChannelMask). The chain:

1. a 4×8 matrix (`pipeline::mix`);
2. the EQ;
3. a per-output delay (0–500 ms, linear interpolation, so 0.01 ms steps
   work) and polarity.

Gains:

- **Automatic**: fronts as they are; centre (-3 dB) and LFE (-6 dB) into both
  fronts; back/side into the rear, or folded into the fronts at -3 dB when
  the layout has no rear. Optional row normalisation.
- **By hand**: every gain.

Settings:

- The settings and named presets live in `auracast_mix.json`
  (`matrix_mix.rs`, `Target::Auracast`).
- The encode thread reads a versioned `MixHandle`, so changes from the
  Auracast tab (`auracast.mix_set`) are heard from the next block while
  broadcasting.
- Only the matrix layout uses it (`matrix_<front>_<rear>`, each pair stereo /
  separate / subgroups / off; `BroadcastLayout::Matrix`). Stereo, mono and
  split keep the fixed downmix. Unicast streams have the [TWS
  mixer](#tws-matrix-mixer).
- The BT600 runs two BIGs at most, which the Auracast tab warns about.
  Stereo and subgroups take one BIG, separate two.

#### Rear at another rate

- The rear may run at another rate than the front (`rear_quality`,
  `BroadcastConfig::rear_preset`, same 10 ms frames).
- Its BIS carry their own `CisPlan::preset`. Each BIG and BASE is made from
  its group's (`group_plan`).
- All broadcasts share one presentation delay.
- The encode thread works at the top rate (`StreamPlan::top_sampling_hz`).
- A 24 kHz channel next to 48 kHz ones goes through a 63-tap windowed-sinc
  decimator. The 48 kHz channels go through the same 31-sample (0.65 ms)
  delay, so front and rear stay in step.

#### Switching the source

- The source switches while broadcasting (`auracast.set_source`).
- `Service::change_source` hands it to the broadcast loop, which stops the
  capture and starts the new one into the same queue.
- The BIGs stay; silence goes out for the moment in between.
- The sources (`state::broadcast_source`):
  - the test tone;
  - the system audio;
  - the loopback of an output device (`output` with its endpoint id,
    `SourceRequest::OutputDevice` without the default output switch);
  - a recording device (`input`, `SourceRequest::InputDevice`,
    `audio_capture::Source::CaptureDevice`): WASAPI capture of a capture
    endpoint, not loopback. `audio.input_devices` lists them.
- A recording device's capture does not mute the output.

#### Broadcast volume

The receivers of a broadcast have no volume of ours, so the broadcast has a
level of its own (`core::broadcast_volume`, 0..127, kept between
broadcasts).

- The encode thread multiplies the audio by its gain (`pipeline::gain`, the
  level's share squared, ramped over 5 ms) before resampling.
- It is the stream's volume while the broadcast runs, so the volume slider,
  `stream.set_volume` and `stream.volume_step` move it.
- **Follow Windows** (`auracast.set_follow_volume`, `stream.start_broadcast`'s
  `follow_volume`; `auracast.follow_volume` reads it): the level and the
  Windows volume of the device the audio comes from act as one
  (`broadcast_volume::Follow`, ticked by the broadcast loop).
  - The broadcast takes the Windows volume first.
  - The volume keys then move the broadcast, and the slider moves Windows'.
  - A muted device silences the broadcast. With mute_output on, Windows' mute
    key does.
  - Not for the test tone or a recording device, whose recording level is in
    the audio already.

## LE Audio off

While Windows sharing is set up there is no LE Audio. LE itself stays up, to
hold the LE keys of classic devices (issue #86).

- **LE keys.** The service always sets `HostConfig.le_keys`.
  - LE is not hidden, and BTstack runs its normal HCI init for a dual-mode
    controller, as with LE Audio on.
  - `Stack::le_init` then sets up the bonds file and SM. The LE core, its
    modules and the GATT server do not exist.
  - A classic pairing also yields the device's LE keys
    (`btstack-sys/src/ctkd.rs`), just as Windows and Linux get them from
    headphones without LE Audio.
  - Forgetting the device deletes them (`BtHost::forget_link_key`).
  - Emulator: no case covers this mode (it needs Windows sharing). `ctkd`
    and `ctkd-developer-off` cover the keys with LE Audio on.
- **LE hidden.** A BtHost with neither `le_keys` nor `le_audio` (tests,
  tools) keeps LE hidden, the default for every run.
  - `btstack-sys/src/transport.rs` clears LE Supported (Controller) in Read
    Local Supported Features, and the LE command bits BTstack looks up in Read
    Local Supported Commands. BTstack then skips all LE setup.
  - BTstack still sends LE Set Scan Parameters, whose flag cannot be cleared
    from outside. The transport answers such LE commands with Unknown HCI
    Command, so they never reach the controller.
- **Toggling the setting** takes effect when BTstack starts.
  - An idle stack is stopped immediately.
  - While streaming or scanning, the change waits for the next scan or
    connection (`Service::le_audio_deferred()`). The UI shows v1's note from
    `settings.set`'s `le_audio_deferred`.
- **The device scan** (`Service::scan_devices`) runs the LE scan alongside
  the classic inquiry from the start (scan window 30 ms of every 60 ms).
  - LE Audio entries appear as they are found, even when the scan is stopped
    once the classic entry appears, and in the first-run setup's long scan.
  - A scan that nobody stops scans LE for at least 5 s
    (`status.le_scanning` while only the LE part runs).
  - Chained extended advertising data is joined before it is parsed.
  - The log has one `LE scan: ...` summary line per scan.
  - The log also has an INFO line for each advertiser without an LE Audio
    service that has the address or name of a classic device from the scan or
    `devices.txt`. Earbuds whose LE Audio is off still advertise over LE for
    their app.
  - Emulator scan case: `le-audio` (`run_test.py --scan le-audio`).
- **Devices and profiles.** A dual-mode device has two entries (classic and
  LE Audio, same address) in the core. An LE scan never marks a classic
  entry.
  - The UI shows the two entries as one (issue #86, `ui-model/src/profile.rs`
    `listed_devices`). With the setting on, the LE Audio entry represents
    both.
  - Add / Rename / Forget act on both, and Add makes both profiles.
  - A scan that finds the other entry of a saved device saves that entry too
    (`service.rs` `save_twins`).
  - Turning the setting on or off while a device streams restarts the stack
    and starts the device's profile of the other kind (`state.rs`
    `le_switched_profile`). An LE profile is made from the classic one when
    missing.
  - CTKD runs whenever SM is up, not only in developer mode, so a classic
    pairing always yields the LE keys.
- **Link key from an LE pairing.** Conversely, an LE pairing (the LE Audio
  entry) yields the link key (issue #86).
  - SM offers LinkKey and CT2.
  - SM derives the BR/EDR link key (h6, or h7 with CT2 on both sides) only
    when the device's Pairing Response carries LinkKey in both key
    distributions, so the device derives the same key.
  - `ctkd.rs` (`bluecaster_rs_ctkd_from_le`) keeps the key in
    `link_keys.txt` under a public identity address only (type 7 or 8). It
    replaces an older key, since the device replaced it too.
  - An authenticated older key is dropped instead of being replaced by an
    unauthenticated one (BLURtooth).
  - Developer mode's Pairing keys then shows the key for the LE Audio entry.
  - Forgetting the LE Audio entry deletes the key, unless the classic entry is
    still saved.
  - The log has one `LE pairing: BR/EDR link key ...` line per bonding,
    without an address.
  - Emulator cases: `run_test.py --le-pairing` (one dual-mode sink, LE then
    classic runs; the sink authenticates only with the key it derived).
- **Conversational contexts.** With the microphone, the sink ASEs name the
  source contexts alone (Conversational), not Media | Conversational: EarFun
  earbuds answered that Enable with Rejected Metadata. A conversational start
  that fails is retried once without the microphone.
- **Device files.** LE Audio entries are saved in `le_audio_devices.txt`, so
  that `devices.txt` stays readable by older versions. `addr|name|le` lines
  of earlier prototypes are still read and moved.
- **With the setting off**, the UI does not list LE Audio entries, and an LE
  Audio profile fails with `error.le_audio_disabled`.
- `profiles.json` has `le_audio` only for LE Audio profiles.

## Pitfalls

- Touch BTstack only from the BTstack thread and never block it. Do blocking
  waits only on the worker.
- All CIS of a CIG are created at once, and a CIG cannot get new CIS later.
  To change the CIS set, stop the stream and start it again.
- BTstack never removes a CIG whose CIS were never established:
  `gap_cig_remove` "succeeds" without sending LE Remove CIG. btstack-sys has 4
  CIG slots, freed when LE Remove CIG is sent, after a failed CIG_CREATED or
  at power off.
- `gap_cig_remove` inside `GAP_SUBEVENT_CIS_CREATED` is lost: `hci.c` sets the
  CIG's state right after emitting the event. `bap.rs` defers the removal
  until the event has been handled (`UnicastTimer::Remove`), and drops a CIS
  that comes up while the stream is stopping.
- Only one LE connection can be set up at a time: connect set members one
  after another.
- LE ACL buffers can be small (27 bytes in the emulator), so GATT writes are
  fragmented. BTstack negotiates the ATT MTU before the first query.
- Connect with the address type the advertisement showed.
- The device / CIS handles in captures differ between BlueCaster's controller
  and the sink's. `bluecaster_decode --le-audio` maps them by CIG / CIS id.

## Known limitations

- **Headset microphone** (source ASEs):
  - verified only against the emulator, which writes it to a WAV file
    (rendering to a real cable is not exercised there);
  - one mono source direction per device;
  - the source preset is fixed by the plan, with no renegotiation when the
    headset changes its available contexts;
  - the mix of two earbuds' microphones aligns them by arrival, not by time
    stamp.
- **Broadcast** works only as a source (developer mode, see above). BASS only
  as the assistant of its own broadcast. No CAP procedures beyond what BAP
  needs.
- **Timing**: SDUs without time stamps; no LE Read ISO TX Sync; a simple
  jitter buffer (the prefill only grows).
  - Without time stamps, the controller puts an SDU in the next event of its
    CIS. So a CIS whose first SDUs (or those after an underrun) just missed
    their event plays a frame behind the others.
  - The sound of a set then moves to the other side (seen with WF-1000XM6 at
    a buffer margin of 0-1).
  - `iso_send.rs` realigns such a CIS (details below).
  - Developer > Stream > LE Audio stream's "Realign a CIS that plays a frame behind" turns the
    realignment off (`bt_host::set_realign_off`), at once.
- **Capture**: LE Audio does not support application capture. It does
  support system loopback, virtual devices and the test tone.
- **Not verified** with real LE Audio headphones or a real controller's CIS
  scheduling. Extended scanning only through BTstack's fallback to legacy
  scanning in the emulator. The aarch64 build of the LE code has not been
  checked.

<details markdown="1">
<summary>How a CIS that plays a frame behind is realigned</summary>

- `iso_send.rs` compares the CIS's low (10th percentile) completion delays
  every 500 ms by default, with at least 25 completions per CIS. Turning
  off **Resync earbuds faster** in Developer > Stream > LE Audio stream changes this to 2 s
  and 50 completions for all devices. Switching during playback starts a
  fresh window and resets both confirmation counts. The standing queue
  check still runs every 2 s.
- Retransmissions (FT 2 on 48_6_2) can move the median by up to an
  interval, so the median only corroborates the low percentile.
- In line, a CIS completes later than another by the difference of their
  places in the CIG event (`CIG_Sync_Delay - CIS_Sync_Delay` of LE CIS
  Established). So each delay is taken from its place first.
- Measured with WF-1000XM6 on a BT600: places 0 and 3.1 ms. The CIS that
  comes first, a frame behind, completes only 7 ms after the other one.
- A start or an underrun arms the check. The first window after one is left
  out.
- A CIS later than in line by 80 % of a frame or more, in three windows in a
  row, gets one SDU left out for every frame confirmed in all three windows,
  3 at most. With fast realignment, the adjusted median must also lag by
  at least half a frame in the same direction.
- After a correction, three consecutive windows with less than half a
  frame of adjusted skew or completions reported together arm the check
  again. In fast mode the adjusted median must also be within half a
  frame unless the controller reports the completions together. This lets
  the sender correct recurring skew without repeatedly skipping SDUs for
  a persistent difference in completion times. If all three windows showed
  more frames than one correction leaves out, the same CIS can be corrected
  again after three windows confirm a remaining offset within that
  difference. If the queue grew during the correction, three fresh
  windows can also confirm a larger lag on the same CIS. In each window
  both the adjusted 10th percentile and the median must exceed the
  previously confirmed lag by at least 80 % of a frame. The sender
  skips only as many frames as both measurements support across all
  three windows, up to the same limit of 3.
- Completions less than 20 % of a frame apart are left alone whatever the
  places say, for a controller that reports all CIS together.
- A window with late or failed SDUs breaks the run of confirmations.
  When trimming a standing queue, start at the newest queue head so a
  slower CIS still sends the frames already sent to the other earbud.
- With automatic reconnection enabled, a multi-CIS stream can recover
  from heavy loss even when both controller queues report similar delays.
  The sender reports once a second. After three reports in a row in which
  at least 25% of the outgoing SDUs were dropped or failed (reports of at
  least 50 sets), two clean reports of at least 50 sets each trigger a
  joint restart of the audio streams on the existing links.
- Full queues can hide a difference in audio position. After three trims
  and at least 50 dropped or failed SDUs in the episode, the sender also
  checks the latest completed audio sequence on each of two CIS. If the
  same side trails by at least three frames in three consecutive clean,
  saturated 2 s windows, it requests a joint restart before another trim.
  Missing completions break the count.
- A partial correction can leave one queue full and the other shorter.
  After at least 50 losses since the last confirmed in-line period,
  three clean alignment windows can request a restart if the same CIS
  still trails by three or more rounded frames on both the adjusted
  low percentile and median, and no follow-up skip is warranted.
  All restart paths require
  automatic reconnection, can interrupt playback briefly and run at
  most once a minute. A CIS that gets no audio through after such a
  restart is set up once more, as after a start.

</details>

## TODO (before LE Audio can leave "experimental")

Collected from the v1 profile branches (2026-10-16) and the v2 port
(2026-10-18). So far, everything has been verified only against the Bumble
emulator.

### Verification

- [ ] Real hardware: a Bluetooth 5.2+ adapter with ISO channels in WinUSB
  mode (the HCI ISO path over the bulk endpoints has never run on real
  hardware), an LE Audio headset and a pair of LE Audio earbuds.
- [ ] The UI with real devices: the LE Audio settings; LE devices and set
  members in the scan list; streaming an LE Audio profile; classic A2DP while
  the LE setting is on; toggling the setting while streaming; a dual-mode
  headset's two entries.
- [ ] MCP commands to real Windows players (SMTC and the media-key fallback);
  only reading SMTC was tried.
- [ ] Values written from memory because the specs could not be fetched:
  - TBS: Bearer Technology 0x04, Signal Strength 255, ATT error 0x80 for a
    long read that changed, ATT 0x0D for a wrong length; the notification
    order follows Zephyr's `tbs.c`;
  - MCS: ATT error 0x80 for a long read that changed;
  - CSIS error codes (0x80-0x84);
  - GMAP: Table 3.16 preset values, UGG / UGT feature bits, Table 3.18 `_gs`
    presets (60 ms presentation delay).
- [ ] Service Changed after a database change and the Database Hash were
  only exercised for the hash itself (`mcp-read`). A client bonded with an
  older database has no emulator case.
- [ ] Untested paths: a device that lost its bond, extended advertising
  scanning, rotating RSIs, CSIS included by CAS, RPAs on real devices
  (emulated: `privacy-rpa`).
- [ ] Emulator: late SDUs are measured against each SDU interval, with the
  emulator's own stalls excluded. Watch whether `late SDU` still fails
  occasionally on a loaded machine. With the 1 ms timer resolution, it did not
  appear on an idle one.
- [ ] The aarch64 build (`cargo check --target aarch64-pc-windows-msvc`).

### Missing features

- [ ] Source ASEs (microphone): real headsets; the render to a real virtual
  cable over hours (the drift control against a headset's clock); GMAP `_gs`
  values checked against the spec; CCP calls with the microphone (the
  conversational stream does not follow CCP's call state yet).
- [ ] Broadcast: emulator cases in `run_test.py`, BIS in `bluecaster_decode`,
  real hardware; TMAP BMS / GMAP BGS roles.
- [ ] CSIP: SIRK / size / rank change notifications, OOB-only SIRK. After a
  link loss, the CLI reconnects only the address it was given. The 10 s member
  search time is fixed.
- [ ] VCP: "remember volume" per device, Mute and relative opcodes, mute
  mirrored to Windows, Volume Flags.
- [ ] MCP: fast forward / rewind and seeking state, artist in the track
  title.
- [ ] CCP: a real call source (softphone integration via
  `ccp_model::Backend`), Join, TBS instances besides GTBS, signal strength
  reports.
- [ ] TMAP / GMAP roles in the UI's device list (the diagnostics show them).
  TMAP low-latency 48_x_1 presets are only used with `--le-preset`.
- [ ] Core: SDU time stamps / LE Read ISO TX Sync, a better jitter buffer,
  application capture mode.
