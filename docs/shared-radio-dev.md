---
title: Windows BLE sharing (developer note)
layout: default
nav_exclude: true
english_only: true
---

# Windows BLE sharing (experimental) - developer note

In developer mode, BlueCaster can share Bluetooth LE peripherals with Windows (**Tools > Peripherals**, shown once **Peripherals** is turned on under **Tools > Choose tools** and confirmed; beside BlueCaster's own keyboards and mice; with no Intel adapter on WinUSB it says so) while the classic audio stack owns the physical WinUSB adapter. Select the adapter, scan for the peripherals (or type an address) and add them to the list, up to eight, then turn sharing on. Start a new classic connection and pair the peripherals in Windows Settings. Windows connects up to three of them at a time (`MAX_LINKS` in `hci-transport/src/shared/broker.rs`). Turn off **Share LE peripherals with Windows (Intel only)** to return to ordinary audio, including LE Audio, on the next connection. Sharing is for classic audio. While sharing is set up (developer mode, sharing on, peripherals listed), BlueCaster runs a classic-only stack, and LE Audio and hearing aids stay off (`Settings::le_audio` and `Settings::hearing_aids` both check `Settings::shared_radio`). **Connect Bluetooth keyboards and mice through BlueCaster** still gives the stack sole use of the adapter, so sharing pauses while that switch is on. Sharing is available only for Intel adapters on WinUSB, because the shared transport loads only Intel firmware. Turning developer mode off turns sharing off and hides the section; the list and the switch are kept for when it is on again.

The scan (`shared_radio.scan`) is a plain LE scan on BTstack, independent of LE Audio; beside a stream it uses a short scan window. Peripherals with a changing random address (resolvable or non-resolvable private) cannot be added: the broker matches peripherals by address.

When Windows connects through its accept list (its paired peripherals), the broker connects the listed peripheral that advertised last, and switches to another one that starts advertising while the first stays quiet (`RETARGET_QUIET`). The cancel and the switched connection are internal: Windows sees one connection attempt.

The section shows where sharing is: not running (it starts with the next classic connection), starting, waiting for Windows (the virtual controller is not attached yet), ready (pair or connect the peripherals in Windows), connected, or stopped with its error (usually usbip-win2 is missing; classic audio goes on). `hci-transport/src/shared.rs` reports it as `AdapterState::shared_radio`. Once a second the core also reports each peripheral (connected, RSSI, connection parameters, ACL counts) and how long packets took from their sender to the adapter (median and 99th percentile, classic audio and Windows separately). Diagnostics > Sharing shows them while sharing is on, with a two-minute chart of the 99th percentile. The window's side is `ui-model/src/view/shared_radio.rs` (the rules and their tests), `ui/src/screens/shared_radio.rs` (the Share with Windows section, on Tools > Peripherals) and `ui/src/screens/diagnostics/sharing_panel.rs`.

The Windows machine needs the signed usbip-win2 virtual host controller and its client in the default USBip installation directory. Installing BlueCaster does not change the Windows kernel driver configuration. Users install the regular BlueCaster package and use the existing core and UI.

The core opens the WinUSB adapter itself and puts a broker (`hci-transport/src/shared/broker.rs`) between it, the classic audio stack and Windows: classic audio goes from the stack to the adapter on the stack's own thread. For the lifetime of the shared transport the core also serves Windows' side: a virtual USB Bluetooth controller (1209:BC03) over USB/IP on an ephemeral loopback port (`shared/usbip.rs`), which `usbip.exe attach` attaches once the radio's public address is known. The virtual controller answers Windows' initialization and settings itself (`shared/vhci.rs`, the answers of Bumble's controller it was first built on); everything that goes to the air the broker sends to the adapter. No other process or runtime takes part, apart from usbip-win2. The Intel USB loader runs on the original transport before the shared transport opens the adapter again. Windows owns at most three BLE connections. Classic Bluetooth peripherals, rotating peripheral addresses, LE Audio sharing, and multiple physical adapters with identical USB IDs are outside the tested configuration.

Known limits:

- The headset microphone does not work while sharing: the shared transport carries no voice (SCO) audio.
- The USB/IP port accepts connections from any program on this PC. In service mode, a program run by another user could attach the virtual controller instead of Windows.
- The virtual controller is attached to Windows once per stack start. After Windows detaches it (`usbip detach`), sharing resumes only at the next stack start.

## Build and test

Sharing needs no build option: it is part of the core. Run `cargo test -p hci-transport` for the broker's routing, the virtual controller's answers and the USB/IP framing, all hardware-independent. Hardware validation needs a controller on WinUSB, firmware for the controller, a classic audio receiver and a BLE peripheral. Verify the chosen audio codec in BlueCaster and read actual peripheral input in Windows. Validate cold startup, disconnect/reconnect and disabling sharing separately.
