---
title: 安装与设置
layout: default
parent: 首页
nav_order: 1
---

# 安装与设置
{: .no_toc }

## 目录
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## 前提条件

- **Windows 10 / 11**（x64 或 ARM64）
- **供 BlueCaster 使用的 USB 蓝牙适配器。** 最好使用单独的适配器。USB 类型的内置适配器也可以，但这样 Windows 就没有自己的蓝牙可用了（请参阅[第 2 步](#winusb)）。

BlueCaster 会自动为适配器分配 WinUSB 驱动程序，因此不需要 [Zadig](#zadig)。

## 安装 BlueCaster

每个[发布版本](https://github.com/SeiyaFunaokaJP/BlueCaster/releases)提供两种形式，内含文件相同。

| | 安装程序 | 便携版 |
|:--|:--|:--|
| 文件（x64） | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| 文件（ARM64） | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| 启动方式 | “开始”菜单项 **BlueCaster** | 解压到任意位置，运行 `bluecaster.exe` |
| 更新 | **设置 > 更新 > 立即更新** | 应用只会提示有可用更新 |
| 程序位置 | `%LOCALAPPDATA%\BlueCaster\` | 解压到的位置 |

- 安装程序无需管理员权限，并会添加卸载程序。
- 便携版需要把 `bluecaster.exe`、`bluecaster-core.exe` 和 `bluecaster-driver.exe` 放在同一个文件夹中。
- 两种形式都将设置、配置文件、链接密钥和固件保存在 `%APPDATA%\BlueCaster` 中，因此可以在两者之间切换。

{: .warning }
卸载时会删除 `%APPDATA%\BlueCaster`，除非你关闭**删除用户数据**。

要从 v1 或 2.0.x（A2DP Windows Bridge）升级？直接运行安装程序覆盖旧版本即可。设置和配对都会沿用（[详情](upgrading#from-v1)）。

## 第 1 步：首次运行设置 {#first-run}

插入 USB 蓝牙适配器并启动 BlueCaster。**设置向导**分四步，带你完成首次连接。

- 还没有音频设备，或者没有使用 WinUSB 的适配器时，向导会自动打开。
- **稍后设置**会跳过剩余步骤。**设置 > 高级 > 运行设置向导**可再次打开向导。

### 1. 选择适配器

- 如果列表中没有你的适配器，请插入后单击**刷新**。
- 标为**不支持**的适配器无法选择。

### 2. 驱动程序和固件

**准备此适配器**会把适配器的驱动程序替换为 WinUSB（[第 2 步](#winusb)），并下载该适配器所需的 Realtek 固件（[固件](#firmware)）。Windows 会请求管理员权限。

{: .warning }
BlueCaster 使用该适配器期间，Windows 通过它配对的设备（例如键盘或鼠标）在 Windows 中无法使用。**准备此适配器**会先列出这些设备，单击**取消**可让它们继续工作。自带 USB 接收器的设备不受影响。

### 3. 查找音频设备

1. 让音频设备进入配对模式。扫描会自动开始。
2. 单击设备旁边的**连接**，或输入地址后单击**使用**。
3. BlueCaster 会保存该设备并连接，编解码器设为“自动”（设备支持的最佳编解码器）。

- **添加设备**会断开当前设备，并扫描下一台设备。
- **导入 Windows 的配对**会导入 Windows 通过此适配器配对过的设备（[第 3 步](#headphones)）。
- 没有设备也可以单击**下一步**。之后可以在**音频设备**页面添加设备。

#### 虚拟音频线

如果已安装 **Hi-Fi Cable**，新设备会以它为输出源，否则使用 VB-CABLE。

| 音频线 | 推荐用于 | 在设置向导中 |
|:--|:--|:--|
| Hi-Fi Cable | 声音（增加的延迟最小） | **下载**会打开 VB-Audio 的网页 |
| VB-CABLE | 耳机的麦克风 | **安装**会下载并安装 VB-Audio 的安装包（1.3 MB） |

- 如果安装 VB-CABLE 时没有出现管理员权限提示，请重启 Windows。
- BlueCaster 发现新的音频线时，设为**默认设备**的设备会改用该音频线。

{: .note }
两种音频线都是 VB-Audio 的捐赠软件（[vb-cable.com](https://vb-cable.com/)）。BlueCaster 不附带 VB-CABLE，捐款归 VB-Audio 所有。公司和其他组织每次安装都需要购买许可证（[许可](https://vb-audio.com/Services/licensing.htm)）。

### 4. 常规设置

选择主题、启动、通知和更新选项，与“设置”中的选项相同。首次设置会开启**随 Windows 启动**和**在托盘中启动**。

## 第 2 步：为适配器分配 WinUSB {#winusb}

BlueCaster 通过 WinUSB（Windows 自带的通用 USB 驱动程序）直接控制适配器。使用**专用适配器**，内置蓝牙在 Windows 中就能继续使用。

设置向导中的**准备此适配器**会自动完成这一步。如需手动操作：

1. 打开**适配器**页面。
2. 单击**替换为 WinUSB 驱动程序**，并在管理员权限提示中确认。
3. 驱动程序一行现在显示 **WinUSB**。

如果驱动程序一行显示**请重新插拔或重启 Windows**，请拔下适配器后重新插入（内置适配器请重启 Windows）。在此之前，连接会失败，并显示 `failed to initialize WinUSB (error 50)`。

{: .warning }
适配器使用 WinUSB 期间，Windows 自带的蓝牙无法使用它。如果把内置适配器交给 BlueCaster，在恢复其驱动程序之前，**这台 PC 将完全无法使用 Windows 蓝牙**（鼠标、键盘和其他音频设备都无法使用）。

### 把适配器交还给 Windows

**适配器**页面上的**恢复原始驱动程序**会把适配器交还给 Windows 蓝牙。

- Windows 一次只使用一个蓝牙适配器。如果另一个适配器正在使用，请在设备管理器中禁用它，然后重新插拔此适配器。
- Windows 曾通过此适配器配对的耳机，无需重新配对即可在 Windows 中连接。BlueCaster 会把新密钥交给 Windows。
- LE 设备（LE Audio）需要在 Windows 中重新配对。开发者模式下也可以尝试转移 LE 密钥（[高级](advanced#developer-debug)）。

### 卸载时

| 选项 | 作用 | 默认 |
|:--|:--|:--|
| **恢复原来的蓝牙驱动程序** | 恢复 BlueCaster 分配过 WinUSB 的所有适配器 | 开启 |
| **删除用户数据** | 删除 `%APPDATA%\BlueCaster` 中的设置、编解码器、配对和固件 | 开启 |
| **移除 VB-CABLE** | 已安装 VB-CABLE 时显示 | 关闭，因为其他应用也可能在使用 |
| **移除 Hi-Fi Cable** | 已安装 Hi-Fi Cable 时显示 | 关闭，因为其他应用也可能在使用 |

- 对于用 Zadig 设置的适配器，**恢复原来的蓝牙驱动程序**默认关闭。开启后，由 Windows 为这些适配器选择驱动程序。
- 更新和静默卸载（`/S`）会保留 WinUSB 和用户数据。

### 改用 Zadig {#zadig}

使用 [Zadig](https://zadig.akeo.ie/) 安装的 WinUSB 驱动程序同样可用：

1. 在 Zadig 中选择 **Options > List All Devices**。
2. 选择你的 USB 蓝牙适配器。
3. 选择 **WinUSB**，然后单击 **Replace Driver**。

### 在设备管理器中手动操作 {#device-manager}

如果 BlueCaster 的列表中没有该适配器，或者**适配器**页面上的按钮执行失败，请使用设备管理器（右键单击**开始**）。这两项操作都需要管理员权限。

**替换为 WinUSB 驱动程序**

1. 在**蓝牙**下找到适配器。**查看 > 依连接排序设备**可以帮你把它与内置蓝牙区分开。
2. 右键单击适配器 > **更新驱动程序** > **浏览我的电脑以查找驱动程序** > **让我从计算机上的可用驱动程序列表中选取**。
3. 如果 Windows 询问设备类型，请选择**通用串行总线设备**。
4. 取消勾选**显示兼容硬件**，厂商和型号都选择 **WinUsb 设备**，单击**下一页**并确认。
5. 重启 BlueCaster，或重新打开**适配器**页面。

**恢复原来的驱动程序**

1. 在**通用串行总线设备**下右键单击该适配器 > **卸载设备**。如果驱动程序来自 Zadig，还要勾选**尝试删除此设备的驱动程序**。
2. 拔出适配器并重新插入。Windows 会安装自己的驱动程序。
3. 如果适配器随后带有黄色标记（例如代码 31），请选择**更新驱动程序** > **浏览我的电脑以查找驱动程序** > **让我从计算机上的可用驱动程序列表中选取** > **通用蓝牙适配器**。

## 第 3 步：查找耳机 {#headphones}

让耳机进入配对模式，然后在**音频设备**页面上单击**扫描设备**。扫描持续 30 秒。在设置向导中，扫描会一直持续到有设备连接为止。

### 手动输入地址

如果扫描找不到耳机，请在**手动：**下输入耳机的蓝牙地址并单击**使用**。常见格式都可以，例如 `AA:BB:CC:DD:EE:FF` 或 `AABBCCDDEEFF`。

要查看已与 Windows 配对的耳机的地址，请打开**设置 > 蓝牙和其他设备**，单击该设备，然后单击**属性**。

### 导入 Windows 的配对

Windows 通过此适配器配对过的耳机可以保留这些配对。

- 设置向导中的**导入 Windows 的配对**会列出这些设备。导入的设备无需进入配对模式即可连接。
- Windows 会请求管理员权限。
- **仍然添加**会把这类设备作为新设备重新配对。

新耳机的编解码器一开始为**自动**，输出源为系统音频。其他内容请参阅[使用方法](usage)。

---

## 固件（Realtek 适配器） {#firmware}

基于 Realtek 的适配器（如 TP-Link UB500）需要 Realtek 的固件。CSR 适配器不需要固件。其他芯片请参阅[推荐适配器](#adapters)。

{: .note }
没有固件时，Realtek 适配器仍能打开，看起来一切正常，但连接或串流会失败。适配器会一直保留已加载的固件，直到断电为止。因此删除文件后，要等重启或重新插拔适配器才会生效。

### 在应用中（下载引导）

**适配器**页面和设置向导会显示固件状态：

| 状态 | 含义 |
|:--|:--|
| **固件正常** | 固件文件已就位 |
| **无需 Realtek 文件** | 芯片设为**非 Realtek** |
| **未找到固件** | 缺少文件。状态会列出文件名 |

**下载固件**会从 linux-firmware（kernel.org）下载文件，校验后保存到固件文件夹。这些文件不属于 BlueCaster，只在你要求时才会下载。

### 手动下载

1. **打开下载页面**会打开 [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt)。下载与芯片对应的固件和配置 `.bin` 文件（如 `rtl8761bu_fw.bin` 和 `rtl8761bu_config.bin`）。
2. **打开固件文件夹**会打开 `%APPDATA%\BlueCaster\firmware`。把这两个文件放进去。

{: .note }
这些 Realtek 专有文件来自 linux-firmware 项目。再分发条款请参阅 [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE)。

### 装有 Realtek Windows 驱动程序时的 RTL8761B

如果已安装 Realtek 的 Windows 驱动程序，RTL8761B 适配器（如 TP-Link UB500）无需下载固件。BlueCaster 会使用该驱动程序的固件。

如需改为加载固件文件夹中的文件，请在该适配器的固件区域中选择**使用自定义固件**。选择**使用驱动程序的固件**即可切换回来。

### 其他厂商

其他厂商的适配器会用标签显示固件的来源：

| 标签 | 厂商 | 说明 |
|:--|:--|:--|
| **来自 MediaTek 的驱动程序** | MediaTek | 请保留厂商的 Windows 驱动程序 |
| **来自 Qualcomm 的驱动程序** | Qualcomm | 请保留厂商的 Windows 驱动程序 |
| **来自 Wi-Fi 驱动程序** | Marvell | 请保持 Wi-Fi 开启 |
| **来自固件文件夹** | Intel | 请参阅 [Intel 详情](#intel-details) |
| **可选** | Broadcom | 请参阅 [Broadcom 详情](#broadcom-details) |
| **不需要** | CSR、Barrot、Actions、Realtek RTL8761C | |

加载后，标签显示**已加载**或**未加载**。

### 蓝牙芯片设置

**适配器**页面上的**蓝牙芯片**列表决定 BlueCaster 是否上传 Realtek 固件：

| 选项 | 含义 |
|:-------|:--------|
| **自动**（默认） | 为已知的 Realtek 适配器选择对应的芯片。其他适配器不上传 Realtek 固件 |
| **非 Realtek** | 从不上传 Realtek 固件 |
| **RTL8761BU**、**RTL8822CU**…… | 用于“自动”无法识别的 Realtek 适配器，例如 OEM 产品 |
| **Custom** | 上传固件文件夹中的 `custom_fw.bin` 和 `custom_config.bin`，代替芯片自身的文件。仅适用于“自动”能识别的 Realtek 适配器 |

{: .warning }
不要为非 Realtek 适配器选择 Realtek 芯片或 **Custom**，否则适配器可能无法启动。

---

## 推荐适配器 {#adapters}

对于 LDAC 等高比特率编解码器，USB 蓝牙 5.0+ 适配器效果最好。用户试过的适配器和耳机，请参阅[已验证的硬件](hardware)。

| 芯片组 | 产品示例 | 固件 | 说明 |
|:--------|:-----------------|:---------|:------|
| Realtek | TP-Link UB500、RTL8761BU | 来自 Realtek 的驱动程序，或[下载](#firmware) | 测试最充分 |
| Realtek | RTL8852BD（`0BDA:B853`）、RTL8852BT、RTL8922A | 来自 Realtek 的 Windows 驱动程序，或日志中列出的文件 | 尚未在实际硬件上测试 |
| Realtek | RTL8761C 适配器（ASUS USB-BT540、USB-BT600、Edimax `7392:F611`） | 无需固件 | 开箱即用 |
| Realtek | RTL8922D | – | 不支持（[帮助添加支持](chip-support)） |
| CSR | CSR8510 适配器 | 无需固件 | 开箱即用 |
| Barrot | 蓝牙 5.3 / 5.4 / 6.0 适配器（`33FA:0001`、`33FA:0010`、`33FA:0012`） | 无需固件 | 目前有两份用户报告 |
| Barrot | 蓝牙 6.0 适配器（`33FA:0013`、`33FA:0014`） | 无需固件 | 尚未在实际硬件上测试 |
| Marvell | Microsoft Surface Pro / Surface Book（88W8897） | 来自 Wi-Fi 驱动程序：请保持 Wi-Fi 开启 | 尚未在实际硬件上测试 |
| Actions | ATS2851 适配器（`10D7:B012`） | 无需固件 | 尚未在实际硬件上测试 |
| Broadcom | ASUS BT400（BCM20702）及其他 BCM20702 / BCM20703 / BCM43142 | 可选补丁（[详情](#broadcom-details)） | 不用补丁也能工作 |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc`（[详情](#intel-details)） | 从 Intel 驱动程序读取文件的功能尚未在实际硬件上测试 |
| MediaTek | MT7925、MT7927、MT7922、MT7921、MT7902（AMD RZ717、RZ738、RZ616、RZ608） | 来自 MediaTek 驱动程序的 `BT_RAM_CODE_MT*_hdr.bin`，或 linux-firmware 的 `mediatek/` | MT7927 尚未在实际硬件上测试 |
| MediaTek | MT7663 | 来自 MediaTek 驱动程序的补丁文件，或日志中列出的文件 | 尚未在实际硬件上测试 |
| Qualcomm | QCA61x4、QCA9377、WCN6855（FastConnect 6900）、WCN785x（FastConnect 7800） | 来自 Qualcomm 的驱动程序，或 linux-firmware 的 `qca/` | 尚未在实际硬件上测试 |
| Qualcomm Atheros | AR3012 及其他 AR30xx（较旧的笔记本电脑） | 来自 Qualcomm Atheros 的驱动程序，或日志中列出的文件 | 尚未在实际硬件上测试 |
| MediaTek、Qualcomm | MT7935、MT7630、MT7650、QCA6290 | – | 不支持（[帮助添加支持](chip-support)） |

从 linux-firmware 获取的文件或日志中列出的文件，请放入固件文件夹。

### 在多个适配器之间选择

BlueCaster 会使用找到的第一个使用 WinUSB 的适配器。要使用另一个适配器，请在**适配器**页面上该适配器的卡片中单击**使用此适配器**。

### Broadcom 详情 {#broadcom-details}

- 如果装有 Broadcom 的 Windows 驱动程序，BlueCaster 会上传该驱动程序中的补丁。固件文件夹中的 PatchRAM `.hcd` 文件优先。
- 如果补丁上传失败，BlueCaster 会请你重新插拔适配器，之后不再上传补丁。
- 驱动程序的补丁尚未在实际硬件上测试。

### Intel 详情 {#intel-details}

- 冷启动后，适配器需要日志中列出的 `ibt-*.sfi` 和 `ibt-*.ddc` 文件。
- 如果装有 Intel 的 Windows 驱动程序，BlueCaster 会从中读取这些文件。否则，请将 linux-firmware `intel/` 中的文件放入固件文件夹。
- 7260 / 3160 / 7265 / 3165 / 3168 无需文件。
