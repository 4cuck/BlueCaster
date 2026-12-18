"""Virtual Bluetooth link with an A2DP test sink, for testing BlueCaster without hardware.

Runs two Bumble virtual controllers on one in-process link:
  - controller "BlueCaster" is served as H4 over TCP; BlueCaster connects to it with
    `bluecaster-core.exe --cli --hci-tcp 127.0.0.1:<port>`
  - controller "SINK" is driven by a Bumble host acting as an A2DP sink that
    offers SBC (SBC XQ capable), AAC, aptX, aptX HD, aptX LL, LDAC, LHDC V5,
    FastStream, Opus, Opus 05, aptX Adaptive and SSC like a typical headset; with
    --hfp also an HFP hands-free unit with SCO audio (hfp_audio.py)

The sink's HCI traffic is written to a PacketLogger (.pklg) capture, so
bluecaster_decode --received can check what actually arrived at the sink.

Run with the Python of the tools/emu virtual environment (see setup_env.py).
Prints "READY" once BlueCaster can connect; stops on SIGTERM / Ctrl+C.
"""

import argparse
import asyncio
import logging
import struct
import time

import bumble.logging
from bumble import hci, ll
from bumble.a2dp import (
    A2DP_MPEG_2_4_AAC_CODEC_TYPE,
    A2DP_NON_A2DP_CODEC_TYPE,
    A2DP_SBC_CODEC_TYPE,
    AacMediaCodecInformation,
    SbcMediaCodecInformation,
    VendorSpecificMediaCodecInformation,
    make_audio_sink_service_sdp_records,
)
from bumble.avdtp import (
    AVDTP_PSM,
    AVDTP_AUDIO_MEDIA_TYPE,
    AVDTP_BAD_STATE_ERROR,
    AVDTP_DELAY_REPORTING_SERVICE_CATEGORY,
    AVDTP_DISCOVER,
    AVDTP_MEDIA_CODEC_SERVICE_CATEGORY,
    AVDTP_UNSUPPORTED_CONFIGURATION_ERROR,
    DelayReport_Command,
    Discover_Response,
    EndPointInfo,
    Listener,
    MediaCodecCapabilities,
    Open_Response,
    Protocol,
    ServiceCapabilities,
    Set_Configuration_Reject,
)
from bumble.controller import Controller
from bumble.device import Device
from bumble import l2cap
from bumble import lmp
from bumble.core import BT_BR_EDR_TRANSPORT, UUID
from bumble.host import Host
from bumble.link import LocalLink
from bumble.pairing import PairingConfig, PairingDelegate
from bumble.smp import SMP_BR_CID
from bumble.rfcomm import Server, make_service_sdp_records
from bumble.snoop import Snooper
from bumble.transport import open_transport
from bumble.transport.common import AsyncPipeSink

BLUECASTER_ADDRESS = '00:A2:D0:00:00:01'
# The Device ID each vendor's earbuds list by default: source 1 (Bluetooth
# SIG company id), vendor id, product id. BlueCaster tells the vendors apart
# by it, never by the name.
VENDOR_DEVICE_IDS = {'huawei': (1, 0x027D, 0x0001), 'oppo': (1, 0x079A, 0x0001), 'airpods': (1, 0x004C, 0x2014),
                     'vivo': (1, 0x0837, 0x0001), 'sony': (1, 0x012D, 0x0001),
                     'nothing': (1, 0x0CCB, 0x0001), 'soundcore': (1, 0x0CC2, 0x0001),
                     'earfun': (1, 0x0D72, 0x0001)}
SINK_ADDRESS = '00:A2:D0:00:00:02'
# A second BlueCaster on the link (--second-port): the A2DP sink tool's
# BlueCaster to BlueCaster case
BLUECASTER2_ADDRESS = '00:A2:D0:00:00:04'

log = logging.getLogger('emu_sink')


# A BR/EDR + LE dual-mode controller's features. Bumble's default controller
# is LE only (BR/EDR Not Supported): BTstack then never inquires.
DUAL_MODE_FEATURES = (
    hci.LmpFeatureMask.LMP_3_SLOT_PACKETS
    | hci.LmpFeatureMask.LMP_5_SLOT_PACKETS
    | hci.LmpFeatureMask.ENCRYPTION
    | hci.LmpFeatureMask.ROLE_SWITCH
    | hci.LmpFeatureMask.SNIFF_MODE
    | hci.LmpFeatureMask.ENHANCED_DATA_RATE_ACL_2_MBPS_MODE
    | hci.LmpFeatureMask.ENHANCED_DATA_RATE_ACL_3_MBPS_MODE
    | hci.LmpFeatureMask.LMP_3_SLOT_ENHANCED_DATA_RATE_ACL_PACKETS
    | hci.LmpFeatureMask.LMP_5_SLOT_ENHANCED_DATA_RATE_ACL_PACKETS
    | hci.LmpFeatureMask.LE_SUPPORTED_CONTROLLER
    | hci.LmpFeatureMask.SIMULTANEOUS_LE_AND_BR_EDR_TO_SAME_DEVICE_CAPABLE_CONTROLLER
    | hci.LmpFeatureMask.SECURE_SIMPLE_PAIRING_CONTROLLER_SUPPORT
    | hci.LmpFeatureMask.EXTENDED_INQUIRY_RESPONSE
    | hci.LmpFeatureMask.EXTENDED_FEATURES
)


def strip_names(eir):
    """The EIR without its (shortened or complete) local name."""
    out, i = b'', 0
    while i < len(eir) and eir[i]:
        length = eir[i]
        if eir[i + 1] not in (0x08, 0x09):
            out += eir[i:i + 1 + length]
        i += 1 + length
    return out


class EmuController(Controller):
    """Bumble virtual controller plus the classic HCI commands BTstack needs.

    Bumble's controller has no LMP encryption. On a virtual link encryption is
    only bookkeeping, so it is reported as enabled on both ends.
    """

    # BR/EDR ACL buffers like a real USB adapter (e.g. Realtek RTL8761B:
    # 1021 bytes); Bumble's default of 27 bytes is the LE minimum.
    acl_data_packet_length = 1021
    total_num_acl_data_packets = 8

    # Inquiry, which Bumble's controller lacks: every other controller of the
    # link with inquiry scan on answers, the first time after
    # INQUIRY_FIRST_ANSWER and then again every INQUIRY_REPEAT (a real
    # controller hears a device many times per inquiry); the format follows
    # the inquiry mode the host wrote
    INQUIRY_FIRST_ANSWER = 1.0
    INQUIRY_REPEAT = 2.0
    class_of_device = 0
    inquiry_mode = 0
    eir = b''
    # False: the EIR it answers with leaves the name out (a name request
    # gets it)
    eir_name = True
    inquiry_task = None
    # Seconds between an HCI Disconnect and its Disconnection Complete: the
    # link stays up meanwhile, as with headphones that take their time
    disconnect_delay = 0
    # Seconds BlueCaster's own Encryption Change comes after the sink's
    # (--encryption-change-delay): over USB a real adapter can deliver the
    # device's next ACL packet first (issue #602)
    encryption_change_delay = 0

    # Link details BlueCaster reads, none of which Bumble answers: link quality,
    # supervision timeout and the remote version as a controller has them,
    # the failed contact counter refused as unknown (the unsupported path)
    supported_commands = Controller.supported_commands | {
        hci.HCI_READ_LINK_QUALITY_COMMAND,
        hci.HCI_READ_LINK_SUPERVISION_TIMEOUT_COMMAND,
        hci.HCI_READ_FAILED_CONTACT_COUNTER_COMMAND,
    }
    REMOTE_VERSION = (12, 0x0094, 0x2209)  # Bluetooth 5.3, Airoha
    # Leave Read Remote Version without any answer, as Bumble itself does
    silent_remote_version = False
    # Report encryption as AES-CCM (Secure Connections), not E0 (--ctkd)
    aes_ccm = False
    # --link-policy-delay: Write Link Policy Settings listed, its Command
    # Complete this many seconds late. BTstack sends nothing else meanwhile,
    # as on an adapter with one command slot (CSR, issue #944)
    link_policy_delay = None
    # Authentication asks the host for its link key first, as a real
    # controller (--ctkd): a device paired before connects without pairing
    # again. Bumble's controller always pairs anew.
    link_key_request = False
    # --auth-collision: the address of a device whose own link (it paged
    # the PC) is up; BlueCaster's authentication on it collides with the
    # device's (Different Transaction Collision), as EDIFIER W830NB turned
    # back on (#775)
    auth_collision_from = None

    def on_hci_authentication_requested_command(self, command):
        connection = self.find_classic_connection_by_handle(command.connection_handle)
        if connection is not None and connection.peer_address == self.auth_collision_from:
            print('authentication on the link the sink opened: collision (0x2A)', flush=True)
            self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
            self.send_hci_packet(hci.HCI_Authentication_Complete_Event(
                status=hci.HCI_ErrorCode.DIFFERENT_TRANSACTION_COLLISION_ERROR,
                connection_handle=connection.handle))
            return None
        if not self.link_key_request or connection is None:
            return super().on_hci_authentication_requested_command(command)
        self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
        # Link Key Request Reply: Bumble sends Authentication Complete;
        # Negative Reply: it pairs
        connection.ssp_state.is_initiator = True
        self.send_hci_packet(hci.HCI_Link_Key_Request_Event(bd_addr=connection.peer_address))
        return None

    # --check-link-key: a function giving the link key the sink has for
    # BlueCaster (None: none); a Link Key Request Reply with another key
    # fails authentication, as LMP would with a real device
    expected_link_key = None

    def on_hci_link_key_request_reply_command(self, command):
        connection = self.classic_connections.get(command.bd_addr)
        if self.expected_link_key is None or connection is None:
            return super().on_hci_link_key_request_reply_command(command)
        expected = self.expected_link_key()
        if expected is not None and bytes(command.link_key) == expected:
            print('link key: authenticated with the key the sink has', flush=True)
            return super().on_hci_link_key_request_reply_command(command)
        print(f"link key: the key BlueCaster gave differs from the sink's ({'none there' if expected is None else 'another'}), "
              'authentication failed', flush=True)
        self.send_hci_packet(hci.HCI_Authentication_Complete_Event(
            status=hci.HCI_ErrorCode.AUTHENTICATION_FAILURE_ERROR, connection_handle=connection.handle))
        return hci.HCI_StatusAndAddressReturnParameters(status=hci.HCI_ErrorCode.SUCCESS, bd_addr=command.bd_addr)

    def _complete(self, command, data):
        self.send_hci_packet(hci.HCI_Command_Complete_Event(
            num_hci_command_packets=1,
            command_opcode=command.op_code,
            return_parameters=hci.HCI_GenericReturnParameters(data),
        ))

    def on_hci_write_link_policy_settings_command(self, command):
        asyncio.get_running_loop().call_later(
            self.link_policy_delay or 0, self._complete, command, bytes([0]) + bytes(command.parameters[:2]))
        return None

    def on_hci_read_link_quality_command(self, command):
        self._complete(command, bytes([0]) + bytes(command.parameters[:2]) + bytes([230]))

    def on_hci_read_link_supervision_timeout_command(self, command):
        self._complete(command, bytes([0]) + bytes(command.parameters[:2]) + (0x7D00).to_bytes(2, 'little'))

    def on_hci_read_failed_contact_counter_command(self, command):
        self._complete(command, bytes([hci.HCI_ErrorCode.UNKNOWN_HCI_COMMAND_ERROR]))

    def on_hci_read_remote_version_information_command(self, command):
        if self.silent_remote_version:
            return None
        handle = command.connection_handle
        if self.find_classic_connection_by_handle(handle) is None:
            self._send_hci_command_status(hci.HCI_ErrorCode.UNKNOWN_CONNECTION_IDENTIFIER_ERROR, command.op_code)
            return None
        self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
        version, company, subversion = self.REMOTE_VERSION
        self.send_hci_packet(hci.HCI_Read_Remote_Version_Information_Complete_Event(
            status=hci.HCI_ErrorCode.SUCCESS, connection_handle=handle,
            version=version, manufacturer_name=company, subversion=subversion))
        return None

    def on_hci_read_afh_channel_map_command(self, command):
        # Bumble does not answer it, and BTstack then sends no other command
        self.send_hci_packet(hci.HCI_Command_Complete_Event(
            num_hci_command_packets=1,
            command_opcode=command.op_code,
            return_parameters=hci.HCI_StatusReturnParameters(hci.HCI_ErrorCode.UNKNOWN_HCI_COMMAND_ERROR),
        ))

    def on_hci_write_class_of_device_command(self, command):
        self.class_of_device = command.class_of_device
        return hci.HCI_StatusReturnParameters(hci.HCI_ErrorCode.SUCCESS)

    def on_hci_write_extended_inquiry_response_command(self, command):
        self.eir = bytes(command.extended_inquiry_response)
        return hci.HCI_StatusReturnParameters(hci.HCI_ErrorCode.SUCCESS)

    def on_hci_write_inquiry_mode_command(self, command):
        self.inquiry_mode = command.inquiry_mode
        return hci.HCI_StatusReturnParameters(hci.HCI_ErrorCode.SUCCESS)

    def on_hci_inquiry_command(self, command):
        if self.inquiry_task is not None:
            self._send_hci_command_status(hci.HCI_ErrorCode.COMMAND_DISALLOWED_ERROR, command.op_code)
            return None
        self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
        log.info('inquiry for %.2f s (mode %d)', command.inquiry_length * 1.28, self.inquiry_mode)
        self.inquiry_task = asyncio.get_running_loop().create_task(
            self.run_inquiry(command.inquiry_length * 1.28))
        return None

    def on_hci_inquiry_cancel_command(self, _command):
        # No Inquiry Complete after a cancel (Core Vol 4 Part E 7.1.2)
        if self.inquiry_task is not None:
            self.inquiry_task.cancel()
            self.inquiry_task = None
        return hci.HCI_StatusReturnParameters(hci.HCI_ErrorCode.SUCCESS)

    # The connection interval range of the last LE connection attempt (1.25
    # ms units): a hearing aid of emu_asha.py drops a link that does not
    # start at 20 ms
    le_connect_interval = None

    def on_hci_le_create_connection_command(self, command):
        self.le_connect_interval = (command.connection_interval_min, command.connection_interval_max)
        print(f'le create connection interval={command.connection_interval_min}-'
              f'{command.connection_interval_max} latency={command.max_latency} '
              f'timeout={command.supervision_timeout}', flush=True)
        return super().on_hci_le_create_connection_command(command)

    def on_hci_le_extended_create_connection_command(self, command):
        self.le_connect_interval = (command.connection_interval_mins[0], command.connection_interval_maxs[0])
        print(f'le create connection interval={self.le_connect_interval[0]}-{self.le_connect_interval[1]} '
              f'latency={command.max_latencies[0]} timeout={command.supervision_timeouts[0]}', flush=True)
        return super().on_hci_le_extended_create_connection_command(command)
    # Called once each time the host stops an LE scan (emu_asha.py
    # --new-address-after-scan)
    scan_stopped_hooks = ()

    # --le-drop-first: BlueCaster's first LE link goes down with this HCI
    # reason (0x3E or 0x08) while its encryption is pending, as an Intel AX211
    # lost 3 of 4 links to vivo earbuds (issue #814)
    le_drop_first = None

    def on_hci_le_enable_encryption_command(self, command):
        connection = self.find_le_connection_by_handle(command.connection_handle)
        reason = self.le_drop_first
        if reason is None or connection is None:
            return super().on_hci_le_enable_encryption_command(command)
        self.le_drop_first = None
        self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
        print(f'LE GATT: dropping the first LE link (0x{reason:02X})', flush=True)
        connection.send_ll_control_pdu(ll.TerminateInd(reason))
        self.on_le_disconnected(connection, reason)
        return None

    def on_hci_le_create_connection_cancel_command(self, _command):
        # Bumble's keeps the attempt pending, and every later connection
        # (classic too) is refused as busy: ended here, as a controller does
        pending = self.pending_le_connection
        self.pending_le_connection = None
        if pending is not None:
            # After the Command Complete: the attempt ended (0x02)
            asyncio.get_running_loop().call_soon(self._le_connect_cancelled)
        return hci.HCI_StatusReturnParameters(status=hci.HCI_ErrorCode.SUCCESS)

    def _le_connect_cancelled(self):
        self.send_hci_packet(hci.HCI_LE_Connection_Complete_Event(
            status=hci.HCI_ErrorCode.UNKNOWN_CONNECTION_IDENTIFIER_ERROR,
            connection_handle=0, role=hci.Role.CENTRAL, peer_address_type=0, peer_address=hci.Address.ANY,
            connection_interval=0, peripheral_latency=0, supervision_timeout=0, central_clock_accuracy=0))

    def on_hci_le_set_scan_enable_command(self, command):
        result = super().on_hci_le_set_scan_enable_command(command)
        if not command.le_scan_enable:
            for hook in self.scan_stopped_hooks:
                hook()
        return result

    def on_hci_le_connection_update_command(self, command):
        # Taken as asked (Bumble's controller has no such command): the host
        # gets LE Connection Update Complete with its own values. ASHA asks
        # for a 20 ms interval before it streams.
        print(f'le connection update interval={command.connection_interval_max} '
              f'latency={command.max_latency} timeout={command.supervision_timeout} '
              f'ce={command.min_ce_length}', flush=True)
        self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
        self.send_hci_packet(hci.HCI_LE_Connection_Update_Complete_Event(
            status=hci.HCI_ErrorCode.SUCCESS, connection_handle=command.connection_handle,
            connection_interval=command.connection_interval_max, peripheral_latency=command.max_latency,
            supervision_timeout=command.supervision_timeout))
        return None

    def on_hci_le_set_phy_command(self, command):
        # Taken as asked too (Bumble's controller has no such command and,
        # as it expects Command Status from a handler, would not answer at
        # all: BTstack then sends no further command). ASHA asks for 2M.
        print(f'le set phy tx={int(command.tx_phys)} rx={int(command.rx_phys)}', flush=True)
        self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
        phy = 2 if int(command.tx_phys) & 2 else 1
        self.send_hci_packet(hci.HCI_LE_PHY_Update_Complete_Event(
            status=hci.HCI_ErrorCode.SUCCESS, connection_handle=command.connection_handle, tx_phy=phy, rx_phy=phy))
        return None

    # Called for the first Create Connection, which is refused with ACL
    # Connection Already Exists: the peer pages this controller at that
    # moment (--crossed-page)
    crossed_page = None

    def on_hci_create_connection_command(self, command):
        if self.crossed_page is None:
            return super().on_hci_create_connection_command(command)
        page, self.crossed_page = self.crossed_page, None
        self._send_hci_command_status(hci.HCI_ErrorCode.CONNECTION_ALREADY_EXISTS_ERROR, command.op_code)
        page()

    # Until this time (the event loop's clock) a page gets no answer, as
    # from headphones that restart for a setting (restart_headphones): the
    # paging side gets a Page Timeout after PAGE_TIMEOUT, shorter than a real
    # controller's 5.12 s to keep the cases short
    refuse_pages_until = 0.0
    PAGE_TIMEOUT = 1.0
    pages_refused = 0

    def on_classic_connection_request(self, peer_address, link_type):
        loop = asyncio.get_running_loop()
        if link_type != hci.HCI_Connection_Complete_Event.LinkType.ACL or loop.time() >= self.refuse_pages_until:
            return super().on_classic_connection_request(peer_address, link_type)
        self.pages_refused += 1
        log.info('restarting: page %d not answered (Page Timeout)', self.pages_refused)
        loop.call_later(self.PAGE_TIMEOUT, lambda: self.link.send_lmp_packet(
            self, peer_address,
            lmp.LmpNotAccepted(lmp.Opcode.LMP_HOST_CONNECTION_REQ, hci.HCI_ErrorCode.PAGE_TIMEOUT_ERROR)))
        return None

    def on_classic_connection_complete(self, peer_address, status):
        super().on_classic_connection_complete(peer_address, status)
        if status != hci.HCI_ErrorCode.SUCCESS:
            # Bumble keeps the failed page's connection (handle 0)
            self.classic_connections.pop(peer_address, None)

    # --hangs-after-suspend: until this time (the event loop's clock) the
    # sink takes in nothing on its links, as MOMENTUM True Wireless 5 after
    # a host-timed aptX Adaptive stream was suspended (issue #671). The
    # link to it ends at its supervision timeout (hang_ends).
    hung_until = 0.0
    # BlueCaster's controller: the sink's, whose hang leaves an HCI Disconnect
    # pending until the link times out (no LMP answer)
    hung_peer = None

    def hung(self):
        return asyncio.get_running_loop().time() < self.hung_until

    def on_link_acl_data(self, sender_address, transport, data):
        if self.hung():
            return None
        return super().on_link_acl_data(sender_address, transport, data)

    def hang(self, seconds, peer):
        """The sink stops answering for `seconds`; then the link to `peer`
        (BlueCaster's controller) times out on both sides."""
        loop = asyncio.get_running_loop()
        self.hung_until = loop.time() + seconds
        peer.hung_peer = self

        def link_timeout():
            self.hung_until = 0.0
            peer.hung_peer = None
            if peer.classic_connections.get(self.public_address) is not None:
                peer.on_classic_disconnected(self.public_address, hci.HCI_CONNECTION_TIMEOUT_ERROR)
            if self.classic_connections.get(peer.public_address) is not None:
                self.on_classic_disconnected(peer.public_address, hci.HCI_CONNECTION_TIMEOUT_ERROR)
        loop.call_later(seconds, link_timeout)

    def on_hci_disconnect_command(self, command):
        connection = self.find_classic_connection_by_handle(command.connection_handle)
        if (self.hung_peer is not None and self.hung_peer.hung() and connection is not None
                and connection.peer_address == self.hung_peer.public_address):
            print('HCI Disconnect: the hung sink does not answer, the link ends at its timeout', flush=True)
            self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
            return None
        if not self.disconnect_delay:
            return super().on_hci_disconnect_command(command)
        self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)

        def disconnect():
            self._send_hci_command_status = lambda *_: None
            try:
                super(EmuController, self).on_hci_disconnect_command(command)
            finally:
                del self._send_hci_command_status

        asyncio.get_running_loop().call_later(self.disconnect_delay, disconnect)

    async def run_inquiry(self, length):
        loop = asyncio.get_running_loop()
        end = loop.time() + length
        await asyncio.sleep(min(self.INQUIRY_FIRST_ANSWER, length))
        while loop.time() < end:
            for peer in list(self.link.controllers):
                if peer is not self and isinstance(peer, EmuController) and peer.classic_scan_enable & 0x01:
                    self.send_hci_packet(self.inquiry_result(peer))
            await asyncio.sleep(max(0.0, min(self.INQUIRY_REPEAT, end - loop.time())))
        self.inquiry_task = None
        self.send_hci_packet(hci.HCI_Inquiry_Complete_Event(status=hci.HCI_ErrorCode.SUCCESS))

    def inquiry_result(self, peer):
        address, cod, psrm, clock, rssi = peer.public_address, peer.class_of_device, 1, 0x1234, -55
        if self.inquiry_mode == 2:
            eir = peer.eir if peer.eir_name else strip_names(peer.eir)
            return hci.HCI_Extended_Inquiry_Result_Event(
                num_responses=1, bd_addr=address, page_scan_repetition_mode=psrm, reserved=0,
                class_of_device=cod, clock_offset=clock, rssi=rssi,
                extended_inquiry_response=eir.ljust(240, b'\0')[:240])
        if self.inquiry_mode == 1:
            return hci.HCI_Inquiry_Result_With_RSSI_Event(
                bd_addr=[address], page_scan_repetition_mode=[psrm], reserved=[0],
                class_of_device=[cod], clock_offset=[clock], rssi=[rssi])
        return hci.HCI_Inquiry_Result_Event(
            bd_addr=[address], page_scan_repetition_mode=[psrm], reserved_0=[0], reserved_1=[0],
            class_of_device=[cod], clock_offset=[clock])

    def on_hci_write_secure_connections_host_support_command(self, command):
        return hci.HCI_StatusReturnParameters(hci.HCI_ErrorCode.SUCCESS)

    def on_hci_read_encryption_key_size_command(self, command):
        return hci.HCI_Read_Encryption_Key_Size_ReturnParameters(
            status=hci.HCI_ErrorCode.SUCCESS,
            connection_handle=command.connection_handle,
            key_size=16,
        )

    def on_hci_set_connection_encryption_command(self, command):
        connection = self.find_classic_connection_by_handle(command.connection_handle)
        if connection is None:
            self._send_hci_command_status(
                hci.HCI_ErrorCode.UNKNOWN_CONNECTION_IDENTIFIER_ERROR, command.op_code
            )
            return None
        self._send_hci_command_status(hci.HCI_COMMAND_STATUS_PENDING, command.op_code)
        enabled = command.encryption_enable
        if enabled and self.aes_ccm:
            # Secure Connections: AES-CCM, as a real link after SC pairing
            enabled = 2
        own = hci.HCI_Encryption_Change_Event(
            status=0, connection_handle=connection.handle, encryption_enabled=enabled
        )
        if self.encryption_change_delay:
            asyncio.get_running_loop().call_later(self.encryption_change_delay, self.send_hci_packet, own)
        else:
            self.send_hci_packet(own)
        peer = self.link.find_classic_controller(connection.peer_address)
        peer_connection = peer.classic_connections.get(self.public_address) if peer else None
        if peer_connection:
            peer.send_hci_packet(
                hci.HCI_Encryption_Change_Event(
                    status=0,
                    connection_handle=peer_connection.handle,
                    encryption_enabled=enabled,
                )
            )
        return None


class PacketLoggerSnooper(Snooper):
    """Writes HCI packets in PacketLogger format (as BlueCaster's own capture)."""

    def __init__(self, path):
        self.file = open(path, 'wb', buffering=0)  # unbuffered: survives being killed

    def snoop(self, hci_packet, direction):
        h4_type, payload = hci_packet[0], hci_packet[1:]
        to_controller = direction == Snooper.Direction.HOST_TO_CONTROLLER
        if h4_type == hci.HCI_COMMAND_PACKET:
            pl_type = 0x00
        elif h4_type == hci.HCI_EVENT_PACKET:
            pl_type = 0x01
        elif h4_type == hci.HCI_ACL_DATA_PACKET:
            pl_type = 0x02 if to_controller else 0x03
        elif h4_type == hci.HCI_SYNCHRONOUS_DATA_PACKET:
            pl_type = 0x08 if to_controller else 0x09
        else:
            return
        now = time.time()
        sec, usec = int(now), int((now - int(now)) * 1e6)
        self.file.write(struct.pack('>IIIB', 9 + len(payload), sec, usec, pl_type) + payload)


# Codec of each sink_codec_capabilities() entry, in order (for --in-use)
CODEC_NAMES = ['sbc', 'aac', 'aptx', 'aptxhd', 'aptxll', 'ldac', 'lhdcv5', 'faststream', 'opus', 'opus05', 'aptxad',
               'ssc']

# aptX Adaptive as the B&W Px7 S2e lists it (AKS-Logic/aptx-adaptive-linux
# spec/px7s2e-a2dp-caps.md), after the vendor header: an R1 sink, 48 + 44.1
# kHz with its own flag 0x01, stereo + joint stereo, its target latencies (HQ
# 0), the R1 end marker; 40 bytes in all
APTXAD_R1 = [0x19, 0x0A, 0x37, 0x6A, 0x00, 0xAF, 0x64, 0x4B, 0x00, 0x00, 0xAA] + [0] * 23
# An R2 sink: capability extension version 1, the R2.1 features word
# 0x0F000003, setup preferences, the end marker at 24..25
APTXAD_R2 = ([0x39, 0x0A, 0x37, 0x6A, 0x00, 0xAF, 0x64, 0x4B, 0x00, 0x01, 0x03, 0x00, 0x00, 0x0F,
              0x02, 0x03, 0x03, 0x03, 0x00, 0xAA] + [0] * 14)


def sink_codec_capabilities(sbc_dual=True, sbc_max_bitpool=53, aptxad_r2=False, aptxad_rates=None,
                            lhdcv5_limited=False, aptxll_ext=False, ssc_flags=0x3E):
    """Endpoints a typical high-end headset offers (all sample rates / modes).
    SBC allows SBC XQ (dual channel, bitpool up to 53) unless sbc_dual is
    False; aptX Adaptive is an R1 sink's unless aptxad_r2, with its rate
    byte (bits 7..3 of byte 6) replaced by aptxad_rates when given. aptX LL
    lists the extended capabilities (buffer levels) with aptxll_ext, as a
    FiiO BTR13 does (issue #520). SSC lists the modes of ssc_flags (0x20 44.1
    kHz, 0x10 48 kHz, 0x04 HiFi, 0x02 UHQ; 0x08: no 128 kbps limit)."""
    aptxad = list(APTXAD_R2 if aptxad_r2 else APTXAD_R1)
    if aptxad_rates is not None:
        aptxad[0] = (aptxad_rates & 0xF8) | (aptxad[0] & 0x07)
    sbc = SbcMediaCodecInformation
    sbc_modes = sbc.ChannelMode.MONO | sbc.ChannelMode.STEREO | sbc.ChannelMode.JOINT_STEREO
    if sbc_dual:
        sbc_modes |= sbc.ChannelMode.DUAL_CHANNEL
    aac = AacMediaCodecInformation

    def vendor(vendor_id, codec_id, value):
        return MediaCodecCapabilities(
            media_type=AVDTP_AUDIO_MEDIA_TYPE,
            media_codec_type=A2DP_NON_A2DP_CODEC_TYPE,
            media_codec_information=VendorSpecificMediaCodecInformation(
                vendor_id, codec_id, bytes(value)
            ),
        )

    # aptX family: high nibble 0x20 44.1 kHz | 0x10 48 kHz, low nibble 0x02 stereo
    aptx_freq_ch = 0x32
    return [
        MediaCodecCapabilities(
            media_type=AVDTP_AUDIO_MEDIA_TYPE,
            media_codec_type=A2DP_SBC_CODEC_TYPE,
            media_codec_information=sbc(
                sampling_frequency=sbc.SamplingFrequency.SF_48000
                | sbc.SamplingFrequency.SF_44100,
                channel_mode=sbc_modes,
                block_length=sbc.BlockLength.BL_4
                | sbc.BlockLength.BL_8
                | sbc.BlockLength.BL_12
                | sbc.BlockLength.BL_16,
                subbands=sbc.Subbands.S_4 | sbc.Subbands.S_8,
                allocation_method=sbc.AllocationMethod.LOUDNESS
                | sbc.AllocationMethod.SNR,
                minimum_bitpool_value=2,
                maximum_bitpool_value=sbc_max_bitpool,
            ),
        ),
        MediaCodecCapabilities(
            media_type=AVDTP_AUDIO_MEDIA_TYPE,
            media_codec_type=A2DP_MPEG_2_4_AAC_CODEC_TYPE,
            media_codec_information=aac(
                object_type=aac.ObjectType.MPEG_2_AAC_LC | aac.ObjectType.MPEG_4_AAC_LC,
                sampling_frequency=aac.SamplingFrequency.SF_48000
                | aac.SamplingFrequency.SF_44100,
                channels=aac.Channels.MONO | aac.Channels.STEREO,
                vbr=1,
                bitrate=320000,
            ),
        ),
        vendor(0x0000004F, 0x0001, [aptx_freq_ch]),               # aptX
        vendor(0x000000D7, 0x0024, [aptx_freq_ch, 0, 0, 0, 0]),   # aptX HD
        # aptX LL; extended: new caps flag, then target / initial level,
        # SRA max rate and averaging time, good level (PipeWire a2dp_aptx_ll_ext_t)
        vendor(0x0000000A, 0x0002, [aptx_freq_ch, 0x02, 0x00, 0xB4, 0x00, 0x68, 0x01, 0x32, 0x01, 0xB4, 0x00]
               if aptxll_ext else [aptx_freq_ch, 0x00]),
        # LDAC: 44.1 / 48 / 88.2 / 96 kHz, mono / dual / stereo
        vendor(0x0000012D, 0x00AA, [0x3C, 0x07]),
        # LHDC V5 (Android a2dp_vendor_lhdcv5_constants.h): 44.1 / 48 / 96 / 192 kHz,
        # 16 / 24-bit, 64..1000 kbps, V5 ver.1 with 5 ms frames, low latency offered
        # (limited: 44.1 / 48 kHz and at most 400 kbps, as issue #237's earbuds)
        vendor(0x0000053A, 0x4C35, [0x30, 0x16, 0x11, 0x40, 0x00] if lhdcv5_limited
               else [0x35, 0x06, 0x11, 0x40, 0x00]),
        # FastStream (PipeWire a2dp_faststream_t) as a CSR headset lists it:
        # music (sink) and voice (source) directions, music at 44.1 / 48 kHz,
        # voice at 16 kHz
        vendor(0x0000000A, 0x0001, [0x03, 0x23]),
        # Opus (Android a2dp_vendor_opus_constants.h): Android's own sink
        # capabilities, 48 kHz (0x80), 20 ms frames (0x10), stereo (0x02)
        vendor(0x000000E0, 0x0001, [0x92]),
        # Opus 05 (PipeWire a2dp-codec-opus.c, its opus_05 sink SEP): main
        # direction stereo at front left + right (0x00000003), every frame
        # duration (0x1F), no bit rate limit; no return channel
        vendor(0x000005F1, 0x1005, [2, 0, 0x03, 0, 0, 0, 0x1F, 0, 0] + [0] * 9),
        vendor(0x000000D7, 0x00AD, aptxad),
        # SSC (Samsung Scalable / Seamless Codec): one byte of flags
        vendor(0x00000075, 0x0103, [ssc_flags]),
    ]


def huawei_packet(command, params):
    """A packet of the earbuds' protocol (app/src/crates/core/src/vendor/huawei.rs)."""
    body = struct.pack('>H', command) + b''.join(bytes([k, len(v)]) + v for k, v in params)
    packet = b'\x5A' + struct.pack('>H', len(body) + 1) + b'\0' + body
    crc = 0
    for b in packet:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021 if crc & 0x8000 else crc << 1) & 0xFFFF
    return packet + struct.pack('>H', crc)


class AvrcpKeys:
    """Headphone buttons: once BlueCaster opens AVRCP, FAST FORWARD (no
    Windows media key, so nothing on this PC reacts) is pressed and released
    `count` times. Each answer must carry the state flag of its command
    (AV/C pass through; issue #420: releases came back as presses). Another
    `key` (--avrcp-key PLAY) only with a BlueCaster that keeps media keys a
    dry run over --hci-tcp (logs "media key ...: dry run, not sent")."""

    def __init__(self, device, count, key='FAST_FORWARD'):
        from bumble import avc, avrcp
        self.avc, self.count, self.key = avc, count, key
        self.protocol = avrcp.Protocol()
        self.protocol.listen(device)
        device.sdp_service_records[0x00010004] = avrcp.ControllerServiceSdpRecord(0x00010004).to_service_attributes()
        device.sdp_service_records[0x00010005] = avrcp.TargetServiceSdpRecord(0x00010005).to_service_attributes()
        self.protocol.on('start', self.on_start)

    def on_start(self):
        print('AVRCP opened', flush=True)
        task = asyncio.ensure_future(self.press())
        task.add_done_callback(
            lambda t: print(f'avrcp keys failed: {t.exception()!r}', flush=True) if t.exception() else None)

    async def press(self):
        await asyncio.sleep(1)
        key = self.avc.PassThroughFrame.OperationId[self.key]
        matched = 0
        for _ in range(self.count):
            for pressed in (True, False):
                sent = 'PRESSED' if pressed else 'RELEASED'
                response = await asyncio.wait_for(self.protocol.send_key_event(key, pressed), 5)
                print(f'avrcp key: {key.name} {sent} answered {response.response.name} '
                      f'{response.state_flag.name} {response.operation_id.name}', flush=True)
                matched += response.state_flag.name == sent and response.operation_id == key
        print(f'avrcp keys: {matched} of {2 * self.count} answers carry the state flag sent', flush=True)


# Seconds headphones take to restart for a setting (the vendors' --*-restart):
# long enough that BlueCaster's own connection attempts (three, a page
# timeout each) all fail, so the codec switch's longer wait is what reconnects
RESTART_SECONDS = 8


async def restart_headphones(device, connection, who):
    """The link dropped and pages left without an answer for
    RESTART_SECONDS, as from headphones that restart for a setting."""
    controller = device.emu_controller
    controller.refuse_pages_until = asyncio.get_running_loop().time() + RESTART_SECONDS
    await connection.disconnect()
    await asyncio.sleep(RESTART_SECONDS)
    log.info('%s control: accepting connections again (%d pages refused)', who, controller.pages_refused)


class HuaweiEarbuds:
    """The control service of Huawei earbuds: LDAC is listed from the
    connection after a "sound quality first" write, also when the read
    reported the mode on already (set from a phone, as issue #30's FreeBuds).
    drop: the earbuds end the link at the write. silent: nothing answered.
    no_ldac: the write is taken, and LDAC is never listed. channel: the
    protocol is served there, and SDP does not list it. Low latency starts
    off and is reported as written (issue #842). control: the model, the
    batteries, noise control, the equalizer's presets and dual connection
    are answered too, and writes of them taken (a FreeBuds Pro 3's model id,
    noise control off)."""

    def __init__(self, device, mode_on, drop, silent, no_ldac, channel, control=False):
        self.device, self.mode, self.drop, self.silent = device, int(mode_on), drop, silent
        self.no_ldac, self.control = no_ldac, control
        self.ldac = False
        self.low_latency = 0
        # Noise control [level, mode], the preset in force, dual connection
        self.noise, self.preset, self.dual = [1, 0], 5, 1
        self.connection = None
        device.on('connection', self.on_connection)
        served = Server(device).listen(self.on_dlc, channel or 0)
        if not channel:
            device.sdp_service_records[0x00010002] = make_service_sdp_records(
                0x00010002, served, UUID.from_16_bits(0x1101))

    def on_connection(self, connection):
        self.connection = connection

    def on_dlc(self, dlc):
        log.info('Huawei control channel open')
        dlc.sink = lambda data: self.on_data(dlc, data)

    def on_data(self, dlc, data):
        command, params = struct.unpack('>H', data[4:6])[0], data[6:-2]
        log.info('Huawei control: %04X %s', command, params.hex())
        if self.silent:
            return
        if self.control and self.on_control(dlc, command, params):
            return
        if command == 0x2BA3:
            dlc.write(huawei_packet(command, [(2, bytes([self.mode]))]))
        elif command == 0x2B2F:
            dlc.write(huawei_packet(command, [(1, bytes([self.dual]))]))
        elif command == 0x2B6C and params[:1] == b'\x01':
            self.low_latency = params[2]
            dlc.write(huawei_packet(command, [(2, bytes([self.low_latency]))]))
        elif command == 0x2B6C:
            dlc.write(huawei_packet(command, [(2, bytes([self.low_latency]))]))
        elif command == 0x2B31:
            # The phone has a name and an address, which BlueCaster does not log
            dlc.write(huawei_packet(command, [(2, b'\x02'), (3, b'\x00'), (4, b'\xAA' * 6), (5, b'\x09'),
                                              (9, b'Emulated phone')]))
            dlc.write(huawei_packet(command, [(2, b'\x02'), (3, b'\x01'), (4, b'\xBB' * 6), (5, b'\x01'),
                                              (9, b'BlueCaster')]))
        elif command == 0x2BA2:
            self.mode = params[2]
            self.ldac = self.mode == 1 and not self.no_ldac
            if self.drop:
                asyncio.ensure_future(self.connection.disconnect())

    def on_control(self, dlc, command, params):
        """The settings of --huawei-control; False: not one of them."""
        done = [(0x7F, (100000).to_bytes(4, 'big'))]
        if command == 0x0107:
            dlc.write(huawei_packet(command, [(2, b'\x01\x49'), (15, b'EMU00001')]))
        elif command == 0x0108:
            dlc.write(huawei_packet(command, [(1, b'\x46'), (2, bytes([80, 60, 40])), (3, b'\x00\x01\x00')]))
        elif command == 0x2B2A:
            dlc.write(huawei_packet(command, [(1, bytes(self.noise))]))
        elif command == 0x2B04:
            mode, level = params[2], params[3]
            self.noise = [self.noise[0] if level == 0xFF else level, mode]
            log.info('Huawei control: noise control mode %d level %d', mode, self.noise[0])
            dlc.write(huawei_packet(command, [(2, b'\x00')]))
        elif command == 0x2B4A:
            dlc.write(huawei_packet(command, [(1, b'\x01'), (2, bytes([self.preset])),
                                              (3, b'\x02\x03\x05\x09\xFF')]))
        elif command == 0x2B49:
            self.preset = params[2]
            dlc.write(huawei_packet(command, done))
        elif command == 0x2B2E:
            self.dual = params[2]
            dlc.write(huawei_packet(command, done))
        else:
            return False
        return True


def oppo_packet(command, sequence, payload):
    """A packet of the earbuds' protocol (app/src/crates/core/src/vendor/oppo.rs)."""
    return b'\xAA' + bytes([7 + len(payload)]) + b'\0\0' + struct.pack('<HBH', command, sequence, len(payload)) + payload


class OppoEarbuds:
    """The HeyMelody service of Enco Free4 earbuds: LHDC V5 is listed without
    its 400 kbps limit from the connection after a write that asks for
    Hi-Res, also when the read reported it on already (set from a phone, as
    issue #237's earbuds). drop: the earbuds end the link at the write.
    product: what they report. no_change: the write is taken, and the limit
    stays. spatial: spatial audio is on. no_write: the capabilities list
    no feature write. control: the capabilities list the battery, noise
    control and equalizer reads too, answered (noise off, preset 0)."""

    PRODUCT = 0x068C10
    # Writing features and reading the codec, and with codec_write the codec
    CAPABILITIES = 1 << 7 | 1 << 17

    def __init__(self, device, hi_res, drop, product, no_change, spatial, codec_write, no_write, control=False):
        self.hi_res, self.drop, self.no_change = int(hi_res), drop, no_change
        self.spatial, self.product = int(spatial), product or self.PRODUCT
        self.capabilities = self.CAPABILITIES | (1 << 37 if codec_write else 0)
        if control:
            self.capabilities |= 1 << 1 | 1 << 8 | 1 << 10
        if no_write:
            self.capabilities &= ~(1 << 7)
        self.unlimited = False
        self.connection = None
        device.on('connection', self.on_connection)
        served = Server(device).listen(self.on_dlc, 0)
        device.sdp_service_records[0x00010003] = make_service_sdp_records(
            0x00010003, served, UUID('0000079A-D102-11E1-9B23-00025B00A5A5'))

    def on_connection(self, connection):
        self.connection = connection

    def on_dlc(self, dlc):
        log.info('OPPO control channel open')
        dlc.sink = lambda data: self.on_data(dlc, data)

    def on_data(self, dlc, data):
        command, sequence, length = struct.unpack('<HBH', data[4:9])
        payload = data[9:9 + length]
        log.info('OPPO control: %04X %s', command, payload.hex())
        reply = lambda answer: dlc.write(oppo_packet(command | 0x8000, sequence, answer))
        if command == 0x0100:
            reply(b'\0' + self.capabilities.to_bytes(6, 'little'))
        elif command == 0x0103:
            reply(b'\0' + self.product.to_bytes(3, 'little'))
        elif command == 0x010D:
            reply(bytes([0, 3, 0x11, 1, 0x18, self.hi_res, 0x1B, self.spatial]))
        elif command == 0x0114:
            reply(bytes([0, 8]))
        elif command == 0x0106 and self.capabilities & 1 << 1:
            reply(bytes([0, 2, 1, 0x50, 2, 0x52]))
        elif command == 0x010C and self.capabilities & 1 << 8:
            reply(bytes([0, 1, 1, 0x08, 0x00]))
        elif command == 0x010F and self.capabilities & 1 << 10:
            reply(bytes([0, 0]))
        elif command in (0x0403, 0x041A):
            on = command == 0x041A or payload[1] == 1
            self.hi_res = int(on)
            self.unlimited = on and not self.no_change
            if self.drop:
                asyncio.ensure_future(self.connection.disconnect())
            else:
                reply(b'\0')


def vivo_packet(version, vendor, command, payload):
    """A packet of the earbuds' protocol (app/src/crates/core/src/vendor/vivo.rs)."""
    return bytes([0xFF, version, 0, len(payload)]) + struct.pack('>HH', vendor, command) + payload


class VivoEarbuds:
    """The control service of vivo TWS earbuds: game mode as given. They ask
    for the time after the handshake, as real ones do. drop: the earbuds end
    the link at a write. on_game: called with each game mode written.
    game_lost: game mode goes off when the classic link ends (issue #947).
    They report a TWS 4's model, its noise payload (noise cancellation), the
    batteries and a preset when asked."""

    def __init__(self, device, game, drop, on_game=None, game_lost=False):
        self.game, self.drop, self.on_game, self.game_lost = int(game), drop, on_game, game_lost
        self.noise = 0
        self.connection = None
        self.buf = b''
        device.on('connection', self.on_connection)
        served = Server(device).listen(self.on_dlc, 0)
        device.sdp_service_records[0x00010007] = make_service_sdp_records(
            0x00010007, served, UUID('00000837-D102-11E1-9B23-00025B00A5A5'))

    def on_connection(self, connection):
        if connection.transport != BT_BR_EDR_TRANSPORT:
            return
        self.connection = connection
        if self.game_lost:
            connection.on('disconnection', lambda *_: self.lose_game())

    def lose_game(self):
        if self.game:
            log.info('vivo control: game mode lost with the link')
        self.game = 0

    def on_dlc(self, dlc):
        log.info('vivo control channel open')
        self.buf = b''
        dlc.sink = lambda data: self.on_data(dlc, data)

    def on_data(self, dlc, data):
        self.buf += data
        while len(self.buf) >= 8:
            length = self.buf[3]
            if len(self.buf) < 8 + length:
                return
            vendor, command = struct.unpack('>HH', self.buf[4:8])
            payload, self.buf = self.buf[8:8 + length], self.buf[8 + length:]
            log.info('vivo control: %04X/%04X %s', vendor, command, payload.hex())
            if vendor == 0x000A and command == 0x0300:
                dlc.write(vivo_packet(4, 0x000A, 0x8300, b'\0'))
                dlc.write(vivo_packet(3, 0x001B, 0x8509, b''))
            elif command == 0x0251:
                dlc.write(vivo_packet(3, 0x001B, 0x8251, bytes([0, self.game])))
            elif command == 0x021B:
                dlc.write(vivo_packet(3, 0x001B, 0x821B, b'\0\x08DPD2327A\x07QCC3081'))
            elif command == 0x0230:
                dlc.write(vivo_packet(3, 0x001B, 0x8230, bytes([0, self.noise, 3, 1])))
            elif command == 0x0207:
                dlc.write(vivo_packet(3, 0x001B, 0x8207, bytes([0, 0x53, 0x52, 0x5F, 0])))
            elif command == 0x0218:
                dlc.write(vivo_packet(3, 0x001B, 0x8218, bytes([0, 2])))
            elif command == 0x0151:
                self.game = payload[0]
                if self.on_game:
                    self.on_game(self.game)
                if self.drop:
                    asyncio.ensure_future(self.connection.disconnect())
                else:
                    dlc.write(vivo_packet(3, 0x001B, 0x8151, bytes([0, self.game])))


def sony_frame(kind, seq, payload):
    """A frame of the headphones' protocol (app/src/crates/core/src/vendor/sony.rs)."""
    body = bytes([kind, seq]) + struct.pack('>I', len(payload)) + payload
    body += bytes([sum(body) & 0xFF])
    escaped = b''.join(bytes([0x3D, b & 0xEF]) if b in (0x3C, 0x3D, 0x3E) else bytes([b]) for b in body)
    return b'\x3E' + escaped + b'\x3C'


def sony_unframe(escaped):
    """(type, sequence, payload) of what was between the markers, or None."""
    body, i = bytearray(), 0
    while i < len(escaped):
        if escaped[i] == 0x3D:
            if i + 1 >= len(escaped) or escaped[i + 1] not in (0x2C, 0x2D, 0x2E):
                return None
            body.append(escaped[i + 1] | 0x10)
            i += 2
        else:
            body.append(escaped[i])
            i += 1
    if len(body) < 7 or sum(body[:-1]) & 0xFF != body[-1]:
        return None
    length = struct.unpack('>I', bytes(body[2:6]))[0]
    payload = bytes(body[6:-1])
    return (body[0], body[1], payload) if len(payload) == length else None


class SonyHeadphones:
    """The control service of Sony headphones, first (v1) or second (v2)
    generation: LDAC is listed while the connection mode is sound quality
    (0). Each command is acknowledged with the other sequence bit, and the
    host's ACKs are checked. silent: nothing answered, not even an ACK.
    no_ldac: the mode changes, LDAC is never listed (multipoint on).
    restart: a mode write raises the alert that asks to confirm it; on yes
    the mode changes and the headphones drop the link and answer no
    page for RESTART_SECONDS. nc (v2): noise control (setting 17), off at
    first; a write is told back in a notification. eq (v2): the equalizer
    (LinkBuds Clip's presets, 10 custom bands) at Off, and a multipoint
    general setting (slot D2) on; a multipoint write asks to confirm it
    first."""

    UUIDS = {'v2': '956C7B26-D49A-4BA8-B03F-B17D393CB6E2', 'v1': '96CC203E-5068-46AD-B32D-E316F5E069BA'}

    def __init__(self, device, generation, mode_on, silent, no_ldac, restart, nc=False, eq=False):
        self.device, self.v2 = device, generation == 'v2'
        self.nc = bytes([0x01, 0x00, 0x00, 0x00, 0x00]) if nc else None
        self.eq = eq
        self.preset, self.curve = 0x00, bytes([0x06] * 10)
        self.multipoint, self.mp_pending = True, None
        self.mode, self.silent, self.no_ldac, self.restart = 0 if mode_on else 1, silent, no_ldac, restart
        self.connection = None
        self.buf = b''
        self.seq = 0          # this side's bit
        self.host_seq = None  # the bit the host's next command should carry
        self.pending = None   # a mode write waiting for the alert's answer
        device.on('connection', self.on_connection)
        served = Server(device).listen(self.on_dlc, 0)
        device.sdp_service_records[0x00010008] = make_service_sdp_records(
            0x00010008, served, UUID(self.UUIDS[generation]))

    @property
    def ldac(self):
        return self.mode == 0 and not self.no_ldac

    def on_connection(self, connection):
        self.connection = connection

    def on_dlc(self, dlc):
        log.info('Sony control channel open')
        self.buf, self.host_seq = b'', None
        dlc.sink = lambda data: self.on_data(dlc, data)

    def send(self, dlc, payload):
        dlc.write(sony_frame(0x0C, self.seq, payload))

    def on_data(self, dlc, data):
        self.buf += data
        while True:
            start = self.buf.find(b'\x3E')
            end = self.buf.find(b'\x3C', start + 1)
            if start < 0 or end < 0:
                return
            frame, self.buf = sony_unframe(self.buf[start + 1:end]), self.buf[end + 1:]
            if frame is None:
                log.info('Sony control: broken frame')
                continue
            kind, seq, payload = frame
            if kind == 0x01:
                if seq != 1 - self.seq:
                    log.info('Sony control: bad ACK %d', seq)
                else:
                    log.info('Sony control: ACK')
                    self.seq = seq
                continue
            log.info('Sony control: %02X %s', kind, payload.hex())
            if self.silent:
                continue
            if self.host_seq is not None and seq != self.host_seq:
                log.info('Sony control: host sequence wrong (%d)', seq)
            self.host_seq = 1 - seq
            dlc.write(sony_frame(0x01, 1 - seq, b''))
            if kind == 0x0C:
                self.on_command(dlc, payload)

    def on_command(self, dlc, p):
        mode_type = 0x02 if self.v2 else 0x01
        if p[:2] == b'\x00\x00':
            self.send(dlc, b'\x01\x00\x03\x00\x00\x00\x00\x00' if self.v2 else b'\x01\x00\x40\x10')
            # A notification of its own (the codec in use), which the host must acknowledge
            asyncio.get_event_loop().call_later(0.2, lambda: self.send(dlc, b'\x15\x02\x01' if self.v2 else b'\x1B\x00\x01'))
        elif p[:2] == b'\x06\x00':
            if self.v2:
                functions = ([0x20, 0x12, 0xE3, 0xE2, 0x90, 0x61] + ([0x6B] if self.nc else [])
                             + ([0x50, 0xD2] if self.eq else []))
                self.send(dlc, bytes([0x07, 0x00, len(functions)]) + b''.join(bytes([f, 0]) for f in functions))
            else:
                functions = [0x11, 0x13, 0xE1, 0xE2, 0x61]
                self.send(dlc, bytes([0x07, 0x00, len(functions)]) + bytes(functions))
        elif p[0] == 0x94:
            log.info('Sony control: alerts on')
        elif self.eq and p == b'\x50\x00\x01':
            self.send(dlc, bytes.fromhex('51 00 0A 0D 08 00 00 30 00 31 00 32 00 33 00 A0 00 A1 00 A2 00'))
        elif self.eq and p == b'\x5A\x00':
            hz = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]
            self.send(dlc, b'\x5B\x00\x0A' + b''.join(b'\x01' + h.to_bytes(2, 'big') if h < 1000
                                                         else b'\x02' + (h // 1000).to_bytes(2, 'big') for h in hz))
        elif self.eq and p == b'\x56\x00':
            self.send(dlc, bytes([0x57, 0x00, self.preset, 0x0A]) + self.curve)
        elif self.eq and p[:2] == b'\x58\x00' and len(p) >= 4:
            if p[2] == 0xA0 and len(p) == 4 + p[3]:
                self.preset, self.curve = 0xA0, p[4:]
            else:
                self.preset = p[2]
            log.info('Sony control: equalizer preset %02X, curve %s', self.preset, self.curve.hex())
            self.send(dlc, bytes([0x59, 0x00, self.preset, 0x0A]) + self.curve)
        elif self.eq and p == b'\xD0\xD2\x01':
            out = b'\xD1\xD2\x00\x01'
            for s in (b'MULTIPOINT_SETTING', b'MULTIPOINT_SETTING_SUMMARY_LDAC_AVAILABLE'):
                out += bytes([len(s)]) + s
            self.send(dlc, out)
        elif self.eq and p == b'\xD6\xD2':
            self.send(dlc, bytes([0xD7, 0xD2, 0x00, 0x00 if self.multipoint else 0x01]))
        elif self.eq and p[:3] == b'\xD8\xD2\x00' and len(p) == 4:
            self.mp_pending = p[3] == 0x00
            self.send(dlc, b'\x99\x00\x07\x01')
        elif self.eq and p[0] == 0x98 and self.mp_pending is not None:
            if p[3:4] == b'\x01':
                self.multipoint = self.mp_pending
                log.info('Sony control: multipoint %s', 'on' if self.multipoint else 'off')
                self.send(dlc, bytes([0xD9, 0xD2, 0x00, 0x00 if self.multipoint else 0x01]))
            self.mp_pending = None
        elif self.nc and p == b'\x66\x17':
            self.send(dlc, b'\x67\x17' + self.nc)
        elif self.nc and p[:2] == b'\x68\x17' and len(p) == 7:
            self.nc = p[2:]
            log.info('Sony control: noise control %s', self.nc.hex())
            self.send(dlc, b'\x69\x17' + self.nc)
        elif p[:2] == bytes([0xE2, mode_type]):
            self.send(dlc, bytes([0xE3, mode_type, 0x00, 0x00]))
        elif p[:2] == bytes([0xE6, mode_type]):
            self.send(dlc, bytes([0xE7, mode_type]) + (b'\x00' if not self.v2 else b'') + bytes([self.mode]))
        elif p[:2] == bytes([0xE8, mode_type]):
            value = p[-1]
            if self.restart:
                self.pending = value
                self.send(dlc, bytes([0x99, 0x00 if self.v2 else 0x01, 0x00 if self.v2 else 0x01, 0x01]))
            else:
                self.mode = value
                self.send(dlc, bytes([0xE9, mode_type]) + (b'\x00' if not self.v2 else b'') + bytes([self.mode]))
        elif p[0] == 0x98:
            if self.pending is not None and p[3] == 0x01:
                self.mode, self.pending = self.pending, None
                log.info('Sony control: restarting for connection mode %d', self.mode)
                asyncio.ensure_future(self.restart_link())

    async def restart_link(self):
        await asyncio.sleep(0.2)
        await restart_headphones(self.device, self.connection, 'Sony')


def nothing_crc(data):
    """CRC-16/MODBUS (app/src/crates/core/src/vendor/nothing.rs)."""
    crc = 0xFFFF
    for b in data:
        crc ^= b
        for _ in range(8):
            crc = (crc >> 1) ^ 0xA001 if crc & 1 else crc >> 1
    return crc


def nothing_frame(command, seq, payload, control=0x0160):
    """A frame of the earbuds' protocol, with the CRC (control bit 0x0020)."""
    frame = b'\x55' + struct.pack('<HHHB', control, command, len(payload), seq) + payload
    return frame + struct.pack('<H', nothing_crc(frame)) if control & 0x0020 else frame


class NothingEarbuds:
    """The control service of Nothing earbuds: LDAC is listed while the
    hi-res codec setting is 2, LHDC V5 while it is 1. A write is
    acknowledged and the control channel closed. model: the model code
    reported. silent: nothing answered. no_codec: the setting changes, no
    codec is ever listed. restart: after a write the earbuds drop the link
    and answer no page for RESTART_SECONDS. A frame without a CRC makes them
    ignore writes for the rest of the connection, as real ones do."""

    UUID = 'AEAC4A03-DFF5-498F-843A-34487CF133EB'

    def __init__(self, device, value, model, silent, no_codec, restart):
        self.device, self.value, self.model = device, value, model
        self.silent, self.no_codec, self.restart = silent, no_codec, restart
        self.connection = None
        self.buf = b''
        self.no_crc = False
        device.on('connection', self.on_connection)
        served = Server(device).listen(self.on_dlc, 0)
        device.sdp_service_records[0x00010009] = make_service_sdp_records(0x00010009, served, UUID(self.UUID))

    def lists(self, codec):
        return not self.no_codec and (codec, self.value) in (('ldac', 2), ('lhdcv5', 1))

    def on_connection(self, connection):
        self.connection = connection
        self.no_crc = False

    def on_dlc(self, dlc):
        log.info('Nothing control channel open')
        self.buf = b''
        dlc.sink = lambda data: self.on_data(dlc, data)

    def on_data(self, dlc, data):
        self.buf += data
        while True:
            start = self.buf.find(b'\x55')
            if start < 0:
                self.buf = b''
                return
            self.buf = self.buf[start:]
            if len(self.buf) < 8:
                return
            control, command, length, seq = struct.unpack('<HHHB', self.buf[1:8])
            with_crc = bool(control & 0x0020)
            total = 8 + length + (2 if with_crc else 0)
            if len(self.buf) < total:
                return
            frame, self.buf = self.buf[:total], self.buf[total:]
            if not with_crc:
                log.info('Nothing control: frame without CRC')
                self.no_crc = True
            elif struct.unpack('<H', frame[-2:])[0] != nothing_crc(frame[:-2]):
                log.info('Nothing control: bad CRC')
                continue
            payload = frame[8:8 + length]
            log.info('Nothing control: %04X %s', command, payload.hex())
            if not self.silent:
                self.on_command(dlc, command, seq, payload)

    def on_command(self, dlc, command, seq, payload):
        reply = lambda answer: dlc.write(nothing_frame(command & 0x7FFF, seq, answer))
        if command == 0xC001:
            reply(b'4.0')
        elif command == 0xF001:
            reply(b'')
        elif command == 0xC01C:
            reply(struct.pack('<H', self.model))
        elif command == 0xC029:
            reply(bytes([self.value]))
        elif command == 0xF01C:
            reply(b'')
            if self.no_crc:
                log.info('Nothing control: write ignored (a frame without CRC came)')
                return
            self.value = payload[0]
            log.info('Nothing control: hi-res codec now %d', self.value)
            asyncio.ensure_future(self.restart_link() if self.restart else self.close(dlc))

    async def close(self, dlc):
        await asyncio.sleep(0.2)
        await dlc.disconnect()

    async def restart_link(self):
        await asyncio.sleep(0.2)
        await restart_headphones(self.device, self.connection, 'Nothing')


def soundcore_packet(command, body):
    """A packet of the earbuds' protocol, from the earbuds (app/src/crates/core/src/vendor/soundcore.rs)."""
    data = b'\x09\xff\x00\x00\x01' + command + struct.pack('<H', 10 + len(body)) + body
    return data + bytes([sum(data) & 0xFF])


class SoundcoreEarbuds:
    """The control service of Soundcore earbuds: LDAC is listed while its
    setting is on. The service UUID ends in the model's digits. model b3947
    answers the setting's own read and sends the change after a write;
    b3035 reports the setting only in its state (byte 81); b3959 is a model
    without LDAC; b3999 reports it in neither. refuse: the setting's own
    read is refused. silent: nothing answered. no_ldac: the setting changes, LDAC is never
    listed. restart: the earbuds drop the link at a write, without an
    answer, and answer no page for RESTART_SECONDS."""

    PREFIX = '0CF12D31-FAC3-4553-BD80-D6832E7'

    def __init__(self, device, ldac_on, model, silent, no_ldac, restart, refuse=False):
        self.device, self.setting, self.model = device, int(ldac_on), model
        self.silent, self.no_ldac, self.restart, self.refuse = silent, no_ldac, restart, refuse
        self.connection = None
        self.buf = b''
        device.on('connection', self.on_connection)
        served = Server(device).listen(self.on_dlc, 0)
        device.sdp_service_records[0x0001000A] = make_service_sdp_records(
            0x0001000A, served, UUID(self.PREFIX + model.upper()))

    @property
    def ldac(self):
        return self.setting == 1 and not self.no_ldac

    def on_connection(self, connection):
        self.connection = connection

    def on_dlc(self, dlc):
        log.info('Soundcore control channel open')
        self.buf = b''
        dlc.sink = lambda data: self.on_data(dlc, data)

    def state(self):
        serial = self.model[1:].upper().encode() + b'ABCDEF012345'
        if self.model == 'b3035':
            body = bytearray(bytes([4, 0xFF]) + b'01.23' + serial + bytes(95 - 23))
            # 95 bytes: the length byte at 65 leads to the sound mode at 69,
            # LDAC at 81, multipoint (off) at 82
            body[65], body[81] = 4, self.setting
            return bytes(body)
        if self.model == 'b3959':
            body = bytearray(bytes([0, 1, 3, 4, 0, 0]) + b'01.2301.23' + serial + bytes(91 - 32))
            # 91 bytes: the length byte at 54 leads to the sound mode at 64
            body[54] = 10
            return bytes(body)
        return bytes([0, 1, 3, 4, 0, 0]) + b'01.2301.23' + serial + bytes(20)

    def on_data(self, dlc, data):
        self.buf += data
        while len(self.buf) >= 10:
            length = struct.unpack('<H', self.buf[7:9])[0]
            if self.buf[:5] != b'\x08\xee\x00\x00\x00' or length < 10:
                log.info('Soundcore control: broken packet')
                self.buf = b''
                return
            if len(self.buf) < length:
                return
            packet, self.buf = self.buf[:length], self.buf[length:]
            if sum(packet[:-1]) & 0xFF != packet[-1]:
                log.info('Soundcore control: broken packet')
                continue
            command, body = packet[5:7], packet[9:-1]
            log.info('Soundcore control: %s %s', command.hex(), body.hex())
            if not self.silent:
                self.on_command(dlc, command, body)

    def on_command(self, dlc, command, body):
        if command == b'\x01\x01':
            dlc.write(soundcore_packet(command, self.state()))
        elif command == b'\x01\x7f' and self.refuse:
            refused = b'\x09\xff\x00\x00\x00' + command + struct.pack('<H', 10)
            dlc.write(refused + bytes([sum(refused) & 0xFF]))
        elif command == b'\x01\x7f' and self.model == 'b3947':
            dlc.write(soundcore_packet(command, bytes([self.setting])))
        elif command == b'\x01\xff' and len(body) == 1:
            self.setting = body[0]
            if self.restart:
                # No answer: the link drops first
                log.info('Soundcore control: restarting for LDAC %d', self.setting)
                asyncio.ensure_future(self.restart_link())
                return
            dlc.write(soundcore_packet(command, b''))
            if self.model == 'b3947':
                dlc.write(soundcore_packet(b'\x01\x7f', bytes([self.setting])))

    async def restart_link(self):
        await restart_headphones(self.device, self.connection, 'Soundcore')


def earfun_packet(command, payload):
    """A packet of the earbuds' protocol (app/src/crates/core/src/vendor/earfun.rs)."""
    return bytes([0xFF, 0x04, 0x00, len(payload)]) + struct.pack('>HH', 0x000A, command) + payload


class EarfunEarbuds:
    """The serial port service of EarFun earbuds: their codec setting (0x00
    stable connection, 0x01 aptX, 0x03 aptX Adaptive, 0x08 LDAC) decides
    the codecs listed: LDAC with 0x08 only, aptX and aptX HD with 0x01, aptX
    and aptX Adaptive with 0x03. Answers carry the top bit and a status
    byte. silent: nothing answered. no_ldac: the setting changes, LDAC is
    never listed. restart: a write drops the link, and no page is
    answered for RESTART_SECONDS. nc: the Air Pro 4's firmware string and
    noise control too (ambient setting read 0x0315, written 0x0314 without
    an answer; noise cancelling mode 0x033B strong; multipoint 0x0326 off)."""

    VALUES = {'stable': 0x00, 'aptx': 0x01, 'aptxad': 0x03, 'ldac': 0x08}
    CODECS = {'ldac', 'aptx', 'aptxhd', 'aptxad'}
    FIRMWARE = b'TW600-3091_20250919_v0.4.1'

    def __init__(self, device, setting, silent, no_ldac, restart, nc=False):
        self.device, self.value = device, self.VALUES[setting]
        self.silent, self.no_ldac, self.restart, self.nc = silent, no_ldac, restart, nc
        self.ambient = 0
        self.connection = None
        self.buf = b''
        device.on('connection', self.on_connection)
        served = Server(device).listen(self.on_dlc, 0)
        device.sdp_service_records[0x0001000B] = make_service_sdp_records(
            0x0001000B, served, UUID.from_16_bits(0x1101))

    def listed(self, name):
        """Whether the sink lists codec `name` with the setting in force."""
        if self.value == 0x08:
            return name == 'ldac' and not self.no_ldac
        if self.value == 0x01:
            return name in ('aptx', 'aptxhd')
        if self.value in (0x03, 0x13):
            return name in ('aptx', 'aptxad')
        return False

    def on_connection(self, connection):
        self.connection = connection

    def on_dlc(self, dlc):
        log.info('EarFun control channel open')
        self.buf = b''
        dlc.sink = lambda data: self.on_data(dlc, data)

    def on_data(self, dlc, data):
        self.buf += data
        while len(self.buf) >= 8:
            length = self.buf[3]
            if len(self.buf) < 8 + length:
                return
            vendor, command = struct.unpack('>HH', self.buf[4:8])
            payload, self.buf = self.buf[8:8 + length], self.buf[8 + length:]
            log.info('EarFun control: %04X/%04X %s', vendor, command, payload.hex())
            if self.silent or vendor != 0x000A:
                continue
            if self.nc and command == 0x0309:
                dlc.write(earfun_packet(0x8309, b'\0' + self.FIRMWARE))
            elif self.nc and command == 0x0315:
                dlc.write(earfun_packet(0x8315, bytes([0, self.ambient])))
            elif self.nc and command == 0x0314 and payload:
                self.ambient = payload[0]
                log.info('EarFun control: ambient setting %02X', self.ambient)
            elif self.nc and command == 0x033B:
                dlc.write(earfun_packet(0x833B, b'\0\x02'))
            elif self.nc and command == 0x0326:
                dlc.write(earfun_packet(0x8326, b'\0\0'))
            elif command == 0x032F:
                dlc.write(earfun_packet(0x832F, bytes([0, self.value])))
            elif command == 0x032E and payload:
                self.value = payload[0]
                if self.restart:
                    log.info('EarFun control: restarting for codec setting %02X', self.value)
                    asyncio.ensure_future(self.restart_link())
                else:
                    dlc.write(earfun_packet(0x832E, b'\0'))

    async def restart_link(self):
        await asyncio.sleep(0.2)
        await restart_headphones(self.device, self.connection, 'EarFun')


class EchoService:
    """An SPP-style service on a test UUID that sends back what it receives,
    for the IPC's RFCOMM passthrough (rfcomm.open / send / close)."""

    UUID = '5D6A7B8C-0E1F-4A2B-9C3D-4E5F60718293'

    def __init__(self, device):
        served = Server(device).listen(self.on_dlc, 0)
        device.sdp_service_records[0x00010006] = make_service_sdp_records(0x00010006, served, UUID(self.UUID))

    def on_dlc(self, dlc):
        print('echo: channel open', flush=True)
        dlc.sink = lambda data: (print(f'echo: {len(data)} bytes', flush=True), dlc.write(data))
        dlc.on('close', lambda: print('echo: channel closed', flush=True))


def device_id_record(handle, source, vendor, product, protocols=True):
    """A Device ID (PnP Information) record: what BlueCaster tells the
    vendors apart by. Without protocols, a search for L2CAP misses it
    (issue #595)."""
    from bumble.core import BT_L2CAP_PROTOCOL_ID, BT_PNP_INFORMATION_SERVICE, BT_SDP_PROTOCOL_ID
    from bumble.sdp import DataElement, ServiceAttribute
    u16 = DataElement.unsigned_integer_16
    attributes = [
        ServiceAttribute(0x0000, DataElement.unsigned_integer_32(handle)),
        ServiceAttribute(0x0001, DataElement.sequence([DataElement.uuid(BT_PNP_INFORMATION_SERVICE)])),
    ]
    if protocols:
        attributes.append(ServiceAttribute(0x0004, DataElement.sequence([
            DataElement.sequence([DataElement.uuid(BT_L2CAP_PROTOCOL_ID), u16(0x0001)]),
            DataElement.sequence([DataElement.uuid(BT_SDP_PROTOCOL_ID)]),
        ])))
    return attributes + [
        ServiceAttribute(0x0200, u16(0x0103)),
        ServiceAttribute(0x0201, u16(vendor)),
        ServiceAttribute(0x0202, u16(product)),
        ServiceAttribute(0x0203, u16(0x0100)),
        ServiceAttribute(0x0204, DataElement.boolean(True)),
        ServiceAttribute(0x0205, u16(source)),
    ]


def device_id_arg(text):
    if text == 'none':
        return ()
    source, vendor, product = (int(x, 16) for x in text.split(':'))
    return source, vendor, product


class AirPodsEarbuds:
    """The control channel of AirPods on classic L2CAP PSM 0x1001, written from
    a fact sheet on the AirPods control protocol. Answers the host's connect,
    and once notifications are asked for reports the battery (left 75 %
    charging, right 80 %, case 30 %; a second report 1 s later: right 79 %,
    the case gone), both buds in the ear, the device info and the listening
    mode. A listening mode the model has is set and echoed; Adaptive without
    the host's features, or with adaptive_refused, is echoed as the mode in
    force. A model without listening modes answers a set with nothing.
    opens: the earbuds open the channel themselves (and take none of the
    host's); silent_connect: no connect answer. Lines start with 'AirPods:'."""

    PSM = 0x1001
    # Model number, listening modes (1 off, 2 noise cancellation,
    # 3 transparency, 4 adaptive)
    # A0000 and A0001 are in no table: a model released later
    MODELS = {'pro2': ('A3048', (1, 2, 3, 4)), 'pro': ('A2084', (1, 2, 3)), 'plain': ('A0000', ()),
              'new': ('A0001', (1, 2, 3))}

    def __init__(self, device, model, opens, silent_connect, adaptive_refused):
        self.model, self.modes = self.MODELS[model]
        self.silent_connect, self.adaptive_refused = silent_connect, adaptive_refused
        self.mode = self.modes[0] if self.modes else None
        self.features = False
        self.channel = None
        if opens:
            device.on('connection', lambda connection: asyncio.ensure_future(self.open(connection)))
        else:
            device.create_l2cap_server(spec=l2cap.ClassicChannelSpec(psm=self.PSM), handler=self.on_channel)

    async def open(self, connection):
        down = []
        connection.on('disconnection', lambda _reason: down.append(True))
        # Until the host listens (it does once it streams)
        await asyncio.sleep(2)
        for _ in range(40):
            if self.channel is not None or down:
                return
            try:
                channel = await connection.create_l2cap_channel(spec=l2cap.ClassicChannelSpec(psm=self.PSM))
            except Exception as e:  # refused while nobody listens
                log.info('AirPods: open refused (%s)', e)
                await asyncio.sleep(0.5)
                continue
            print('AirPods: opened the channel', flush=True)
            self.on_channel(channel)
            return

    def on_channel(self, channel):
        print('AirPods: channel open', flush=True)
        self.channel = channel
        channel.sink = self.on_data
        channel.on('close', lambda: (print('AirPods: channel closed', flush=True), setattr(self, 'channel', None)))

    def send(self, opcode, payload):
        if self.channel is not None:
            self.channel.write(bytes([4, 0, 4, 0]) + struct.pack('<H', opcode) + bytes(payload))

    def battery(self, cells):
        payload = bytes([len(cells)])
        for part, level, state in cells:
            payload += bytes([part, 1, level, state, 1])
        self.send(0x0004, payload)

    def on_data(self, data):
        if data[:4] == bytes([0, 0, 4, 0]):
            print(f'AirPods: connect {data[4:8].hex()}', flush=True)
            if not self.silent_connect:
                self.channel.write(bytes.fromhex('01000400 0000 0100 0200 0500494E0500A54F'))
            return
        if len(data) < 6 or data[:4] != bytes([4, 0, 4, 0]):
            print(f'AirPods: unknown packet {data.hex()}', flush=True)
            return
        opcode = struct.unpack('<H', data[4:6])[0]
        payload = data[6:]
        if opcode == 0x004D:
            self.features = True
            print(f'AirPods: host features {payload.hex()}', flush=True)
        elif opcode == 0x000F:
            print(f'AirPods: notifications {payload.hex()}', flush=True)
            asyncio.ensure_future(self.report())
        elif opcode == 0x0009 and len(payload) >= 2 and payload[0] == 0x0D:
            wanted = payload[1]
            if not self.modes:
                print(f'AirPods: listening mode {wanted} ignored', flush=True)
                return
            if wanted in self.modes and not (wanted == 4 and (self.adaptive_refused or not self.features)):
                self.mode = wanted
                print(f'AirPods: listening mode set to {wanted}', flush=True)
            else:
                print(f'AirPods: listening mode {wanted} refused', flush=True)
            self.send(0x0009, [0x0D, self.mode, 0, 0, 0])
        else:
            print(f'AirPods: opcode {opcode:04X} {payload.hex()}', flush=True)

    async def report(self):
        self.battery([(0x04, 75, 0x01), (0x02, 80, 0x02), (0x08, 30, 0x02)])
        self.send(0x0006, [0x00, 0x00])
        name = b'Test AirPods'
        self.send(0x001D, bytes.fromhex('02D5000400') + name + b'\0' + self.model.encode() + b'\0Apple Inc.\0')
        if self.mode is not None:
            self.send(0x0009, [0x0D, self.mode, 0, 0, 0])
        await asyncio.sleep(1)
        self.battery([(0x02, 79, 0x02), (0x04, 75, 0x01), (0x08, 0, 0x04)])
        print('AirPods: reported', flush=True)


class TozoEarbuds:
    """TOZO earbuds' control over LE (issue #867): GATT service 0xB610,
    frames written without response to 0xB611, answers notified by 0xB612,
    at the classic (public) address. A frame is op, id, length, payload and
    the sum of the payload bytes: op 00 reads, 10 writes (answered with a
    status, 00), 20 is a notice. Once the answers are subscribed to, a burst
    of state frames comes first, as from real earbuds. Six noise modes as the
    NC9 Pro reports them in 0x30 (0 off, 1 noise cancelling, 2 transparency,
    3 wind, 4 leisure, 6 adaptive), each by its own switch's write; a mode
    write takes effect MODE_DELAY later, a read before that gives the old
    one. A write of multipoint (0x25) or LDAC (0x29) drops the LE link, as
    on some earbuds."""

    MODE_DELAY = 0.3
    MODE_SWITCHES = {0x04: 1, 0x05: 2, 0x07: 3, 0x08: 4, 0x11: 6}
    DROPS_LINK = (0x25, 0x29)

    def __init__(self, device):
        from bumble.gatt import Characteristic, CharacteristicValue, Service
        self.device = device
        self.mode = 0
        self.gains = bytes(10)
        self.answers = Characteristic('B612', Characteristic.Properties.NOTIFY, Characteristic.READABLE, b'')
        command = Characteristic('B611', Characteristic.Properties.WRITE_WITHOUT_RESPONSE, Characteristic.WRITEABLE,
                                 CharacteristicValue(write=self.on_write))
        device.add_service(Service('B610', [command, self.answers]))
        self.answers.on('subscription', self.on_subscription)
        device.on('connection', self.on_connection)

    @staticmethod
    def frame(op, ident, payload=b''):
        return bytes([op, ident, len(payload)]) + payload + bytes([sum(payload) & 0xFF])

    def on_connection(self, connection):
        if connection.transport == BT_BR_EDR_TRANSPORT:
            return
        print('TOZO LE: connected', flush=True)
        connection.on('disconnection', lambda reason: print(f'TOZO LE: disconnected (0x{reason:02X})', flush=True))

    def notify(self, connection, data):
        asyncio.get_running_loop().create_task(self.device.notify_subscriber(connection, self.answers, data))

    def on_subscription(self, connection, notify, _indicate):
        if not notify:
            return
        print('TOZO LE: answers subscribed', flush=True)
        # The burst real earbuds send: the mode, the batteries, a notice
        for data in (self.frame(0x00, 0x30, bytes([self.mode])), self.frame(0x00, 0x02, bytes([100, 100])),
                     self.frame(0x20, 0x0D, bytes([1, 3])), self.frame(0x00, 0x30, bytes([self.mode]))):
            self.notify(connection, data)

    def value(self, ident):
        if ident == 0x30:
            return bytes([self.mode])
        if ident in self.MODE_SWITCHES:
            return bytes([int(self.mode == self.MODE_SWITCHES[ident])])
        if ident == 0x0B:
            return self.gains + bytes([0x05, 0x06, 0x07, 0x08, 0x0A, 0x0C, 0x0E, 0x10, 0x12, 0x14])
        return b'\xFF'

    def on_write(self, connection, value):
        value = bytes(value)
        if len(value) < 4 or value[2] + 4 != len(value) or sum(value[3:-1]) & 0xFF != value[-1]:
            print(f'TOZO control: broken frame {value.hex(" ")}', flush=True)
            return
        op, ident, payload = value[0], value[1], value[3:-1]
        if op == 0x00:
            print(f'TOZO control: read {ident:02X}', flush=True)
            self.notify(connection, self.frame(0x00, ident, self.value(ident)))
            return
        if op != 0x10:
            print(f'TOZO control: op {op:02X} not known', flush=True)
            return
        print(f'TOZO control: write {ident:02X} {payload.hex(" ")}', flush=True)
        if ident in self.DROPS_LINK:
            print('TOZO control: a write that drops the LE link', flush=True)
            asyncio.get_running_loop().create_task(
                connection.disconnect(hci.HCI_REMOTE_USER_TERMINATED_CONNECTION_ERROR))
            return
        self.notify(connection, self.frame(0x10, ident, b'\x00'))
        if ident in self.MODE_SWITCHES and payload in (b'\x00', b'\x01'):
            mode = self.MODE_SWITCHES[ident] if payload == b'\x01' else 0

            def take():
                self.mode = mode
                print(f'TOZO control: noise mode {mode}', flush=True)
            asyncio.get_running_loop().call_later(self.MODE_DELAY, take)
        elif ident == 0x0B and len(payload) == 21:
            self.gains = payload[:10]


def add_le_audio_gatt(device, name, ascs):
    """LE Audio in the GATT services only (issue #814: vivo TWS 5 Pro): PACS,
    ASCS and CAS of le_audio/bap.py, or (ascs False) the Battery Service
    alone. Reads of them need no encryption here; BlueCaster encrypts first."""
    if not ascs:
        from bumble.profiles.battery_service import BatteryService
        device.add_service(BatteryService(lambda _: 80))
        print('LE GATT: Battery Service only', flush=True)
        return
    from le_audio import bap
    from le_audio.sink import SinkContext
    sink = SinkContext(index=0, address=str(device.public_address), name=name, locations=0x3, sink_ases=2,
                       channel_counts=[1, 2], device=device)
    bap.configure_sink(sink, argparse.Namespace())
    print('LE GATT: PACS, ASCS and CAS', flush=True)


async def advertise_le_audio_gatt(device, name):
    """vivo TWS 5 Pro over LE: connectable at the classic address, vivo's
    company data and the name, no LE Audio UUID"""
    name = name.encode()[:20]
    data = bytes([2, 0x01, 0x06, 5, 0xFF, 0x37, 0x08, 0x01, 0x02, len(name) + 1, 0x09]) + name
    await device.start_advertising(own_address_type=hci.OwnAddressType.PUBLIC, auto_restart=True,
                                   advertising_data=data)
    device.on('connection', lambda c: c.transport != BT_BR_EDR_TRANSPORT and print(
        'LE GATT: LE connection', flush=True))
    print('LE GATT: advertising without LE Audio', flush=True)


async def advertise_le_audio(device, name):
    """Over LE at the classic address: a CAS general announcement and the
    name (in place of what it advertised)"""
    await device.stop_advertising()
    name = name.encode()[:21]
    data = bytes([2, 0x01, 0x06, 4, 0x16, 0x53, 0x18, 0x00, len(name) + 1, 0x09]) + name
    await device.start_advertising(own_address_type=hci.OwnAddressType.PUBLIC, auto_restart=True,
                                   advertising_data=data)
    print('advertising LE Audio (CAS)', flush=True)


async def advertise_tozo(device):
    """TOZO earbuds advertise connectable at their classic address, with
    their manufacturer data: that address, a model mark and "WR" """
    address = bytes(reversed(bytes(device.public_address)))
    data = bytes([2, 0x01, 0x06, 11, 0xFF]) + address + bytes([0x16]) + b'WR' + bytes([0x0E])
    await device.start_advertising(own_address_type=hci.OwnAddressType.PUBLIC, auto_restart=True,
                                   advertising_data=data)
    print('TOZO LE: advertising', flush=True)


def refuse_dual_channel(sink):
    """The SBC endpoint lists dual channel but rejects a SET_CONFIGURATION
    with it, as some headsets do (SBC XQ then has to fall back to SBC)."""
    accept = sink.on_set_configuration_command

    async def on_set_configuration_command(configuration):
        for capability in configuration:
            if (isinstance(capability, MediaCodecCapabilities)
                    and capability.media_codec_type == A2DP_SBC_CODEC_TYPE
                    and bytes(capability.media_codec_information)[0] & 0x0F
                    == SbcMediaCodecInformation.ChannelMode.DUAL_CHANNEL):
                log.info('refusing a dual channel SBC configuration')
                return Set_Configuration_Reject(
                    service_category=AVDTP_MEDIA_CODEC_SERVICE_CATEGORY,
                    error_code=AVDTP_UNSUPPORTED_CONFIGURATION_ERROR,
                )
        return await accept(configuration)

    sink.on_set_configuration_command = on_set_configuration_command


async def main(args):
    link = LocalLink()
    if args.le_link_key or args.asha or args.tozo or args.le_audio_gatt:
        # LE data from the address the connection uses (BTstack connects with
        # its public one), as for the LE Audio sinks
        from le_audio.controller import LeLocalLink
        link = LeLocalLink()
    transport = await open_transport(f'tcp-server:127.0.0.1:{args.port}')
    controller_class = EmuController
    if args.hfp:
        from hfp_audio import HfpEmuController  # SCO between the controllers
        controller_class = HfpEmuController
    bluecaster_controller = controller_class(
        'BlueCaster',
        host_source=transport.source,
        host_sink=transport.sink,
        link=link,
        public_address=BLUECASTER_ADDRESS,
    )
    bluecaster_controller.disconnect_delay = args.disconnect_delay
    bluecaster_controller.le_drop_first = args.le_drop_first and int(args.le_drop_first, 16)
    bluecaster_controller.encryption_change_delay = args.encryption_change_delay
    bluecaster_controller.silent_remote_version = args.silent_remote_version
    if args.link_policy_delay is not None:
        bluecaster_controller.link_policy_delay = args.link_policy_delay
        bluecaster_controller.supported_commands = bluecaster_controller.supported_commands | {
            hci.HCI_WRITE_LINK_POLICY_SETTINGS_COMMAND,
        }
    # --phone: BTstack makes the PC discoverable (inquiry scan) only on a
    # controller that lists BR/EDR, as a real adapter
    if args.dual_mode or args.asha or args.phone:
        bluecaster_controller.lmp_features = DUAL_MODE_FEATURES
    sink_controller = controller_class('SINK', link=link, public_address=args.sink_address)
    if args.ssp_host:
        # Secure Simple Pairing in the controller's features and (page 1,
        # bit 0) the host's, as real headphones report it. BTstack's Security
        # Mode 4 check drops a link only for such a device.
        sink_controller.lmp_features |= hci.LmpFeatureMask.SECURE_SIMPLE_PAIRING_CONTROLLER_SUPPORT | (1 << 64)
        # ...and in BlueCaster's controller, as a real adapter: BTstack checks
        # both sides
        bluecaster_controller.lmp_features |= hci.LmpFeatureMask.SECURE_SIMPLE_PAIRING_CONTROLLER_SUPPORT
        sink_controller.lmp_features_max_page_number = max(sink_controller.lmp_features_max_page_number, 1)
        # BTstack reads page 1 only with the command in the supported ones
        bluecaster_controller.supported_commands = bluecaster_controller.supported_commands | {
            hci.HCI_READ_REMOTE_EXTENDED_FEATURES_COMMAND,
        }
        # A later connection authenticates with the stored link key, as
        # with paired headphones
        bluecaster_controller.link_key_request = True
    if args.hfp:
        from hfp_audio import VOICE_LMP_FEATURES
        bluecaster_controller.lmp_features |= VOICE_LMP_FEATURES
    sink_controller.eir_name = not args.no_eir_name
    host = Host(sink_controller, AsyncPipeSink(sink_controller))
    if args.capture:
        host.snooper = PacketLoggerSnooper(args.capture)
    device = Device(name=args.name, address=args.sink_address, host=host)
    device.emu_controller = sink_controller  # restart_headphones
    device.classic_enabled = True
    device.class_of_device = 0x240404  # Audio / Video, wearable headset
    device.sdp_service_records = {
        0x00010001: make_audio_sink_service_sdp_records(0x00010001)
    }
    if args.hfp:
        from hfp_audio import HfSide
        HfSide(device, args.hfp, sink_controller, early_at=args.hfp_early_at)
    if args.avrcp_keys:
        AvrcpKeys(device, args.avrcp_keys, args.avrcp_key)
    huawei = None
    if args.huawei:
        huawei = HuaweiEarbuds(device, args.huawei == 'on', args.huawei_drop, args.huawei_silent,
                               args.huawei_no_ldac, args.huawei_channel, args.huawei_control)
    if args.echo:
        EchoService(device)
    oppo = None
    if args.oppo:
        oppo = OppoEarbuds(device, args.oppo == 'on', args.oppo_drop, args.oppo_product, args.oppo_no_change,
                           args.oppo_spatial, args.oppo_codec_write, args.oppo_no_write, args.oppo_control)
    if args.vivo:
        on_game = None
        if args.vivo_le_audio_adv:
            # LE Audio in their adverts once game mode is on
            def on_game(game):
                if game == 1:
                    asyncio.ensure_future(advertise_le_audio(device, args.name))
        VivoEarbuds(device, args.vivo == 'on', args.vivo_drop, on_game, args.vivo_game_lost)
    sony = None
    if args.sony:
        sony = SonyHeadphones(device, args.sony_generation, args.sony == 'on', args.sony_silent, args.sony_no_ldac,
                              args.sony_restart, args.sony_nc, args.sony_eq)
    nothing = None
    if args.nothing:
        nothing = NothingEarbuds(device, {'standard': 0, 'lhdc': 1, 'ldac': 2}[args.nothing], args.nothing_model,
                                 args.nothing_silent, args.nothing_no_codec, args.nothing_restart)
    soundcore = None
    if args.soundcore:
        soundcore = SoundcoreEarbuds(device, args.soundcore == 'on', args.soundcore_model, args.soundcore_silent,
                                     args.soundcore_no_ldac, args.soundcore_restart, args.soundcore_refuse)
    earfun = None
    if args.earfun:
        earfun = EarfunEarbuds(device, args.earfun, args.earfun_silent, args.earfun_no_ldac, args.earfun_restart,
                               args.earfun_nc)
    if args.tozo:
        TozoEarbuds(device)
    if args.airpods:
        AirPodsEarbuds(device, args.airpods, args.airpods_opens, args.airpods_silent_connect,
                       args.airpods_no_adaptive)
    device_id = args.device_id
    if device_id is None:
        device_id = next((VENDOR_DEVICE_IDS[v] for v in VENDOR_DEVICE_IDS if getattr(args, v)), None)
    if device_id:
        device.sdp_service_records[0x00010010] = device_id_record(
            0x00010010, *device_id, protocols=not args.device_id_without_protocols)
    if args.ctkd:
        bluecaster_controller.aes_ccm = sink_controller.aes_ccm = True
        bluecaster_controller.link_key_request = True
        # Earbuds' LE identity: an IRK, and a random static address unless
        # --ctkd-public-identity (then the classic one)
        device.irk = bytes.fromhex('a0a1a2a3a4a5a6a7a8a9aaabacadaeaf')
        device.static_address = hci.Address('C3:5A:11:22:33:44', hci.Address.RANDOM_DEVICE_ADDRESS)

        class Refuse(PairingDelegate):
            async def accept(self):
                print('CTKD: refusing the pairing request', flush=True)
                return False
        make_config = device.pairing_config_factory

        def ctkd_config(connection):
            config = make_config(connection)
            config.identity_address_type = (PairingConfig.AddressType.PUBLIC if args.ctkd_public_identity
                                            else PairingConfig.AddressType.RANDOM)
            if args.ctkd_refuse:
                config.delegate = Refuse()
            return config
        device.pairing_config_factory = ctkd_config
    # LE pairing of a dual-mode device (issue #86): its public address as
    # identity, LinkKey in its key distribution (--le-link-key on) or not,
    # CT2 (h7) with --le-ct2; the link key it derives is printed
    sink_link_key = {'key': bytes.fromhex(args.keeps_classic_key) if args.keeps_classic_key else None}
    if args.le_link_key:
        distribution = PairingDelegate.DEFAULT_KEY_DISTRIBUTION
        if args.le_link_key == 'on':
            distribution |= PairingDelegate.KeyDistribution.DISTRIBUTE_LINK_KEY
        make_le_config = device.pairing_config_factory

        def le_config(connection):
            config = make_le_config(connection)
            if connection.transport == BT_BR_EDR_TRANSPORT:
                return config
            config.identity_address_type = PairingConfig.AddressType.PUBLIC
            config.delegate = PairingDelegate(local_initiator_key_distribution=distribution,
                                              local_responder_key_distribution=distribution)
            return config
        device.pairing_config_factory = le_config
        if args.le_ct2:
            from bumble import smp
            session_init = smp.Session.__init__

            def with_ct2(self, *a, **k):
                session_init(self, *a, **k)
                self.ct2 = True   # Bumble leaves it off; the request's CT2 then decides
            smp.Session.__init__ = with_ct2
    if args.check_link_key:
        bluecaster_controller.aes_ccm = sink_controller.aes_ccm = True
        bluecaster_controller.link_key_request = True
        bluecaster_controller.expected_link_key = lambda: sink_link_key['key']
    if args.opens_a2dp_during_sdp:
        # The PC's first SDP request (its connect asks for the A2DP record)
        # is answered, and the sink opens A2DP itself at once; the close of
        # that SDP channel is confirmed S seconds after the sink answered
        # the PC's first capabilities request on its connection, as with
        # MediaTek-based headphones (BTstack then sent that request again)
        sdp_server = device.sdp_server
        answer_sdp = sdp_server.on_pdu
        crossed = []

        def on_sdp_pdu(pdu):
            answer_sdp(pdu)
            if crossed:
                return
            crossed.append(True)
            channel = sdp_server.channel
            confirm_close = channel.on_disconnection_request
            caps_answered = asyncio.Event()

            def on_close_request(request):
                async def later():
                    await caps_answered.wait()
                    await asyncio.sleep(args.opens_a2dp_during_sdp)
                    print('SDP: channel close confirmed late, after the first capabilities', flush=True)
                    confirm_close(request)
                asyncio.ensure_future(later())
            channel.on_disconnection_request = on_close_request

            def on_open(protocol):
                answer_caps = protocol.on_get_all_capabilities_command

                async def first_caps(command):
                    response = await answer_caps(command)
                    caps_answered.set()
                    return response
                protocol.on_get_all_capabilities_command = first_caps
            asyncio.ensure_future(open_a2dp(channel.connection, delay=0, on_open=on_open))
        sdp_server.on_pdu = on_sdp_pdu
    if args.le_audio_gatt:
        add_le_audio_gatt(device, args.name, args.le_audio_gatt == 'on')
    await device.power_on()
    # SMP over BR/EDR (Bumble serves it by default): with --ctkd as from
    # --ctkd-from's connection on (none before, as a device without it),
    # answering nothing with --ctkd-silent
    smp_handler = device.l2cap_channel_manager.fixed_channels.get(SMP_BR_CID)
    if args.ctkd_silent:
        smp_handler = lambda handle, pdu: print(f'CTKD: ignoring SMP PDU 0x{pdu[0]:02X}', flush=True)

    def smp_over_br_edr(connections):
        on = smp_handler is not None and connections >= args.ctkd_from
        device.l2cap_channel_manager.deregister_fixed_channel(SMP_BR_CID)
        if on:
            device.l2cap_channel_manager.register_fixed_channel(SMP_BR_CID, smp_handler)
        print(f'SMP over BR/EDR {"listed" if on else "not listed"} (connection {connections})', flush=True)
    if args.no_smp_br_edr:
        # No LE keys from a classic pairing: a later LE pairing is a new one
        device.l2cap_channel_manager.deregister_fixed_channel(SMP_BR_CID)
    if args.le_audio_adv:
        # Earbuds with LE Audio on (issue #86): over LE too, under the
        # classic address, a CAS general announcement and the name
        name = args.name.encode()[:21]
        data = bytes([2, 0x01, 0x06, 4, 0x16, 0x53, 0x18, 0x00, len(name) + 1, 0x09]) + name
        await device.start_advertising(own_address_type=hci.OwnAddressType.PUBLIC, auto_restart=True,
                                       advertising_data=data)
        print('advertising LE Audio (CAS)', flush=True)
    if args.tozo:
        await advertise_tozo(device)
    if args.le_audio_gatt:
        await advertise_le_audio_gatt(device, args.name)
    await device.set_discoverable(True)
    await device.set_connectable(True)

    def same_codec(a, b):
        """Capabilities of the same codec: type, and vendor and codec ID"""
        if a.media_codec_type != b.media_codec_type:
            return False
        ids = lambda c: (getattr(c.media_codec_information, 'vendor_id', None),
                         getattr(c.media_codec_information, 'codec_id', None))
        return ids(a) == ids(b)

    # The codec and configuration BlueCaster set last: headphones turned back on
    # with --opens-stream set up that stream themselves
    last_configuration = {}

    def remember_configuration(name, sink):
        last_configuration.update(name=name, configuration=list(sink.configuration))

    def on_avdtp_connection(server):
        log.info('AVDTP connection')
        on_avdtp_connection.sinks = {}
        if args.stray_reject:
            # As a MediaTek headset on a new link: a REJECT of DISCOVER under
            # the label of BlueCaster's OPEN, just before accepting the OPEN
            send = server.send_message

            def send_message(label, message, send=send):
                if isinstance(message, Open_Response):
                    print('stray reject: REJECT DISCOVER before the OPEN accept', flush=True)
                    server.l2cap_channel.send_pdu(bytes([label << 4 | 0x03, AVDTP_DISCOVER, AVDTP_BAD_STATE_ERROR]))
                send(label, message)
            server.send_message = send_message
        if args.hangs_after_suspend and not getattr(on_avdtp_connection, 'hung', False):
            # As MOMENTUM True Wireless 5 (issue #671): SUSPEND is accepted,
            # then nothing on the link is answered until it times out, and
            # the headphones page the PC again
            answer_suspend = server.on_suspend_command

            async def on_suspend_command(command):
                response = await answer_suspend(command)
                if not getattr(on_avdtp_connection, 'hung', False):
                    on_avdtp_connection.hung = True
                    print(f'SUSPEND accepted: hanging for {args.hangs_after_suspend} s', flush=True)
                    asyncio.get_running_loop().call_soon(
                        sink_controller.hang, args.hangs_after_suspend, bluecaster_controller)

                    async def page_after_hang():
                        await asyncio.sleep(args.hangs_after_suspend + 0.2)
                        if sink_controller.classic_connections:
                            print('the PC connected first after the hang', flush=True)
                            return
                        try:
                            await device.connect(BLUECASTER_ADDRESS, transport=BT_BR_EDR_TRANSPORT)
                            print('paged the PC after the hang', flush=True)
                        except Exception as e:
                            print(f'paging the PC after the hang failed: {e}', flush=True)
                    asyncio.ensure_future(page_after_hang())
                return response
            server.on_suspend_command = on_suspend_command
        for _ in range(args.extra_seps):
            # A codec BlueCaster does not know, discovered before the real ones
            server.add_sink(MediaCodecCapabilities(
                media_type=AVDTP_AUDIO_MEDIA_TYPE,
                media_codec_type=A2DP_NON_A2DP_CODEC_TYPE,
                media_codec_information=VendorSpecificMediaCodecInformation(0x0000FFFE, 0x0001, bytes(1)),
            ))
        for name, capabilities in zip(CODEC_NAMES, sink_codec_capabilities(not args.sbc_no_dual, args.sbc_max_bitpool,
                                                                         args.aptxad_r2, args.aptxad_rates,
                                                                         oppo is not None and not oppo.unlimited,
                                                                         args.aptxll_ext, args.ssc_flags)):
            # Huawei's, Sony's and Soundcore's setting adds LDAC, Nothing's
            # adds LDAC or LHDC V5 to --codecs; EarFun's alone decides its
            # codecs, whatever --codecs says
            ldac_on = (huawei and huawei.ldac) or (sony and sony.ldac) or (soundcore and soundcore.ldac)
            vendor_on = nothing is not None and nothing.lists(name)
            if earfun and name in EarfunEarbuds.CODECS:
                if not earfun.listed(name):
                    continue
            elif args.codecs and name not in args.codecs and not (name == 'ldac' and ldac_on) and not vendor_on:
                continue
            # BTstack 1.8.1 keeps at most 10 discovered SEPs (a2dp.c
            # AVDTP_MAX_SEP_NUM) and overflows its array beyond that: aptX
            # Adaptive and SSC, the 11th and 12th, only when asked for with
            # --codecs
            if not args.codecs and name in ('aptxad', 'ssc'):
                continue
            sink = server.add_sink(capabilities)
            sink.on('configuration', lambda sink=sink, name=name: remember_configuration(name, sink))
            if args.delay_report is not None:
                # Headphones with Delay Reporting: listed as a service
                # capability, and the playout delay sent once the stream is
                # open (AVDTP 8.19; in 1/10 ms)
                sink.capabilities.append(ServiceCapabilities(AVDTP_DELAY_REPORTING_SERVICE_CATEGORY))

                async def send_delay_report(sink, server=server):
                    stream = sink.stream
                    if stream is None:
                        print('delay report: no stream', flush=True)
                        return
                    delay = round(args.delay_report * 10)
                    print(f'delay report: sending {delay / 10:.1f} ms to SEID {stream.remote_endpoint.seid}', flush=True)
                    await server.send_command(DelayReport_Command(acp_seid=stream.remote_endpoint.seid, delay=delay))
                    print(f'delay report sent ({delay / 10:.1f} ms)', flush=True)

                def report_delay(sink=sink):
                    task = asyncio.ensure_future(send_delay_report(sink))
                    task.add_done_callback(
                        lambda t: print(f'delay report failed: {t.exception()!r}', flush=True) if t.exception() else None)

                sink.on('open', report_delay)
            if name == 'sbc' and args.sbc_reject_dual:
                refuse_dual_channel(sink)
            on_avdtp_connection.sinks[name] = sink
            if name in args.in_use:
                # As a multipoint headset streaming this codec to another
                # device: listed by Discover with in_use = 1
                sink.__class__ = type('InUseSink', (sink.__class__,), {'in_use': property(lambda self: 1)})
        if args.in_use:
            # Bumble's Discover response always reports in_use = 0
            async def on_discover_command(command):
                return Discover_Response([
                    EndPointInfo(e.seid, e.in_use, e.media_type, e.tsep) for e in server.local_endpoints
                ])
            server.on_discover_command = on_discover_command
            # Media is checked from the HCI capture with bluecaster_decode. Bumble
            # would parse every packet as RTP, but classic aptX / aptX LL carry
            # no RTP header, so the parser is bypassed.
            sink.on_avdtp_packet = lambda packet: None

    # Links whose A2DP connection the sink opened and the PC closed
    replaced_a2dp = set()
    # --opens-stream-on-discover: set when the headphones are back on, and
    # when the PC's A2DP connection has been taken for it
    turned_on = asyncio.Event()
    stream_on_discover = asyncio.Event()
    # --ends-link-on-reopen / --ends-link-after-reopen: links (not handles,
    # which come back) whose A2DP connection the PC released
    released_a2dp = set()

    def on_pc_avdtp_connection(server):
        connection = server.l2cap_channel.connection
        if args.ends_link_on_a2dp_close and connection.handle in replaced_a2dp:
            # As Sony headphones (issue #602): the PC replaced their A2DP
            # connection with its own, and they end the link
            print('ending the link: the PC replaced our A2DP connection', flush=True)
            asyncio.ensure_future(connection.disconnect(hci.HCI_REMOTE_USER_TERMINATED_CONNECTION_ERROR))
            return
        if args.ends_link_after_reopen and connection in released_a2dp:
            # As --ends-link-on-reopen, a moment later: the channel opened,
            # and the link ends before the capability discovery finishes
            print('ending the link: the PC\'s A2DP channel opened again on the link it released', flush=True)
            asyncio.ensure_future(connection.disconnect(hci.HCI_REMOTE_USER_TERMINATED_CONNECTION_ERROR))
            return
        if args.ends_link_on_reopen or args.ends_link_after_reopen:
            server.l2cap_channel.once('close', lambda c=connection: released_a2dp.add(c))
        on_avdtp_connection(server)
        if turned_on.is_set() and not stream_on_discover.is_set():
            # --opens-stream-on-discover: as headphones turned back on (EDIFIER
            # W830NB, issue #775), the stream is set up while the PC discovers
            stream_on_discover.set()
            answer_discover = server.on_discover_command

            async def on_discover_command(command):
                await open_last_stream(server)
                return await answer_discover(command)
            server.on_discover_command = on_discover_command

    listener = Listener.for_device(device)
    listener.on('connection', on_pc_avdtp_connection)

    if args.ends_link_on_reopen:
        # As Sennheiser MOMENTUM headphones (issue #671): the PC released
        # A2DP, and its next A2DP connection request on the same link meets
        # the sink ending that link before it answers
        manager = device.l2cap_channel_manager
        answer_request = manager.on_l2cap_connection_request

        def on_l2cap_connection_request(connection, cid, request):
            if request.psm == AVDTP_PSM and connection in released_a2dp:
                print('ending the link: the PC opened A2DP again on the link it released', flush=True)
                asyncio.ensure_future(connection.disconnect(hci.HCI_REMOTE_USER_TERMINATED_CONNECTION_ERROR))
                return
            answer_request(connection, cid, request)
        manager.on_l2cap_connection_request = on_l2cap_connection_request

    async def turn_off_and_on(connection):
        """Headphones switched off and on: they drop the link and page the PC,
        and open A2DP themselves with --opens-a2dp."""
        await asyncio.sleep(args.turn_off_after)
        print('turned off', flush=True)
        await connection.disconnect(hci.HCI_REMOTE_DEVICE_TERMINATED_CONNECTION_DUE_TO_POWER_OFF_ERROR)
        await asyncio.sleep(2)
        if args.auth_collision:
            bluecaster_controller.auth_collision_from = hci.Address(SINK_ADDRESS, hci.Address.PUBLIC_DEVICE_ADDRESS)
        connection = await device.connect(BLUECASTER_ADDRESS, transport=BT_BR_EDR_TRANSPORT)
        print('turned on', flush=True)
        if args.opens_stream_on_discover:
            turned_on.set()
        if args.auth_collision:
            def on_disconnection(reason):
                bluecaster_controller.auth_collision_from = None
            connection.on('disconnection', on_disconnection)
        if args.opens_a2dp:
            await open_a2dp(connection)

    async def open_a2dp(connection, delay=0.5, on_open=None):
        """A2DP signaling opened by the sink, as headphones just turned on
        open it to the PC they used last"""
        await asyncio.sleep(delay)
        protocol = await Protocol.connect(connection)
        if on_open:
            on_open(protocol)

        def on_close():
            print('A2DP closed', flush=True)
            replaced_a2dp.add(connection.handle)
        protocol.l2cap_channel.on('close', on_close)
        listener.set_server(connection, protocol)
        on_avdtp_connection(protocol)
        print('A2DP opened', flush=True)
        if args.opens_stream:
            await open_last_stream(protocol)

    async def page_back():
        """The PC ended the link (Disconnect): headphones that look for it
        again page it a moment later and open A2DP themselves"""
        await asyncio.sleep(args.pages_after_disconnect)
        connection = await device.connect(BLUECASTER_ADDRESS, transport=BT_BR_EDR_TRANSPORT)
        print('paged the PC after its disconnect', flush=True)
        await open_a2dp(connection)

    async def open_last_stream(protocol):
        """Configure and open the stream BlueCaster set up last, at once, as
        headphones resuming it do: BTstack then discovers no capabilities."""
        name = last_configuration.get('name')
        sink = on_avdtp_connection.sinks.get(name)
        if sink is None:
            print('no earlier stream to open', flush=True)
            return
        codec = next(c for c in last_configuration['configuration'] if c.service_category == AVDTP_MEDIA_CODEC_SERVICE_CATEGORY)
        for endpoint in await protocol.discover_remote_endpoints():
            caps = next((c for c in endpoint.capabilities if c.service_category == AVDTP_MEDIA_CODEC_SERVICE_CATEGORY), None)
            if caps and same_codec(caps, codec):
                break
        else:
            print(f'BlueCaster has no {name} endpoint', flush=True)
            return
        sink.configuration = last_configuration['configuration']
        stream = await protocol.create_stream(sink, endpoint)
        await stream.open()
        print(f'stream opened ({name})', flush=True)

    def on_connection(connection):
        log.info('ACL connection from %s', connection.peer_address)
        connection.on('disconnection', lambda reason: print(f'link down (0x{reason:02X})', flush=True))
        if args.le_link_key or args.check_link_key:
            le = connection.transport != BT_BR_EDR_TRANSPORT

            def on_pairing(keys):
                # --keeps-classic-key: as OnePlus Buds Pro 4 (issue #671),
                # LinkKey agreed over LE, the classic key used on as before
                if keys.link_key is not None and not (le and args.keeps_classic_key):
                    sink_link_key['key'] = keys.link_key.value
                if le:
                    print(f'LE pairing: link key {keys.link_key.value.hex() if keys.link_key else "-"}', flush=True)
                else:
                    print('classic pairing', flush=True)
            connection.on('pairing', on_pairing)
        on_connection.count += 1
        if args.rfcomm_on_encryption:
            async def open_rfcomm():
                try:
                    await connection.create_l2cap_channel(spec=l2cap.ClassicChannelSpec(psm=0x0003))
                    print('RFCOMM L2CAP channel opened right after encryption', flush=True)
                except Exception as e:
                    print(f'RFCOMM L2CAP channel after encryption failed: {e}', flush=True)

            opened = []

            def on_encryption():
                if connection.is_encrypted and not opened:
                    opened.append(True)
                    asyncio.ensure_future(open_rfcomm())
            connection.on('connection_encryption_change', on_encryption)
        if args.ctkd:
            smp_over_br_edr(on_connection.count)
            # The keys as the sink has them (virtual ones: printed for run_test.py)
            identity = SINK_ADDRESS if args.ctkd_public_identity else str(device.static_address)
            connection.on('pairing', lambda keys: print(
                f'CTKD: keys LTK {keys.ltk.value.hex() if keys.ltk else "-"} IRK {device.irk.hex()} '
                f'identity {identity}', flush=True))
            connection.on('pairing_failure', lambda reason: print(f'CTKD: pairing failed 0x{reason:02X}', flush=True))
        if args.turn_off_after and not on_connection.turned_off:
            on_connection.turned_off = True
            asyncio.ensure_future(turn_off_and_on(connection))
        if args.pages_after_disconnect is not None and not on_connection.paged_back:
            def on_disconnection(reason):
                if not on_connection.paged_back:
                    on_connection.paged_back = True
                    asyncio.ensure_future(page_back())
            connection.on('disconnection', on_disconnection)
    on_connection.turned_off = False
    on_connection.paged_back = False
    on_connection.count = 0

    device.on('connection', on_connection)

    if args.leave_channel_unconfigured:
        # As a Sony ULT WEAR now and then does (#602): the first channel the
        # PC opens is accepted, but the sink's Configure Request never comes
        left = []
        send_configure_request = l2cap.ClassicChannel.send_configure_request

        def leave_unconfigured(channel):
            if not left and channel.state == channel.State.WAIT_CONFIG:
                left.append(True)
                print(f'L2CAP channel 0x{channel.source_cid:04X} accepted and left unconfigured', flush=True)
                return
            send_configure_request(channel)
        l2cap.ClassicChannel.send_configure_request = leave_unconfigured

    if args.l2cap_after_encryption:
        # As a Sony ULT WEAR seemed to (#602): L2CAP requests on a link that
        # is not encrypted yet get no answer at all
        manager = device.l2cap_channel_manager
        answer = manager.on_l2cap_connection_request

        def on_l2cap_connection_request(connection, cid, request):
            if not connection.is_encrypted:
                print(f'L2CAP request for PSM 0x{request.psm:04X} ignored: link not encrypted', flush=True)
                return
            answer(connection, cid, request)
        manager.on_l2cap_connection_request = on_l2cap_connection_request

    if args.pages_first is not None:
        async def page_first():
            """Headphones turned on while the PC streams nothing: they page it
            until its Bluetooth answers"""
            await asyncio.sleep(args.pages_first)
            while True:
                try:
                    await asyncio.wait_for(
                        device.connect(BLUECASTER_ADDRESS, transport=BT_BR_EDR_TRANSPORT), 5)
                    break
                except Exception:  # noqa: BLE001 - the PC's Bluetooth is not up yet
                    await asyncio.sleep(1)
            print('paged the PC by itself', flush=True)
        asyncio.ensure_future(page_first())
    if args.crossed_page:
        async def page_the_pc():
            # The Connection Request follows the refused page by some 10 ms
            await asyncio.sleep(0.01)
            await device.connect(BLUECASTER_ADDRESS, transport=BT_BR_EDR_TRANSPORT)
            print('paged the PC', flush=True)
        bluecaster_controller.crossed_page = lambda: asyncio.ensure_future(page_the_pc())
    if args.asha:
        # A hearing aid beside the A2DP sink (bimodal): its lines start
        # with 'asha:' (emu_asha.py)
        import emu_asha
        await emu_asha.start_aids(link, [args.asha], args.asha_out, central=bluecaster_controller)
    if args.second_port:
        # Another BlueCaster core on the same link, over its own TCP port
        transport2 = await open_transport(f'tcp-server:127.0.0.1:{args.second_port}')
        second = controller_class('BlueCaster2', host_source=transport2.source, host_sink=transport2.sink,
                                  link=link, public_address=BLUECASTER2_ADDRESS)
        second.lmp_features = DUAL_MODE_FEATURES
    if args.phone:
        # A phone streaming to BlueCaster's A2DP sink tool (emu_phone.py),
        # beside this headset; its lines start with 'phone:'
        import emu_phone
        target = BLUECASTER2_ADDRESS if args.phone_to_second else BLUECASTER_ADDRESS
        await emu_phone.start_phone(link, controller_class, args.phone, target, args.phone_delay,
                                    args.phone_capture, PacketLoggerSnooper, args.phone_volume_at,
                                    args.phone_lead_byte, args.phone_clock_ppm, args.phone_fallback or ())
    if args.second_sink:
        # More headphones: a second headset on its own controller on the same
        # link (emu_headset2.py); its lines start with 'headset2:'
        import emu_headset2
        await emu_headset2.start_headset2(
            link, controller_class, CODEC_NAMES, sink_codec_capabilities(), make_audio_sink_service_sdp_records,
            args.second_codecs, args.second_delay_report, args.second_capture, PacketLoggerSnooper)
    print(f'READY 127.0.0.1:{args.port} sink={args.sink_address}', flush=True)
    await asyncio.get_running_loop().create_future()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument('--port', type=int, default=9001, help='TCP port for BlueCaster (H4)')
    parser.add_argument('--capture', help='PacketLogger capture of the sink HCI traffic')
    parser.add_argument('--phone', metavar='REPLAY',
                        help='a phone streaming this replay (emu_phone.py) to the A2DP sink tool of BlueCaster')
    parser.add_argument('--phone-delay', type=float, default=1.0, metavar='S',
                        help='with --phone: seconds before the phone connects')
    parser.add_argument('--phone-capture', help='with --phone: PacketLogger capture of the phone')
    parser.add_argument('--phone-fallback', action='append', metavar='REPLAY',
                        help='with --phone: a replay streamed instead when BlueCaster does not offer the codec of '
                             "the ones before it (repeatable, as a phone's codec order)")
    parser.add_argument('--phone-volume-at', type=float, metavar='S',
                        help='with --phone: set an absolute volume over AVRCP this many seconds into the stream')
    parser.add_argument('--second-sink', action='store_true',
                        help='a second headset (emu_headset2.py) on its own controller on the same link')
    parser.add_argument('--second-codecs', nargs='+', choices=CODEC_NAMES, metavar='CODEC',
                        help='with --second-sink: offer only these codecs there')
    parser.add_argument('--second-delay-report', type=float, metavar='MS',
                        help='with --second-sink: its Delay Reporting, as --delay-report')
    parser.add_argument('--second-capture', help='with --second-sink: PacketLogger capture of its HCI traffic')
    parser.add_argument('--phone-lead-byte', action='store_true',
                        help='with --phone: a 0x00 byte between the RTP header and the frames of every packet '
                             '(as a USB aptX HD dongle sends it)')
    parser.add_argument('--phone-clock-ppm', type=float, default=0.0, metavar='PPM',
                        help="with --phone: the phone's clock this far off (it sends faster when positive)")
    parser.add_argument('--second-port', type=int, metavar='PORT',
                        help=f'a second BlueCaster controller ({BLUECASTER2_ADDRESS}) over this TCP port')
    parser.add_argument('--phone-to-second', action='store_true',
                        help='with --phone and --second-port: the phone streams to the second controller '
                             '(the A2DP sink tool on a second adapter)')
    parser.add_argument('--log-level', default='WARNING')
    parser.add_argument('--asha', choices=['left', 'right'],
                        help='an ASHA hearing aid of this side on the same link (emu_asha.py), for bimodal '
                             "streaming; BlueCaster's controller is dual mode then")
    parser.add_argument('--asha-out', metavar='BASE', help='with --asha: the received G.722 to BASE-<side>.g722')
    parser.add_argument('--turn-off-after', type=float, metavar='S',
                        help='S seconds after the first connection, end the link as when turned off, then page BlueCaster')
    parser.add_argument('--opens-a2dp', action='store_true', help='with --turn-off-after, open A2DP after paging')
    parser.add_argument('--auth-collision', action='store_true',
                        help="with --turn-off-after, BlueCaster's authentication on the sink's own link collides (0x2A)")
    parser.add_argument('--opens-stream', action='store_true',
                        help='with --opens-a2dp, also configure and open the last stream')
    parser.add_argument('--opens-stream-on-discover', action='store_true',
                        help="with --turn-off-after, configure and open the last stream on the PC's next A2DP "
                             "connection before answering its DISCOVER")
    parser.add_argument('--pages-first', type=float, metavar='S',
                        help='S seconds after starting, page the PC until it answers (headphones turned on)')
    parser.add_argument('--pages-after-disconnect', type=float, metavar='S',
                        help='S seconds after the PC ends the first link, page it and open A2DP')
    parser.add_argument('--opens-a2dp-during-sdp', type=float, metavar='S',
                        help="open A2DP after answering the PC's first SDP request, and confirm the close of "
                             "its channel S seconds after answering the PC's first capabilities request")
    parser.add_argument('--ends-link-on-a2dp-close', action='store_true',
                        help='end the link when the PC replaces an A2DP connection the sink opened with its own')
    parser.add_argument('--ends-link-on-reopen', action='store_true',
                        help='end the link when the PC opens A2DP again on a link where it released A2DP')
    parser.add_argument('--ends-link-after-reopen', action='store_true',
                        help='as --ends-link-on-reopen, but after the PC\'s A2DP channel opened')
    parser.add_argument('--hangs-after-suspend', type=float, metavar='S',
                        help='after the first SUSPEND, answer nothing for S seconds, then the link times out '
                             'and the sink pages the PC')
    parser.add_argument('--disconnect-delay', type=float, default=0, metavar='S',
                        help="seconds until an HCI Disconnect from BlueCaster takes effect")
    parser.add_argument('--encryption-change-delay', type=float, default=0, metavar='S',
                        help="seconds BlueCaster's Encryption Change comes after the sink's")
    parser.add_argument('--link-policy-delay', type=float, metavar='S',
                        help="list Write Link Policy Settings and answer it S seconds late")
    parser.add_argument('--ssp-host', action='store_true',
                        help='report Secure Simple Pairing host support in feature page 1')
    parser.add_argument('--rfcomm-on-encryption', action='store_true',
                        help='open an RFCOMM L2CAP channel to the PC as soon as the link is encrypted')
    parser.add_argument('--l2cap-after-encryption', action='store_true',
                        help='leave L2CAP channel requests unanswered until the link is encrypted')
    parser.add_argument('--leave-channel-unconfigured', action='store_true',
                        help='accept the first L2CAP channel the PC opens, but never send a Configure Request for it')
    parser.add_argument('--crossed-page', action='store_true',
                        help="page the PC at its first page, which its controller then refuses (0x0B)")
    parser.add_argument('--silent-remote-version', action='store_true',
                        help='never answer Read Remote Version Information (no Command Status either)')
    parser.add_argument('--name', default='BlueCaster Test Sink',
                        help='the Bluetooth name, as an inquiry or a name request gets it')
    parser.add_argument('--no-eir-name', action='store_true',
                        help='answer inquiries without the name in the EIR (BlueCaster asks for it)')
    parser.add_argument('--tozo', action='store_true',
                        help="TOZO earbuds' noise control over LE (GATT service B610) at the classic address")
    parser.add_argument('--sink-address', default=SINK_ADDRESS,
                        help='the sink\'s public address (default %(default)s)')
    parser.add_argument('--dual-mode', action='store_true',
                        help="report BR/EDR support on BlueCaster's controller (BTstack inquires only then)")
    parser.add_argument('--le-audio-gatt', choices=['on', 'no-ascs'],
                        help='LE Audio in the GATT services only (on; no-ascs: the Battery Service alone), '
                             'advertised connectable without LE Audio UUIDs (issue #814)')
    parser.add_argument('--le-drop-first', choices=['3e', '08'],
                        help="drop BlueCaster's first LE link with this reason while its encryption is pending")
    parser.add_argument('--le-audio-adv', action='store_true',
                        help='also advertise over LE as an LE Audio device (CAS announcement, the classic address)')
    parser.add_argument('--in-use', nargs='*', default=[], choices=CODEC_NAMES, metavar='CODEC',
                        help='report the SEP of these codecs as in use by another device (multipoint)')
    parser.add_argument('--codecs', nargs='+', choices=CODEC_NAMES, metavar='CODEC',
                        help='offer only these codecs (default: all)')
    parser.add_argument('--delay-report', type=float, metavar='MS',
                        help='list Delay Reporting on every codec and report this playout delay once a stream opens')
    parser.add_argument('--stray-reject', action='store_true',
                        help="answer OPEN with a REJECT of DISCOVER under the OPEN's label first, then the accept")
    parser.add_argument('--extra-seps', type=int, default=0, metavar='N',
                        help='list N more sink SEPs (an unknown vendor codec) before the codecs')
    parser.add_argument('--sbc-no-dual', action='store_true',
                        help='SBC without dual channel (no SBC XQ)')
    parser.add_argument('--sbc-reject-dual', action='store_true',
                        help='list dual channel but reject a configuration with it')
    parser.add_argument('--sbc-max-bitpool', type=int, default=53,
                        help='largest SBC bitpool the sink takes (default 53)')
    parser.add_argument('--ssc-flags', type=lambda x: int(x, 0), default=0x3E,
                        help='SSC: the flags the sink lists (default 0x3E: 44.1 / 48 kHz, HiFi, UHQ, no bit rate '
                             'limit)')
    parser.add_argument('--aptxad-r2', action='store_true',
                        help='aptX Adaptive as an R2 sink lists it (default: R1, the B&W Px7 S2e)')
    parser.add_argument('--aptxad-rates', type=lambda x: int(x, 0),
                        help='aptX Adaptive rate byte to list instead (e.g. 0xD1: an EarFun Air Pro 4+, '
                             '96 kHz by its 0x80 bit only; 0x51: a Bose QC Ultra, no 96 kHz; issue #86)')
    parser.add_argument('--aptxll-ext', action='store_true',
                        help='aptX LL with the extended capabilities (17 bytes, as a FiiO BTR13; issue #520)')
    parser.add_argument('--avrcp-key', default='FAST_FORWARD', metavar='OP',
                        help='the AV/C operation --avrcp-keys presses (e.g. PLAY: a dry run of the keys only)')
    parser.add_argument('--avrcp-keys', type=int, default=0, metavar='N',
                        help='press and release FAST FORWARD N times over AVRCP, checking each answer')
    parser.add_argument('--huawei', choices=['off', 'on'],
                        help='serve the control channel of Huawei earbuds, their sound quality first mode as given')
    parser.add_argument('--huawei-drop', action='store_true',
                        help='end the link when sound quality first is written')
    parser.add_argument('--huawei-silent', action='store_true',
                        help='the control channel answers nothing (earbuds without the mode)')
    parser.add_argument('--huawei-no-ldac', action='store_true',
                        help='sound quality first is taken, and LDAC is never listed')
    parser.add_argument('--huawei-channel', type=int,
                        help='serve the control channel on this RFCOMM channel, not listed in SDP')
    parser.add_argument('--huawei-control', action='store_true',
                        help='also answer the batteries, noise control, the equalizer and dual connection')
    parser.add_argument('--echo', action='store_true',
                        help=f'serve an echo service on RFCOMM ({EchoService.UUID})')
    parser.add_argument('--oppo', choices=['off', 'on'],
                        help='serve the control channel of Enco Free4 earbuds, Hi-Res as given; '
                             'LHDC V5 lists 400 kbps at 44.1 / 48 kHz until a write asks for it')
    parser.add_argument('--oppo-drop', action='store_true', help='end the link at a write')
    parser.add_argument('--oppo-product', type=lambda s: int(s, 16), help='the product id reported, in hex')
    parser.add_argument('--oppo-no-change', action='store_true', help='take writes and keep the limit')
    parser.add_argument('--oppo-spatial', action='store_true', help='report spatial audio on')
    parser.add_argument('--oppo-codec-write', action='store_true', help='advertise the codec write')
    parser.add_argument('--oppo-no-write', action='store_true', help='advertise no feature write')
    parser.add_argument('--oppo-control', action='store_true',
                        help='advertise and answer the battery, noise control and equalizer reads')
    parser.add_argument('--vivo', choices=['off', 'on'],
                        help='serve the control channel of vivo TWS earbuds, game mode as given')
    parser.add_argument('--vivo-drop', action='store_true', help='end the link at a game mode write')
    parser.add_argument('--vivo-game-lost', action='store_true',
                        help='with --vivo, game mode goes off when the classic link ends')
    parser.add_argument('--vivo-le-audio-adv', action='store_true',
                        help='with --vivo and --le-audio-gatt, advertise LE Audio once game mode is on')
    parser.add_argument('--sony', choices=['off', 'on'],
                        help='serve the control channel of Sony headphones, sound quality mode as given')
    parser.add_argument('--sony-generation', choices=['v1', 'v2'], default='v2', help='the protocol generation')
    parser.add_argument('--sony-silent', action='store_true', help='with --sony, answer nothing')
    parser.add_argument('--sony-no-ldac', action='store_true', help='with --sony, never list LDAC')
    parser.add_argument('--sony-eq', action='store_true',
                        help='with --sony (v2), offer the equalizer and a multipoint setting')
    parser.add_argument('--sony-nc', action='store_true',
                        help='with --sony (v2), offer noise control, off at first')
    parser.add_argument('--sony-restart', action='store_true',
                        help='with --sony, ask to confirm a mode write, then drop the link and answer no page for 8 s')
    parser.add_argument('--nothing', choices=['standard', 'lhdc', 'ldac'],
                        help='serve the control channel of Nothing earbuds, hi-res codec setting as given')
    parser.add_argument('--nothing-model', type=lambda s: int(s, 16), default=0xB171,
                        help='with --nothing, the model code reported, in hex (default B171: LDAC and LHDC)')
    parser.add_argument('--nothing-silent', action='store_true', help='with --nothing, answer nothing')
    parser.add_argument('--nothing-no-codec', action='store_true', help='with --nothing, never list LDAC or LHDC V5')
    parser.add_argument('--nothing-restart', action='store_true',
                        help='with --nothing, drop the link after a write and answer no page for 8 s')
    parser.add_argument('--soundcore', choices=['off', 'on'],
                        help='serve the control channel of Soundcore earbuds, LDAC setting as given')
    parser.add_argument('--soundcore-model', choices=['b3947', 'b3035', 'b3959', 'b3999'], default='b3947',
                        help="the model's digits in the service UUID: how the setting is reported")
    parser.add_argument('--soundcore-silent', action='store_true', help='with --soundcore, answer nothing')
    parser.add_argument('--soundcore-refuse', action='store_true',
                        help="with --soundcore, refuse the LDAC setting's own read")
    parser.add_argument('--soundcore-no-ldac', action='store_true', help='with --soundcore, never list LDAC')
    parser.add_argument('--soundcore-restart', action='store_true',
                        help='with --soundcore, drop the link after a write and answer no page for 8 s')
    parser.add_argument('--earfun', choices=list(EarfunEarbuds.VALUES),
                        help='serve the serial port service of EarFun earbuds, codec setting as given')
    parser.add_argument('--earfun-silent', action='store_true', help='with --earfun, answer nothing')
    parser.add_argument('--earfun-no-ldac', action='store_true', help='with --earfun, never list LDAC')
    parser.add_argument('--earfun-restart', action='store_true',
                        help='with --earfun, drop the link at a codec write and answer no page for 8 s')
    parser.add_argument('--earfun-nc', action='store_true',
                        help='with --earfun, answer the firmware read as an Air Pro 4 and serve noise control')
    parser.add_argument('--airpods', choices=sorted(AirPodsEarbuds.MODELS),
                        help="serve AirPods' control channel (L2CAP PSM 0x1001) as this model")
    parser.add_argument('--airpods-opens', action='store_true',
                        help='with --airpods, the earbuds open the control channel (and take no open of the host)')
    parser.add_argument('--airpods-silent-connect', action='store_true', help='with --airpods, no connect answer')
    parser.add_argument('--airpods-no-adaptive', action='store_true',
                        help='with --airpods, a request for Adaptive is echoed as the mode in force')
    parser.add_argument('--device-id', type=device_id_arg, metavar='SOURCE:VENDOR:PRODUCT',
                        help='the Device ID record listed, in hex (e.g. 1:004C:2014), or "none"; default: the one '
                             'of the vendor given with --huawei, --oppo or --airpods, else none')
    parser.add_argument('--device-id-without-protocols', action='store_true',
                        help='list the Device ID record without a ProtocolDescriptorList (no L2CAP in it)')
    parser.add_argument('--ctkd', action='store_true',
                        help='encrypt with AES-CCM (Secure Connections) and answer SMP over BR/EDR: the LE keys '
                             'derived from the link key (cross-transport key derivation, issue #86)')
    parser.add_argument('--ctkd-from', type=int, default=1, metavar='N',
                        help='with --ctkd, list SMP over BR/EDR only from the Nth connection on')
    parser.add_argument('--ctkd-refuse', action='store_true', help='with --ctkd, refuse the pairing request')
    parser.add_argument('--ctkd-public-identity', action='store_true',
                        help='with --ctkd, give the classic address as identity (default: a random static one)')
    parser.add_argument('--hfp', nargs='?', const='cvsd', choices=['cvsd', 'msbc', 'lc3swb'],
                        help='also an HFP hands-free unit with these codecs (cvsd: no codec negotiation), '
                             'SCO carried between the controllers (hfp_audio.py)')
    parser.add_argument('--hfp-early-at', action='store_true',
                        help='with --hfp, send AT+BRSF in the frame with the first credits, before the AG '
                             'granted any (issue #899)')
    parser.add_argument('--ctkd-silent', action='store_true', help='with --ctkd, list SMP over BR/EDR, answer nothing')
    parser.add_argument('--le-link-key', choices=['on', 'off'],
                        help='LE pairing gives the public address as identity and LinkKey in its key '
                             'distribution (on) or not (off); prints the link key derived (issue #86)')
    parser.add_argument('--le-ct2', action='store_true', help='with --le-link-key, derive with h7 (CT2) when asked')
    parser.add_argument('--no-smp-br-edr', action='store_true', help='do not list SMP over BR/EDR (no CTKD from BR/EDR)')
    parser.add_argument('--keeps-classic-key', metavar='HEX',
                        help='with --le-link-key on: the classic link key the sink has, kept after an LE pairing '
                             'that derived another')
    parser.add_argument('--check-link-key', action='store_true',
                        help='authenticate a classic link only with the link key the sink has for BlueCaster')
    bumble.logging.setup_basic_logging(parser.parse_known_args()[0].log_level)
    args = parser.parse_args()
    if args.hfp or args.le_link_key or args.asha:
        # SCO and LE timing to about a millisecond, set before the event loop
        # exists (le_audio/controller.py would do it on import, inside main)
        from emu_timing import precise_event_loop_timing
        precise_event_loop_timing()
    asyncio.run(main(args))
