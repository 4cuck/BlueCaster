---
title: Setup
layout: default
nav_order: 2
---

# Setup
{: .no_toc }

## Table of contents
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Prerequisites

- **Windows 10 / 11** (x64 or ARM64)
- **A USB Bluetooth adapter for BlueCaster.** A separate dongle is best. A built-in USB adapter also works, but then Windows has no Bluetooth of its own (see [Step 2](#winusb)).

BlueCaster assigns the WinUSB driver itself, so you don't need [Zadig](#zadig).

## Installing BlueCaster

Each [release](https://github.com/SeiyaFunaokaJP/BlueCaster/releases) comes in two forms with the same files.

| | Installer | Portable |
|:--|:--|:--|
| File (x64) | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| File (ARM64) | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| How to start | Start menu entry **BlueCaster** | Extract anywhere and run `bluecaster.exe` |
| Updates | **Settings > Updates > Update now** | The app only notifies you |
| Program location | `%LOCALAPPDATA%\BlueCaster\` | Wherever you extract it |

- The installer needs no administrator rights and adds an uninstaller.
- The portable version needs `bluecaster.exe`, `bluecaster-core.exe` and `bluecaster-driver.exe` in one folder.
- Both keep settings, profiles, link keys and firmware in `%APPDATA%\BlueCaster`, so you can switch between them.

{: .warning }
Uninstalling deletes `%APPDATA%\BlueCaster` unless you turn **Delete user data** off.

Upgrading from v1 or 2.0.x (A2DP Windows Bridge)? Run the installer over the old version. Your settings and pairings carry over ([details](upgrading#from-v1)).

## Step 1: First-Run Setup {#first-run}

Plug in the USB Bluetooth adapter and start BlueCaster. The **Setup Wizard** gets you to your first connection in four steps.

- The wizard opens when there is no audio device yet, or no adapter with WinUSB.
- **Set up later** skips the rest. **Settings > Advanced > Run setup** opens the wizard again.

### 1. Choose the adapter

- If your adapter is missing, plug it in and press **Refresh**.
- Adapters marked **Unsupported** cannot be selected.

### 2. Driver and firmware

**Set up this adapter** replaces the adapter's driver with WinUSB ([Step 2](#winusb)) and downloads any Realtek firmware it needs ([Firmware](#firmware)). Windows asks for administrator permission.

{: .warning }
Devices that Windows paired through this adapter, such as a keyboard or mouse, stop working in Windows while BlueCaster uses the adapter. **Set up this adapter** lists them first, and **Cancel** keeps them working. Devices with their own USB receiver are not affected.

### 3. Find your audio devices

1. Put the audio device into pairing mode. The scan starts automatically.
2. Press **Connect** next to the device, or type its address and press **Use**.
3. BlueCaster saves the device with the codec set to Auto (the best one the device supports) and connects.

- **Add a device** disconnects the current device and scans for another one.
- **Import pairings from Windows** brings over devices that Windows paired through this adapter ([Step 3](#headphones)).
- **Next** also works without a device. You can add devices later on **Audio Devices**.

#### Virtual cables

New devices use the **Hi-Fi Cable** as their source if it is installed, otherwise VB-CABLE.

| Cable | Recommended for | In the wizard |
|:--|:--|:--|
| Hi-Fi Cable | Sound (adds the least delay) | **Download** opens VB-Audio's page |
| VB-CABLE | The headphones' microphone | **Install** downloads and installs VB-Audio's package (1.3 MB) |

- If the administrator prompt for VB-CABLE does not appear, restart Windows.
- When BlueCaster finds a new cable, devices set to **Default device** switch to that cable.

{: .note }
Both cables are donationware by VB-Audio ([vb-cable.com](https://vb-cable.com/)). BlueCaster does not include VB-CABLE, and donations go to VB-Audio. Companies and other organisations need a licence per installation ([licensing](https://vb-audio.com/Services/licensing.htm)).

### 4. General Settings

Choose the theme, startup, notification and update options, as in Settings. The first setup turns on **Start with Windows** and **Start in the tray**.

## Step 2: Assign WinUSB to the Adapter {#winusb}

BlueCaster controls the adapter directly through WinUSB, the generic USB driver included in Windows. A **dedicated adapter** keeps your built-in Bluetooth working in Windows.

The wizard's **Set up this adapter** does this for you. To do it by hand:

1. Open the **Adapters** screen.
2. Click **Replace with WinUSB driver** and confirm the administrator prompt.
3. The driver line now shows **WinUSB**.

If the driver line shows **Replug or restart Windows**, unplug the adapter and plug it back in (for a built-in adapter, restart Windows). Until then, connecting fails with `failed to initialize WinUSB (error 50)`.

{: .warning }
While the adapter has WinUSB, Windows' own Bluetooth cannot use it. If you give BlueCaster a built-in adapter, **the PC has no Windows Bluetooth at all** (no mice, keyboards or other audio devices) until you restore its driver.

### Giving the adapter back to Windows

**Restore original driver** on the **Adapters** screen returns the adapter to Windows Bluetooth.

- Windows uses only one Bluetooth adapter at a time. If another adapter is active, disable it in Device Manager and replug this one.
- Headphones that Windows had paired through this adapter connect in Windows without pairing again. BlueCaster passes the new key to Windows.
- LE devices (LE Audio) must be paired again in Windows. Developer mode can try to pass LE keys too ([Advanced](advanced#developer-debug)).

### When you uninstall

| Option | What it does | Default |
|:--|:--|:--|
| **Restore the original Bluetooth driver** | Restores every adapter BlueCaster put on WinUSB | On |
| **Delete user data** | Deletes settings, codecs, pairings and firmware in `%APPDATA%\BlueCaster` | On |
| **Remove VB-CABLE** | Shown when VB-CABLE is installed | Off, because other apps may use it |
| **Remove Hi-Fi Cable** | Shown when the Hi-Fi Cable is installed | Off, because other apps may use it |

- For adapters set up with Zadig, **Restore the original Bluetooth driver** is off by default. If you turn it on, Windows picks a driver for them.
- Updates and a silent uninstall (`/S`) keep WinUSB and your user data.

### Using Zadig instead {#zadig}

A WinUSB driver from [Zadig](https://zadig.akeo.ie/) works just as well:

1. In Zadig, choose **Options > List All Devices**.
2. Select your USB Bluetooth adapter.
3. Select **WinUSB** and click **Replace Driver**.

### By hand in Device Manager {#device-manager}

Use Device Manager (right-click **Start**) if the adapter is missing from BlueCaster's list or a button on **Adapters** fails. Both tasks need administrator rights.

**Replace with WinUSB driver**

1. Find the adapter under **Bluetooth**. **View > Devices by connection** helps tell it apart from the built-in Bluetooth.
2. Right-click the adapter > **Update driver** > **Browse my computer for drivers** > **Let me pick from a list of available drivers on my computer**.
3. If Windows asks for a device type, choose **Universal Serial Bus devices**.
4. Clear **Show compatible hardware**, choose **WinUsb Device** as both manufacturer and model, click **Next** and confirm.
5. Restart BlueCaster, or open the **Adapters** screen again.

**Restore the original driver**

1. Under **Universal Serial Bus devices**, right-click the adapter > **Uninstall device**. If the driver came from Zadig, also tick **Attempt to remove the driver for this device**.
2. Unplug the adapter and plug it back in. Windows installs its own driver.
3. If the adapter then shows a yellow mark (for example Code 31), choose **Update driver** > **Browse my computer for drivers** > **Let me pick from a list of available drivers on my computer** > **Generic Bluetooth Adapter**.

## Step 3: Find Your Headphones {#headphones}

Put the headphones into pairing mode, then press **Scan Devices** on **Audio Devices**. The scan runs for 30 seconds. In the wizard, the scan continues until a device connects.

### Entering the address by hand

If the scan does not find the headphones, enter their Bluetooth address under **Manual:** and click **Use**. Any common format works, such as `AA:BB:CC:DD:EE:FF` or `AABBCCDDEEFF`.

To find the address of headphones paired with Windows, open **Settings > Bluetooth & devices**, click the device, then **Properties**.

### Importing pairings from Windows

Headphones that Windows paired through this adapter can keep that pairing.

- **Import pairings from Windows** in the wizard lists them. Imported devices connect without pairing mode.
- Windows asks for administrator permission.
- **Add anyway** pairs such a device again as a new device.

New headphones start with the codec set to **Auto** and the system audio as the source. See [Usage](usage) for everything else.

---

## Firmware (Realtek Adapters) {#firmware}

Realtek-based adapters (such as the TP-Link UB500) need Realtek's firmware. CSR adapters need none. For other chips, see [Recommended Adapters](#adapters).

{: .note }
Without the firmware, a Realtek adapter still opens and looks fine, but connecting or streaming fails. An adapter keeps loaded firmware until it loses power, so removing the files has no effect until a restart or replug.

### In the App (Guided Download)

The **Adapters** screen and the wizard show the firmware status:

| Status | Meaning |
|:--|:--|
| **Firmware OK** | The firmware files are in place |
| **No Realtek files needed** | The chip is set to **Not Realtek** |
| **Firmware not found** | Files are missing. The status lists their names |

**Download Firmware** downloads the files from linux-firmware (kernel.org), checks them and saves them in the firmware folder. The files are not part of BlueCaster and are downloaded only when you ask.

### Manual Download

1. **Open Download Page** opens [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt). Download the firmware and config `.bin` files for your chip (such as `rtl8761bu_fw.bin` and `rtl8761bu_config.bin`).
2. **Open Firmware Folder** opens `%APPDATA%\BlueCaster\firmware`. Put both files there.

{: .note }
These proprietary Realtek files come from the linux-firmware project. See [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE) for redistribution terms.

### RTL8761B with Realtek's Windows driver

If Realtek's Windows driver is installed, an RTL8761B adapter (such as the TP-Link UB500) needs no download. BlueCaster uses the driver's firmware.

To load the files in the firmware folder instead, select **Use custom firmware** in the adapter's firmware box. **Use the driver's firmware** switches back.

### Other vendors

For other vendors, a tag shows where the firmware comes from:

| Tag | Vendor | Notes |
|:--|:--|:--|
| **From MediaTek's driver** | MediaTek | Keep the vendor's Windows driver installed |
| **From Qualcomm's driver** | Qualcomm | Keep the vendor's Windows driver installed |
| **From the Wi-Fi driver** | Marvell | Keep Wi-Fi on |
| **From the firmware folder** | Intel | See [Intel details](#intel-details) |
| **Optional** | Broadcom | See [Broadcom details](#broadcom-details) |
| **Not needed** | CSR, Barrot, Actions, Realtek RTL8761C | |

After loading, the tag reads **Loaded** or **Not loaded**.

### Bluetooth Chip setting

The **Bluetooth Chip** list on **Adapters** decides whether BlueCaster uploads Realtek firmware:

| Choice | Meaning |
|:-------|:--------|
| **Auto** (default) | Picks the chip for known Realtek adapters. Other adapters get no Realtek firmware |
| **Not Realtek** | Never upload Realtek firmware |
| **RTL8761BU**, **RTL8822CU**, ... | For a Realtek adapter that Auto does not recognize, such as an OEM product |
| **Custom** | Uploads `custom_fw.bin` and `custom_config.bin` from the firmware folder instead of the chip's own files. Works only for Realtek adapters that Auto recognizes |

{: .warning }
Don't choose a Realtek chip or **Custom** for a non-Realtek adapter. The adapter may fail to start.

---

## Recommended Adapters {#adapters}

USB Bluetooth 5.0+ adapters work best for high bit rates like LDAC. [Verified Hardware](hardware) lists the adapters and headphones users have tried.

| Chipset | Example Products | Firmware | Notes |
|:--------|:-----------------|:---------|:------|
| Realtek | TP-Link UB500, RTL8761BU | From Realtek's driver, or [download it](#firmware) | Best tested |
| Realtek | RTL8852BD (`0BDA:B853`), RTL8852BT, RTL8922A | From Realtek's Windows driver, or the file named in the log | Not yet tested on real hardware |
| Realtek | RTL8761C dongles (ASUS USB-BT540, USB-BT600, Edimax `7392:F611`) | None needed | Works out of the box |
| Realtek | RTL8922D | – | Not supported ([help add one](chip-support)) |
| CSR | CSR8510 dongles | None needed | Works out of the box |
| Barrot | Bluetooth 5.3 / 5.4 / 6.0 dongles (`33FA:0001`, `33FA:0010`, `33FA:0012`) | None needed | Two user reports so far |
| Barrot | Bluetooth 6.0 dongles (`33FA:0013`, `33FA:0014`) | None needed | Not yet tested on real hardware |
| Marvell | Microsoft Surface Pro / Surface Book (88W8897) | From the Wi-Fi driver: keep Wi-Fi on | Not yet tested on real hardware |
| Actions | ATS2851 dongles (`10D7:B012`) | None needed | Not yet tested on real hardware |
| Broadcom | ASUS BT400 (BCM20702), other BCM20702 / BCM20703 / BCM43142 | Optional patch ([details](#broadcom-details)) | Works without the patch |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc` ([details](#intel-details)) | Reading the files from Intel's driver is not yet tested on real hardware |
| MediaTek | MT7925, MT7927, MT7922, MT7921, MT7902 (AMD RZ717, RZ738, RZ616, RZ608) | `BT_RAM_CODE_MT*_hdr.bin` from MediaTek's driver, or linux-firmware `mediatek/` | MT7927 not yet tested on real hardware |
| MediaTek | MT7663 | Patch file from MediaTek's driver, or the file named in the log | Not yet tested on real hardware |
| Qualcomm | QCA61x4, QCA9377, WCN6855 (FastConnect 6900), WCN785x (FastConnect 7800) | From Qualcomm's driver, or linux-firmware `qca/` | Not yet tested on real hardware |
| Qualcomm Atheros | AR3012 and other AR30xx (older laptops) | From Qualcomm Atheros' driver, or the files named in the log | Not yet tested on real hardware |
| MediaTek, Qualcomm | MT7935, MT7630, MT7650, QCA6290 | – | Not supported ([help add one](chip-support)) |

Put files from linux-firmware, or files the log names, in the firmware folder.

### Choosing between several adapters

BlueCaster uses the first adapter with WinUSB it finds. To use another one, press **Use this adapter** on its card on **Adapters**.

### Broadcom details {#broadcom-details}

- BlueCaster uploads the patch from Broadcom's Windows driver, if installed. A PatchRAM `.hcd` in the firmware folder takes precedence.
- If the patch fails, BlueCaster asks you to replug the adapter and then skips the patch.
- The driver's patch is not yet tested on real hardware.

### Intel details {#intel-details}

- After a cold boot, the adapter needs the `ibt-*.sfi` and `ibt-*.ddc` files named in the log.
- BlueCaster reads them from Intel's Windows driver, if installed. Otherwise, put the files from linux-firmware `intel/` in the firmware folder.
- The 7260 / 3160 / 7265 / 3165 / 3168 need no files.
