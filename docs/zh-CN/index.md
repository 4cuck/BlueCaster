---
title: 首页
layout: default
nav_order: 12
has_children: true
has_toc: false
---

# BlueCaster

适用于 Windows 的高级蓝牙音频发射器，全面支持各种编解码器。
{: .fs-6 .fw-300 }

BlueCaster 能以 **LDAC@96 kHz**、**LHDC V5@192 kHz** 和 **aptX Adaptive** 等 Hi-Fi 编解码器，向你的头戴式耳机和入耳式耳机串流音频。Windows 本身不支持这些编解码器。

- **直接使用你现有的蓝牙。** 便宜的 USB 适配器可以，许多笔记本电脑内置的 Intel、Realtek 或 MediaTek 蓝牙也可以。一键即可把适配器交还给 Windows。
- **只在需要时工作的耳机麦克风。** 麦克风只在应用录音时打开，其余时间音乐保持完整音质。内置噪声抑制。
- **无需额外工具。** 在应用内即可完成适配器设置。

![BlueCaster 的编解码器页面，正在以 LDAC 990 kbps / 96 kHz 向 Sony WH-1000XM4 串流，Windows 快速设置上方显示着 BlueCaster 的卡片](../images/app_sample.png)

[开始使用](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## 支持的编解码器

| 编解码器 | 比特率 | 采样率 | 位深度 | 延迟 |
|:------|:--------|:------------|:----------|:--------|
| LHDC V5 | 400/500/900/1000 kbps，ABR 160--400 kbps | 44.1/48/96/192 kHz | 16/24 bit | -- |
| LDAC | 330/660/990 kbps | 44.1--96 kHz | 16/24/32 bit | 约 200 ms |
| aptX Adaptive | 265/427 kbps（96 kHz：646） | 48/96 kHz | 24 bit | -- |
| Opus | 256 kbps | 48 kHz | 16 bit | -- |
| aptX HD | 576 kbps | 44.1/48 kHz | 24 bit | 约 150 ms |
| aptX | 352/384 kbps | 44.1/48 kHz | 16 bit | -- |
| aptX Low Latency | 352 kbps | 44.1/48 kHz | 16 bit | 约 32 ms |
| AAC | 最高 256 kbps | 44.1/48 kHz | 16 bit | 约 150 ms |
| SBC XQ | 约 385/505/552 kbps | 44.1/48 kHz | 16 bit | 约 150 ms |
| SBC | 最高约 345 kbps | 44.1/48 kHz | 16 bit | 约 150 ms |
| FastStream | 198/216 kbps | 44.1/48 kHz | 16 bit | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bit | -- |
| SSC | 192 kbps（96 kHz：584），ABR 最低降至 88（96 kHz：152） | 44.1/48/96 kHz | 16/24 bit | -- |
| LC3（LE Audio） 🧪 | 每声道 32--124 kbps | 16/24/32/48 kHz | 16 bit | 约 140 ms |
| LC3 LL（LE Audio GMAP） 🧪 | 每声道 64--96 kbps | 32/48 kHz | 16 bit | 约 30 ms |

延迟为典型值，并非使用 BlueCaster 实测。

### 各平台的编解码器支持情况（向耳机发送）

| 编解码器 | Windows 10 内置 | Windows 11 内置 | Ubuntu 内置（PipeWire） | **BlueCaster**（Windows 10 / 11） |
|:------|:-------------------:|:-------------------:|:--------------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus（Android 的 A2DP Opus） | ❌ | ❌ | ✅ PipeWire 1.2+ | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅（耳机允许时） |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅（仅音乐，需手动选择） |
| Opus 05（PipeWire 自有的 Opus） | ❌ | ❌ | ✅（仅限 PipeWire 设备） | ✅（开发者模式，[详情](advanced#opus-05)） |
| SSC（三星用于 Galaxy Buds 的编解码器） | ❌ | ❌ | ❌ | 🧪（需手动选择，[详情](advanced#ssc)） |
| LC3（LE Audio） | ❌ | ✅ 需要支持 LE Audio 的硬件 | ✅ | 🧪（[详情](usage#le-audio)） |

✅ 支持 · 🧪 实验性 · ❌ 不支持。“内置”指不使用 BlueCaster 时操作系统自带的蓝牙音频。Ubuntu 一列为 Ubuntu 26.04。

{: .note }
**只需要经典 aptX？** Windows 已经支持经典 aptX，这种情况不需要 BlueCaster。

### 编解码器说明

| 编解码器 | 说明 |
|:--|:--|
| LHDC V5 | 已确认 1000 kbps / 192 kHz。只支持有损模式：不支持 LHDC V2/V3 和无损模式。“自动”把它排在第一位 |
| aptX Adaptive | 48 kHz、24-bit（44.1 kHz 的音频以 48 kHz 发送）。高模式为 427 kbps 并支持 ABR，低延迟模式为 265 kbps。手动选择且耳机支持时可用 96 kHz（646 kbps）。已在真实耳机上确认（[详情](usage#aptx-compatibility)） |
| Opus | Android 的 A2DP Opus，48 kHz，256 kbps 立体声。“自动”把它排在 aptX Adaptive 之后 |
| SBC XQ | 已用 Sony WH-1000XM4 确认（552 kbps）。耳机拒绝时会改用 SBC |
| FastStream | 仅音乐。“自动”从不选择它 |
| SSC | 用于 Galaxy Buds。已用 Galaxy Buds 2 确认（48 kHz、24-bit、192 kbps）。“自动”从不选择它 |

{: .warning }
**Opus、Opus 05 和 FastStream** 尚未在真实耳机上测试。

## 音频捕获模式

| 模式 | BlueCaster 发送的内容 | 用途 |
|:-----|:------------|:---------|
| **默认设备** | 默认播放设备的全部声音 | 设置简单：所有声音都送到耳机 |
| **虚拟设备** | VB-CABLE 或 VoiceMeeter 等虚拟音频设备 | 把部分应用送到蓝牙，其余仍从扬声器播放 |
| **应用程序** | 单个应用的声音（Windows 11 / Windows 10 2004+） | 单个应用，或均衡器应用的输出 |

使用**默认设备**时，PC 的扬声器也会继续播放声音。请参阅[捕获模式](usage#capture-modes)。

## 功能

- **自动选择编解码器**，链路不稳定时使用 ABR（LDAC、LHDC V5、aptX Adaptive、SBC）
- **自动重新连接**：连接中断后和睡眠唤醒后
- **窗口、托盘和命令行**（[使用方法](usage)）
- **耳机控制**：音量同步，以及播放/暂停和切换曲目按键（[使用方法](usage#headphone-buttons)）
- **按设备设置**：每个音频设备都有自己的编解码器和输出源
- **链路质量与避开 Wi-Fi 信道**（[使用方法](usage#link-quality)）
- **自动更新**，等音频设备断开连接后再进行（[使用方法](usage#updates)）
- **诊断**，用于错误报告
- **12 种语言**：英语、日语、简体中文、繁体中文、韩语、德语、法语、西班牙语、乌克兰语、俄语、土耳其语和巴西葡萄牙语
- **LE Audio**（实验性）（[使用方法](usage#le-audio)）

## 工作原理

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["系统环回"]
    s2["虚拟设备"]
    s3["应用程序（进程环回）"]
    s1 & s2 & s3 --> cap["WASAPI 环回捕获（PCM）"]
    cap --> enc["音频编码器：<br>LDAC / aptX 系列 / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack：A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → USB 蓝牙适配器"]
    usb -.-> hp["耳机"]
```

BlueCaster 绕过 Windows 的蓝牙堆栈：[BTstack](https://github.com/bluekitchen/btstack) 通过 WinUSB 直接控制 USB 适配器。关闭窗口不会中断音频（[架构](architecture)）。

## 更多内容

- **[已验证的硬件](hardware)**：用户试过的适配器和耳机，例如 Sony WH-1000XM4、EarFun Air Pro 4+、TP-Link UB500 和笔记本电脑的内置蓝牙
- **[断音与连接问题](wireless)**：报告问题之前应做的检查
- **[配合使用的工具](works-with)**：第三方应用，例如耳机控制应用
- **[高级功能与开发者模式](advanced)**：专家工具、诊断和开发者功能
