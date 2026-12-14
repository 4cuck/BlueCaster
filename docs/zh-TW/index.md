---
title: 首頁
layout: default
nav_order: 13
has_children: true
has_toc: false
---

# BlueCaster

適用於 Windows 的進階藍牙音訊發射器，全面支援各種編解碼器。
{: .fs-6 .fw-300 }

BlueCaster 能以 **LDAC@96 kHz**、**LHDC V5@192 kHz** 與 **aptX Adaptive** 等 Hi-Fi 編解碼器，將音訊串流到您的耳機與耳塞式耳機。Windows 本身不支援這些編解碼器。

- **直接使用您現有的藍牙。** 便宜的 USB 介面卡可以用，許多筆電內建的 Intel、Realtek 或 MediaTek 藍牙也能用。按一下就能把介面卡交還給 Windows。
- **只在需要時運作的耳機麥克風。** 麥克風只在應用程式錄音時開啟，其餘時間音樂維持完整音質。內建雜訊抑制。
- **不需要額外的工具。** 在應用程式內就能完成介面卡設定。

![BlueCaster 的編解碼器畫面，正以 LDAC 990 kbps / 96 kHz 串流到 Sony WH-1000XM4，Windows 快速設定上方顯示著 BlueCaster 的卡片](../images/app_sample.png)

[開始使用](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## 支援的編解碼器

| 編解碼器 | 位元率 | 取樣率 | 位元深度 | 延遲 |
|:------|:--------|:------------|:----------|:--------|
| LHDC V5 | 400/500/900/1000 kbps，ABR 160--400 kbps | 44.1/48/96/192 kHz | 16/24 bit | -- |
| LDAC | 330/660/990 kbps | 44.1--96 kHz | 16/24/32 bit | 約 200 ms |
| aptX Adaptive | 265/427 kbps（96 kHz：646） | 48/96 kHz | 24 bit | -- |
| Opus | 256 kbps | 48 kHz | 16 bit | -- |
| aptX HD | 576 kbps | 44.1/48 kHz | 24 bit | 約 150 ms |
| aptX | 352/384 kbps | 44.1/48 kHz | 16 bit | -- |
| aptX Low Latency | 352 kbps | 44.1/48 kHz | 16 bit | 約 32 ms |
| AAC | 最高 256 kbps | 44.1/48 kHz | 16 bit | 約 150 ms |
| SBC XQ | 約 385/505/552 kbps | 44.1/48 kHz | 16 bit | 約 150 ms |
| SBC | 最高約 345 kbps | 44.1/48 kHz | 16 bit | 約 150 ms |
| FastStream | 198/216 kbps | 44.1/48 kHz | 16 bit | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bit | -- |
| SSC | 192 kbps（96 kHz：584），ABR 最低降至 88（96 kHz：152） | 44.1/48/96 kHz | 16/24 bit | -- |
| LC3（LE Audio） 🧪 | 每聲道 32--124 kbps | 16/24/32/48 kHz | 16 bit | 約 140 ms |
| LC3 LL（LE Audio GMAP） 🧪 | 每聲道 64--96 kbps | 32/48 kHz | 16 bit | 約 30 ms |

延遲為一般數值，並非用 BlueCaster 實測。

### 各平台的編解碼器支援（傳送到耳機）

| 編解碼器 | Windows 10 內建 | Windows 11 內建 | Ubuntu 內建 (PipeWire) | **BlueCaster** (Windows 10 / 11) |
|:------|:-------------------:|:-------------------:|:--------------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus（Android 的 A2DP Opus） | ❌ | ❌ | ✅ PipeWire 1.2+ | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅（耳機允許時） |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅（僅限音樂，需自行選擇） |
| Opus 05（PipeWire 自有的 Opus） | ❌ | ❌ | ✅（僅限 PipeWire 裝置） | ✅（開發人員模式，[詳細資訊](advanced#opus-05)） |
| SSC（Samsung 用於 Galaxy Buds 的編解碼器） | ❌ | ❌ | ❌ | 🧪（需自行選擇，[詳細資訊](advanced#ssc)） |
| LC3（LE Audio） | ❌ | ✅ 需支援 LE Audio 的硬體 | ✅ | 🧪（[詳細資訊](usage#le-audio)） |

✅ 支援 · 🧪 實驗性 · ❌ 不支援。「內建」指不使用 BlueCaster 時，作業系統本身的藍牙音訊。Ubuntu 欄位為 Ubuntu 26.04。

{: .note }
**只需要傳統 aptX？** Windows 已支援傳統 aptX，因此不需要 BlueCaster。

### 編解碼器說明

| 編解碼器 | 說明 |
|:--|:--|
| LHDC V5 | 已確認可在 1000 kbps / 192 kHz 下運作。僅支援有損模式，不支援 LHDC V2/V3 或無損模式。「自動」會把它排在第一位 |
| aptX Adaptive | 48 kHz、24 位元（44.1 kHz 的音訊會以 48 kHz 傳送）。高品質模式使用 427 kbps 並搭配 ABR，低延遲模式為 265 kbps。您選擇 96 kHz 且耳機支援時，以 96 kHz（646 kbps）傳送。已在實際耳機上確認（[詳細資訊](usage#aptx-compatibility)） |
| Opus | Android 的 A2DP Opus，48 kHz、256 kbps 立體聲。「自動」會把它排在 aptX Adaptive 之後 |
| SBC XQ | 已用 Sony WH-1000XM4 確認（552 kbps）。耳機拒絕時改用 SBC |
| FastStream | 僅限音樂。「自動」不會選擇它 |
| SSC | 用於 Galaxy Buds。已用 Galaxy Buds 2 確認（48 kHz、24 位元、192 kbps）。「自動」不會選擇它 |

{: .warning }
**Opus、Opus 05 與 FastStream** 尚未在實際耳機上測試。

## 音訊擷取模式

| 模式 | BlueCaster 傳送的內容 | 使用情境 |
|:-----|:------------|:---------|
| **預設裝置** | 預設播放裝置的所有聲音 | 設定簡單，所有聲音都送到耳機 |
| **虛擬裝置** | VB-CABLE 或 VoiceMeeter 等虛擬音訊裝置 | 將部分應用程式送到藍牙，其他聲音仍由喇叭播放 |
| **應用程式** | 單一應用程式的聲音（Windows 11 / Windows 10 2004 以上） | 單一應用程式，或等化器應用程式的輸出 |

使用 **預設裝置** 時，電腦的喇叭也會繼續播放聲音。請參閱 [擷取模式](usage#capture-modes)。

## 功能

- **自動選擇編解碼器**，並以 ABR 因應不穩定的連線（LDAC、LHDC V5、aptX Adaptive、SBC）
- **自動重新連線**：連結中斷或電腦從睡眠中恢復後
- **視窗、系統匣與命令列**（[使用方式](usage)）
- **耳機控制**：音量同步，以及播放/暫停與切換曲目按鈕（[使用方式](usage#headphone-buttons)）
- **依裝置設定**：每個音訊裝置都有各自的編解碼器與來源
- **連線品質與避開 Wi-Fi 通道**（[使用方式](usage#link-quality)）
- **自動更新**：等到音訊裝置中斷連線後才更新（[使用方式](usage#updates)）
- **診斷**：供錯誤回報使用
- **12 種語言**：英文、日文、簡體中文、繁體中文、韓文、德文、法文、西班牙文、烏克蘭文、俄文、土耳其文、葡萄牙文（巴西）
- **LE Audio**（實驗性）（[使用方式](usage#le-audio)）

## 運作方式

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["系統回送"]
    s2["虛擬裝置"]
    s3["應用程式（處理程序回送）"]
    s1 & s2 & s3 --> cap["WASAPI 回送擷取 (PCM)"]
    cap --> enc["音訊編碼器:<br>LDAC / aptX 系列 / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack: A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → USB 藍牙介面卡"]
    usb -.-> hp["耳機"]
```

BlueCaster 不經過 Windows 藍牙堆疊：[BTstack](https://github.com/bluekitchen/btstack) 透過 WinUSB 直接控制 USB 介面卡。關閉視窗不會停止音訊（[架構](architecture)）。

## 更多資訊

- **[已驗證的硬體](hardware)**：使用者試過的介面卡與耳機，例如 Sony WH-1000XM4、EarFun Air Pro 4+、TP-Link UB500 與筆電內建的藍牙
- **[斷音與連線問題](wireless)**：回報問題前應先做的檢查
- **[搭配使用的工具](works-with)**：第三方應用程式，例如耳機控制 App
- **[進階與開發人員模式](advanced)**：專家工具、診斷與開發人員功能
