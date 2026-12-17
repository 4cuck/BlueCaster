"""BAP unicast server of every emulated sink: PACS, ASCS and CAS.

Sink PAC: LC3 at 16 / 24 / 32 / 48 kHz, 10 ms (and 7.5 ms) frames, 26-155
octets, the channel counts and audio locations of the sink (sink.py), 1
codec frame per channel and SDU (Supported_Max_Codec_Frames_Per_SDU counts
per channel: a 2-channel ASE still takes 1). The
ASCS state machine is Bumble's; with a Sink ASE it accepts the CIS and goes
to Streaming by itself (Receiver Start Ready of the server). --mic adds a
source ASE (mic.py): Streaming after the client's Receiver Start Ready. Advertising:
ASCS and CAS service data (general announcement, media available).

Release: Releasing, then Idle once the data path is gone (patch_release()
keeps the notifications in that order). --ascs-release-waits-for-cis: a
released ASE whose CIS is still up stays in Releasing until the client
disconnects the CIS (as many real servers do; Bumble's ASCS goes to Idle
by itself). --available-contexts-after S: no sink context available until
S seconds after the LE connection (then all, notified), so Enable has to
wait for it. --reject-enable: every Enable is rejected with Unspecified
Error (0x0E) in QoS Configured, as Pixel Buds Pro 2 did while their classic
link was up: the CIG is set but no CIS was ever created.
--reject-game-enable: only an Enable with the Game context is rejected that
way (a headset that has Game available but does not take it next to its
microphone). --reject-7500-enable: only an Enable of an ASE configured
with 7.5 ms frames is rejected that way (a headset whose PAC records list
7.5 ms but that does not stream it). --game-codec: a second sink PAC record, Game Mode's vendor
codec (FF 0A00 0200: 48 kHz, the sink's channel counts, 20-500 octets,
preferred context Game) as gaming headsets (MR268) list it; BlueCaster
built with the le-game-codec feature streams it with --le-game-mode.
"""

import asyncio
import logging
import struct

from bumble import gatt, utils
from bumble.core import AdvertisingData
from bumble.profiles.ascs import (
    AseReasonCode,
    AseResponseCode,
    AseStateMachine,
    AudioStreamControlService,
)
from bumble.profiles.bap import (
    AudioLocation,
    CodecSpecificCapabilities,
    ContextType,
    SupportedFrameDuration,
    SupportedSamplingFrequency,
)
from bumble.profiles.pacs import PacRecord, PublishedAudioCapabilitiesService
from bumble import hci

from . import mic

log = logging.getLogger('emu_le_audio')

CONTEXTS = ContextType.MEDIA | ContextType.UNSPECIFIED | ContextType.CONVERSATIONAL | ContextType.GAME


def add_arguments(parser):
    parser.add_argument('--ascs-release-waits-for-cis', action='store_true',
                        help='keep a released ASE in Releasing until the client drops its CIS')
    parser.add_argument('--available-contexts-after', type=float, metavar='SECONDS',
                        help='no available sink context until SECONDS after the LE connection')
    parser.add_argument('--reject-enable', action='store_true',
                        help='reject every Enable with Unspecified Error (0x0E)')
    parser.add_argument('--reject-game-enable', action='store_true',
                        help='reject an Enable with the Game context with Unspecified Error (0x0E)')
    parser.add_argument('--reject-7500-enable', action='store_true',
                        help='reject an Enable of an ASE with 7.5 ms frames with Unspecified Error (0x0E)')
    parser.add_argument('--targeted-announcement', action='store_true',
                        help='advertise ASCS / CAS targeted announcements (asks a known central to connect)')
    parser.add_argument('--game-codec', action='store_true',
                        help="also list Game Mode's vendor codec (FF 0A00 0200) in the sink PACs")


def game_codec_record(sink):
    """Game Mode's sink PAC record (vendor codec FF 0A00 0200) as MR268
    lists it: LTVs of the standard types, metadata Preferred Audio Contexts
    Game"""
    counts = 0
    for n in sink.channel_counts:
        counts |= 1 << (n - 1)
    caps = bytes([0x03, 0x01, 0x80, 0x00,          # sampling frequencies: 48 kHz
                  0x02, 0x03, counts,              # channel counts
                  0x05, 0x04, 0x14, 0x00, 0xF4, 0x01])   # octets 20-500
    return PacRecord.from_bytes(
        bytes([0xFF, 0x0A, 0x00, 0x02, 0x00, len(caps)]) + caps + bytes([0x04, 0x03, 0x01, 0x08, 0x00]))


def patch_release(sink, ascs, ase, wait_for_cis):
    """Release of an ASE.

    Bumble's own handler goes to Idle in a task that, when the CIS is
    already gone, notifies Idle before the Releasing notification of the
    Release write itself (so the client is left seeing Releasing). Here the
    Idle transition comes after that notification.

    wait_for_cis: an ASE whose CIS is still up stays in Releasing until the
    client disconnects the CIS, then goes to Idle (no caching)."""
    original_disconnection = ase.on_cis_disconnection
    waiting = []

    async def idle_later():
        await asyncio.sleep(0.02)     # after the notifications of the Release write
        if ase.state == AseStateMachine.State.RELEASING:
            ase.state = AseStateMachine.State.IDLE
            await ascs.device.notify_subscribers(ase, ase.value)

    def on_release():
        if ase.state == AseStateMachine.State.IDLE:
            return (AseResponseCode.INVALID_ASE_STATE_MACHINE_TRANSITION, AseReasonCode.NONE)
        if ase.cis_link is not None and not wait_for_cis:
            # Bumble's: removes the data path first, so Idle comes later anyway
            return type(ase).on_release(ase)
        ase.state = AseStateMachine.State.RELEASING
        if ase.cis_link is not None:
            waiting.append(True)
            log.info('%s: ASE %d releasing, waiting for the client to drop the CIS', sink.name, ase.ase_id)
        else:
            utils.cancel_on_event(ascs.device, 'flush', idle_later())
        return (AseResponseCode.SUCCESS, AseReasonCode.NONE)

    def on_cis_disconnection(reason):
        original_disconnection(reason)
        # Also without wait_for_cis: when the client drops the CIS while
        # Bumble's release task removes the data path, that removal fails
        # (Unknown Connection Identifier) and the ASE would stay in Releasing
        if ase.state == AseStateMachine.State.RELEASING:
            if waiting:
                waiting.clear()
                log.info('%s: ASE %d released after the CIS was dropped', sink.name, ase.ase_id)
            utils.cancel_on_event(ascs.device, 'flush', idle_later())

    # ASCS looks the handlers up on the instance (getattr / bound at CIS set-up)
    ase.on_release = on_release
    ase.on_cis_disconnection = on_cis_disconnection


def reject_enable(sink, ase):
    """--reject-enable: Enable of an ASE in QoS Configured refused"""
    log.info('%s: rejecting Enable of ASE %d (--reject-enable)', sink.name, ase.ase_id)
    return (AseResponseCode.UNSPECIFIED_ERROR, AseReasonCode.NONE)


def streaming_contexts(metadata):
    """Streaming Audio Contexts (LTV type 0x02) of Enable's metadata, 0 without"""
    at = 0
    while at + 1 < len(metadata):
        length, kind = metadata[at], metadata[at + 1]
        if kind == 0x02 and length >= 3:
            return int.from_bytes(metadata[at + 2:at + 4], 'little')
        at += 1 + length
    return 0


def reject_game_enable(sink, ase, enable, metadata):
    """--reject-game-enable: Enable with the Game context refused"""
    if streaming_contexts(bytes(metadata)) & int(ContextType.GAME):
        log.info('%s: rejecting Enable of ASE %d with the Game context (--reject-game-enable)', sink.name, ase.ase_id)
        return (AseResponseCode.UNSPECIFIED_ERROR, AseReasonCode.NONE)
    return enable(metadata)


def reject_7500_enable(sink, ase, enable, metadata):
    """--reject-7500-enable: Enable of an ASE with 7.5 ms frames refused"""
    duration = getattr(getattr(ase, 'codec_specific_configuration', None), 'frame_duration', None)
    if duration is not None and duration.us == 7500:
        log.info('%s: rejecting Enable of ASE %d with 7.5 ms frames (--reject-7500-enable)', sink.name, ase.ase_id)
        return (AseResponseCode.UNSPECIFIED_ERROR, AseReasonCode.NONE)
    return enable(metadata)


def configure_sink(sink, args):
    device = sink.device
    record = PacRecord(
        coding_format=hci.CodingFormat(hci.CodecID.LC3),
        codec_specific_capabilities=CodecSpecificCapabilities(
            supported_sampling_frequencies=(
                SupportedSamplingFrequency.FREQ_16000
                | SupportedSamplingFrequency.FREQ_24000
                | SupportedSamplingFrequency.FREQ_32000
                | SupportedSamplingFrequency.FREQ_48000
            ),
            supported_frame_durations=(
                SupportedFrameDuration.DURATION_10000_US_SUPPORTED
                | SupportedFrameDuration.DURATION_7500_US_SUPPORTED
            ),
            supported_audio_channel_count=sink.channel_counts,
            min_octets_per_codec_frame=26,
            max_octets_per_codec_frame=155,
            supported_max_codec_frames_per_sdu=1,
        ),
    )
    later = getattr(args, 'available_contexts_after', None) is not None
    # --mic (mic.py): a Source PAC, source contexts and a source ASE
    source_pacs, source_ases = mic.source_setup(sink, args)
    pacs_args = dict(
        supported_source_context=ContextType.PROHIBITED,
        available_source_context=ContextType.PROHIBITED,
    )
    pacs_args.update(source_pacs)
    pacs = PublishedAudioCapabilitiesService(
        supported_sink_context=CONTEXTS,
        available_sink_context=ContextType.PROHIBITED if later else CONTEXTS,
        sink_pac=[record] + ([game_codec_record(sink)] if getattr(args, 'game_codec', False) else []),
        sink_audio_locations=AudioLocation(sink.locations),
        **pacs_args,
    )
    # Real headsets notify every PACS characteristic, and some sources drop
    # the link without it; Bumble's template notifies only Available Audio
    # Contexts. Set before add_service(), which adds the CCCDs.
    for chr in pacs.characteristics:
        chr.properties |= gatt.Characteristic.Properties.NOTIFY
    ascs = AudioStreamControlService(device, sink_ase_id=list(range(1, sink.sink_ases + 1)),
                                     source_ase_id=source_ases)
    cas = gatt.Service(gatt.GATT_COMMON_AUDIO_SERVICE, [])
    device.add_service(pacs)
    device.add_service(ascs)
    device.add_service(cas)
    sink.state['bap'] = dict(pacs=pacs, ascs=ascs)

    for ase in ascs.ase_state_machines.values():
        ase.on('state_change', lambda ase=ase: log.info('%s: ASE %d -> %s', sink.name, ase.ase_id, ase.state.name))
        patch_release(sink, ascs, ase, getattr(args, 'ascs_release_waits_for_cis', False))
        if getattr(args, 'reject_enable', False):
            ase.on_enable = lambda metadata, ase=ase: reject_enable(sink, ase)
        elif getattr(args, 'reject_game_enable', False):
            ase.on_enable = lambda metadata, ase=ase, enable=ase.on_enable: reject_game_enable(
                sink, ase, enable, metadata)
        elif getattr(args, 'reject_7500_enable', False):
            ase.on_enable = lambda metadata, ase=ase, enable=ase.on_enable: reject_7500_enable(
                sink, ase, enable, metadata)

    # ASCS: general announcement (targeted with --targeted-announcement),
    # available sink contexts, no metadata; CAS: the same announcement
    announcement = 0x01 if getattr(args, 'targeted_announcement', False) else 0x00
    sink.adv_structures.append((AdvertisingData.SERVICE_DATA_16_BIT_UUID, struct.pack(
        '<HBHHB', 0x184E, announcement, CONTEXTS, 0, 0)))
    sink.adv_structures.append((AdvertisingData.SERVICE_DATA_16_BIT_UUID, struct.pack(
        '<HB', 0x1853, announcement)))


async def start(sink, args):
    log.info('%s: LE Audio sink, locations 0x%x, %d sink ASE(s), channel counts %s',
             sink.name, sink.locations, sink.sink_ases, sink.channel_counts)
    delay = getattr(args, 'available_contexts_after', None)
    if delay is not None:
        pacs = sink.state['bap']['pacs']
        device = sink.device

        async def make_available():
            await asyncio.sleep(delay)
            source = mic.SOURCE_CONTEXTS if 'mic' in sink.state else 0
            pacs.available_audio_contexts.value = struct.pack('<HH', CONTEXTS, source)
            log.info('%s: available sink contexts now 0x%04x', sink.name, CONTEXTS)
            await device.notify_subscribers(pacs.available_audio_contexts)

        device.once('connection', lambda _connection: utils.AsyncRunner.spawn(make_available()))
