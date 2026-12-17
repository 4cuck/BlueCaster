---
title: 高级功能与开发者模式
layout: default
parent: 首页
nav_order: 2.3
---

# 高级功能与开发者模式
{: .no_toc }

用于测试设备、调整链路以及检查 BlueCaster 所发送内容的工具。大多数用户都不需要它们。

- 其中大部分工具需要开启**设置 > 高级 > 开发者模式**。
- 其余的是面向专业用户的工具：命令行、HCI 捕获和对端接收器测试。

## 目录
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## 开发者模式 {#developer-mode}

**设置 > 高级 > 开发者模式**无需重新启动即可生效。开发者模式会添加：

- [开发者](#developer)页面和**工具**页面
- 编解码器设置中的 SBC **帧结构**（请参阅[编解码器选项](#developer-codec-options)）
- 日志中更多的细节

以下各项还需要开启各自的开关：

- **Opus (PipeWire)** 编解码器：**开发者 > 流传输 > 编解码器设置**中的 **Opus (PipeWire) 编解码器**
- **音频设备**上的**服务**标记及其中的配对密钥：**开发者 > 调试**中的**显示服务**和**显示配对密钥**（请参阅[服务与配对密钥](#shared-pairing)）
- **适配器**上的**读取芯片信息**：**工具 > 选择工具**中的**芯片工具和不支持的适配器**（请参阅[芯片](#developer-chip)）

## 开发者 {#developer}

**开发者**页面用于测试设备和排查问题。其中部分设置只对某些设备有效。此页面共有五个选项卡：**功能**、**流传输**、**适配器**、**日志**和**调试**。

在开发者模式下，菜单中还会显示**工具**页面。可在**工具 > 选择工具**中选择要显示的工具。

### 功能 {#developer-app-settings}

**功能**选项卡中的开关分为**音频**、**显示**和**更新**三组。关闭的功能会被隐藏，也不会使用。

| 设置 | 作用 | 默认 |
|:--------|:-------------|:--------|
| **使用音量合成器** | 开启**音量合成器**页面、浮出窗口中的应用列表和输出静音（请参阅[音量合成器与输出静音](#volume-mixer)）。不推荐使用：要让电脑不发声，VB-CABLE 是更好的办法 | 关 |
| **在源列表中显示所有音频设备** | **音频设备**页面上的**输出源**和**输入源**会列出所有设备，包括不适用的设备（请参阅[在源列表中显示所有音频设备](#every-audio-device)） | 关 |
| **隐藏虚拟音频设备警告** | 隐藏缺少 VB-Audio 线缆的警告（请参阅[虚拟线缆](usage#virtual-cables)） | 关 |
| **检查更新时包括 Alpha 版本** | 也会提示 Alpha 版本：在两个 beta 版本之间发布的构建（例如带有新的芯片支持），发布更频繁，测试较少 | Alpha 版本中开启 |

此选项卡中还有**交叉馈送 (Crossfeed)**（请参阅[交叉馈送 (Crossfeed)](#crossfeed)）和**在托盘图标上显示电池电量**（请参阅[托盘与浮出窗口](usage#tray)）。

### 编解码器设置 {#developer-codec-settings}

**流传输**选项卡的**编解码器设置**下有：

- **Opus (PipeWire) 编解码器**：在**编解码器**页面上添加 **Opus (PipeWire)** 卡片（请参阅 [Opus (PipeWire)](#opus-pipewire)）。
- 用于查明设备为何没有声音的开关：RTP 标记位、AAC 配置和编码器选项。
- 每台已保存设备的**最大媒体数据包大小**（请参阅[最大媒体数据包大小](#max-packet)）。
- **自动选择编解码器时也使用各编解码器的设置**：开启自动选择时，编解码器卡片的 **…** 可以直接打开，不会关闭自动选择。“自动”选择的编解码器会用这些设置连接，而不是“自动”的设置。
- **让采样率和位深度匹配电脑的输出**：设为“自动”的采样率或位深度会跟随 Windows 声音设置中输出设备的格式，而不是 48 kHz。
  - 在设备为该编解码器列出的采样率中，BlueCaster 优先使用电脑自身的采样率，其次是同一系列（44.1 kHz 或 48 kHz 的倍数）中最接近的采样率，再次是高于它的最接近的采样率。
  - 16 位输出以 16 位串流。
- **忽略设备的最大比特率**：即使设备列出的最大值更低（LHDC V5、AAC 或 Opus 05 的比特率，或 SBC 的 bitpool），所有编解码器也以所选音质的比特率运行。
  - 此时**编解码器**页面会提供所有音质和 bitpool。
  - 超过最大值时，设备可能断续或无声。
- **加快 ABR 并提高比特率上限**：开启 ABR 时，LHDC V5 会升到 400 kbps 以上，最高到 1000 kbps 或设备的最大值。
  - 高于 400 kbps 时，如果连接不稳定，LHDC V5 会逐级下调。
  - LDAC 每秒提升一级音质，而不是每 2 到 6 秒。
  - 连接较弱时，断音会更频繁。
- **发送队列上限**（请参阅[发送队列上限](#send-queue-limit)）。
- **发送时编码**：链路停滞期间，音频以未编码的形式等待，而不是以已编码的数据包等待。
  - 因此开启 ABR 时（SBC、SBC XQ、LDAC、LHDC V5 和 aptX Adaptive），音频会以 ABR 在此期间降到的比特率发送，而不是停滞开始时的比特率。
  - 停滞本身不会缩短：在无线恢复之前什么都发不出去。只是之后追赶时所需的数据更少。
  - 等待时间超过发送队列上限的音频无论如何都会被丢弃。“诊断”会把等待中的音频计入发送队列等待时间。

在 **编解码器** 中，AAC、LHDC V5、Opus 和 Opus (PipeWire) 设置的 **开发者** 选项卡里有 **编码器比特率（kbit/s）**：

- 编码器使用此比特率，而不是所选音质的比特率。留空即可恢复使用音质的比特率。
- LHDC V5 可接受 64 到 1000 kbit/s 之间的任意比特率，而不仅是 Android 使用的几档。介于两档之间的比特率可以让每个数据包容纳两帧而不是一帧，耳机收到的数据包数量因此减半。
- 设备的上限和媒体数据包大小仍然适用。日志会显示正在使用的比特率。对于 LHDC V5，日志还会显示每个数据包的帧数。
- 设置比特率后，LHDC V5 的 ABR 会关闭。
- 部分耳机在 Android 从不使用的比特率下会没有声音。

以上选项默认全部关闭，并在下一次串流开始时生效。只要有一项开启，就会显示横幅提示。**全部关闭**可将它们全部重置。

### 厂商 {#developer-vendors}

在**流传输**选项卡上，**厂商**用于设置 BlueCaster 是否使用耳塞自己的协议：华为用于 LDAC 和低延迟，OPPO 用于 Hi-Res，vivo 用于 LE Audio，AirPods 和许多其他耳塞用于电池、噪声控制、均衡器和多点连接（请参阅[编解码器](usage#codecs)）。

- 每个厂商都有**厂商协议**设置：
  - **自动**（默认）：报告自己由该厂商制造的耳塞，与名称无关
  - **始终**：任何设备
  - **不使用**
- OPPO 还有**每次连接都请求 Hi-Res（每次重新连接）**。
- vivo 还有**每次连接都检查 LE Audio**。
- Sony：选择 LDAC 时，BlueCaster 会开启耳机的音质优先模式。此功能尚未在真实耳机上试过，因此只在开发者模式下有效。
- Nothing（含 CMF）：选择 LDAC 或 LHDC V5 时，BlueCaster 会将耳机的高清编解码器设置切换为该编解码器。此功能尚未在真实耳机上试过，因此只在开发者模式下有效。
- Soundcore：选择 LDAC 时，BlueCaster 会开启耳机的 LDAC 设置。此功能尚未在真实耳机上试过，因此只在开发者模式下有效。
- EarFun：选择 LDAC 或 aptX 系列编解码器时，BlueCaster 会相应地更改耳塞的编解码器设置。如果耳塞未报告 EarFun 为制造商，请选择**始终**。此功能尚未在真实耳塞上试过，因此只在开发者模式下有效。
- Technics、Edifier、Audio-Technica、UGREEN 和 Cambridge Audio：选择 LDAC 时，BlueCaster 会开启耳机的 LDAC 设置。Audio-Technica 仅支持部分型号。此功能尚未在真实耳机上试过，因此只在开发者模式下有效。
- FiiO 接收器（BTR 系列）：选择 LDAC、aptX、aptX HD 或 AAC 时，如果接收器未提供该编解码器，BlueCaster 会在接收器中开启它。FiiO Control 会关闭所有未勾选的编解码器。BlueCaster 从不关闭编解码器。如果编解码器仍未出现，BlueCaster 会恢复之前的编解码器列表。BlueCaster 只更改已知的型号。此功能尚未在真实接收器上试过，因此只在开发者模式下有效。
- SoundPEATS、QCY 和 Moondrop：选择 LDAC 时，BlueCaster 会开启耳塞的 LDAC 设置。BlueCaster 无法按制造商识别这些耳塞，因此**自动**永远不会使用此功能。请改为对该厂商选择**始终**。这样，BlueCaster 只会更改应答方式与该厂商耳塞一致的耳塞，不会改动其他设备。SoundPEATS 耳塞在开启多点连接时不会被更改。QCY 需要开启 LE Audio 或助听器功能，因为 BlueCaster 通过蓝牙 LE 查找 QCY 耳塞。此功能尚未在真实耳塞上试过，因此只在开发者模式下有效。
- SoundPEATS、EarFun、UGREEN、1MORE 和 Moondrop：设为**自动**时，BlueCaster 也能根据应答方式识别这些耳塞并提供噪声控制。如果没有出现噪声控制，请对该厂商选择**始终**，然后重新连接耳塞。
- Technics：要使用噪声控制、电量和均衡器，请选择**始终**。Technics 耳塞报告的厂商是其芯片厂商而不是 Technics，因此**自动**无法识别。BlueCaster 只控制 EAH-AZ80 和 EAH-AZ100。
- 如果对多个厂商选择了**始终**，BlueCaster 会依次尝试这些厂商来进行噪声控制，并优先尝试耳塞自身报告的厂商。
- 更改在下一次串流开始时生效。只要有一项被更改，就会显示横幅提示，**全部关闭**可将它们重置。
- 关闭开发者模式后不会使用这些设置。

### 适配器 {#developer-adapters}

- **避开 Wi-Fi 信道的综合模式**（请参阅[综合](#afh-blend)）。
- **为 RTL8761B 以外的 Realtek 芯片使用适配器驱动程序中的固件**。
- **同时显示不是蓝牙适配器的设备**：用于查找**适配器**列表中没有的适配器。
- **MediaTek LE Audio**：针对 MediaTek 适配器的实验性设置。

### 日志 {#developer-logging}

- 日志文件的保留时间（默认 7 天）。
- 每日大小上限（默认 100 MB）。
- 保持开启的详细日志：没有 24 小时或 1 小时的限制，并从核心启动时就开始记录。
- 每 10 秒一次的串流健康状况行。
- **记录最初的数据包**：将每个数据包的大小、时间戳和开头几个字节写入日志。
- **添加标记**：在日志中写入一行带编号的标记，便于之后找到这一时刻。

关闭开发者模式后会恢复为默认值。

### 对端接收器测试 {#developer-receiver}

要使用此工具，请在**工具 > 选择工具**中开启**对端接收器测试**。此工具向另一台电脑上的测量用接收器串流，并比较发送的内容和到达的内容（请参阅[对端接收器测试](#receiver)）。

### 芯片 {#developer-chip}

- 要使用此工具，请在**工具 > 选择工具**中开启**芯片工具和不支持的适配器**。
- 在使用 WinUSB 的适配器上运行芯片脚本：对芯片发出的请求，可以手动输入，也可以从文件加载。
- 此工具供为芯片添加支持的人使用（请参阅[添加芯片支持](chip-support#chip-scripts)）。
- 可能更改芯片的行只有在单击**允许运行**后才会运行。
- 运行期间蓝牙会停止，下次需要时自动重新启动。

开启同一开关后，**适配器**页面上还会有：

- 使用 WinUSB 的适配器上的**读取芯片信息**：把芯片对几条读取命令的应答保存到 `logs\probe\`，供为它添加支持的人使用。期间蓝牙会停止，下次需要时自动重新启动。之后，**在 GitHub 上报告**会新建一个已填好这些信息的 issue。
- 为 BlueCaster 无法使用的适配器分配 WinUSB（请参阅[BlueCaster 无法使用的适配器](usage#unsupported-adapters)）。

### 调试 {#developer-debug}

实验性功能，默认全部关闭。

- **显示服务**（请参阅[服务与配对密钥](#shared-pairing)）。

**配对密钥与 Windows** 下有：

- **显示配对密钥**（请参阅[配对密钥](#pairing-keys)）。
- **恢复原始驱动程序时，也将 LE 密钥复制到 Windows**：在**恢复原始驱动程序**时，把 BlueCaster 的 LE 密钥（Long Term Key、EDIV、Rand、密钥长度、Identity Resolving Key）写入 Windows。
  - 仅限 Windows 已为该适配器保存了 LE 密钥的设备。
  - Windows 原有的密钥会保存在 `pairing\replaced_windows_keys.json` 中，只有你的 Windows 用户能读取。
- **与 Windows 比较**（需要管理员权限）：针对一个适配器，统计链接密钥和 LE 密钥在 BlueCaster 与 Windows 中相同、不同或只存在于一方的设备数量。
  - 结果只显示和记录数字，从不包含地址或密钥，因此可以放心分享。
  - 结果还会列出 Windows 为该适配器及其 LE 设备保存的值的名称、类型和大小，但从不显示其数据。

## 编解码器选项 {#developer-codec-options}

### SBC 帧结构 {#sbc-frame-setup}

SBC 和 SBC XQ 设置中的**帧结构**需要开发者模式。

- 设置块数、子带数、比特分配，以及 SBC 的声道模式。
- “自动”采用 16 块、8 子带、响度和联合立体声。
- 设备不接受某个值时，BlueCaster 连接时会对该值使用“自动”。
- 在一位用户测试的 Sony 设备上，12 块会使声音失真，并可能断开连接。编码器的输出能正确解码，其他块数也能正常播放。
- 关闭开发者模式后，这些选择仍会保存，但不会使用。

### aptX Adaptive: 源端定时 {#aptx-adaptive-source-timed}

**源端定时** 开关位于 aptX Adaptive 和 aptX Adaptive LL 的设置中，不需要开发者模式。

- 该开关适用于使用 aptX Adaptive 时没有声音的耳机，例如 Bose QC Ultra Headphones。
- 开启后，BlueCaster 会根据蓝牙适配器的时钟，在每个数据包中标注播放时间。
- 适配器必须能够报告该时钟。如果不能，串流不会开始，日志会记录原因。

### Opus (PipeWire) {#opus-pipewire}

- **Opus (PipeWire)** 卡片即 PipeWire 的 Opus 05 编解码器，用于 PipeWire 接收端。该卡片仅在开启**开发者 > 流传输 > 编解码器设置 > Opus (PipeWire) 编解码器**后显示。
- Opus 05 无论排在哪里，都只在被选择时使用。关闭该开关后，即使已选择 Opus 05 也不会使用。

#### Opus 05 详情 {#opus-05}

Opus 05 是 PipeWire 自己的 A2DP Opus 厂商编解码器（Vendor ID 0x000005F1，Codec 0x1005；PipeWire `opus_05`）。只有 PipeWire 实现了它，因此接收端必须是一台把 PipeWire 作为 A2DP 接收端运行的电脑。

- BlueCaster 只发送立体声音乐（不支持 5.1 / 7.1，也没有回传声道）。
- 48 kHz，10 ms 帧（接收端只支持 20 ms 时使用 20 ms）。
- 使用与 Opus 相同的 libopus 编码器和比特率，上限为接收端的限制。
- “自动”从不选择它。请在**编解码器**页面（需开启该开关）中选择，或使用 `-c opus05`。
- Opus 05 通过了针对一个提供 PipeWire 能力的虚拟接收端的端到端测试，但尚未在真实的 PipeWire 接收端上试用过。

| Ubuntu | PipeWire | 可解码 |
|:--|:--|:--|
| 24.04 LTS | 1.0.5 | 仅 Opus 05 |
| 25.10 | 1.4.7 | Opus 05 和 Android 的 Opus |
| 26.04 LTS | 1.6.2 | Opus 05 和 Android 的 Opus |

作为 A2DP 接收端，PipeWire 自 0.3.57 起可以解码 Opus 05，自 1.2.0 起可以解码 Android 的 Opus（`opus_g`）。这两种编解码器都尚未与 BlueCaster 一起测试过。

### SSC {#ssc}

- **SSC** 卡片是三星用于 Galaxy Buds 的编解码器。SSC 是 Samsung Scalable Codec 的缩写。三星把 24 位模式称为 Samsung Seamless Codec。
- SSC 无论排在哪里，都只在被选择时使用。
- SSC 可以在 Galaxy Buds 2 上播放（参见[已验证的硬件](hardware#headphones)）。其他 Galaxy Buds 型号尚未测试。

| 采样率 | 位深度 | 比特率 | 开启 ABR 时 |
|:--|:--|:--|:--|
| 44.1 kHz | 16 位 | 192 kbps | 先降到 128 kbps，再降到 88 kbps |
| 48 kHz | 16 位或 24 位 | 192 kbps | 先降到 128 kbps，再降到 88 kbps |
| 96 kHz | 24 位 | 584 kbps | 先降到 291 kbps，再降到 152 kbps |

- 设为**自动**时，SSC 以 48 kHz 运行。如果耳塞列出了 24 位模式，SSC 就使用 24 位。
- 在 44.1 kHz 和 48 kHz 下，如果耳塞没有列出 192 kbps，SSC 以 128 kbps 运行。
- **ABR** 会在连接拥塞时降低比特率，并在连接恢复后重新提高比特率。Galaxy 手机也是这样做的。
- 在命令行中，使用 `-c ssc`。需要 96 kHz 时，再加上 `--rate 96000`。
- 在 44.1 kHz 和 48 kHz 下，192 kbps 是最高比特率。只有 96 kHz 模式的比特率更高，而且只有列出 96 kHz 模式的耳塞才能使用。
- Galaxy Buds 2 列出了 16 位的 44.1 kHz 和 48 kHz，以及 24 位的 48 kHz，但没有列出 96 kHz 模式。因此，SSC 在 Galaxy Buds 2 上以 48 kHz、24 位、192 kbps 运行。
- BlueCaster 与三星没有关联，BlueCaster 的 SSC 支持也未经三星认证。

### OPPO Hi-Res {#oppo-hi-res-again}

LHDC V5 设置中的**重新请求 Hi-Res**会清除设备列出的内容和已请求的记录，下次连接时会再次请求（请参阅 [OPPO Hi-Res](usage#oppo-hi-res)）。

## 音频设备选项 {#developer-audio-options}

### 交叉馈送 (Crossfeed) {#crossfeed}

开启**开发者 > 功能 > 交叉馈送 (Crossfeed)** 后，**音频设备**中每个设备的**均衡器**下方都有**交叉馈送 (Crossfeed)** 设置。它让耳机听起来更像音箱：在预设频率以下，每只耳朵也会听到少量另一声道的声音。

- 预设来自 bs2b：**默认** (700 Hz, 4.5 dB)、**Chu Moy** (700 Hz, 6 dB)、**Jan Meier** (650 Hz, 9.5 dB)。
- **非常强** (1000 Hz, 2 dB) 和 **强** (700 Hz, 3 dB) 混入的另一声道声音比 bs2b 的任何预设都多。
- 浮出窗口中有当前设备的**交叉馈送 (Crossfeed)** 开关。关闭后预设会保留。
- 交叉馈送仅适用于立体声音频流。更改会立即生效，播放时也是如此。

### Windows 默认设备 {#developer-default-devices}

在**音频设备**页面上，开发者模式会显示两个开关。不在开发者模式下时，这两个开关始终开启：

- **连接期间设为 Windows 默认输出设备**：使用虚拟设备或声音设备时（请参阅[连接期间的 Windows 默认输出](usage#default-output-while-connected)）。Windows 没有用于更改默认设备的公开 API。BlueCaster 与其他音频切换工具一样，使用未公开的 IPolicyConfig 接口（Windows 10 和 11）。
- **输入源**下的**连接期间设为 Windows 默认输入设备**：在设备连接期间，把线缆的录音端（*CABLE Output*）设为 Windows 默认麦克风。

麦克风的**开**模式会让麦克风一直打开。这样，录制输出设备的应用（例如 OBS 的音频输出采集）就能从那里获取麦克风。**自动**无法判断是否有人在收听声卡。不在开发者模式下时，设为**开**的设备与**自动**效果相同。

### 在源列表中显示所有音频设备 {#every-audio-device}

开启**开发者 > 功能 > 在源列表中显示所有音频设备**后，**输出源**和**输入源**列表会列出所有设备：

- 没有录音端的输出设备（扬声器等）列在**监听**下，因为它们只能播放麦克风。
- VB-CABLE 的 16 声道线缆显示为 *CABLE Output · CABLE In 16ch*：先是共用的录音端，再是它自己的名称。
- 输出源所用的线缆显示为灰色，名称后带有 *（用作输出源）*。

### 音量合成器与输出静音 {#volume-mixer}

开启**开发者 > 功能 > 使用音量合成器**后，BlueCaster 可以将电脑的输出静音，并设置各应用的音量。

- **连接期间将 Windows 默认输出设备静音**（位于**音量合成器**页面；默认关闭）会在串流期间将该设备静音，并在串流停止时取消静音。
  - 静音适用于测试音以外的所有捕获来源。
  - 静音不会影响 BlueCaster 捕获的音频。
- 此时，Windows 的静音键会改为让耳机静音：BlueCaster 发送静音。再按一次即可恢复播放。该设备保持静音。
- 音量键在 Windows 中也会取消静音，但此时该设备仍保持静音，耳机继续播放。
- 对于 LE Audio 设备，静音键只会让该设备保持静音。
- 你自己静音的设备会保持静音。
- 关闭开发者模式时，无论此设置如何，都不会静音。
- 可以在**音量合成器**页面和浮出窗口中设置各应用的音量，无论是否使用静音。即使输出已静音（此时 Windows 合成器可能会切断声音），这些控件也能正常使用。
- 如果 Windows 默认输出是虚拟设备，将其静音可能会让串流也没有声音。此时请关闭静音。

{: .warning }
如果 BlueCaster 意外退出，设备会保持静音。请在 Windows 中取消静音。

## 最大媒体数据包大小（每台设备） {#max-packet}

**最大媒体数据包大小**设置每个蓝牙数据包中音频数据的上限，范围为 679 到 1679 字节。需要不同值的音频设备可以各自设置。

- 在**开发者 > 流传输 > 编解码器设置**中设置（每台已保存的设备一个字段），或在 CLI 模式下使用 `--max-packet <bytes>`。
- 音频设备自身的上限（MTU）也始终有效，BlueCaster 使用两者中较小的值。
- 更改从下次连接时生效。
- 关闭开发者模式后，该值仍会保存，但不会使用，此时采用默认值。

**推荐使用 1005（默认）。**

- 1005 正好容纳一个蓝牙基带数据包（3-DH5）。
- 更大的值只能节省 1-2% 的开销，而每丢失一个数据包会损失更多音频。
- 679 正好容纳一个 2-DH5 数据包，也是 LDAC 接受的最小值。

## 发送队列上限 {#send-queue-limit}

**开发者 > 流传输 > 编解码器设置 > 发送队列上限**设置媒体数据包在发送队列中最多可等待多久，超时即被丢弃：50 到 2000 ms（留空 = 100 ms）。

- 该上限本身不会增加延迟。链路良好时，也没有数据包会接近这个上限，因此该上限不会降低延迟（请参阅[延迟](usage#latency)）。
- 该上限只在无线停滞时起作用。上限较短时，会以一段声音中断换取之后更少的延迟。

## 过时音频与音频流重启 {#stale-audio}

- 适配器会丢弃未能在 100 ms 内送达的媒体数据包。只有音频会被丢弃：控制消息、AVRCP 和通话始终会送达。不支持此功能的适配器会保留所有数据包。
- 环境变量 `BLUECASTER_MEDIA_FLUSH_MS` 可设置其他上限，最大 1279 ms。设为 `0` 则不再丢弃，发送队列上限恢复为 350 ms（LHDC V5 低延迟时为 100 ms）。
- 如果 10 秒内丢失 40% 或更多的音频，链路连续 5 秒无丢失后，音频流会自动重启。重启最多每 30 秒一次。`BLUECASTER_RESYNC_LOSS_PCT` 可设置其他阈值，设为 `0` 则不再重启。
- **诊断 > 链路质量**中的**丢弃的数据包**也包含适配器丢弃的数据包。

## 验证媒体流（bluecaster_decode） {#verify-stream}

大多数耳机无法显示正在使用的编解码器。通过 HCI 捕获，可以检查 BlueCaster 实际发送了什么。

### 录制捕获 {#hci-capture}

- **诊断 > 开始 HCI 捕获** / **停止 HCI 捕获**会记录一份 HCI 数据包日志：设置文件夹根目录下的 `hci_<date>_<time>.pklg`。
- 该日志包含编解码器协商和发送的每个媒体数据包。
- 在 CLI 模式下，`--hci-capture <file.pklg>` 会记录整个运行过程。
- 默认情况下，捕获会经过屏蔽处理，不包含音频、蓝牙地址、设备名称、配对密钥以及键盘和鼠标输入。数据包的大小和时间信息会保留。
- **保存诊断包**会包含经过屏蔽处理的捕获。
- 如需为 `bluecaster_decode` 保留音频，请在开始捕获前打开 **开发者 > 日志 > 在 HCI 捕获中保留音频**。在 CLI 模式下，请添加 `--hci-capture-keep audio`。
- **在 HCI 捕获中保留地址、密钥和输入**还会保留设备名称。打开任一开关后录制的捕获不会包含在诊断包中。
- 可以在连接前开始捕获，也可以在串流过程中开始。
- 如果在连接期间开始捕获，BlueCaster 会先写入它记住的连接建立数据包（L2CAP 信道建立和 AVDTP 信令，包括编解码器协商）。因此该文件仍然可以分析。
- “诊断”会在记录期间和停止后显示文件路径。

{: .warning }
在 LDAC 990 kbps 下，捕获文件每小时大约增长 0.5 GB。请只在需要时进行捕获。

### 检查捕获 {#check-capture}

可以用 Wireshark 打开捕获文件，或使用开发者工具 `bluecaster_decode`（需从源代码构建，请参阅[构建](building)）进行检查：

```
bluecaster_decode "%APPDATA%\BlueCaster\hci_20260925_120000.pklg" -o C:\temp\check
```

该工具会跟踪 AVDTP 信令（SET_CONFIGURATION / RECONFIGURE 以及耳机是否接受），提取 BlueCaster 发送的媒体数据包，并对照协商的配置进行检查：

| 编解码器 | 检查内容 | 输出 |
|:------|:----------------|:-------|
| SBC、SBC XQ、FastStream、AAC、aptX、aptX HD、aptX LL、Opus、Opus 05、SSC | 使用参考解码器完整解码；帧参数与配置是否一致；媒体负载标头中的帧数 | 可供试听的 `<prefix>.<n>.<codec>.wav` |
| LDAC | 仅检查帧头（同步字、采样率、声道模式、帧长度）、帧数和比特率。不存在开源的 LDAC 解码器 | 仅报告 |
| LHDC V5 | 仅检查帧头（媒体负载标头中的帧数、序列号）和比特率。不存在开源解码器 | 仅报告 |
| aptX Adaptive | 仅检查其自身的 RTP 标头（采样计数时间戳、延迟模式）和编解码器数据包标头。不存在开源解码器 | 仅报告 |

- `bluecaster_decode --le-audio` 对 LE Audio 捕获（通过 CIS 传输的 LC3）进行同样的检查。
- 对于每个流，该工具还会报告 RTP 序列号的间断、RTP 时间戳的推进速度、比特率，以及蓝牙控制器报告已完成的 ACL 数据包数量。
- 最后一行为 `RESULT: OK` 或 `RESULT: PROBLEMS FOUND`（退出代码为 0 或 1）。

{: .note }
这表明了 BlueCaster 发送的内容，并证明这些内容对协商的编解码器有效。由于接收端只能解码协商好的编解码器，如果耳机的声音正常，而且报告也没有问题，就有力地证明该编解码器确实在使用中。

## 无线选项卡与综合 {#radio-and-blend}

### 无线选项卡 {#radio-tab}

**诊断 > 无线**会绘制适配器为该链路报告的信道图（Read AFH Channel Map）。即使电脑没有 Wi-Fi，也能看出链路在哪里受到干扰。

- 红色信道是适配器自身的 AFH 排除的信道。
- 某个 Wi-Fi 信道宽度的大部分为红色时，选项卡会指出该信道。
- BlueCaster 要求适配器避开的信道（“自动”或“手动”，请参阅[避开 Wi-Fi 信道](usage#avoid-wifi)）带有边框。

在开发者模式下，**扫描**会请 Windows 重新扫描 Wi-Fi，并把每个 2.4 GHz 网络画在频段上，信号越强位置越高。

- 在 Windows 11 24H2 及更高版本中，该列表属于位置信息。Windows 可能会请求位置访问权限；如果关闭了**允许桌面应用访问你的位置**，Windows 不会返回列表。
- 扫描不会改变 AFH：“自动”仍只避开本机所用的信道（原因请参阅[避开 Wi-Fi 信道](usage#avoid-wifi)）。

在开发者模式下，设备卡片还会显示**设备报告的制造商**：即耳机自己报告的制造商。这通常是耳机蓝牙芯片的制造商，而不是品牌。每次连接时，日志也会记录该制造商。向我们报告它，可以帮助 BlueCaster 识别更多耳机。

### 综合 {#afh-blend}

开启**开发者 > 适配器 > 避开 Wi-Fi 信道的综合模式**后，**避开 Wi-Fi 信道**还提供**综合**，强度可选**弱**、**中**或**强**。“综合”会避开“自动”所避开的信道，另外还会避开有两种迹象表明存在干扰的蓝牙信道：

- 11 MHz 以内接收到的 Wi-Fi 网络，从 -90 dBm 开始计入，-50 dBm 时完全计入。
- 适配器自己在最近的信道图中排除该信道的频率。

| 设置 | 始终保留使用的信道（共 79 个） |
|:--------|:-----------------------------------------|
| **弱** | 56 |
| **中** | 48 |
| **强** | 40 |

- 强度越高，信道越容易被避开，始终保留使用的信道也越少。
- 在“弱”或“中”下，如果适配器一直正常使用某个信道，仅凭一个强网络还不足以避开它。
- “综合”运行期间，BlueCaster 每 2 分钟扫描一次 Wi-Fi。与**扫描**一样，这需要位置访问权限。没有权限时，只按适配器的信道图决定。
- 该开关或开发者模式关闭时，“综合”按“自动”运行。
- 在 `settings.json` 和 `--afh` 中，取值为 `blend-mild`、`blend-medium` 和 `blend-strong`。

{: .warning }
“综合”尚未在真实适配器上测量过，可能让链路比“自动”更差。保留此设置之前，请先用[对端接收器测试](#receiver)进行比较。

## 对端接收器测试（tools/linux_sink） {#receiver}

链路质量显示的是 BlueCaster 发送的内容。要查看实际到达的内容，请在另一台运行 Linux 的电脑上运行 `tools/linux_sink/bluecaster_sink.py`。

- 接收器直接驱动该电脑上的普通蓝牙适配器（内置适配器即可；通过 HCI user channel 使用 Bumble）。
- 接收器作为 A2DP 接收端，支持包括 LDAC 在内的所有编解码器。
- 接收器测量到达的每个媒体数据包，并通过网络提供统计数据。

### 从命令行运行 {#receiver-cli}

1. 将 `tools/linux_sink` 文件夹复制到 Linux 电脑上。只需这个文件夹。
2. 在 Linux 电脑上运行：

   ```bash
   sh setup.sh      # once: decoder libraries, Python environment (Ubuntu / Debian, Python 3.11+)
   sudo sh run.sh   # start the receiver (root: it takes the Bluetooth adapter)
   ```

3. 在 Windows 电脑上退出 BlueCaster（托盘 > **退出**），然后运行：

   ```bash
   bluecaster-core.exe --cli --remote-sink auto -c ldac --test-tone
   ```

- `--remote-sink auto` 会在本地网络中查找接收器，并向其蓝牙适配器串流，除非 `-d` 指定了其他设备。
- `--remote-sink <host[:port]>` 可直接指定接收器，而不进行查找。
- 不加 `--test-tone` 时，测试发送系统音频。
- 接收器的统计数据每 5 秒以及结束时输出一次：
  - 比特率
  - 丢失和迟到的数据包（RTP 序列号）
  - 抖动和间隔
  - 模拟播放缓冲区中的断音和跳过
  - 流 / 解码错误
  - 接收端的 RSSI，相对于其理想接收范围：0 = 正常，负值 = 太弱

### 从窗口运行 {#receiver-window}

无需先退出任何程序：窗口使用的是正在运行的 BlueCaster。

1. 在**工具 > 选择工具**中开启**对端接收器测试**，然后打开**工具 > 对端接收器测试**。
2. 将**接收器**留空可在本地网络中查找接收器，也可以输入其地址。**连接**会连接到接收器的统计数据。
3. 选择编解码器及其设置、音源（**测试音**或**系统音频**）。如有需要，再设置接收器提供的 L2CAP MTU 和播放缓冲区。
4. 单击**开始**。测试会逐步检查，并将本机发送的内容与接收器统计的内容并排显示。

### 解读结果 {#receiver-results}

- 双方都从音频流的第一个数据包开始计数，因此可以比较发送和接收的数据包数：两者应当相等。
- 蓝牙会在控制器内部重传丢失的无线数据包。适配器会丢弃未能在 100 ms 内送达的音频（请参阅[过时音频与音频流重启](#stale-audio)）。
- 因此无线链路较差时，接收端表现为间隔、抖动和断音，发送端则表现为丢弃的数据包。
- 双方都看不到控制器重传的次数。
- 适配器的“放弃发送次数”只统计它放弃的数据包。由于 BlueCaster 不会放弃数据包，该值通常保持为 0。

注意：

- 工具运行期间，接收端电脑自身的蓝牙协议栈无法使用该适配器。
- 接收器发现使用 UDP 端口 51201 上的广播，因此两台电脑必须位于同一网段。否则请输入地址。
- 所有选项和统计协议请参阅 `tools/linux_sink/README.md`。

## 服务与配对密钥 {#shared-pairing}

开启**开发者 > 调试 > 显示服务**后，已保存的设备在**音频设备**页面中有一个**服务**标记。

- 对于 LE Audio 条目，该标记列出设备上次连接时的 GATT 服务，不显示密钥。
- 对于经典设备，该标记会展开配对密钥（需开启**显示配对密钥**）和服务列表。

### 配对密钥 {#pairing-keys}

开启**开发者 > 调试 > 显示配对密钥**后，**配对密钥**位于最前面，单击前保持折叠。配对密钥与服务一样以**名称** / **值**表格显示：

| 名称 | 值 |
|:-----|:------|
| **Link Key** | BlueCaster 为该设备保存的链接密钥及其类型 |
| **Long Term Key (LTK)** | 设备的 LE 密钥，附密钥长度（例如 *密钥长度 16*） |
| **Identity Resolving Key (IRK)** | 设备的另一个 LE 密钥 |

LE 密钥的来源：

- LE 密钥由链接密钥得出。BlueCaster 会在配对后立即向设备请求这些密钥；如果设备是之前配对的，则在下次连接时请求（每次蓝牙启动时，每台设备请求一次）。
- 双方由链接密钥推导出 Long Term Key（跨传输密钥推导），设备则发送其 Identity Resolving Key。
- 只有支持此功能的设备才会提供 LE 密钥，而且仅限由 BlueCaster 主导的连接（通常是由它发起的连接）。无需开启 LE Audio。
- BlueCaster 没有的密钥显示为**无**，绝不会显示编造的值。
- 如果缺少 LE 密钥，密钥下方会有一行说明原因：尚未请求（BlueCaster 只在自己发起的连接中请求），或设备的回应（无法提供、拒绝、无应答）。

复制密钥：

- 密钥按蓝牙发送的字节顺序显示（最低有效字节在前）。
- Windows 不保存密钥类型，因此从 Windows 导入的密钥类型为 4。
- 密钥旁的复制按钮可复制该密钥。例如，可以让同一台电脑上的另一个系统使用同一适配器获得相同的配对。

{: .warning }
任何拿到这些密钥的人都能冒充该设备。请勿分享。

### 服务 {#services}

- 密钥下方（**显示配对密钥**关闭时只有这一部分）列出设备提供的服务，以**名称** / **GUID** 表格显示。
- **名称**优先使用蓝牙规范中的名称，其次是设备自己的名称，再次是已知厂商的名称，例如 Qualcomm GAIA 或 Google Fast Pair。都没有时显示**未知服务**。
- 设备连接时会请求该列表。未连接时，显示上次连接时的列表。

## aptX Adaptive 编码器 {#aptx-adaptive-encoder}

- 编码器是 [AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) 的纯 Rust aptX Adaptive 编码器（MIT）。
- 上游称其为净室重新实现，其中的数值表是根据合法获得的 Qualcomm 已出货二进制文件和空中抓包重建的。不包含任何 Qualcomm 代码、SDK 或二进制文件（请参阅[许可证](licenses)）。
- aptX Adaptive 通过了单元测试、上游的逐位一致性测试套件，以及针对虚拟蓝牙接收端（`tools/emu`）的端到端测试。
- 端到端测试检查 RTP 标头、数据包大小和帧类型。由于没有开源解码器，不对音频进行解码。
- 上游报告，它在 Linux / PipeWire 上可用于 Bose QuietComfort Ultra（第 1 代）和 B&W Px7 S2e，48 kHz 下高音质和低延迟均可。

## 编解码器实现说明 {#codec-implementation}

- **aptX HD 和 aptX Low Latency** 参照 Android / PipeWire 的实现，并通过了编码/解码往返测试。
- **LHDC V5**：BlueCaster 使用 Google 加入 Android 17（AOSP，Apache-2.0）的 LHDC V5 编码器的 C 移植版。该移植版的输出与 AOSP 的 Rust 编码器逐位一致，A2DP 信令遵循 Android 的 `a2dp_vendor_lhdcv5`。LHDC V2/V3 和无损的“LHDC-RAW”模式没有开源编码器。
- **aptX Adaptive**：请参阅 [aptX Adaptive 编码器](#aptx-adaptive-encoder)。低延迟模式在 R2 接收端上使用 270 kbps。96 kHz 需要列出 96 kHz 的 R2 接收端。低延迟模式从不使用 96 kHz，“自动”以 48 kHz 串流。在命令行中，使用 `-c aptxad` 选择 aptX Adaptive。
- **Opus**：Android 的 A2DP Opus 厂商编解码器（Android 13+，Vendor ID 0x000000E0 Google），20 ms 帧，libopus 1.6.1。按 Android 的请求，以 256 kbps 立体声串流（标准 192 kbps，移动 128 kbps）。通过了针对虚拟接收端的端到端测试。
- **SBC XQ** 使用双声道，48 kHz 时 bitpool 为 43（552 kbps），需要 SBC 允许双声道且 bitpool 达到 29 或以上的接收端。
- **FastStream** 通过了针对虚拟接收端的端到端测试。

## 平台支持 {#platform-support}

| 组件 | Windows 10（x64 / ARM64） | Windows 11（x64 / ARM64） | Linux（Ubuntu） |
|:----------|:----------------:|:----------------:|:--------------:|
| **BlueCaster**（窗口、托盘、CLI） | ✅（尚未在真实硬件上试用） | ✅ | ❌ |
| [从源代码构建](building)（Rust、Visual Studio 2022+） | ✅ | ✅ | ❌ |
| `bluecaster_decode`（媒体流检查工具） | ✅ | ✅ | ❌ |
| 端到端测试 `tools/emu/run_test.py` | ✅ | ✅ | ❌ |
| 虚拟适配器 `tools/emu/emu_vhci.py` | ❌ | ❌ | ✅ |
| [测量用接收器](#receiver) `tools/linux_sink` | ❌ | ❌ | ✅ |

- Linux 工具需要 Python 3.11 或更高版本（已在 Ubuntu 26.04 上验证）。
- `setup.sh` 面向 Ubuntu / Debian。其他发行版需要手动安装所需的软件包。

## 适配器详情 {#adapter-details}

- **Intel AX211**：从引导加载程序加载固件需要 1.5–1.7 秒。`ibt-0180-0041` 为变体 0x1B，`ibt-1040-0041` 为变体 0x19。
- **Intel 7260 / 3160 / 7265 / 3165 / 3168**：如果 linux-firmware 的 `intel/` 中有对应的补丁 `ibt-hw-*.bseq`，BlueCaster 会应用它。
- **Broadcom**：BlueCaster 也能识别报告厂商类别 `FF/01/01`（而非蓝牙的 `E0/01/01`）的适配器（BCM20702 OEM 适配器）。
- **Actions ATS2851**：该适配器会列出它并不支持的命令。BlueCaster 会隐藏这些命令。
- **“Realtek Bluetooth 6.0”适配器（0BDA:A760）**：报告的 LMP 子版本为 0x8761。
- **Realtek 固件**：如果 linux-firmware 中没有某个芯片的配置文件，**下载固件**会保存一个空的 `_config.bin`，芯片使用自身的设置。BlueCaster 会用预期的 SHA-256 哈希检查每个文件。
- **MediaTek MT7925 上的 LE Audio**（实验性）只在部分测试中有声音。

## 测试设备 {#test-equipment}

| 内容 | 配置 | 编解码器 | 结果 |
|:--|:--|:--|:--|
| 测量用接收器 [`tools/linux_sink`](#receiver) | TP-Link UB500 → Ubuntu 26.04（Intel AX201），无线传输 | SBC、AAC、aptX、aptX HD、aptX LL、LDAC | ✅ 接收无丢失 |
| 虚拟链路 `tools/emu`（Bumble） | 不经过无线传输 | 所有编解码器以及 LE Audio | ✅ 通过端到端测试 |

## 全部选项 {#all-options}

`bluecaster-core.exe --cli` 的全部选项（基本用法：[CLI 模式](usage#cli-mode)）：

| 选项 | 说明 |
|:-------|:------------|
| `-d <addr>` | 耳机 / 接收器的蓝牙地址（`AA:BB:CC:DD:EE:FF`；默认：与 Windows 配对的第一台音频设备） |
| `--device-name <name>` | 设备名称，与 `-d` 一起使用，作用与已保存设备的名称相同 |
| `--noise-control <mode>` | 支持噪声控制的耳塞：耳塞支持此噪声控制模式（`off`、`anc`、`transparency`、`adaptive`）后即切换到该模式 |
| `-l` | 列出与 Windows 配对的蓝牙设备并退出 |
| `-u <adapter>` | 有多个使用 WinUSB 的适配器时要使用的 USB 适配器：实例 ID、设备路径或 `VID:PID`（例如 `0bda:8771`） |
| `-c <codec>` | `ldac`、`aptxhd`、`aptxll`、`aptx`、`aptxad`、`aac`、`sbcxq`、`sbc`、`lhdcv5`、`opus`、`opus05`、`ssc`、`faststream`、`auto`（默认：`auto`） |
| `-q <mode>` | 音质：`hq`（高，默认）；LDAC 和 LHDC V5 另有 `sq`（中）和 `mq`（低），LHDC V5 另有 `mhq`（中高）；aptX Adaptive 另有 `ll`（低延迟）。其他编解码器的任何级别都以 `hq` 运行 |
| `-a` | ABR（LDAC、LHDC V5 和 aptX Adaptive；SBC / SBC XQ：自适应 bitpool） |
| `--fallback` | 耳机不提供 `-c` 指定的编解码器时，像应用那样回退到耳机提供的最佳编解码器，而不是报错停止 |
| `-m <mode>` | 捕获模式：`loopback`（默认）、`virtual`、`app` |
| `--audio-device <id>` | 用于 `-m virtual` 的渲染设备 |
| `--app <exe>` | 用于 `-m app` 的可执行文件（如 `spotify.exe`） |
| `--headset-mic` | 耳机麦克风（请参阅[输入源](usage#input-source)）：把耳机的麦克风播放到 `--mic-output`；在此期间经典设备以通话音质播放。与 `--le-audio` 一起使用时，采用同时传输麦克风的 LE Audio 配置 |
| `--mic-output <name>` | 播放麦克风的输出设备，按其名称的一部分指定（如 `"CABLE Input"`；默认：Windows 的默认输出），或要写入的 `.wav` 文件 |
| `--voice-codec <cvsd\|msbc\|lc3_swb>` | 与 `--headset-mic` 一起用于经典设备：要使用的最佳通话编解码器（耳机不支持时使用低一级的编解码器；默认：双方都支持的最佳编解码器） |
| `--mic-rate <Hz>` | 与 `--headset-mic --le-audio` 一起使用：麦克风的采样率（如 `16000`；耳机不支持时，使用其支持的第一个采样率） |
| `--mic-gain <dB>` | 与 `--headset-mic` 一起使用：麦克风的增益（-12 至 24；默认 0） |
| `--mic-noise-suppression` | 与 `--headset-mic` 一起使用：对麦克风降噪 |
| `--rate <hz>` | 捕获采样率（默认：48 kHz；设备没有 48 kHz 时，使用其列出的其他采样率） |
| `--bits <16\|24>` | 位深度（默认：编解码器支持时为 24） |
| `--max-packet <bytes>` | 最大媒体数据包大小，679-1679，默认 1005（请参阅[最大媒体数据包大小](#max-packet)） |
| `--sbc-blocks <n>`, `--sbc-subbands <n>`, `--sbc-alloc <method>`, `--sbc-bitpool <n>` | SBC / SBC XQ 帧结构：块数 4/8/12/16（默认 16）、子带数 4/8（默认 8）、比特分配 `loudness`（默认）或 `snr`、bitpool（默认：按音质；超过 53 需要 `--unlisted-options`） |
| `--sbc-mode <mode>` | SBC 声道模式：`joint_stereo`（默认）、`stereo`、`mono`（双声道请使用 `-c sbcxq`） |
| `--afh <auto\|off\|6,11>` | AFH 主机信道分类（请参阅[链路质量与 AFH](usage#link-quality)） |
| `--remote-sink <host[:port]\|auto>` | 显示对端接收器收到的内容；未指定 `-d` 时，向该接收器串流（请参阅[对端接收器测试](#receiver)） |
| `--scan [seconds]` | 列出附近的设备并退出（默认 10 秒） |
| `--probe` | 将适配器对读取命令的应答保存到 `logs\probe\` 并退出，用于 BlueCaster 尚不能使用的适配器（请参阅[添加芯片支持](chip-support)） |
| `--script <file>`, `--allow-writes` | 在适配器上运行芯片脚本，保存其报告并退出；`--allow-writes` 允许运行可能更改芯片的行（请参阅[添加芯片支持](chip-support#chip-scripts)） |
| `-h` | 显示帮助。帮助中也会列出 LE Audio 的选项 |
| `--services` | 开始串流后，列出设备通过 SDP 提供的服务 |

### LE Audio 选项 {#le-audio-cli}

`bluecaster-core.exe --cli -h` 会列出所有 LE 选项（请参阅 [LE Audio](usage#le-audio)）：

| 选项 | 说明 |
|:-------|:------------|
| `--le-audio -d <地址>` | 向 LE Audio 设备串流 |
| `--le-device <地址>` | 添加组中的另一台设备（另一只耳塞） |
| `--le-scan` | 列出附近的 LE Audio 设备 |
| `--le-low-latency` / `--le-preset <名称>` | 选择配置 |

### 用于开发和测试的选项 {#cli-dev-options}

请参阅[构建](building#emu)。

| 选项 | 说明 |
|:-------|:------------|
| `--hci-tcp <host:port>` | 通过 TCP 使用虚拟控制器，代替 WinUSB 适配器 |
| `--test-tone` | 以左 1 kHz / 右 1.5 kHz 的测试音代替捕获的音频 |
| `--duration <s>` | 运行指定秒数后停止 |
| `--sessions <n>` | 连续串流 n 次，相当于在应用中断开连接 / 连接 |
| `--restart` | 与 `--sessions` 一起使用：每次之间重新启动蓝牙 |
| `--listen-idle` | 在第一次会话之前启动蓝牙，并等待耳机主动连接到电脑 |
| `--restart-on-link` | 链路一建立就重新开始会话，与连接期间更改设置时一样 |
| `--wait-off` | 耳机关机不会结束运行 |
| `--eq <Hz>:<dB>[:<Q>[:<type>]],...` | 开启均衡器并使用这些点；类型为 `peak`、`lowshelf`、`highshelf`、`highpass` 或 `lowpass` |
| `--hci-capture <file.pklg>` | 对整个运行过程进行 HCI 捕获 |
| `--hci-capture-keep <what>` | 捕获保留的内容：`audio`、`private`（地址、名称、密钥、输入）或 `all` |

### 不带 --cli 运行 {#without-cli}

- 不带 `--cli` 时，`bluecaster-core.exe` 作为常驻程序运行，并会启动窗口。
- `--background` 只启动托盘图标。开启**在托盘中启动**时，**随 Windows 启动**会使用此选项。
- `bluecaster-core.exe --quit` 会请求正在运行的 BlueCaster 停止串流并退出。安装程序会使用此选项。
- `bluecaster-core.exe --resync` 会重启正在运行的 BlueCaster 的音频流，效果与**重置音频延迟**相同。

## 设置文件 {#settings-files}

- BlueCaster 在 `profiles.json` 中为每台设备保存一个条目：设备的编解码器、各编解码器的设置以及该设备的编解码器顺序。在该文件中，条目名为“*设备* | *编解码器*”。窗口和托盘菜单只显示设备名称。
- `settings.json` 保存应用设置，例如**避开 Wi-Fi 信道**保存为 `"afh"`。
- **随 Windows 启动**是 `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` 下名为 `BlueCaster` 的值。其数据为 `"<folder>\bluecaster-core.exe"`；开启**在托盘中启动**时，后面会加上 `--background`。如需手动关闭此设置，删除该值即可。
