---
title: 已验证的硬件
layout: default
parent: 首页
nav_order: 2.5
---

# 已验证的硬件
{: .no_toc }

在 BlueCaster 上用过的适配器和耳机，信息来自维护者自己的测试和用户报告。

| 标记 | 含义 |
|:--|:--|
| ✅ | 可用 |
| ⚠️ | 可用但有限制，或部分可用 |
| ❌ | 不可用 |
| ❓ | 未确认 |

{: .note }
在其他硬件上试过？请在 [issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues) 中告诉我们（编解码器相关请在 [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11) 中），并附上**诊断 > 复制诊断信息**的文本。

## 目录
{: .no_toc .text-delta }

1. TOC
{:toc}

## 蓝牙适配器

| 适配器 | 芯片 | USB ID | 类型 | 结果 | 说明 | 来源 |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | USB 适配器 | ✅ 测试最充分 | 固件 `rtl8761bu`。不支持 LE Audio | 维护者；[#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84)、[#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| 通用 RTL8761B 适配器 | Realtek RTL8761BU | 0BDA:A729 | USB 适配器 | ✅ | 固件 `rtl8761bu`。不支持 LE Audio | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66)、[#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Realtek RTL8852BE（笔记本电脑） | Realtek RTL8852BU | 0BDA:4853 | 内置 | ✅ | 固件 `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | USB 适配器 | ✅ | 无需固件文件 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18)、[#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27)、[#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek RTL8761C | 0B05:1D70 | USB 适配器 | ✅ | LE Audio 和 Auracast（最多同时两路广播） | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek RTL8761C | 0B05:1BEF | USB 适配器 | ✅ | LE Audio，包括麦克风 | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| “Realtek Bluetooth 6.0”适配器 | Realtek RTL8761B | 0BDA:A760 | USB 适配器 | ✅ | 不支持 LE Audio | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek RTL8761C | 7392:F611 | USB 适配器 | ✅ | 无需固件文件。支持 LE Audio 和 Auracast（仅测试了公开广播） | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| CSR8510 A10 适配器 | CSR8510 | 0A12:0001 | USB 适配器 | ✅ | 无需固件文件 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | 内置 | ✅ | AAC 和 LDAC。固件为 linux-firmware `intel/` 中的 `ibt-0180-0041` 或 `ibt-1040-0041`（日志中会写明） | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261)、[#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | 内置 | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | 内置 | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | 内置 | ✅ | 固件来自 MediaTek 的 Windows 驱动程序。LE Audio 尚不能稳定工作 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | 内置 | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| “MA530”适配器 | 未提供 | – | USB 适配器 | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3)、[#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| UGREEN Bluetooth 5.4 和 6.0 适配器 | 未提供 | – | USB 适配器 | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

BlueCaster 使用内置适配器期间，Windows 没有蓝牙可用。Qualcomm 适配器尚无报告。请参阅[推荐适配器](setup#adapters)。

## 耳机 {#headphones}

| 耳机 | 适配器 | 编解码器 | 说明 | 版本 | 来源 |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps（最高 96 kHz）· ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | 该型号不支持 aptX。开启多点连接时不提供 LDAC | 1.0 – 2.0 | 维护者 |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps，48 kHz / 24 bit | Windows 10 22H2 | 1.0.12、1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18)、[#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | 内置 RTL8852BU | ✅ LDAC 990 kbps，48 kHz / 24 bit（5 分钟无丢包） | 请在耳机上关闭 LE Audio。首次连接时请使用配对模式 | 2.0.1、2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | 内置 Intel 9560 | ✅ LDAC 990 kbps，48 kHz / 24 bit | ABR 关闭 | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | 内置 Intel AX211 | ✅ SSC 192 kbps，48 kHz / 24 bit · ✅ AAC · ✅ SBC | 耳机没有列出 96 kHz 模式 | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1、2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | “MA530” | ✅ aptX | aptX Adaptive 尚未测试 | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| LHDC V5 耳机（未提供型号） | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | 请在耳机的应用中设为 192 kHz 模式。96 kHz 模式只允许 400 kbps | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz（10 分钟无丢包） | BlueCaster 会开启 Hi-Res 并重新连接。不开启 Hi-Res 时，耳机只允许 48 kHz 和 400 kbps | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | 请在耳机的应用中开启 Hi-Res。1000 kbps 时出现丢包，可能是附近的 Wi-Fi 所致 | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC（无声） | AAC 的修复（[#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)）尚未在该型号上确认 | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43)、[#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84)、[#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | 在配置文件中选择 LDAC（关闭自动选择）后，BlueCaster 会把耳机切换到“音质优先”模式。尚未确认。不支持 L2HC（专有编解码器） | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | 只在部分连接中提供 LDAC。不支持 Huawei 编解码器（0x027D/0x4C36） | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | 在配置文件中选择 LDAC（关闭自动选择）。2.4 GHz Wi-Fi 繁忙时，请将 AFH 设为“手动”并填入路由器的信道 | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208)、[#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB（双金标版） | CSR8510 A10 | ✅ SBC · ❓ LDAC | LDAC 的修复尚未确认 | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | LDAC 最稳定。LHDC V5 可能随机断音 | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | 未提供 | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | 未提供 | ✅ 可正常播放（未提供编解码器） | BlueCaster 不支持噪声控制 | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | 未提供 | ✅ LDAC · ❌ LHDC V3 | 其他编解码器也都能正常使用。LDAC 需要 FiiO 的测试版固件。由于没有开源编码器，不支持 LHDC V3 | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ 游戏模式（48 kHz，6.25 ms，每声道 138 kbps） | 噪声控制可用。仅做了短时间测试 | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ 游戏模式 | 选择游戏模式时，耳机仍以普通的 10 ms 帧连接。仅做了短时间测试 | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | 需在耳机上开启 LE Audio。有短暂卡顿。这款耳机的 LE Audio 本身就不稳定 | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## 尚未验证

- **真实耳机上的编解码器**：Opus、Opus 05、FastStream
- **LE Audio**（实验性）：在真实适配器上尚不能稳定工作
- **ARM64 上的 Windows**，以及 **Windows 10 上的 v2 及更高版本**

另请参阅 [BlueCaster 的测试方式](advanced#test-equipment)。
