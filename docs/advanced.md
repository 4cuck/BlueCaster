---
title: Advanced and Developer Mode
layout: default
nav_order: 3.3
---

# Advanced and Developer Mode
{: .no_toc }

Tools for testing devices, tuning the link and checking what BlueCaster sends. Most users never need them.

- Most of these tools need **Settings > Advanced > Developer mode**.
- The others are expert tools: the command line, HCI captures and the peer receiver test.

## Table of contents
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Developer Mode {#developer-mode}

**Settings > Advanced > Developer mode** takes effect without a restart. Developer mode adds:

- the [Developer](#developer) and **Tools** screens
- the SBC **Frame setup** in the codec settings (see [Codec options](#developer-codec-options))
- more details in the log
- the **Microphone earbud** setting for LE Audio earbuds (see [Microphone earbud](#mic-earbud))

The following also need their own switch:

- the **Opus (PipeWire)** codec: **Opus (PipeWire) codec** on **Developer > Stream > Codec settings**
- the **Services** tag on **Audio Devices** and its pairing keys: **Show services** and **Show pairing keys** on **Developer > Debug** (see [Services and Pairing Keys](#shared-pairing))
- **Read chip info** on **Adapters**: **Chip tools and unsupported adapters** on **Tools > Choose tools** (see [Chip](#developer-chip))

## Developer {#developer}

The **Developer** screen is for testing devices and troubleshooting. Some of its settings work only with certain devices. The screen has five tabs: **Features**, **Stream**, **Adapters**, **Logging** and **Debug**.

In developer mode, the menu also shows the **Tools** screen. Choose the tools it offers under **Tools > Choose tools**.

### Features {#developer-app-settings}

The **Features** tab groups its switches under **Audio**, **Display** and **Updates**. A feature that is off is hidden and not used.

| Setting | What it does | Default |
|:--------|:-------------|:--------|
| **Use the Volume Mixer** | Turns on the **Volume Mixer** screen, the flyout's app list and the output mute (see [Volume Mixer and output mute](#volume-mixer)). Not recommended: VB-CABLE is a better way to keep the PC silent | Off |
| **Show every audio device in the source lists** | **Output Source** and **Input Source** on **Audio Devices** offer every device, including unsuitable ones (see [Every audio device in the source lists](#every-audio-device)) | Off |
| **Hide the virtual audio device warning** | Removes the warning about a missing VB-Audio cable (see [Virtual cables](usage#virtual-cables)) | Off |
| **Include Alphas in Update Checks** | Also offers alpha releases: builds between betas, for example with new chip support, released more often and tested less | On in alpha builds |

The tab also has **Crossfeed** (see [Crossfeed](#crossfeed)) and **Show battery level on the tray icon** (see [Tray and Flyout](usage#tray)).

### Codec settings {#developer-codec-settings}

On the **Stream** tab, under **Codec settings**:

- **Opus (PipeWire) codec**: adds the **Opus (PipeWire)** card to **Codecs** (see [Opus (PipeWire)](#opus-pipewire)).
- Switches for finding out why a device stays silent: RTP marker bit, AAC configuration and encoder options.
- Each saved device's **Max media packet size** (see [Max Media Packet Size](#max-packet)).
- **Use each codec's settings when the codec is auto-selected**: with Auto-select on, a codec card's **…** opens without turning Auto-select off. The codec Auto picks then connects with those settings instead of Auto's.
- **Match the sample rate and bit depth to the PC's output**: a sample rate or bit depth set to Auto follows the format of the output device in Windows' sound settings, instead of 48 kHz.
  - Of the rates the device lists for the codec, BlueCaster takes the PC's own rate, else the nearest of the same family (multiples of 44.1 or 48 kHz), else the nearest higher rate.
  - A 16-bit output streams 16-bit.
- **Ignore the device's peak bit rate**: every codec runs at the bit rate of the chosen quality, even when the device lists a lower maximum (the bit rate of LHDC V5, AAC or Opus 05, or the SBC bitpool).
  - The **Codecs** screen then offers every quality and bitpool.
  - A device may drop out or go silent above its maximum.
- **Faster ABR with higher bit rates**: with ABR on, LHDC V5 climbs above 400 kbps, up to 1000 kbps or the device's maximum.
  - Above 400 kbps, LHDC V5 steps down one level at a time when the connection struggles.
  - LDAC raises quality one step per second, instead of every 2 to 6 seconds.
  - On a weak connection, expect more dropouts.
- **Suspend A2DP after silence** (seconds, empty or 0 = off). When Windows reports silence for this long, BlueCaster pauses sending to the headphones but keeps capturing. Sending resumes as soon as audio plays again. A call restarts the countdown. The setting takes effect on the next stream and works only with a Windows loopback source. It is skipped while **More headphones** has headphones added. If the headphones refuse to resume, for example while a phone is playing to them, BlueCaster retries twice. After that, the stream stays paused and BlueCaster tries again 5 seconds later if audio is playing. A slow restart can drop audio, because the capture buffer is limited.
- **Send queue limit** (see [Send queue limit](#send-queue-limit)).
- **Encode at send time**: while the link stalls, audio waits unencoded, instead of as already-encoded packets.
  - With ABR on (SBC, SBC XQ, LDAC, LHDC V5 and aptX Adaptive), the audio is then sent at the bit rate ABR has lowered to in the meantime, not the one in use when the stall began.
  - The stall itself is not shorter: nothing is sent until the radio resumes. Only the catch-up afterwards takes less data.
  - Audio that waits longer than the send queue limit is dropped either way. Diagnostics counts the waiting audio in the send queue wait.

On **Codecs**, the settings for AAC, LHDC V5, Opus and Opus (PipeWire) include **Encoder bit rate (kbit/s)** on the **Developer** tab:

- The encoder uses this bit rate instead of the one from the chosen quality. Leave the field empty to use the quality's bit rate again.
- LHDC V5 accepts any bit rate from 64 to 1000 kbit/s, not only the steps Android uses. A bit rate between two steps can fit two frames into each packet instead of one, so the headphones receive half as many packets.
- The device's limits and the media packet size still apply. The log shows the bit rate in use. For LHDC V5, the log also shows the frames per packet.
- Setting a bit rate turns off ABR for LHDC V5.
- Some headphones go silent at bit rates that Android never uses.

All of these are off by default and take effect when the next stream starts. While any switch is on, a banner says so. **Turn all off** resets them.

### Vendors {#developer-vendors}

On the **Stream** tab, **Vendors** sets whether BlueCaster uses earbuds' own protocols: Huawei for LDAC and low latency, OPPO for Hi-Res, vivo for LE Audio, AirPods and many other earbuds for battery, noise control, equalizer and multipoint (see [Codecs](usage#codecs)).

- Each vendor has **Vendor protocol**:
  - **Auto** (the default): earbuds that report that vendor as their maker, whatever their name
  - **Always**: any device
  - **Never**
- OPPO also has **Ask for Hi-Res on every connection (reconnects each time)**.
- vivo also has **Check for LE Audio on every connection**.
- Sony: when you choose LDAC, BlueCaster turns on the headphones' sound quality mode. This hasn't been tried with real headphones yet, so it works only in developer mode.
- Nothing and CMF: when you choose LDAC or LHDC V5, BlueCaster switches the earbuds' hi-res codec setting to that codec. This hasn't been tried with real earbuds yet, so it works only in developer mode.
- Soundcore: when you choose LDAC, BlueCaster turns on the earbuds' LDAC setting. This hasn't been tried with real earbuds yet, so it works only in developer mode.
- EarFun: when you choose LDAC or an aptX codec, BlueCaster changes the earbuds' codec setting to match. For earbuds that don't report EarFun as their maker, choose **Always**. This hasn't been tried with real earbuds yet, so it works only in developer mode.
- Technics, Edifier, Audio-Technica, UGREEN and Cambridge Audio: when you choose LDAC, BlueCaster turns on the headphones' LDAC setting. Only some Audio-Technica models support this. This hasn't been tried with real headphones yet, so it works only in developer mode.
- FiiO receivers (BTR series): when you choose LDAC, aptX, aptX HD or AAC and the receiver doesn't offer it, BlueCaster adds that codec to the receiver's codec list. This is needed because FiiO Control turns off every codec that isn't ticked in the app. BlueCaster never turns a codec off. If the codec still doesn't appear, BlueCaster restores the earlier codec list. BlueCaster changes only the models it knows. This hasn't been tried with real receivers yet, so it works only in developer mode.
- SoundPEATS, QCY and Moondrop: when you choose LDAC, BlueCaster turns on the earbuds' LDAC setting. BlueCaster can't recognize these earbuds by their maker, so **Auto** never changes them. Choose **Always** for the maker instead. BlueCaster then changes only earbuds that respond the way that maker's earbuds do. SoundPEATS earbuds are left alone while multipoint is on. For QCY, turn on LE Audio or hearing aids, because BlueCaster finds QCY earbuds over Bluetooth LE. This hasn't been tried with real earbuds yet, so it works only in developer mode.
- SoundPEATS, EarFun, UGREEN, 1MORE, Moondrop, Technics, Shokz, Baseus and Haylou: with **Auto**, BlueCaster can recognize these earbuds for noise control by how they respond. If noise control doesn't appear, choose **Always** for the maker, then reconnect the earbuds.
- If you choose **Always** for several makers, BlueCaster tries each maker in turn for noise control, starting with the maker that the earbuds report.
- Changes take effect when the next stream starts. While any setting is changed, a banner says so, and **Turn all off** resets them.
- These settings are not used while developer mode is off.

### Adapters {#developer-adapters}

- **Blend mode for avoiding Wi-Fi channels** (see [Blend](#afh-blend)).
- **Use firmware from the adapter's driver for Realtek chips other than RTL8761B**.
- **Show devices that are not Bluetooth adapters**: for an adapter that is missing from the **Adapters** list.
- **MediaTek LE Audio**: experiments for MediaTek adapters.

### Logging {#developer-logging}

- How long log files are kept (default 7 days).
- The daily size limit (default 100 MB).
- Verbose logging that stays on: no 24-hour or 1-hour limit, and active from the moment the core starts.
- The stream health line, every 10 seconds.
- **Log the first packets**: writes the size, timestamp and first bytes of each packet to the log.
- **Add marker**: writes a numbered line to the log, so you can find that moment later.

Turning developer mode off restores the defaults.

### Peer Receiver Test {#developer-receiver}

To use this tool, turn on **Peer Receiver Test** under **Tools > Choose tools**. The tool streams to the measuring receiver on another PC, and compares what was sent with what arrived (see [Peer Receiver Test](#receiver)).

### A2DP sink {#developer-sink}

Plays a phone or another PC through this PC, as a Bluetooth speaker does (see [A2DP Sink](#a2dp-sink)).

### More headphones {#developer-more-headphones}

Plays the stream on more headphones at the same time (see [More Headphones](#more-headphones)).

### PC audio link {#developer-pc-link}

Plays other PCs' audio on this PC's headphones over your home network. The PCs pair once with a code (see [PC Audio Link](#pc-audio-link)).

### Bit rate test {#developer-rate-test}

Tries the stream at several bit rates and counts the dropped packets at each (see [Bit Rate Test](#rate-test)).

### TWS {#developer-tws}

To use this tool, turn on **TWS** under **Tools > Choose tools**. It contains the **TWS matrix mixer** and **Earbud shift**.

**Earbud shift** re-centres the sound on true wireless earbuds whose left and right sides play out of step over LE Audio.

- Works during LE Audio playback (not Auracast).
- Drag the slider towards the side you want the sound to move to. The buttons change the shift by 0.1 ms or one codec frame. The earbuds' offset is often a whole number of frames.
- Turn on **Mono** to play the same sound on both sides. This makes the centre easier to find.
- The shift applies to the current stream only and resets to 0 when the stream is set up again, because the offset usually changes. **Mono** stays on until the next connection.
- Changing the shift may cause a click.
- Turning off **TWS** or developer mode resets the shift and turns off **Mono**.

If a shift centres the sound, please report it on GitHub with your earbuds, adapter, codec and the number of frames. These reports help us build automatic correction.

### Chip {#developer-chip}

- To use this tool, turn on **Chip tools and unsupported adapters** under **Tools > Choose tools**.
- Runs a chip script on an adapter with WinUSB: requests to the chip, typed in or loaded from a file.
- The tool is for anyone adding support for a chip (see [Adding Chip Support](chip-support#chip-scripts)).
- Lines that may change the chip run only after you click **Run them**.
- Bluetooth stops for this, and restarts the next time it is needed.

With the same switch on, **Adapters** also has:

- **Read chip info**, on an adapter with WinUSB: saves the chip's answers to a few read commands to `logs\probe\`, for anyone adding support for the chip. Bluetooth stops for this, and restarts the next time it is needed. **Report on GitHub** then opens an issue with this information filled in.
- WinUSB for an adapter BlueCaster cannot use (see [Adapters BlueCaster cannot use](usage#unsupported-adapters)).

### Debug {#developer-debug}

Experiments, all off by default.

- **Show services** (see [Services and Pairing Keys](#shared-pairing)).

Under **Pairing keys and Windows**:

- **Show pairing keys** (see [Pairing keys](#pairing-keys)).
- **Also copy the LE keys to Windows when restoring the original driver**: on **Restore original driver**, writes BlueCaster's LE keys (Long Term Key, EDIV, Rand, key size, Identity Resolving Key) to Windows.
  - Only for devices whose LE keys Windows already keeps for that adapter.
  - Windows' old keys are saved in `pairing\replaced_windows_keys.json`, readable only by your Windows user.
- **Compare with Windows** (administrator permission): for one adapter, counts the devices whose link keys and LE keys match in BlueCaster and Windows, differ, or exist on only one side.
  - The result shows and logs only numbers, never an address or a key, so it is safe to share.
  - The result also lists the names, types and sizes of the values Windows keeps for the adapter and its LE devices, never their data.

## Codec Options {#developer-codec-options}

### SBC frame setup {#sbc-frame-setup}

**Frame setup**, in the settings of SBC and SBC XQ, needs developer mode.

- Sets the blocks, subbands, bit allocation and, for SBC, the channel mode.
- Auto keeps 16 blocks, 8 subbands, Loudness and Joint stereo.
- If the device does not accept a value, BlueCaster uses Auto for it when connecting.
- On one Sony device a user tested, 12 blocks garble the sound and may cause a disconnect. The encoder's output decodes correctly, and the other block counts play fine.
- Your choices stay saved, but are not used while developer mode is off.

### aptX Adaptive: Source-timed {#aptx-adaptive-source-timed}

The **Source-timed** switch is in the settings of aptX Adaptive and aptX Adaptive LL. It does not need developer mode.

- It is for headphones that stay silent with aptX Adaptive, such as the Bose QC Ultra Headphones.
- BlueCaster marks each packet with the time to play it, taken from the Bluetooth adapter's clock.
- The adapter must be able to report that clock. If it cannot, the stream does not start and the log says why.

### Opus (PipeWire) {#opus-pipewire}

- The **Opus (PipeWire)** card is PipeWire's Opus 05 codec, for PipeWire sinks. The card appears only with **Developer > Stream > Codec settings > Opus (PipeWire) codec** on.
- BlueCaster uses Opus 05 only when you choose it, wherever its card is. With that switch off, Opus 05 is not used even when chosen.

#### Opus 05 details {#opus-05}

Opus 05 is PipeWire's own A2DP Opus vendor codec (vendor ID 0x000005F1, codec 0x1005; PipeWire `opus_05`). Only PipeWire implements it, so the receiver has to be a PC running PipeWire as an A2DP sink.

- BlueCaster sends stereo music only (no 5.1 / 7.1, no return channel).
- 48 kHz, 10 ms frames (20 ms if the sink supports only that).
- The same libopus encoder and bit rates as Opus, capped at the sink's limit.
- Auto never picks it. Choose it on **Codecs** (with the **Opus (PipeWire) codec** switch on) or with `-c opus05`.
- Opus 05 passes the end-to-end test against a virtual sink that offers PipeWire's capabilities, but has not been tried with a real PipeWire receiver.

| Ubuntu | PipeWire | Decodes |
|:--|:--|:--|
| 24.04 LTS | 1.0.5 | Opus 05 only |
| 25.10 | 1.4.7 | Opus 05 and Android's Opus |
| 26.04 LTS | 1.6.2 | Opus 05 and Android's Opus |

As an A2DP sink, PipeWire has decoded Opus 05 since 0.3.57 and Android's Opus (`opus_g`) since 1.2.0. Neither codec has been tested with BlueCaster yet.

### SSC {#ssc}

- The **SSC** card is Samsung's codec for Galaxy Buds. SSC stands for Samsung Scalable Codec; Samsung calls the 24-bit modes Samsung Seamless Codec.
- BlueCaster uses SSC only when you choose it, wherever its card is.
- SSC plays on Galaxy Buds 2 (see [Verified Hardware](hardware#headphones)). Other Galaxy Buds models have not been tested yet.

| Sample rate | Bit depth | Bit rate | With ABR |
|:--|:--|:--|:--|
| 44.1 kHz | 16 bit | 192 kbps | down to 128, then 88 kbps |
| 48 kHz | 16 or 24 bit | 192 kbps | down to 128, then 88 kbps |
| 96 kHz | 24 bit | 584 kbps | down to 291, then 152 kbps |

- On **Auto**, SSC runs at 48 kHz, and at 24 bit if the earbuds list that mode.
- At 44.1 and 48 kHz, SSC runs at 128 kbps if the earbuds do not list 192 kbps.
- **ABR** lowers the bit rate when the link is congested and raises it again once the link recovers. Galaxy phones do the same.
- On the command line, use `-c ssc`. Add `--rate 96000` for 96 kHz.
- 192 kbps is the highest bit rate at 44.1 and 48 kHz. Only the 96 kHz mode goes higher, and only earbuds that list that mode get it.
- Galaxy Buds 2 list 44.1 and 48 kHz in 16 bit and 48 kHz in 24 bit, but no 96 kHz mode. SSC therefore runs at 48 kHz, 24 bit and 192 kbps on these earbuds.
- BlueCaster is not affiliated with Samsung, and Samsung has not certified BlueCaster's SSC support.

### OPPO Hi-Res {#oppo-hi-res-again}

**Ask for Hi-Res again**, in LHDC V5's settings, forgets what the device listed and that BlueCaster already asked. The next connection then asks again (see [OPPO Hi-Res](usage#oppo-hi-res)).

## Audio Device Options {#developer-audio-options}

### Crossfeed {#crossfeed}

With **Developer > Features > Crossfeed** on, each device on **Audio Devices** has a **Crossfeed** setting below **Equalizer**. This makes headphones sound more like speakers: below the preset's frequency, each ear also hears a little of the other channel.

- The presets come from bs2b: **Default** (700 Hz, 4.5 dB), **Chu Moy** (700 Hz, 6 dB) and **Jan Meier** (650 Hz, 9.5 dB).
- **Very strong** (1000 Hz, 2 dB) and **Strong** (700 Hz, 3 dB) mix in more of the other channel than any bs2b preset.
- The flyout has a **Crossfeed** switch for the device in use. Turning it off keeps the preset.
- Crossfeed only affects stereo streams. Changes apply immediately, even during playback.

### Microphone earbud {#mic-earbud}

In developer mode, LE Audio earbuds have a **Microphone earbud** setting on **Audio Devices**, under **Microphone adjustments**: **Auto**, **Left** or **Right**.

- **Left** or **Right** uses that earbud's microphone. If that earbud has no microphone or is not connected, BlueCaster uses the other one.
- Changing this setting sets up the stream again.
- This has not been tested on real earbuds yet. Outside developer mode, BlueCaster always uses **Auto**.

### Windows default devices {#developer-default-devices}

On **Audio Devices**, developer mode shows two switches that are always on outside developer mode:

- **Set as Windows default output while connected**, with a virtual device or a sound device (see [Windows default output while connected](usage#default-output-while-connected)). Windows has no public API for changing the default device. BlueCaster uses the undocumented IPolicyConfig interface, as other audio switching tools do (Windows 10 and 11).
- **Set as Windows default input while connected**, under **Input Source**: makes the cable's recording side (*CABLE Output*) the Windows default microphone while the device is connected.

The microphone's **On** mode keeps the microphone open. An app that records an output device (OBS's audio output capture, for example) can then pick up the microphone there. **Auto** cannot tell who is listening to a sound card. Without developer mode, a device set to **On** behaves like **Auto**.

### Every audio device in the source lists {#every-audio-device}

With **Developer > Features > Show every audio device in the source lists** on, the **Output Source** and **Input Source** lists offer every device:

- Outputs without a recording side (speakers etc.) appear under **Monitoring**, since they only play the microphone.
- VB-CABLE's 16-channel cable appears as *CABLE Output · CABLE In 16ch*: the recording side it shares, then its own name.
- The Output Source's cable appears greyed out, with *(used as Output Source)* after its name.

### Volume Mixer and output mute {#volume-mixer}

With **Developer > Features > Use the Volume Mixer** on, BlueCaster can mute the PC's output and set each app's volume.

- **Mute Windows default output while connected** (on the **Volume Mixer** screen; off by default) mutes that device while streaming, and unmutes it when streaming stops.
  - The mute applies to every capture source except the test tone.
  - The mute does not affect what BlueCaster captures.
- Windows' mute key then mutes the headphones instead: BlueCaster sends silence. Press the key again to resume. The device stays muted.
- The volume keys, which also unmute in Windows, keep the device muted and the headphones playing.
- With an LE Audio device, the mute key only keeps the device muted.
- A device you muted yourself stays muted.
- With developer mode off, the mute is never applied, whatever this setting says.
- The **Volume Mixer** screen and the flyout set each app's volume, with or without the mute. They keep working while the output is muted, when the Windows mixer may cut the sound.
- If the Windows default output is a virtual device, muting it can silence the stream too. Turn the mute off in that case.

{: .warning }
If BlueCaster exits unexpectedly, the device stays muted. Unmute it in Windows.

## Max Media Packet Size (per Device) {#max-packet}

**Max media packet size** sets the upper limit for the audio data in each Bluetooth packet, from 679 to 1679 bytes. Audio devices that need a different value can each have their own.

- Set it on **Developer > Stream > Codec settings**, one field per saved device, or with `--max-packet <bytes>` in CLI mode.
- The audio device's own limit (MTU) always applies too, and BlueCaster uses the smaller of the two.
- Changes take effect from the next connection.
- The value stays saved, but is not used while developer mode is off. The default applies instead.

**1005 (default) is recommended.**

- 1005 fits one Bluetooth baseband packet (3-DH5).
- Larger values save only 1-2% overhead, and each lost packet then loses more audio.
- 679 fits one 2-DH5 packet, and is the minimum LDAC accepts.

## Send Queue Limit {#send-queue-limit}

**Developer > Stream > Codec settings > Send queue limit** sets how long a media packet may wait in the send queue before it is dropped: 50 to 2000 ms (empty = 100 ms).

- The limit adds no delay itself, and on a good link no packet comes close to it. The limit does not reduce the delay on a good link (see [Latency](usage#latency)).
- The limit matters only when the radio stalls. A shorter limit then trades a gap in the sound for less delay afterwards.

## Stale Audio and Stream Restarts {#stale-audio}

- The adapter drops a media packet it could not deliver within 100 ms. Only the audio is dropped: control messages, AVRCP and calls always arrive. An adapter without this feature keeps every packet.
- The environment variable `BLUECASTER_MEDIA_FLUSH_MS` sets a different limit, up to 1279 ms. `0` turns dropping off, and the send queue limit goes back to 350 ms (100 ms with LHDC V5 low latency).
- If 40% or more of the audio is lost within 10 s, the stream restarts automatically once the link has been loss-free for 5 s. This happens at most once every 30 s. `BLUECASTER_RESYNC_LOSS_PCT` sets a different threshold, and `0` turns the restart off.
- **Packets dropped** in **Diagnostics > Link Quality** includes the packets the adapter dropped.

## Verifying the Media Stream (bluecaster_decode) {#verify-stream}

Most headphones cannot show which codec is in use. An HCI capture lets you check what BlueCaster actually sent.

### Recording a capture {#hci-capture}

- **Diagnostics > Start HCI Capture** / **Stop HCI Capture** records an HCI packet log: `hci_<date>_<time>.pklg`, at the top of the settings folder.
- The log holds the codec negotiation and every media packet sent.
- In CLI mode, `--hci-capture <file.pklg>` records the whole run.
- A capture is masked by default. It holds no audio, Bluetooth addresses, device names, pairing keys, or keyboard and mouse input. Packet sizes and timing are kept.
- **Save Diagnostic Bundle** includes masked captures.
- To keep the audio for `bluecaster_decode`, turn on **Developer > Logging > Keep audio in HCI captures** before you start the capture. In CLI mode, add `--hci-capture-keep audio`.
- **Keep addresses, keys and input in HCI captures** also keeps device names. A capture recorded with either switch on is left out of the diagnostic bundle.
- You can start a capture before connecting or while already streaming.
- If you start it during a connection, BlueCaster first writes the connection setup packets it remembered (L2CAP channel setup and AVDTP signaling, including the codec negotiation). The file can then still be analysed.
- Diagnostics shows the file path while it records and after it stops.

{: .warning }
At LDAC 990 kbps, a capture grows by roughly 0.5 GB per hour. Capture only as long as you need.

### Checking a capture {#check-capture}

Open the capture in Wireshark, or check it with the `bluecaster_decode` developer tool (built from source, see [Building](building)):

```
bluecaster_decode "%APPDATA%\BlueCaster\hci_20260925_120000.pklg" -o C:\temp\check
```

The tool follows the AVDTP signaling (SET_CONFIGURATION / RECONFIGURE, and whether the headphones accepted it). It extracts the media packets BlueCaster sent and checks them against the negotiated configuration:

| Codec | What is checked | Output |
|:------|:----------------|:-------|
| SBC, SBC XQ, FastStream, AAC, aptX, aptX HD, aptX LL, Opus, Opus 05, SSC | Full decode with the reference decoders; frame parameters vs configuration; media payload header frame count | `<prefix>.<n>.<codec>.wav` to listen to |
| LDAC | Frame headers only (sync word, sampling rate, channel mode, frame length), frame count, bitrate. No open-source LDAC decoder exists | Report only |
| LHDC V5 | Frame headers only (media payload header frame count, sequence numbers), bitrate. No open-source decoder exists | Report only |
| aptX Adaptive | Its own RTP header (sample count timestamp, latency mode) and the codec packet header only. No open-source decoder exists | Report only |

- `bluecaster_decode --le-audio` does the same for an LE Audio capture (LC3 over CIS).
- For every stream, the tool also reports RTP sequence gaps, how fast the RTP timestamp advances, the bitrate, and how many ACL packets the Bluetooth controller reported as completed.
- The last line is `RESULT: OK` or `RESULT: PROBLEMS FOUND` (exit code 0 or 1).

{: .note }
This shows what BlueCaster sent, and that it is valid for the negotiated codec. Since a sink can only decode the codec that was negotiated, correct audio from the headphones together with a clean report is strong evidence that the codec is really in use.

## Radio Tab and Blend {#radio-and-blend}

### The Radio tab {#radio-tab}

**Diagnostics > Radio** draws the channel map the adapter reports for the link (Read AFH Channel Map). You can see where the link meets interference, even on a PC without Wi-Fi.

- Red channels are those the adapter's own AFH left out.
- When most of a Wi-Fi channel's width is red, the tab names that channel.
- Channels BlueCaster asked the adapter to avoid (Auto or Manual, see [Avoiding Wi-Fi channels](usage#avoid-wifi)) are outlined.

In developer mode, **Scan** asks Windows for a fresh Wi-Fi scan, and draws each 2.4 GHz network over the band, higher the stronger it is.

- On Windows 11 24H2 and later, the list counts as location data. Windows may ask for location access, and with **Let desktop apps access your location** off, Windows returns no list.
- The scan does not change AFH: Auto still avoids only the PC's own channel (see [Avoiding Wi-Fi channels](usage#avoid-wifi) for why).

In developer mode, the device card also shows **Reported maker**: the maker that the headphones report. This is often the maker of their Bluetooth chip rather than the brand. The log records it on every connection. Include it when you report a problem, so BlueCaster can learn to recognize more headphones.

### Blend {#afh-blend}

With **Developer > Adapters > Blend mode for avoiding Wi-Fi channels** on, **Avoid Wi-Fi channels** also offers **Blend**, with **Mild**, **Medium** or **Strong**. Blend avoids what Auto avoids, plus Bluetooth channels where two signals point to interference:

- Wi-Fi networks heard within 11 MHz, counted from -90 dBm, in full at -50 dBm.
- How often the adapter itself left the channel out of its recent channel maps.

| Setting | Channels that always stay in use (of 79) |
|:--------|:-----------------------------------------|
| **Mild** | 56 |
| **Medium** | 48 |
| **Strong** | 40 |

- The stricter the setting, the more readily a channel is avoided, and the fewer channels always stay in use.
- At Mild or Medium, a loud network alone is not enough if the adapter keeps using the channel without trouble.
- While Blend is active, BlueCaster scans for Wi-Fi every 2 minutes. The scan needs location access, just as **Scan** does. Without it, the adapter's map alone decides.
- With the switch or developer mode off, Blend runs as Auto.
- In `settings.json` and with `--afh`, the values are `blend-mild`, `blend-medium` and `blend-strong`.

{: .warning }
Blend has not been measured on real adapters yet, and may make the link worse than Auto. Compare it with the [peer receiver test](#receiver) before keeping it.

## Peer Receiver Test (tools/linux_sink) {#receiver}

The link quality view shows what BlueCaster sends. To see what actually arrives, run `tools/linux_sink/bluecaster_sink.py` on a second PC running Linux.

- The receiver drives that PC's ordinary Bluetooth adapter directly (the built-in one is fine; Bumble over the HCI user channel).
- It acts as an A2DP sink for every codec, including LDAC.
- It measures every media packet that arrives, and serves the statistics over the network.

### From the command line {#receiver-cli}

1. Copy the `tools/linux_sink` folder to the Linux PC. The folder alone is enough.
2. On the Linux PC, run:

   ```bash
   sh setup.sh      # once: decoder libraries, Python environment (Ubuntu / Debian, Python 3.11+)
   sudo sh run.sh   # start the receiver (root: it takes the Bluetooth adapter)
   ```

3. On the Windows PC, quit BlueCaster (tray > **Exit**) and run:

   ```bash
   bluecaster-core.exe --cli --remote-sink auto -c ldac --test-tone
   ```

- `--remote-sink auto` finds the receiver on the local network, and streams to its Bluetooth adapter unless `-d` names another device.
- `--remote-sink <host[:port]>` names the receiver instead of searching for it.
- Without `--test-tone`, the test sends the system audio.
- The receiver's statistics are printed every 5 seconds and at the end:
  - bitrate
  - lost and late packets (RTP sequence numbers)
  - jitter and gaps
  - dropouts and skips of a modelled playout buffer
  - stream / decode errors
  - the RSSI at the receiver, relative to its golden receive range: 0 = fine, negative = too weak

### From the window {#receiver-window}

You do not need to quit anything first: the window uses the running BlueCaster.

1. Open **Tools > Choose tools** and turn on **Peer Receiver Test**, then open **Tools > Peer Receiver Test**.
2. Leave **Receiver** empty to find the receiver on the local network, or enter its address. **Connect** connects to its statistics.
3. Choose the codec, its settings and the source (**Test tone** or **System audio**). If needed, set the L2CAP MTU and playout buffer the receiver offers.
4. Click **Start**. The test checks each step, and shows what this PC sent next to what the receiver counted.

### Reading the results {#receiver-results}

- Both sides count a stream's packets from its first packet, so the packets sent and received can be compared: the counts should match.
- Bluetooth retransmits lost radio packets inside the controllers. The adapter drops audio it could not deliver within 100 ms (see [Stale Audio and Stream Restarts](#stale-audio)).
- A poor radio link therefore shows up as gaps, jitter and dropouts at the receiver, and as packets dropped on the sending side.
- Neither side sees how often the controllers retransmit.
- The adapter's failed contacts count only packets it gave up on. They normally stay at 0, since BlueCaster does not give up on packets.

Notes:

- While the tool runs, the receiver's adapter is not available to that PC's own Bluetooth stack.
- Discovery uses a UDP broadcast on port 51201, so both PCs must be on the same network segment. Otherwise, enter the address.
- See `tools/linux_sink/README.md` for all options and the statistics protocol.

## A2DP Sink {#a2dp-sink}

A phone or another PC streams to BlueCaster, and the audio plays on a Windows output.

- Open **Tools > Choose tools** and turn on **A2DP sink**. Then turn on **Receive audio** in **Tools > A2DP sink**.
- For 3 minutes, other devices find the PC as an audio receiver. Pair and connect from the phone. A device that paired before can connect later while the tool is on.
- Choose the output in the tool. The default output is used otherwise.
- The phone's volume sets the playback volume (AVRCP absolute volume).
- The codecs: SBC (with SBC XQ), AAC, aptX, aptX HD, aptX LL, FastStream, Opus, Opus 05 and SSC. BlueCaster has no decoder for LDAC, LHDC V5 or aptX Adaptive, so it doesn't offer them.
- **Allowed codecs** sets which codecs the phone can choose. Change them while **Receive audio** is off. SBC is always allowed. Google's Opus is off by default: a Pixel switched between Opus and aptX HD each time playback started, and no sound played.
- A stream to headphones keeps running while the tool receives. Both share one adapter's airtime: with a high bit rate codec on both, either stream may stutter. A lower quality for the headphones helps, or a [second adapter](#a2dp-sink-second-adapter).
- Turning the tool off disconnects the device and makes the PC undiscoverable again. Restarting BlueCaster or Bluetooth turns it off too.
- The phone's clock never runs exactly at the PC's. BlueCaster plays a little faster or slower to keep the buffer level, without dropping or repeating samples. **Clock correction** shows by how much, in ppm.
- The tool shows the codec, bit rate, volume, buffer, and counts of lost packets, underruns (audio that came too late) and decoder errors.
- While the tool is on, **Diagnostics > Receiving** charts these over the last minute, so you can see crackle and drift as they happen. The page also charts the phone's link: signal (RSSI), channel hopping (AFH) and how much radio time the received stream uses. Radio time is estimated from the packets that arrive, so it leaves out resent packets.
- **Diagnostics > Radio** also shows the phone's link in its own **Receiving** card. When the tool uses the headphones' adapter, **Total incl. receiving** adds up the radio time of both streams. Above about 80 %, either stream may stutter.

From the command line: `bluecaster-core.exe --cli --a2dp-sink`, optionally with `--sink-output <file>.wav` or beside a stream (`-d <address>`). `--sink-codecs sbc,aac,aptxhd,opus` sets the allowed codecs.

{: .warning }
While the tool is on, any nearby device can pair with the PC without a confirmation. Turn it off when you're done.

### Sending the received audio on {#a2dp-sink-relay}

The received audio can be the source of a stream, so a phone plays through BlueCaster to headphones or to an Auracast broadcast. This works for a phone without LE Audio too.

- On **Audio Devices**, choose **Received over Bluetooth** as the device's source. For a broadcast, choose it as the source on the **Auracast** tab.
- The audio goes to the stream directly, not through a Windows device. While a stream uses it, the PC's output doesn't play it.
- The stream sends silence while nothing is received, and keeps running.
- When the phone's sample rate differs from the stream's, BlueCaster converts it. BlueCaster also follows the phone's clock, so the buffer stays at about 80 ms.
- The audio is decoded and encoded again. The delay adds up: the phone's link, the 80 ms buffer, then the headphones' or the broadcast's own delay.
- Outside developer mode, a device with this source sends what Windows plays instead.
- This works with the tool on a [second adapter](#a2dp-sink-second-adapter) too. Receiving and sending then each have a radio of their own.

From the command line: add `-m bluetooth` to `--a2dp-sink -d <address>` or to `--a2dp-sink --auracast <name>`.

### On a second adapter {#a2dp-sink-second-adapter}

Receiving on a second USB adapter gives receiving and the stream to headphones a radio each. The second adapter must use WinUSB.

- Choose the adapter under **Adapter for receiving**. **Same as for headphones** is the default. The list cannot be changed while only one adapter is on WinUSB.
- **Adapter for headphones** shows the adapter the headphones use.
- The second adapter runs in a process of its own while the tool is on. BlueCaster's own Bluetooth stays off that adapter until the tool is turned off.
- A phone pairs with the second adapter separately. These pairings are kept in `sink-adapter\pairing\`, apart from your headphones' pairings.
- Turning the tool off or exiting BlueCaster ends that process. If the process stops unexpectedly, the tool turns off and the headphones keep playing.
- **Diagnostics > Receiving** shows the second adapter's link and radio time. That radio time does not count toward the headphones' adapter.
- Two adapters next to each other still share the 2.4 GHz band. A USB extension cable helps to put some distance between them.
- This hasn't been tested with two real adapters yet.

From the command line: add `--sink-adapter <instance ID>` to `--a2dp-sink`. The instance ID is the one `-u` takes.
## More Headphones {#more-headphones}

Windows audio plays on up to 3 more headphones at once, alongside the stream's own headphones (A2DP only).

- Open **Tools > Choose tools** and turn on **More headphones**. Then choose **Add** next to the saved headphones you want in **Tools > More headphones**.
- Added headphones connect whenever a stream is running. They reconnect automatically after being turned off or going out of range. **Remove** disconnects them.
- **Codec.** Added headphones each use their own codec. On **Auto**, BlueCaster picks a codec with a moderate bit rate so that all streams fit on one adapter: the stream's codec if it's AAC, aptX Adaptive, aptX or SBC and the headphones support it, otherwise the first codec on that list that they support. AAC runs at 192 kbps, SBC at bitpool 35, and aptX Adaptive starts at its middle bit rate with ABR. Auto never picks aptX HD, LDAC, LHDC V5, SBC XQ or Opus for added headphones. The **Codec** list shows what Auto picked. You can choose any codec the headphones support, and BlueCaster uses it unchanged. Changing the codec reconnects the headphones.
- If headphones on Auto keep dropping audio (at least 2% of packets for 15 seconds), BlueCaster reconnects them once at a lower bit rate: AAC at 128 kbps or SBC at bitpool 29. They keep that bit rate until the stream ends or you choose another codec.
- Added headphones use the stream's sample rate if their codec supports it, up to 48 kHz on Auto. Otherwise, BlueCaster resamples the audio.
- Added headphones each have their own send queue, ABR and stale-audio drops (see [Stale Audio](#stale-audio)). The stream's own settings (EQ, crossfeed, Swap L/R, volume sync) apply only to the stream's headphones. Headphones you add keep their own volume.
- **Alignment.** Headphones play each packet a short time after it arrives, and many report this delay (**Device delay** on Diagnostics). BlueCaster sends audio later to headphones with a shorter delay, so all of them play together if their reports are accurate. The tool shows this extra delay as **Sync delay**. If some headphones report the wrong delay, use **Offset** to make them play earlier or later.
- If added headphones have a longer delay than the stream's own headphones, BlueCaster delays the stream's headphones to match, so their audio pauses once.
- **Airtime.** One adapter carries every stream. Classic Bluetooth carries about 1 to 1.4 Mbit/s of audio on a good link, and less with interference. Three or four streams of 200 to 380 kbps should fit. High-bit-rate codecs (LDAC, LHDC V5, aptX HD) on two or more headphones may not. A stream that can't keep up drops old audio. If its codec supports ABR, ABR lowers the bit rate. Added headphones always have ABR on. Adding headphones doesn't change the stream's own codec. If that codec uses a high bit rate, choose a lower bit rate on the stream's codec card.
- Headphones with different codecs may still play slightly apart, even with accurate delay reports. Using the same codec on all of them usually keeps them in closest sync.
- The A2DP sink tool can run at the same time: a phone that connects to the PC goes to the sink tool, and headphones that BlueCaster connects go to the streams.
- Doesn't work with LE Audio streams. Headset mode (the voice link) pauses the added headphones along with the stream.

From the command line: `bluecaster-core.exe --cli -d <address> --also <address>[,<address>]`, with `--also-at`, `--also-for`, `--also-offset`, `--also-codec` and `--also-codec-at` (see `--help`).

## PC Audio Link {#pc-audio-link}

Hear other PCs on the headphones connected to this PC. Each PC sends what it plays over your home network. Apps on those PCs can also use the headphones' microphone. Up to 4 PCs can send to one PC.

Pair the PCs once with a code, as you would a Bluetooth device:

1. On every PC, turn on **Settings > Advanced > Developer mode**. Then open **Tools > Choose tools** and turn on **PC audio link**.
2. On the PC with the headphones, choose **Play other PCs' audio** in **Tools > PC audio link**. When Windows asks, allow BlueCaster through Windows Firewall.
3. On that PC, select **Allow a new PC** under **Paired PCs**. A 6-digit code appears and stays valid for 2 minutes.
4. On the sending PC, choose **Send this PC's audio**, then select **Search** under **Receiving PCs on the network**.
5. Select **Pair** next to the receiving PC, enter the code, and select **Pair** again. The tool shows **Connected to the receiving PC** once the audio is flowing.

More about pairing:

- Pairing closes after 3 wrong codes or 2 minutes. Select **Allow a new PC** again to get a new code.
- The code appears only in the window where you selected **Allow a new PC**. If you closed that window, select **Get a new code**. The old code then stops working.
- Both PCs remember the pairing. **Remove** under **Paired PCs** forgets a PC only on the PC where you select it. To unpair two PCs completely, select **Remove** on both.
- A PC paired with several receiving PCs sends to the one chosen under **Send to**.
- The audio between paired PCs is encrypted. A PC that isn't paired can't send audio or hear the microphone.
- While a PC is set to **Play other PCs' audio**, other PCs on the local network can see its PC name when they search.

Some networks block searches between PCs. If the receiving PC doesn't appear in the list, enter its IP address or PC name under **Receiving PC's address**, then select **Search** again. The sending PC then always connects to that address.

All PCs use port 51210 unless you change **Port**. Use the same port on every PC.

**Playback.**

- On the receiving PC, the other PCs' audio plays on the Windows default output and mixes with that PC's own sound. With the usual Output Source, the headphones play both.
- To send one PC's audio straight to the headphones, choose **Received from another PC** as the device's Output Source on **Audio Devices**. Then only the first PC to send audio plays.
- The sending PC keeps playing through its own speakers, unless its default output is muted or is a virtual device.
- The audio arrives about 50 to 100 ms later than the sending PC's own sound.
- Surround sound is mixed down to stereo on the sending PC.
- The sending PC shows where it found the receiving PC, and the packets sent and lost. The receiving PC lists each sending PC with its packet counts and whether that PC is playing.

**Microphone.** Apps on the sending PC can use the headphones' microphone, for example for a call:

- On the sending PC, turn on **Use the headphones' microphone on this PC**.
- Under **Microphone for apps**, choose a virtual cable. The list uses the same cable names as your apps. In the app, choose the same cable as the microphone.
- If you choose a virtual cable, the sending PC uses the microphone only while an app on that PC records from the cable. With **Default output**, the sending PC uses the microphone as long as **Use the headphones' microphone on this PC** is on.
- The sending PC shows whether the microphone audio is arriving. The receiving PC marks each PC that uses the microphone.
- With the headphones' microphone set to **Auto** on the receiving PC's **Audio Devices**, the headphones switch to call quality while a sending PC uses the microphone. Music sounds worse until the sending PC stops using the microphone.
- The receiving PC's microphone adjustments (gain, noise suppression) don't apply to the audio sent to other PCs.

## Bit Rate Test {#rate-test}

Finds the highest bit rate that your adapter and headphones carry without drops. Start streaming first. Then open **Tools > Choose tools**, turn on **Bit rate test**, and choose **Start** in **Tools > Bit rate test**.

- **Steps**: the bit rates to try, in kbps. Leave the field empty to use the suggested steps. For frame-based codecs, they sit on both sides of each point where the number of frames per packet changes for the stream's packet size.
- **Time per step**: how long each step plays. The first 5 seconds after each change count as **Startup**, apart from the steady playback after them.
- **Long run of the best two**: the two steps with the fewest drops play again for this long.

What each codec steps:

| Codec | Steps |
|---|---|
| LHDC V5, AAC, Opus, Opus 05 | The encoder's bit rate, as the bit rate field in a codec's developer settings sets it |
| LDAC | Its quality modes: 330, 660 and 990 kbps |
| SBC, SBC XQ | The bitpool, within the range the headphones accepted |
| aptX, aptX HD, aptX LL, aptX Adaptive, FastStream, SSC | Nothing: their bit rate can't be set |

Each step changes only the encoder. The connection stays up and the sound continues, with a short gap at each change. Adaptive bit rate is off during the test. When the test ends, stops, or the stream ends, the stream's own settings come back. The test saves nothing.

The drops are BlueCaster's own counters: packets dropped from the send queue, packets the adapter dropped undelivered, and send errors. They don't measure what reached your ears. **Copy results** copies the table as text for an issue report; the log has the same table.

From the command line, `--rate-test <step>[:<long>[:<steps>]]` runs the test 2 seconds into the stream, for example `--rate-test 20:180:400,530,540`.

## Services and Pairing Keys {#shared-pairing}

With **Developer > Debug > Show services** on, a saved device has a **Services** tag on **Audio Devices**.

- For an LE Audio entry, the tag lists the GATT services the device had at its last connection, with no keys.
- For a classic device, the tag opens the pairing keys (with **Show pairing keys** on) and the services list.

### Pairing keys {#pairing-keys}

With **Developer > Debug > Show pairing keys** on, **Pairing keys** comes first, collapsed until you click it. It is a **Name** / **Value** table like the services:

| Name | Value |
|:-----|:------|
| **Link Key** | The link key BlueCaster keeps for the device, and its type |
| **Long Term Key (LTK)** | The device's LE key, with its size (e.g. *Key Size 16*) |
| **Identity Resolving Key (IRK)** | The device's other LE key |

Where the LE keys come from:

- The LE keys come from the link key. BlueCaster asks the device for them right after pairing, or at the next connection if it was paired earlier (once per device each time Bluetooth starts).
- Both sides derive the Long Term Key from the link key (cross-transport key derivation), and the device sends its Identity Resolving Key.
- Only devices that support this provide the LE keys, and only on a connection BlueCaster leads (usually one it opened). LE Audio does not need to be on.
- A key BlueCaster does not have shows **Not available**, never a made-up value.
- If the LE keys are missing, a line below the keys explains why: not requested yet (BlueCaster asks only on a connection it opens), or the device's answer (cannot provide them, refused, no answer).

Copying keys:

- Keys are shown in the byte order Bluetooth sends them (least significant byte first).
- Windows does not store a key's type, so a key imported from Windows gets type 4.
- The copy button beside a key copies it. For example, you can give another system on the same PC the same pairing with the same adapter.

{: .warning }
Anyone with these keys can impersonate the device. Do not share them.

### Services {#services}

- Below the keys (or alone, with **Show pairing keys** off), the tag lists the services the device offers, as a **Name** / **GUID** table.
- **Name** is the Bluetooth name, else the device's own, else a known vendor's name such as Qualcomm GAIA or Google Fast Pair. **Unknown service** appears if there is none.
- BlueCaster requests the list while the device is connected. Otherwise, the tag shows the list from the device's last connection.

## aptX Adaptive Encoder {#aptx-adaptive-encoder}

- The encoder is the pure-Rust aptX Adaptive encoder of [AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) (MIT).
- Upstream describes it as a clean-room reimplementation whose numeric tables were reconstructed from lawfully obtained shipped Qualcomm binaries and on-air captures. No Qualcomm code, SDK or binary is included (see [Licenses](licenses)).
- aptX Adaptive passes the unit tests, upstream's bit-exact test suite and the end-to-end test against the virtual Bluetooth sink (`tools/emu`).
- The end-to-end test checks the RTP header, the packet sizes and the frame types. The audio is not decoded, since no open decoder exists.
- Upstream reports it working on Linux / PipeWire with Bose QuietComfort Ultra (gen 1) and B&W Px7 S2e at 48 kHz, in High and Low Latency.

## Codec implementation notes {#codec-implementation}

- **aptX HD and aptX Low Latency** follow the Android / PipeWire implementations and pass encode/decode round-trip tests.
- **LHDC V5**: BlueCaster uses a C port of the LHDC V5 encoder that Google added to Android 17 (AOSP, Apache-2.0). The port's output is bit-exact with the AOSP Rust encoder, and the A2DP signaling follows Android's `a2dp_vendor_lhdcv5`. LHDC V2/V3 and the lossless "LHDC-RAW" mode have no open-source encoder.
- **aptX Adaptive**: see [aptX Adaptive Encoder](#aptx-adaptive-encoder). Low Latency uses 270 kbps on R2 sinks. 96 kHz needs an R2 sink that lists 96 kHz. Low Latency never uses 96 kHz, and Auto streams 48 kHz. Choose aptX Adaptive with `-c aptxad` on the command line.
- **Opus**: Android's A2DP Opus vendor codec (Android 13+, vendor ID 0x000000E0 Google), 20 ms frames, libopus 1.6.1. 256 kbps stereo, as Android requests it (Standard 192, Mobile 128 kbps). Passes the end-to-end test against a virtual sink.
- **SBC XQ** uses dual channel, bitpool 43 at 48 kHz (552 kbps), and needs a sink whose SBC allows dual channel with bitpool 29 or more.
- **FastStream** passes the end-to-end test against a virtual sink.

## Platform Support {#platform-support}

| Component | Windows 10 (x64 / ARM64) | Windows 11 (x64 / ARM64) | Linux (Ubuntu) |
|:----------|:----------------:|:----------------:|:--------------:|
| **BlueCaster** (window, tray, CLI) | ✅ (not yet tried on real hardware) | ✅ | ❌ |
| [Building from source](building) (Rust, Visual Studio 2022+) | ✅ | ✅ | ❌ |
| `bluecaster_decode` (stream checker) | ✅ | ✅ | ❌ |
| End-to-end test `tools/emu/run_test.py` | ✅ | ✅ | ❌ |
| Virtual adapter `tools/emu/emu_vhci.py` | ❌ | ❌ | ✅ |
| [Measuring receiver](#receiver) `tools/linux_sink` | ❌ | ❌ | ✅ |

- The Linux tools need Python 3.11 or later (verified on Ubuntu 26.04).
- `setup.sh` targets Ubuntu / Debian. Other distributions need the packages installed by hand.

## Adapter details {#adapter-details}

- **Intel AX211**: loading the firmware from the bootloader takes 1.5–1.7 s. `ibt-0180-0041` is variant 0x1B, `ibt-1040-0041` variant 0x19.
- **Intel 7260 / 3160 / 7265 / 3165 / 3168**: BlueCaster applies the matching patch `ibt-hw-*.bseq` from linux-firmware `intel/` when it is present.
- **Broadcom**: BlueCaster also detects adapters that report the vendor class `FF/01/01` instead of Bluetooth `E0/01/01` (BCM20702 OEM dongles).
- **Actions ATS2851**: the adapter lists commands it does not support. BlueCaster hides them.
- **"Realtek Bluetooth 6.0" dongle (0BDA:A760)**: reports LMP subversion 0x8761.
- **Realtek firmware**: if linux-firmware has no config file for a chip, **Download Firmware** saves an empty `_config.bin`, and the chip uses its own settings. BlueCaster checks each file against its expected SHA-256 hash.
- **LE Audio on the MediaTek MT7925** (experimental) played only in some tests.

## Test equipment {#test-equipment}

| What | Setup | Codecs | Result |
|:--|:--|:--|:--|
| Measuring receiver [`tools/linux_sink`](#receiver) | TP-Link UB500 → Ubuntu 26.04 (Intel AX201) over the air | SBC, AAC, aptX, aptX HD, aptX LL, LDAC | ✅ Received without loss |
| Virtual link `tools/emu` (Bumble) | No radio | Every codec, and LE Audio | ✅ End-to-end test passes |

## All Options {#all-options}

All options of `bluecaster-core.exe --cli` (basic use: [CLI Mode](usage#cli-mode)):

| Option | Description |
|:-------|:------------|
| `-d <addr>` | Bluetooth address of the headphones / receiver (`AA:BB:CC:DD:EE:FF`; default: the first audio device paired with Windows) |
| `--device-name <name>` | The device's name, with `-d`, as for a saved device |
| `--noise-control <mode>` | Earbuds with noise control: switches to this noise control mode (`off`, `anc`, `transparency`, `adaptive`) once the earbuds support it |
| `-l` | List the Bluetooth devices paired with Windows and exit |
| `-u <adapter>` | The USB adapter to use when several have WinUSB: instance ID, device path or `VID:PID` (e.g. `0bda:8771`) |
| `-c <codec>` | `ldac`, `aptxhd`, `aptxll`, `aptx`, `aptxad`, `aac`, `sbcxq`, `sbc`, `lhdcv5`, `opus`, `opus05`, `ssc`, `faststream`, `auto` (default: `auto`) |
| `-q <mode>` | Quality: `hq` (High, default); LDAC and LHDC V5 also `sq` (Medium) and `mq` (Low), LHDC V5 also `mhq` (Medium-High); aptX Adaptive also `ll` (Low Latency). Other codecs run any level as `hq` |
| `-a` | ABR (LDAC, LHDC V5 and aptX Adaptive; SBC / SBC XQ: adaptive bitpool) |
| `--fallback` | If the headphones do not offer the `-c` codec, fall back to the best one they offer, as the app does, instead of stopping with an error |
| `-m <mode>` | Capture mode: `loopback` (default), `virtual`, `app` |
| `--audio-device <id>` | Render device for `-m virtual` |
| `--app <exe>` | Executable for `-m app` (e.g. `spotify.exe`) |
| `--headset-mic` | Headset microphone (see [Input Source](usage#input-source)): plays the headphones' microphone into `--mic-output`; a classic device plays at call quality meanwhile. With `--le-audio`, uses the LE Audio setup that also carries the microphone |
| `--mic-output <name>` | The output device the microphone plays into, by part of its name (e.g. `"CABLE Input"`; default: the Windows default output), or a `.wav` file to write |
| `--voice-codec <cvsd\|msbc\|lc3_swb>` | With `--headset-mic`, a classic device: the best call codec to use (the next lower one if the headphones do not support it; default: the best both sides support) |
| `--mic-rate <Hz>` | With `--headset-mic --le-audio`: the microphone's sample rate (e.g. `16000`; if the headphones do not support it, the first rate they support is used) |
| `--mic-gain <dB>` | With `--headset-mic`: the microphone's gain (-12 to 24; default 0) |
| `--mic-noise-suppression` | With `--headset-mic`: suppresses noise on the microphone |
| `--rate <hz>` | Capture sample rate (default: 48 kHz, or another rate the device lists if it has no 48 kHz) |
| `--bits <16\|24>` | Bit depth (default: 24 where the codec carries it) |
| `--max-packet <bytes>` | Max media packet size, 679-1679, default 1005 (see [Max Media Packet Size](#max-packet)) |
| `--sbc-blocks <n>`, `--sbc-subbands <n>`, `--sbc-alloc <method>`, `--sbc-bitpool <n>` | SBC / SBC XQ frame setup: blocks 4/8/12/16 (default 16), subbands 4/8 (default 8), allocation `loudness` (default) or `snr`, bitpool (default: by quality; above 53 needs `--unlisted-options`) |
| `--sbc-mode <mode>` | SBC channel mode: `joint_stereo` (default), `stereo`, `mono` (dual channel is `-c sbcxq`) |
| `--afh <auto\|off\|6,11>` | AFH host channel classification (see [Link Quality and AFH](usage#link-quality)) |
| `--remote-sink <host[:port]\|auto>` | Show what the peer receiver gets; without `-d`, stream to that receiver (see [Peer Receiver Test](#receiver)) |
| `--scan [seconds]` | List nearby devices and exit (default 10 seconds) |
| `--probe` | Save the adapter's answers to read commands to `logs\probe\` and exit, for adapters BlueCaster cannot use yet (see [Adding Chip Support](chip-support)) |
| `--script <file>`, `--allow-writes` | Run a chip script on the adapter, save its report and exit; `--allow-writes` allows lines that may change the chip to run (see [Adding Chip Support](chip-support#chip-scripts)) |
| `-h` | Show the help. It also lists the LE Audio options |
| `--services` | List the services the device advertises in SDP once streaming |

### LE Audio options {#le-audio-cli}

`bluecaster-core.exe --cli -h` lists all LE options (see [LE Audio](usage#le-audio)):

| Option | Description |
|:-------|:------------|
| `--le-audio -d <address>` | Stream to an LE Audio device |
| `--le-device <address>` | Add another device of the group (the second earbud) |
| `--le-scan` | List the LE Audio devices nearby |
| `--le-low-latency` / `--le-preset <name>` | Choose the configuration |

### Options for development and testing {#cli-dev-options}

See [Building](building#emu).

| Option | Description |
|:-------|:------------|
| `--hci-tcp <host:port>` | A virtual controller over TCP instead of the WinUSB adapter |
| `--test-tone` | 1 kHz left / 1.5 kHz right instead of captured audio |
| `--duration <s>` | Stop after this many seconds |
| `--sessions <n>` | Stream n times in a row, like Disconnect / Connect in the app |
| `--restart` | With `--sessions`: restart Bluetooth between them |
| `--listen-idle` | Before the first session, start Bluetooth and wait for the headphones to connect to the PC on their own |
| `--restart-on-link` | Restart the session as soon as its link is up, as changing a setting while connecting does |
| `--wait-off` | Turning the headphones off does not end the run |
| `--eq <Hz>:<dB>[:<Q>[:<type>]],...` | The Equalizer on with these points; type `peak`, `lowshelf`, `highshelf`, `highpass` or `lowpass` |
| `--hci-capture <file.pklg>` | HCI capture of the whole run |
| `--hci-capture-keep <what>` | What the capture keeps: `audio`, `private` (addresses, names, keys, input) or `all` |

### Running without --cli {#without-cli}

- Without `--cli`, `bluecaster-core.exe` runs as the resident program and also starts the window.
- `--background` starts only the tray icon. **Start with Windows** uses it when **Start in the tray** is on.
- `bluecaster-core.exe --quit` asks a running BlueCaster to stop streaming and exit. The installer uses this.
- `bluecaster-core.exe --resync` restarts the stream of a running BlueCaster, as **Reset audio delay** does.

## Settings Files {#settings-files}

- BlueCaster keeps one entry per device in `profiles.json`: the device's codec, each codec's settings and the device's codec order. In that file the entry is named "*device* | *codec*". The window and the tray menu show only the device's name.
- `settings.json` holds the app settings, for example **Avoid Wi-Fi channels** as `"afh"`.
- **Start with Windows** is the value `BlueCaster` under `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`. Its data is `"<folder>\bluecaster-core.exe"`, followed by `--background` when **Start in the tray** is on. To turn the setting off manually, delete that value.
