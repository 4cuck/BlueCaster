---
title: 進階與開發人員模式
layout: default
parent: 首頁
nav_order: 2.3
---

# 進階與開發人員模式
{: .no_toc }

用於測試裝置、調整連結，以及檢查 BlueCaster 傳送內容的工具。大多數使用者都不需要它們。

- 這些工具大多需要開啟 **設定 > 進階 > 開發人員模式**。
- 其餘的是專家工具：命令列、HCI 擷取與對端接收器測試。

## 目錄
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## 開發人員模式 {#developer-mode}

**設定 > 進階 > 開發人員模式** 不需要重新啟動即可生效。開啟後會加入：

- [開發者](#developer) 畫面與 **工具** 畫面
- 編解碼器設定中 SBC 的 **訊框結構**（請參閱 [編解碼器選項](#developer-codec-options)）
- 記錄中更多的詳細資訊

以下各項還需要開啟各自的開關：

- **Opus (PipeWire)** 編解碼器：**開發者 > 串流 > 編解碼器設定** 中的 **Opus (PipeWire) 編解碼器**
- **音訊裝置** 畫面的 **服務** 標籤及其中的配對金鑰：**開發者 > 偵錯** 中的 **顯示服務** 與 **顯示配對金鑰**（請參閱 [服務與配對金鑰](#shared-pairing)）
- **介面卡** 畫面的 **讀取晶片資訊**：**工具 > 選擇工具** 中的 **晶片工具與不支援的介面卡**（請參閱 [晶片](#developer-chip)）

## 開發者 {#developer}

**開發者** 畫面用於測試裝置與疑難排解。部分設定只對特定裝置有效。此畫面共有五個分頁：**功能**、**串流**、**介面卡**、**記錄** 與 **偵錯**。

在開發人員模式下，選單中還會顯示 **工具** 畫面。可在 **工具 > 選擇工具** 中選擇要顯示的工具。

### 功能 {#developer-app-settings}

**功能** 分頁中的開關分為 **音訊**、**顯示** 與 **更新** 三組。關閉的功能會隱藏，也不會使用。

| 設定 | 作用 | 預設 |
|:--------|:-------------|:--------|
| **使用音量混音程式** | 啟用 **音量混音程式** 畫面、快顯視窗的應用程式清單與輸出靜音（請參閱 [音量混音程式與輸出靜音](#volume-mixer)）。不建議使用：要讓電腦保持無聲，VB-CABLE 是較好的方法 | 關閉 |
| **在來源清單中顯示所有音訊裝置** | 讓 **音訊裝置** 畫面上的 **輸出來源** 與 **輸入來源** 列出所有裝置，包括不適用的裝置（請參閱 [在來源清單中顯示所有音訊裝置](#every-audio-device)） | 關閉 |
| **隱藏虛擬音訊裝置警告** | 移除缺少 VB-Audio 線材的警告（請參閱 [虛擬線材](usage#virtual-cables)） | 關閉 |
| **檢查更新時包含 Alpha 版** | 也會通知 Alpha 版本：在兩個 Beta 版之間推出的組建，例如加入了新的晶片支援；推出較頻繁，測試也較少 | Alpha 版中開啟 |

此分頁中還有 **交叉饋送 (Crossfeed)**（請參閱 [交叉饋送 (Crossfeed)](#crossfeed)）與 **在系統匣圖示上顯示電池電量**（請參閱 [系統匣與快顯視窗](usage#tray)）。

### 編解碼器設定 {#developer-codec-settings}

**串流** 分頁的 **編解碼器設定** 下有：

- **Opus (PipeWire) 編解碼器**：在 **編解碼器** 畫面上加入 **Opus (PipeWire)** 卡片（請參閱 [Opus (PipeWire)](#opus-pipewire)）。
- 用來找出裝置為何沒有聲音的開關：RTP marker bit、AAC 組態與編碼器選項。
- 每個已儲存裝置的 **媒體封包大小上限**（請參閱 [媒體封包大小上限](#max-packet)）。
- **自動選擇編解碼器時也使用各編解碼器的設定**：自動選擇開啟時，可以直接開啟編解碼器卡片的 **…**，而不會關閉自動選擇。自動選擇的編解碼器會以這些設定連線，而不是以「自動」的設定。
- **讓取樣率和位元深度符合電腦的輸出**：設為「自動」的取樣率或位元深度，會改為依照 Windows 音效設定中輸出裝置的格式，而不是 48 kHz。
  - 在裝置為該編解碼器列出的取樣率中，BlueCaster 會優先採用電腦本身的取樣率，其次是同一系列（44.1 或 48 kHz 的倍數）中最接近的取樣率，再其次是高於它的最接近取樣率。
  - 16 位元的輸出會以 16 位元串流。
- **忽略裝置的最大位元率**：即使裝置列出的上限較低（LHDC V5、AAC 或 Opus 05 的位元率，或 SBC 的 bitpool），所有編解碼器仍以所選品質的位元率運作。
  - 此時 **編解碼器** 畫面會提供所有品質與 bitpool。
  - 超過上限時，裝置可能斷音或沒有聲音。
- **加快 ABR 並提高位元率上限**：開啟 ABR 時，LHDC V5 會升到 400 kbps 以上，最高到 1000 kbps 或裝置的上限。
  - 高於 400 kbps 時，若連線不穩定，LHDC V5 會一次調降一級。
  - LDAC 每秒提升一級音質，而不是每 2 到 6 秒。
  - 連線較弱時，斷音會更頻繁。
- **傳送佇列上限**（請參閱 [傳送佇列上限](#send-queue-limit)）。
- **傳送時編碼**：連結停滯期間，音訊會以未編碼的狀態等待，而不是以已編碼的封包等待。
  - 因此開啟 ABR 時（SBC、SBC XQ、LDAC、LHDC V5 與 aptX Adaptive），音訊會以 ABR 在這段期間降低後的位元率送出，而不是停滯開始時的位元率。
  - 停滯本身不會縮短：在無線電恢復之前，不會送出任何資料。只是之後追趕時需要的資料較少。
  - 等待超過傳送佇列上限的音訊無論如何都會被捨棄。「診斷」會將等待中的音訊計入傳送佇列的等待時間。

在 **編解碼器** 中，AAC、LHDC V5、Opus 和 Opus (PipeWire) 設定的 **開發者** 索引標籤裡有 **編碼器位元率（kbit/s）**：

- 編碼器會使用此位元率，而不是所選音質的位元率。留空即可恢復使用音質的位元率。
- LHDC V5 可接受 64 到 1000 kbit/s 之間的任意位元率，而不只是 Android 使用的幾個級距。介於兩個級距之間的位元率可讓每個封包容納兩個訊框而不是一個，耳機收到的封包數因此減半。
- 裝置的上限和媒體封包大小仍然適用。記錄檔會顯示使用中的位元率。對於 LHDC V5，記錄檔也會顯示每個封包的訊框數。
- 設定位元率後，LHDC V5 的 ABR 會關閉。
- 部分耳機在 Android 從不使用的位元率下會沒有聲音。

以上項目預設皆為關閉，並在下次開始串流時生效。只要有任何一項開啟，就會顯示橫幅提示。**全部關閉** 可將它們全部還原。

### 廠商 {#developer-vendors}

在 **串流** 分頁上，**廠商** 設定 BlueCaster 是否使用耳機廠商自有的協定：華為用於 LDAC 和低延遲，OPPO 用於 Hi-Res，vivo 用於 LE Audio，AirPods 和許多其他耳機用於電池、噪音控制、等化器和多點連線（請參閱 [編解碼器](usage#codecs)）。

- 每家廠商各有 **廠商協定**：
  - **自動**（預設）：回報製造商為該廠商的耳機，與名稱無關
  - **一律**：任何裝置
  - **不使用**
- OPPO 另有 **每次連線都要求 Hi-Res（每次重新連線）**。
- vivo 另有 **每次連線都檢查 LE Audio**。
- Sony：選擇 LDAC 時，BlueCaster 會開啟耳機的音質優先模式。此功能尚未在實際耳機上試過，因此只在開發人員模式下有效。
- Nothing（含 CMF）：選擇 LDAC 或 LHDC V5 時，BlueCaster 會將耳機的高解析度編解碼器設定切換為該編解碼器。此功能尚未在實際耳機上試過，因此只在開發人員模式下有效。
- Soundcore：選擇 LDAC 時，BlueCaster 會開啟耳機的 LDAC 設定。此功能尚未在實際耳機上試過，因此只在開發人員模式下有效。
- EarFun：選擇 LDAC 或 aptX 系列編解碼器時，BlueCaster 會相應變更耳機的編解碼器設定。如果耳機未回報製造商為 EarFun，請選擇 **一律**。此功能尚未在實際耳機上試過，因此只在開發人員模式下有效。
- Technics、Edifier、Audio-Technica、UGREEN 和 Cambridge Audio：選擇 LDAC 時，BlueCaster 會開啟耳機的 LDAC 設定。Audio-Technica 僅支援部分型號。此功能尚未在實際耳機上試過，因此只在開發人員模式下有效。
- FiiO 接收器（BTR 系列）：選擇 LDAC、aptX、aptX HD 或 AAC 時，如果接收器未提供該編解碼器，BlueCaster 會在接收器中開啟它。FiiO Control 會關閉所有未勾選的編解碼器。BlueCaster 絕不會關閉編解碼器。如果編解碼器仍未出現，BlueCaster 會還原先前的編解碼器清單。BlueCaster 只會變更已知的型號。此功能尚未在實際接收器上試過，因此只在開發人員模式下有效。
- SoundPEATS、QCY 和 Moondrop：選擇 LDAC 時，BlueCaster 會開啟耳機的 LDAC 設定。BlueCaster 無法依製造商辨識這些耳機，因此 **自動** 永遠不會使用此功能。請改為對該廠商選擇 **一律**。這樣 BlueCaster 只會變更回應方式與該廠商耳機相同的耳機，不會動到其他裝置。SoundPEATS 耳機在開啟多點連線時不會變更。QCY 需要開啟 LE Audio 或助聽器功能，因為 BlueCaster 是透過藍牙 LE 找到 QCY 耳機。此功能尚未在實際耳機上試過，因此只在開發人員模式下有效。
- SoundPEATS、EarFun、UGREEN、1MORE 和 Moondrop：設為 **自動** 時，BlueCaster 也能依回應方式辨識這些耳機並提供噪音控制。如果沒有出現噪音控制，請對該廠商選擇 **一律**，然後重新連線耳機。
- Technics：要使用噪音控制、電量和等化器，請選擇 **一律**。Technics 耳機回報的廠商是其晶片廠商而不是 Technics，因此 **自動** 無法辨識。BlueCaster 只控制 EAH-AZ80 和 EAH-AZ100。
- 如果對多個廠商選擇 **一律**，BlueCaster 會依序嘗試這些廠商來進行噪音控制，並優先嘗試耳機本身回報的廠商。
- 變更會在下次開始串流時生效。只要有任何一項變更，就會顯示橫幅提示，**全部關閉** 可將它們全部還原。
- 開發人員模式關閉時不會使用這些設定。

### 介面卡 {#developer-adapters}

- **避開 Wi-Fi 通道的綜合模式**（請參閱 [綜合](#afh-blend)）。
- **為 RTL8761B 以外的 Realtek 晶片使用介面卡驅動程式中的韌體**。
- **同時顯示不是藍牙介面卡的裝置**：用於尋找 **介面卡** 清單中沒有的介面卡。
- **MediaTek LE Audio**：適用於 MediaTek 介面卡的實驗性設定。

### 記錄 {#developer-logging}

- 記錄檔的保留天數（預設 7 天）。
- 每日大小上限（預設 100 MB）。
- 持續開啟的詳細記錄：沒有 24 小時或 1 小時的限制，且從核心啟動時就開始記錄。
- 每 10 秒一行的串流狀態。
- **記錄最初的封包**：將每個封包的大小、時間戳記和開頭位元組寫入記錄。
- **新增標記**：在記錄中寫入一行編號，方便之後找到該時間點。

關閉開發人員模式會還原為預設值。

### 對端接收器測試 {#developer-receiver}

若要使用此工具，請在 **工具 > 選擇工具** 中開啟 **對端接收器測試**。此工具會串流到另一台電腦上的測量用接收器，並比較送出與實際抵達的內容（請參閱 [對端接收器測試](#receiver)）。

### 晶片 {#developer-chip}

- 若要使用此工具，請在 **工具 > 選擇工具** 中開啟 **晶片工具與不支援的介面卡**。
- 在使用 WinUSB 的介面卡上執行晶片指令碼：直接輸入或從檔案載入的晶片請求。
- 此工具供想為晶片加入支援的人使用（請參閱 [加入晶片支援](chip-support#chip-scripts)）。
- 可能變更晶片的指令行，要在您按下 **允許執行** 後才會執行。
- 執行期間藍牙會停止，下次需要時再重新啟動。

開啟同一個開關後，**介面卡** 畫面上還會有：

- 使用 WinUSB 的介面卡上的 **讀取晶片資訊**：將晶片對幾個讀取命令的回應儲存到 `logs\probe\`，供想為晶片加入支援的人使用。執行期間藍牙會停止，下次需要時再重新啟動。接著按 **在 GitHub 回報**，會開啟一個已填入這些資訊的 issue。
- 為 BlueCaster 無法使用的介面卡指派 WinUSB（請參閱 [BlueCaster 無法使用的介面卡](usage#unsupported-adapters)）。

### 偵錯 {#developer-debug}

實驗性功能，預設全部關閉。

- **顯示服務**（請參閱 [服務與配對金鑰](#shared-pairing)）。

**配對金鑰與 Windows** 下有：

- **顯示配對金鑰**（請參閱 [配對金鑰](#pairing-keys)）。
- **還原原始驅動程式時，也將 LE 金鑰複製到 Windows**：按 **還原原始驅動程式** 時，將 BlueCaster 的 LE 金鑰（Long Term Key、EDIV、Rand、金鑰長度、Identity Resolving Key）寫入 Windows。
  - 只限 Windows 已為該介面卡保存了 LE 金鑰的裝置。
  - Windows 原有的金鑰會儲存在 `pairing\replaced_windows_keys.json` 中，只有您的 Windows 使用者能讀取。
- **與 Windows 比較**（需要系統管理員權限）：針對一個介面卡，統計連結金鑰與 LE 金鑰在 BlueCaster 與 Windows 中相同、不同，或只存在於一方的裝置數量。
  - 結果在畫面與記錄中只顯示數字，絕不顯示位址或金鑰，因此可以放心分享。
  - 結果也會列出 Windows 為該介面卡及其 LE 裝置保存的值的名稱、類型與大小，但絕不顯示其內容。

## 編解碼器選項 {#developer-codec-options}

### SBC 訊框結構 {#sbc-frame-setup}

SBC 與 SBC XQ 設定中的 **訊框結構** 需要開發人員模式。

- 設定區塊數、子頻帶數、位元配置，以及 SBC 的聲道模式。
- 「自動」維持 16 區塊、8 子頻帶、Loudness 與 Joint stereo。
- 裝置不接受的值，BlueCaster 會在連線時改用「自動」。
- 在一位使用者測試的 Sony 裝置上，12 區塊會使聲音失真，還可能中斷連線。編碼器的輸出可以正確解碼，其他區塊數也都能正常播放。
- 您的選擇會保留下來，但開發人員模式關閉期間不會使用。

### aptX Adaptive: 來源端定時 {#aptx-adaptive-source-timed}

**來源端定時** 開關位於 aptX Adaptive 和 aptX Adaptive LL 的設定中，不需要開發人員模式。

- 此開關適用於使用 aptX Adaptive 時沒有聲音的耳機，例如 Bose QC Ultra Headphones。
- 開啟後，BlueCaster 會依據藍牙介面卡的時鐘，在每個封包中標註播放時間。
- 介面卡必須能夠回報該時鐘。如果不能，串流不會開始，記錄會說明原因。

### Opus (PipeWire) {#opus-pipewire}

- **Opus (PipeWire)** 卡片就是 PipeWire 的 Opus 05 編解碼器，用於 PipeWire 接收端。此卡片僅在開啟 **開發者 > 串流 > 編解碼器設定 > Opus (PipeWire) 編解碼器** 後顯示。
- Opus 05 無論排在哪裡，都只在您選擇時使用。此開關關閉時，即使已選擇 Opus 05 也不會使用。

#### Opus 05 詳細資訊 {#opus-05}

Opus 05 是 PipeWire 自有的 A2DP Opus 廠商編解碼器（廠商 ID 0x000005F1，編解碼器 0x1005；PipeWire 的 `opus_05`）。只有 PipeWire 實作了這個編解碼器，因此接收端必須是以 PipeWire 作為 A2DP 接收端的電腦。

- BlueCaster 只傳送立體聲音樂（不支援 5.1 / 7.1，也沒有回傳通道）。
- 48 kHz、10 ms 訊框（接收端只支援 20 ms 時使用 20 ms）。
- libopus 編碼器與位元率和 Opus 相同，並以接收端的上限為限。
- 「自動」不會選擇 Opus 05。請在 **編解碼器** 畫面（需開啟此開關）或用 `-c opus05` 選擇。
- 已通過針對虛擬接收端（提供 PipeWire 的能力）的端對端測試，但尚未用實際的 PipeWire 接收端試過。

| Ubuntu | PipeWire | 可解碼 |
|:--|:--|:--|
| 24.04 LTS | 1.0.5 | 僅 Opus 05 |
| 25.10 | 1.4.7 | Opus 05 與 Android 的 Opus |
| 26.04 LTS | 1.6.2 | Opus 05 與 Android 的 Opus |

作為 A2DP 接收端時，PipeWire 自 0.3.57 起可解碼 Opus 05，自 1.2.0 起可解碼 Android 的 Opus（`opus_g`）。這兩種編解碼器都尚未用 BlueCaster 測試。

### SSC {#ssc}

- **SSC** 卡片是 Samsung 用於 Galaxy Buds 的編解碼器。SSC 是 Samsung Scalable Codec 的縮寫；Samsung 將 24 位元模式稱為 Samsung Seamless Codec。
- SSC 無論排在哪裡，都只在您選擇時使用。
- SSC 可在 Galaxy Buds 2 上播放（請參閱[已驗證的硬體](hardware#headphones)）。其他 Galaxy Buds 型號尚未測試。

| 取樣率 | 位元深度 | 位元率 | 使用 ABR 時 |
|:--|:--|:--|:--|
| 44.1 kHz | 16 位元 | 192 kbps | 降至 128，再降至 88 kbps |
| 48 kHz | 16 或 24 位元 | 192 kbps | 降至 128，再降至 88 kbps |
| 96 kHz | 24 位元 | 584 kbps | 降至 291，再降至 152 kbps |

- 設為 **自動** 時，SSC 以 48 kHz 運作；耳機列出 24 位元模式時，使用 24 位元。
- 在 44.1 與 48 kHz 下，耳機未列出 192 kbps 時，SSC 以 128 kbps 運作。
- **ABR** 會在連線壅塞時降低位元率，連線恢復後再調高。Galaxy 手機的做法相同。
- 在命令列中使用 `-c ssc`。要使用 96 kHz，請加上 `--rate 96000`。
- 在 44.1 與 48 kHz 下，位元率最高為 192 kbps。只有 96 kHz 模式的位元率更高，而且耳機必須列出該模式。
- Galaxy Buds 2 列出 16 位元的 44.1 與 48 kHz，以及 24 位元的 48 kHz，但沒有 96 kHz 模式。因此 SSC 在這款耳機上以 48 kHz、24 位元、192 kbps 運作。
- BlueCaster 與 Samsung 沒有任何關係，BlueCaster 的 SSC 支援也未經 Samsung 認證。

### OPPO Hi-Res {#oppo-hi-res-again}

LHDC V5 設定中的 **重新要求 Hi-Res** 會清除裝置列出的內容，以及 BlueCaster 已要求過的記錄。下次連線時便會再次要求（請參閱 [OPPO Hi-Res](usage#oppo-hi-res)）。

## 音訊裝置選項 {#developer-audio-options}

### 交叉饋送 (Crossfeed) {#crossfeed}

開啟 **開發者 > 功能 > 交叉饋送 (Crossfeed)** 後，**音訊裝置** 中每個裝置的 **等化器** 下方都有 **交叉饋送 (Crossfeed)** 設定。它讓耳機聽起來更像喇叭：在預設頻率以下，每隻耳朵也會聽到少量另一聲道的聲音。

- 預設值來自 bs2b：**預設** (700 Hz, 4.5 dB)、**Chu Moy** (700 Hz, 6 dB)、**Jan Meier** (650 Hz, 9.5 dB)。
- **非常強** (1000 Hz, 2 dB) 和 **強** (700 Hz, 3 dB) 混入的另一聲道聲音比 bs2b 的任何預設值都多。
- 快顯視窗中有目前裝置的**交叉饋送 (Crossfeed)** 開關。關閉後預設會保留。
- 交叉饋送僅適用於立體聲串流。變更會立即生效，播放時也是如此。

### Windows 預設裝置 {#developer-default-devices}

在 **音訊裝置** 畫面上，開發人員模式會顯示兩個開關。開發人員模式關閉時，這兩個開關一律開啟：

- **連線時設為 Windows 預設輸出**：使用虛擬裝置或音效裝置時（請參閱 [連線時的 Windows 預設輸出](usage#default-output-while-connected)）。Windows 沒有用來變更預設裝置的公開 API。BlueCaster 與其他音訊切換工具一樣，使用未公開的 IPolicyConfig 介面（Windows 10 與 11）。
- **輸入來源** 下的 **連線時設為 Windows 預設輸入**：在裝置連線期間，將線材的錄音端（*CABLE Output*）設為 Windows 預設麥克風。

麥克風的 **開啟** 模式會讓麥克風一直開啟。如此一來，錄製輸出裝置的應用程式（例如 OBS 的音訊輸出擷取）就能從那裡取得麥克風聲音。**自動** 無法判斷是否有程式在聽音效卡。開發人員模式關閉時，設為 **開啟** 的裝置會以 **自動** 模式運作。

### 在來源清單中顯示所有音訊裝置 {#every-audio-device}

開啟 **開發者 > 功能 > 在來源清單中顯示所有音訊裝置** 後，**輸出來源** 與 **輸入來源** 清單會列出所有裝置：

- 沒有錄音端的輸出（喇叭等）列在 **監聽** 下，因為它們只能播放麥克風的聲音。
- VB-CABLE 的 16 聲道線材顯示為 *CABLE Output · CABLE In 16ch*：先是共用的錄音端，再是它自己的名稱。
- 輸出來源所用的線材會呈灰色，名稱後附上 *(用作輸出來源)*。

### 音量混音程式與輸出靜音 {#volume-mixer}

開啟 **開發者 > 功能 > 使用音量混音程式** 後，BlueCaster 可以將電腦的輸出靜音，並設定各應用程式的音量。

- **連線時將 Windows 預設輸出靜音**（位於 **音量混音程式** 畫面；預設關閉）會在串流期間將該裝置靜音，並在串流停止時解除靜音。
  - 除了測試音以外，所有擷取來源都適用。
  - 靜音不會影響 BlueCaster 擷取的音訊。
- 此時 Windows 的靜音鍵會改為將耳機靜音：BlueCaster 會傳送無聲。再按一次即可恢復播放。裝置則維持靜音。
- 音量鍵在 Windows 中也會解除靜音，但此時裝置仍維持靜音，耳機則繼續播放。
- 使用 LE Audio 裝置時，靜音鍵只會讓裝置維持靜音。
- 您自己靜音的裝置會維持靜音。
- 開發人員模式關閉時，無論此設定為何，都不會靜音。
- 無論是否搭配靜音，都可以在 **音量混音程式** 畫面與快顯視窗中設定各應用程式的音量。即使輸出已靜音（Windows 混音程式此時可能會切斷聲音），這些設定仍可使用。
- 若 Windows 預設輸出是虛擬裝置，將它靜音可能會讓串流也沒有聲音。此時請關閉靜音。

{: .warning }
若 BlueCaster 意外結束，裝置會維持靜音。請在 Windows 中解除靜音。

## 媒體封包大小上限（依裝置） {#max-packet}

**媒體封包大小上限** 設定每個藍牙封包中音訊資料的上限，範圍為 679 到 1679 位元組。需要不同數值的音訊裝置可以各自設定。

- 可在 **開發者 > 串流 > 編解碼器設定** 中設定（每個已儲存的裝置一個欄位），或在 CLI 模式下使用 `--max-packet <bytes>`。
- 音訊裝置本身的上限 (MTU) 也一律適用，BlueCaster 會採用兩者中較小的值。
- 變更會從下次連線開始生效。
- 設定的值會保留下來，但開發人員模式關閉期間不會使用，改用預設值。

**建議使用 1005（預設）。**

- 1005 剛好可放入一個藍牙基頻封包 (3-DH5)。
- 較大的值只能節省 1-2% 的額外負擔，而且每遺失一個封包，就會遺失更多音訊。
- 679 剛好可放入一個 2-DH5 封包，也是 LDAC 接受的最小值。

## 傳送佇列上限 {#send-queue-limit}

**開發者 > 串流 > 編解碼器設定 > 傳送佇列上限** 設定媒體封包在傳送佇列中最多可等待多久才會被捨棄，範圍為 50 到 2000 ms（留空 = 100 ms）。

- 此上限本身不會增加延遲，連線良好時也不會有封包接近此上限。因此在連線良好時，此上限不會降低延遲（請參閱 [延遲](usage#latency)）。
- 只有在無線電停滯時，此上限才有影響。此時較短的上限會以一段聲音中斷，換取之後較少的延遲。

## 過時的音訊與串流重新啟動 {#stale-audio}

- 介面卡會捨棄未能在 100 ms 內送達的媒體封包。只有音訊會被捨棄：控制訊息、AVRCP 與通話一律會送達。不支援此功能的介面卡會保留所有封包。
- 環境變數 `BLUECASTER_MEDIA_FLUSH_MS` 可設定其他上限，最多 1279 ms。設為 `0` 即不再捨棄，傳送佇列上限會恢復為 350 ms（LHDC V5 低延遲時為 100 ms）。
- 如果 10 秒內遺失 40% 以上的音訊，在連結連續 5 秒沒有遺失後，串流會自動重新啟動。重新啟動最多每 30 秒一次。`BLUECASTER_RESYNC_LOSS_PCT` 可設定其他門檻，設為 `0` 即不再重新啟動。
- **診斷 > 連線品質** 中的 **捨棄的封包** 也包含介面卡捨棄的封包。

## 驗證媒體串流 (bluecaster_decode) {#verify-stream}

大多數耳機無法顯示正在使用的編解碼器。透過 HCI 擷取，就能檢查 BlueCaster 實際傳送了什麼。

### 錄製擷取 {#hci-capture}

- **診斷 > 開始 HCI 擷取** / **停止 HCI 擷取** 會錄製 HCI 封包記錄：設定資料夾根目錄下的 `hci_<date>_<time>.pklg`。
- 記錄中包含編解碼器協商與傳送的每個媒體封包。
- 在 CLI 模式下，`--hci-capture <file.pklg>` 會錄製整個執行期間。
- 擷取預設會經過遮罩處理，不包含音訊、藍牙位址、裝置名稱、配對金鑰，以及鍵盤和滑鼠輸入。封包的大小和時間資訊會保留。
- **儲存診斷套件** 會包含經過遮罩處理的擷取。
- 若要為 `bluecaster_decode` 保留音訊，請在開始擷取前開啟 **開發者 > 記錄 > 在 HCI 擷取中保留音訊**。在 CLI 模式下，請加入 `--hci-capture-keep audio`。
- **在 HCI 擷取中保留位址、金鑰和輸入** 也會保留裝置名稱。開啟任一開關後錄製的擷取不會包含在診斷套件中。
- 您可以在連線前或串流期間開始擷取。
- 若在連線期間開始，BlueCaster 會先寫入它保留的連線建立封包（L2CAP 通道建立與 AVDTP 訊號，包含編解碼器協商）。因此仍可分析該檔案。
- 錄製期間與停止後，「診斷」都會顯示檔案路徑。

{: .warning }
以 LDAC 990 kbps 串流時，擷取檔每小時約增加 0.5 GB。請只擷取需要的時間。

### 檢查擷取 {#check-capture}

您可以在 Wireshark 中開啟擷取檔，或使用 `bluecaster_decode` 開發人員工具檢查（需從原始碼建置，請參閱 [建置](building)）：

```
bluecaster_decode "%APPDATA%\BlueCaster\hci_20260925_120000.pklg" -o C:\temp\check
```

此工具會追蹤 AVDTP 訊號（SET_CONFIGURATION / RECONFIGURE，以及耳機是否接受）。接著擷取 BlueCaster 傳送的媒體封包，並依協商的組態進行檢查：

| 編解碼器 | 檢查內容 | 輸出 |
|:------|:----------------|:-------|
| SBC, SBC XQ, FastStream, AAC, aptX, aptX HD, aptX LL, Opus, Opus 05, SSC | 以參考解碼器完整解碼；比對訊框參數與組態；媒體酬載標頭中的訊框數 | 可試聽的 `<prefix>.<n>.<codec>.wav` |
| LDAC | 僅訊框標頭（同步字、取樣率、聲道模式、訊框長度）、訊框數、位元率。目前沒有開放原始碼的 LDAC 解碼器 | 僅報告 |
| LHDC V5 | 僅訊框標頭（媒體酬載標頭中的訊框數、序號）、位元率。目前沒有開放原始碼的解碼器 | 僅報告 |
| aptX Adaptive | 僅其本身的 RTP 標頭（樣本數時間戳記、延遲模式）與編解碼器封包標頭。目前沒有開放原始碼的解碼器 | 僅報告 |

- `bluecaster_decode --le-audio` 會對 LE Audio 擷取（透過 CIS 傳送的 LC3）進行相同的檢查。
- 對每個串流，此工具也會回報 RTP 序號缺漏、RTP 時間戳記的前進速度、位元率，以及藍牙控制器回報為已完成的 ACL 封包數。
- 最後一行為 `RESULT: OK` 或 `RESULT: PROBLEMS FOUND`（結束代碼 0 或 1）。

{: .note }
這能顯示 BlueCaster 傳送了什麼，以及這些內容對協商的編解碼器是否有效。由於接收端只能解碼協商好的編解碼器，若耳機播放的聲音正確，報告也沒有問題，就足以證明確實使用了該編解碼器。

## 無線電分頁與綜合 {#radio-and-blend}

### 無線電分頁 {#radio-tab}

**診斷 > 無線電** 會繪製介面卡為該連結回報的通道圖（Read AFH Channel Map）。即使電腦沒有 Wi-Fi，也能看出連結在哪裡受到干擾。

- 紅色通道是介面卡本身的 AFH 排除的通道。
- 若某個 Wi-Fi 通道寬度的大部分都是紅色，分頁會指出該通道。
- BlueCaster 要求介面卡避開的通道（自動或手動，請參閱 [避開 Wi-Fi 通道](usage#avoid-wifi)）會加上外框。

在開發人員模式下，**掃描** 會請 Windows 重新掃描 Wi-Fi，並將每個 2.4 GHz 網路畫在頻段上方，訊號越強位置越高。

- 在 Windows 11 24H2 及更新版本中，此清單屬於位置資料。Windows 可能會要求位置存取權限；關閉 **讓傳統型應用程式存取您的位置** 時，Windows 不會提供清單。
- 掃描不會改變 AFH：「自動」仍只避開這台電腦自己的通道（原因請參閱 [避開 Wi-Fi 通道](usage#avoid-wifi)）。

在開發人員模式下，裝置卡片還會顯示 **裝置回報的製造商**：也就是耳機自己回報的製造商。這通常是耳機藍牙晶片的製造商，而不是品牌。每次連線時，記錄也會寫下這個製造商。回報給我們，有助於 BlueCaster 辨識更多耳機。

### 綜合 {#afh-blend}

開啟 **開發者 > 介面卡 > 避開 Wi-Fi 通道的綜合模式** 後，**避開 Wi-Fi 通道** 還提供 **綜合**，強度可選 **弱**、**中** 或 **強**。「綜合」會避開「自動」所避開的通道，另外還會避開兩項訊號都指向干擾的藍牙通道：

- 11 MHz 以內收到的 Wi-Fi 網路，從 -90 dBm 開始計入，-50 dBm 時完全計入。
- 介面卡本身在最近的通道圖中略過該通道的頻率。

| 設定 | 一律保留的通道（共 79 個） |
|:--------|:-----------------------------------------|
| **弱** | 56 |
| **中** | 48 |
| **強** | 40 |

- 強度越高，越容易避開通道，一律保留的通道也越少。
- 在「弱」與「中」下，若介面卡一直正常使用某個通道，單憑強訊號的網路並不會讓該通道被避開。
- 「綜合」啟用期間，BlueCaster 每 2 分鐘掃描一次 Wi-Fi。與 **掃描** 一樣，這需要位置存取權限。沒有權限時，只依介面卡的通道圖決定。
- 此開關或開發人員模式關閉時，「綜合」會以「自動」執行。
- 在 `settings.json` 與 `--afh` 中，值為 `blend-mild`、`blend-medium` 與 `blend-strong`。

{: .warning }
「綜合」尚未在實際介面卡上測量過，可能比「自動」更差。繼續使用前，請以 [對端接收器測試](#receiver) 比較。

## 對端接收器測試 (tools/linux_sink) {#receiver}

連線品質畫面顯示的是 BlueCaster 傳送的內容。若要查看實際抵達的內容，請在另一台執行 Linux 的電腦上執行 `tools/linux_sink/bluecaster_sink.py`。

- 接收器會直接驅動該電腦的一般藍牙介面卡（內建的即可；透過 HCI user channel 使用 Bumble）。
- 它作為 A2DP 接收端，支援所有編解碼器，包括 LDAC。
- 它會測量每個抵達的媒體封包，並透過網路提供統計資料。

### 從命令列執行 {#receiver-cli}

1. 將 `tools/linux_sink` 資料夾複製到 Linux 電腦。只需要這個資料夾。
2. 在 Linux 電腦上執行：

   ```bash
   sh setup.sh      # once: decoder libraries, Python environment (Ubuntu / Debian, Python 3.11+)
   sudo sh run.sh   # start the receiver (root: it takes the Bluetooth adapter)
   ```

3. 在 Windows 電腦上，結束 BlueCaster（系統匣 > **結束**），然後執行：

   ```bash
   bluecaster-core.exe --cli --remote-sink auto -c ldac --test-tone
   ```

- `--remote-sink auto` 會在區域網路上尋找接收器，並串流到其藍牙介面卡，除非 `-d` 指定了其他裝置。
- `--remote-sink <host[:port]>` 可直接指定接收器，不必搜尋。
- 未加上 `--test-tone` 時，測試會傳送系統音訊。
- 每 5 秒及結束時，會輸出接收器的統計資料：
  - 位元率
  - 遺失與延遲的封包（RTP 序號）
  - 抖動與間隔
  - 模擬播放緩衝區的斷音與跳過
  - 串流 / 解碼錯誤
  - 接收端的 RSSI，相對於其黃金接收範圍：0 = 良好，負值 = 太弱

### 從視窗執行 {#receiver-window}

不需要先結束任何程式：視窗會使用執行中的 BlueCaster。

1. 在 **工具 > 選擇工具** 中開啟 **對端接收器測試**，再開啟 **工具 > 對端接收器測試**。
2. 將 **接收器** 留空即可在區域網路上尋找接收器，或輸入其位址。**連線** 會連線到接收器的統計資料。
3. 選擇編解碼器、其設定與音源（**測試音** 或 **系統音訊**）。必要時，再設定接收器提供的 L2CAP MTU 與播放緩衝區。
4. 按一下 **開始**。測試會逐步檢查，並將這台電腦送出的內容與接收器統計的內容並列顯示。

### 解讀結果 {#receiver-results}

- 兩端都從串流的第一個封包開始計數，因此可以比較傳送與接收的封包數：兩者應該相等。
- 藍牙會在控制器內部重新傳送遺失的無線封包。介面卡會捨棄未能在 100 ms 內送達的音訊（請參閱 [過時的音訊與串流重新啟動](#stale-audio)）。
- 因此無線連結不佳時，會在接收端呈現為間隔、抖動與斷音，在傳送端則呈現為捨棄的封包。
- 兩端都無法得知控制器重新傳送的次數。
- 介面卡的傳送失敗次數只計算它放棄的封包。由於 BlueCaster 不會放棄封包，因此通常維持為 0。

注意事項：

- 工具執行期間，接收端電腦本身的藍牙堆疊無法使用該介面卡。
- 探索使用 UDP 連接埠 51201 的廣播，因此兩台電腦必須位於相同的網段。否則請輸入位址。
- 所有選項與統計通訊協定請參閱 `tools/linux_sink/README.md`。

## 服務與配對金鑰 {#shared-pairing}

開啟 **開發者 > 偵錯 > 顯示服務** 後，**音訊裝置** 中已儲存的裝置會有一個 **服務** 標籤。

- 對於 LE Audio 項目，此標籤會列出裝置上次連線時的 GATT 服務，不顯示金鑰。
- 對於傳統裝置，此標籤會展開配對金鑰（需開啟 **顯示配對金鑰**）與服務清單。

### 配對金鑰 {#pairing-keys}

開啟 **開發者 > 偵錯 > 顯示配對金鑰** 後，最上方是 **配對金鑰**，在您點選之前保持摺疊。與服務一樣，以 **名稱** / **值** 表格顯示：

| 名稱 | 值 |
|:-----|:------|
| **Link Key** | BlueCaster 為該裝置保存的連結金鑰及其類型 |
| **Long Term Key (LTK)** | 裝置的 LE 金鑰，附金鑰長度（例如 *金鑰長度 16*） |
| **Identity Resolving Key (IRK)** | 裝置的另一個 LE 金鑰 |

LE 金鑰的來源：

- LE 金鑰是由連結金鑰而來。BlueCaster 會在配對後立即向裝置索取；若裝置先前已配對，則在下次連線時索取（每個裝置在每次藍牙啟動後索取一次）。
- 雙方會由連結金鑰推導出 Long Term Key（跨傳輸金鑰推導），裝置則傳送其 Identity Resolving Key。
- 只有支援此功能的裝置才會提供 LE 金鑰，而且僅限由 BlueCaster 主導的連線（通常是 BlueCaster 發起的連線）。不需要開啟 LE Audio。
- BlueCaster 沒有的金鑰會顯示 **無**，絕不會顯示捏造的數值。
- 若缺少 LE 金鑰，金鑰下方會有一行說明原因：尚未索取（BlueCaster 只在自己發起的連線中索取），或裝置的回應（無法提供、拒絕、無回應）。

複製金鑰：

- 金鑰依藍牙傳送的位元組順序顯示（最低有效位元組在前）。
- Windows 不會儲存金鑰類型，因此從 Windows 匯入的金鑰類型為 4。
- 金鑰旁的複製按鈕可複製該金鑰。例如，可讓同一台電腦上的另一個系統以同一個介面卡使用相同的配對。

{: .warning }
任何取得這些金鑰的人都能冒充該裝置。請勿分享。

### 服務 {#services}

- 標籤會在金鑰下方（**顯示配對金鑰** 關閉時只有這一項）列出裝置提供的服務，以 **名稱** / **GUID** 表格顯示。
- **名稱** 是藍牙名稱；若沒有，則為裝置自己的名稱；再沒有，則為 Qualcomm GAIA、Google Fast Pair 等已知廠商的名稱。都沒有時顯示 **未知服務**。
- 裝置連線時，BlueCaster 會查詢此清單。未連線時，則顯示上次連線時的清單。

## aptX Adaptive 編碼器 {#aptx-adaptive-encoder}

- 編碼器是 [AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) 以純 Rust 撰寫的 aptX Adaptive 編碼器（MIT）。
- 上游說明它是無塵室（clean-room）重新實作，其數值表格是從合法取得的 Qualcomm 出貨二進位檔與空中擷取資料重建而來。其中不含任何 Qualcomm 的程式碼、SDK 或二進位檔（請參閱 [授權](licenses)）。
- aptX Adaptive 通過了單元測試、上游的位元完全一致測試套件，以及針對虛擬藍牙接收端的端對端測試（`tools/emu`）。
- 端對端測試會檢查 RTP 標頭、封包大小與訊框類型。由於沒有開放的解碼器，因此不會解碼音訊。
- 上游回報在 Linux / PipeWire 上搭配 Bose QuietComfort Ultra（第 1 代）與 B&W Px7 S2e，以 48 kHz 的高與低延遲模式都能正常運作。

## 編解碼器實作說明 {#codec-implementation}

- **aptX HD 與 aptX Low Latency** 依照 Android / PipeWire 的實作，並通過編碼/解碼往返測試。
- **LHDC V5**：BlueCaster 使用 Google 加入 Android 17 的 LHDC V5 編碼器（AOSP，Apache-2.0）的 C 語言移植版。移植版的輸出與 AOSP 的 Rust 編碼器位元完全一致，A2DP 信令則依照 Android 的 `a2dp_vendor_lhdcv5`。LHDC V2/V3 與無損的「LHDC-RAW」模式沒有開放原始碼的編碼器。
- **aptX Adaptive**：請參閱 [aptX Adaptive 編碼器](#aptx-adaptive-encoder)。低延遲模式在 R2 接收端上使用 270 kbps。96 kHz 需要列出 96 kHz 的 R2 接收端。低延遲模式一律不使用 96 kHz，「自動」則以 48 kHz 串流。在命令列中以 `-c aptxad` 選擇 aptX Adaptive。
- **Opus**：Android 的 A2DP Opus 廠商編解碼器（Android 13 以上，廠商 ID 0x000000E0 Google），20 ms 訊框，libopus 1.6.1。依照 Android 的要求，以 256 kbps 立體聲傳送（標準 192、行動 128 kbps）。已通過針對虛擬接收端的端對端測試。
- **SBC XQ** 使用雙聲道，48 kHz 下 bitpool 43（552 kbps），需要接收端的 SBC 允許雙聲道與 29 以上的 bitpool。
- **FastStream** 已通過針對虛擬接收端的端對端測試。

## 平台支援 {#platform-support}

| 元件 | Windows 10 (x64 / ARM64) | Windows 11 (x64 / ARM64) | Linux (Ubuntu) |
|:----------|:----------------:|:----------------:|:--------------:|
| **BlueCaster**（視窗、系統匣、CLI） | ✅（尚未在實機上試過） | ✅ | ❌ |
| [從原始碼建置](building)（Rust、Visual Studio 2022 以上） | ✅ | ✅ | ❌ |
| `bluecaster_decode`（串流檢查工具） | ✅ | ✅ | ❌ |
| 端對端測試 `tools/emu/run_test.py` | ✅ | ✅ | ❌ |
| 虛擬介面卡 `tools/emu/emu_vhci.py` | ❌ | ❌ | ✅ |
| [測量用接收器](#receiver) `tools/linux_sink` | ❌ | ❌ | ✅ |

- Linux 工具需要 Python 3.11 以上（已在 Ubuntu 26.04 驗證）。
- `setup.sh` 適用於 Ubuntu / Debian。其他發行版需手動安裝套件。

## 介面卡細節 {#adapter-details}

- **Intel AX211**：從 bootloader 載入韌體約需 1.5–1.7 秒。`ibt-0180-0041` 為 variant 0x1B，`ibt-1040-0041` 為 variant 0x19。
- **Intel 7260 / 3160 / 7265 / 3165 / 3168**：若有 linux-firmware `intel/` 中對應的 `ibt-hw-*.bseq` 修補檔，BlueCaster 會套用。
- **Broadcom**：BlueCaster 也能偵測回報廠商類別 `FF/01/01`（而非藍牙的 `E0/01/01`）的介面卡（BCM20702 OEM 接收器）。
- **Actions ATS2851**：介面卡會列出一些實際不支援的命令，BlueCaster 會將其隱藏。
- **「Realtek Bluetooth 6.0」接收器（0BDA:A760）**：回報的 LMP subversion 為 0x8761。
- **Realtek 韌體**：若 linux-firmware 中沒有該晶片的組態檔，**下載韌體** 會儲存一個空的 `_config.bin`，晶片則使用自己的設定。BlueCaster 會以預期的 SHA-256 雜湊值檢查每個檔案。
- **MediaTek MT7925 上的 LE Audio**（實驗性）僅在部分測試中播放成功。

## 測試設備 {#test-equipment}

| 項目 | 配置 | 編解碼器 | 結果 |
|:--|:--|:--|:--|
| 測量用接收器 [`tools/linux_sink`](#receiver) | TP-Link UB500 → Ubuntu 26.04（Intel AX201），透過無線傳輸 | SBC、AAC、aptX、aptX HD、aptX LL、LDAC | ✅ 接收無遺失 |
| 虛擬連結 `tools/emu`（Bumble） | 無無線電 | 所有編解碼器，以及 LE Audio | ✅ 端對端測試通過 |

## 所有選項 {#all-options}

`bluecaster-core.exe --cli` 的所有選項（基本用法請參閱 [CLI 模式](usage#cli-mode)）：

| 選項 | 說明 |
|:-------|:------------|
| `-d <addr>` | 耳機 / 接收器的藍牙位址（`AA:BB:CC:DD:EE:FF`；預設：第一個與 Windows 配對的音訊裝置） |
| `--device-name <name>` | 裝置名稱，搭配 `-d` 使用，作用與已儲存裝置的名稱相同 |
| `--noise-control <mode>` | 支援噪音控制的耳機：耳機支援此噪音控制模式（`off`、`anc`、`transparency`、`adaptive`）後，即切換到該模式 |
| `-l` | 列出與 Windows 配對的藍牙裝置後結束 |
| `-u <adapter>` | 有多個介面卡使用 WinUSB 時，要使用的 USB 介面卡：執行個體 ID、裝置路徑或 `VID:PID`（例如 `0bda:8771`） |
| `-c <codec>` | `ldac`、`aptxhd`、`aptxll`、`aptx`、`aptxad`、`aac`、`sbcxq`、`sbc`、`lhdcv5`、`opus`、`opus05`、`ssc`、`faststream`、`auto`（預設：`auto`） |
| `-q <mode>` | 品質：`hq`（高，預設）；LDAC 與 LHDC V5 另有 `sq`（中）與 `mq`（低），LHDC V5 另有 `mhq`（中高）；aptX Adaptive 另有 `ll`（低延遲）。其他編解碼器的任何等級都以 `hq` 執行 |
| `-a` | ABR（LDAC、LHDC V5 與 aptX Adaptive；SBC / SBC XQ：自適應 bitpool） |
| `--fallback` | 耳機不提供 `-c` 指定的編解碼器時，像應用程式一樣改用耳機提供的最佳編解碼器，而不是以錯誤停止 |
| `-m <mode>` | 擷取模式：`loopback`（預設）、`virtual`、`app` |
| `--audio-device <id>` | `-m virtual` 使用的播放裝置 |
| `--app <exe>` | `-m app` 使用的執行檔（例如 `spotify.exe`） |
| `--headset-mic` | 耳機麥克風（請參閱 [輸入來源](usage#input-source)）：將耳機的麥克風播放到 `--mic-output`；這段期間傳統裝置以通話音質播放。搭配 `--le-audio` 時，會使用同時傳輸麥克風的 LE Audio 設定 |
| `--mic-output <name>` | 麥克風要播放到的輸出裝置，以其名稱的一部分指定（例如 `"CABLE Input"`；預設：Windows 預設輸出），或要寫入的 `.wav` 檔案 |
| `--voice-codec <cvsd\|msbc\|lc3_swb>` | 搭配 `--headset-mic`，傳統裝置：要使用的最佳通話編解碼器（耳機不支援時改用下一個較低的編解碼器；預設：雙方都支援的最佳編解碼器） |
| `--mic-rate <Hz>` | 搭配 `--headset-mic --le-audio`：麥克風的取樣率（例如 `16000`；耳機不支援時，改用其支援的第一個取樣率） |
| `--mic-gain <dB>` | 搭配 `--headset-mic`：麥克風的增益（-12 至 24；預設 0） |
| `--mic-noise-suppression` | 搭配 `--headset-mic`：為麥克風降噪 |
| `--rate <hz>` | 擷取取樣率（預設：48 kHz；裝置不支援 48 kHz 時，改用其列出的其他取樣率） |
| `--bits <16\|24>` | 位元深度（預設：編解碼器支援時為 24） |
| `--max-packet <bytes>` | 媒體封包大小上限，679-1679，預設 1005（請參閱 [媒體封包大小上限](#max-packet)） |
| `--sbc-blocks <n>`, `--sbc-subbands <n>`, `--sbc-alloc <method>`, `--sbc-bitpool <n>` | SBC / SBC XQ 訊框結構：區塊數 4/8/12/16（預設 16）、子頻帶數 4/8（預設 8）、位元配置 `loudness`（預設）或 `snr`、bitpool（預設：依品質而定；超過 53 需要 `--unlisted-options`） |
| `--sbc-mode <mode>` | SBC 聲道模式：`joint_stereo`（預設）、`stereo`、`mono`（雙聲道請使用 `-c sbcxq`） |
| `--afh <auto\|off\|6,11>` | AFH 主機通道分類（請參閱 [連線品質與 AFH](usage#link-quality)） |
| `--remote-sink <host[:port]\|auto>` | 顯示對端接收器收到的內容；未指定 `-d` 時，會串流到該接收器（請參閱 [對端接收器測試](#receiver)） |
| `--scan [seconds]` | 列出附近的裝置後結束（預設 10 秒） |
| `--probe` | 將介面卡對讀取命令的回應儲存到 `logs\probe\` 後結束，適用於 BlueCaster 尚無法使用的介面卡（請參閱 [加入晶片支援](chip-support)） |
| `--script <file>`, `--allow-writes` | 在介面卡上執行晶片指令碼，儲存其報告後結束；`--allow-writes` 允許執行可能變更晶片的指令行（請參閱 [加入晶片支援](chip-support#chip-scripts)） |
| `-h` | 顯示說明，其中也會列出 LE Audio 選項 |
| `--services` | 開始串流後，列出裝置透過 SDP 公布的服務 |

### LE Audio 選項 {#le-audio-cli}

`bluecaster-core.exe --cli -h` 會列出所有 LE 選項（請參閱 [LE Audio](usage#le-audio)）：

| 選項 | 說明 |
|:-------|:------------|
| `--le-audio -d <address>` | 串流到 LE Audio 裝置 |
| `--le-device <address>` | 加入群組中的另一個裝置（另一耳） |
| `--le-scan` | 列出附近的 LE Audio 裝置 |
| `--le-low-latency` / `--le-preset <name>` | 選擇組態 |

### 開發與測試用的選項 {#cli-dev-options}

請參閱 [建置](building#emu)。

| 選項 | 說明 |
|:-------|:------------|
| `--hci-tcp <host:port>` | 以透過 TCP 連線的虛擬控制器取代 WinUSB 介面卡 |
| `--test-tone` | 以左 1 kHz / 右 1.5 kHz 的測試音取代擷取的音訊 |
| `--duration <s>` | 經過指定秒數後停止 |
| `--sessions <n>` | 連續串流 n 次，相當於在應用程式中中斷連線再連線 |
| `--restart` | 搭配 `--sessions`：每次之間重新啟動藍牙 |
| `--listen-idle` | 在第一個工作階段之前啟動藍牙，並等待耳機主動連線到電腦 |
| `--restart-on-link` | 連結一建立就重新開始工作階段，如同在連線期間變更設定時一樣 |
| `--wait-off` | 關閉耳機不會結束執行 |
| `--eq <Hz>:<dB>[:<Q>[:<type>]],...` | 以這些點開啟等化器；類型為 `peak`、`lowshelf`、`highshelf`、`highpass` 或 `lowpass` |
| `--hci-capture <file.pklg>` | 擷取整個執行期間的 HCI |
| `--hci-capture-keep <what>` | 擷取保留的內容：`audio`、`private`（位址、名稱、金鑰、輸入）或 `all` |

### 不加 --cli 執行 {#without-cli}

- 未加上 `--cli` 時，`bluecaster-core.exe` 會作為常駐程式執行，並同時啟動視窗。
- `--background` 只會啟動系統匣圖示。開啟 **在系統匣中啟動** 時，**隨 Windows 啟動** 會使用此選項。
- `bluecaster-core.exe --quit` 會要求執行中的 BlueCaster 停止串流並結束。安裝程式會使用此選項。
- `bluecaster-core.exe --resync` 會重新啟動執行中 BlueCaster 的串流，效果與 **重設音訊延遲** 相同。

## 設定檔案 {#settings-files}

- BlueCaster 會在 `profiles.json` 中為每個裝置保留一個項目：裝置的編解碼器、各編解碼器的設定與裝置的編解碼器順序。在該檔案中，項目命名為「*裝置* | *編解碼器*」。視窗與系統匣選單只顯示裝置名稱。
- `settings.json` 保存應用程式設定，例如以 `"afh"` 保存 **避開 Wi-Fi 通道**。
- **隨 Windows 啟動** 是 `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` 下名為 `BlueCaster` 的值。其資料為 `"<folder>\bluecaster-core.exe"`；開啟 **在系統匣中啟動** 時，後面會加上 `--background`。若要手動關閉此設定，請刪除該值。
