---
title: 安裝設定
layout: default
parent: 首頁
nav_order: 1
---

# 安裝設定
{: .no_toc }

## 目錄
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## 必要條件

- **Windows 10 / 11** (x64 或 ARM64)
- **供 BlueCaster 使用的 USB 藍牙介面卡。** 最好使用另一張獨立的介面卡。USB 類型的內建介面卡也可以使用，但這段期間 Windows 將無法使用藍牙（請參閱 [步驟 2](#winusb)）。

BlueCaster 會自動為介面卡指派 WinUSB 驅動程式，因此不需要 [Zadig](#zadig)。

## 安裝 BlueCaster

每個 [發行版本](https://github.com/SeiyaFunaokaJP/BlueCaster/releases) 都提供兩種形式，內含的檔案相同。

| | 安裝程式 | 免安裝版 |
|:--|:--|:--|
| 檔案 (x64) | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| 檔案 (ARM64) | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| 啟動方式 | 「開始」功能表項目 **BlueCaster** | 解壓縮到任意位置，然後執行 `bluecaster.exe` |
| 更新 | **設定 > 更新 > 立即更新** | 應用程式只會通知您 |
| 程式位置 | `%LOCALAPPDATA%\BlueCaster\` | 解壓縮的位置 |

- 安裝程式不需要系統管理員權限，並會新增解除安裝程式。
- 免安裝版需要把 `bluecaster.exe`、`bluecaster-core.exe` 與 `bluecaster-driver.exe` 放在同一個資料夾。
- 兩種形式都會把設定、設定檔、連結金鑰與韌體儲存在 `%APPDATA%\BlueCaster`，因此可以互相切換。

{: .warning }
解除安裝時會刪除 `%APPDATA%\BlueCaster`，除非您關閉 **刪除使用者資料**。

要從 v1 或 2.0.x（A2DP Windows Bridge）升級嗎？直接在舊版本上執行安裝程式即可。設定與配對都會沿用（[詳細資訊](upgrading#from-v1)）。

## 步驟 1：首次執行設定 {#first-run}

請插入 USB 藍牙介面卡並啟動 BlueCaster。**設定精靈** 以四個步驟帶您完成第一次連線。

- 還沒有任何音訊裝置，或沒有介面卡使用 WinUSB 時，精靈會自動開啟。
- **稍後設定** 會略過其餘步驟。**設定 > 進階 > 執行設定精靈** 可再次開啟精靈。

### 1. 選擇介面卡

- 如果沒有看到您的介面卡，請插入後按 **重新整理**。
- 標示為 **不支援** 的介面卡無法選取。

### 2. 驅動程式與韌體

**準備此介面卡** 會把介面卡的驅動程式替換為 WinUSB（[步驟 2](#winusb)），並下載介面卡所需的 Realtek 韌體（[韌體](#firmware)）。Windows 會要求系統管理員權限。

{: .warning }
BlueCaster 使用這張介面卡期間，Windows 透過這張介面卡配對的裝置（例如鍵盤或滑鼠）在 Windows 中將無法使用。**準備此介面卡** 會先列出這些裝置，按 **取消** 即可讓這些裝置繼續運作。使用自有 USB 接收器的裝置不受影響。

### 3. 尋找音訊裝置

1. 讓音訊裝置進入配對模式。掃描會自動開始。
2. 按裝置旁的 **連線**，或輸入位址後按 **使用**。
3. BlueCaster 會儲存裝置並連線，編解碼器設為「自動」（裝置支援的最佳編解碼器）。

- **新增裝置** 會中斷目前裝置的連線，並掃描另一個裝置。
- **匯入 Windows 的配對** 會帶入 Windows 透過這張介面卡配對過的裝置（[步驟 3](#headphones)）。
- 沒有裝置也可以按 **下一步**。音訊裝置之後可以在 **音訊裝置** 畫面新增。

#### 虛擬音訊線

已安裝 **Hi-Fi Cable** 時，新裝置會以 Hi-Fi Cable 作為來源，否則使用 VB-CABLE。

| 音訊線 | 建議用途 | 在設定精靈中 |
|:--|:--|:--|
| Hi-Fi Cable | 聲音（增加的延遲最少） | **下載** 會開啟 VB-Audio 的網頁 |
| VB-CABLE | 耳機的麥克風 | **安裝** 會下載並安裝 VB-Audio 的套件（1.3 MB） |

- 如果安裝 VB-CABLE 時沒有出現系統管理員權限的提示，請重新啟動 Windows。
- BlueCaster 找到新的音訊線時，設為 **預設裝置** 的裝置會改用這條音訊線。

{: .note }
兩者都是 VB-Audio 的捐贈軟體（[vb-cable.com](https://vb-cable.com/)）。BlueCaster 並未隨附 VB-CABLE，捐款歸 VB-Audio 所有。公司及其他組織每次安裝都需取得授權（[授權](https://vb-audio.com/Services/licensing.htm)）。

### 4. 一般設定

選擇主題、啟動、通知與更新的選項，與「設定」中的相同。首次設定會開啟 **隨 Windows 啟動** 與 **在系統匣中啟動**。

## 步驟 2：為介面卡指派 WinUSB {#winusb}

BlueCaster 透過 WinUSB（Windows 內建的通用 USB 驅動程式）直接控制介面卡。使用 **專用的介面卡**，內建藍牙就能在 Windows 中照常使用。

設定精靈的 **準備此介面卡** 會自動完成這個步驟。若要手動操作：

1. 開啟 **介面卡** 畫面。
2. 按一下 **替換為 WinUSB 驅動程式**，並在系統管理員權限的提示中確認。
3. 驅動程式那一行現在會顯示 **WinUSB**。

如果驅動程式那一行顯示 **請重新插拔或重新啟動 Windows**，請拔下介面卡再重新插入（內建介面卡則請重新啟動 Windows）。在此之前，連線都會失敗，並顯示 `failed to initialize WinUSB (error 50)`。

{: .warning }
介面卡使用 WinUSB 期間，Windows 本身的藍牙無法使用這張介面卡。如果把內建介面卡交給 BlueCaster，在還原驅動程式之前，**電腦將完全無法使用 Windows 藍牙**（滑鼠、鍵盤與其他音訊裝置都無法使用）。

### 把介面卡交還給 Windows

**介面卡** 畫面上的 **還原原始驅動程式** 會把介面卡交還給 Windows 藍牙。

- Windows 一次只會使用一張藍牙介面卡。如果另一張介面卡正在使用中，請在裝置管理員中停用另一張，再重新插拔這張。
- Windows 曾透過這張介面卡配對的耳機，不必重新配對就能在 Windows 中連線。BlueCaster 會把新的金鑰交給 Windows。
- LE 裝置（LE Audio）必須在 Windows 中重新配對。開發人員模式也可以嘗試轉移 LE 金鑰（[進階](advanced#developer-debug)）。

### 解除安裝時

| 選項 | 作用 | 預設 |
|:--|:--|:--|
| **還原原本的藍牙驅動程式** | 還原 BlueCaster 指派過 WinUSB 的每張介面卡 | 開啟 |
| **刪除使用者資料** | 刪除 `%APPDATA%\BlueCaster` 中的設定、編解碼器、配對與韌體 | 開啟 |
| **移除 VB-CABLE** | 只在已安裝 VB-CABLE 時顯示 | 關閉，因為其他應用程式也可能在使用 |
| **移除 Hi-Fi Cable** | 只在已安裝 Hi-Fi Cable 時顯示 | 關閉，因為其他應用程式也可能在使用 |

- 以 Zadig 設定的介面卡，**還原原本的藍牙驅動程式** 預設為關閉。開啟後，由 Windows 為這些介面卡選擇驅動程式。
- 更新與無訊息解除安裝（`/S`）都會保留 WinUSB 與使用者資料。

### 改用 Zadig {#zadig}

以 [Zadig](https://zadig.akeo.ie/) 安裝的 WinUSB 驅動程式也一樣可以使用：

1. 在 Zadig 中選擇 **Options > List All Devices**。
2. 選取您的 USB 藍牙介面卡。
3. 選擇 **WinUSB**，然後按一下 **Replace Driver**。

### 在裝置管理員中手動操作 {#device-manager}

如果 BlueCaster 的清單中沒有這張介面卡，或 **介面卡** 畫面上的按鈕操作失敗，請使用裝置管理員（以滑鼠右鍵按一下 **開始**）。這兩項操作都需要系統管理員權限。

**替換為 WinUSB 驅動程式**

1. 在 **藍牙** 下方找到介面卡。**檢視 > 依連線排列裝置** 可協助您區分這張介面卡與內建的藍牙。
2. 以滑鼠右鍵按一下介面卡 > **更新驅動程式** > **瀏覽電腦上的驅動程式** > **讓我從電腦上的可用驅動程式清單中挑選**。
3. 如果 Windows 詢問裝置類型，請選擇 **通用序列匯流排裝置**。
4. 取消勾選 **顯示相容硬體**，製造商與型號都選擇 **WinUsb 裝置**，按一下 **下一步** 並確認。
5. 重新啟動 BlueCaster，或重新開啟 **介面卡** 畫面。

**還原原本的驅動程式**

1. 在 **通用序列匯流排裝置** 下方，以滑鼠右鍵按一下介面卡 > **解除安裝裝置**。如果驅動程式來自 Zadig，請同時勾選 **嘗試移除此裝置的驅動程式**。
2. 拔下介面卡再重新插入。Windows 會安裝自己的驅動程式。
3. 如果介面卡之後帶有黃色標記（例如代碼 31），請選擇 **更新驅動程式** > **瀏覽電腦上的驅動程式** > **讓我從電腦上的可用驅動程式清單中挑選** > **一般藍牙介面卡**。

## 步驟 3：尋找耳機 {#headphones}

讓耳機進入配對模式，然後在 **音訊裝置** 畫面按 **掃描裝置**。掃描會持續 30 秒。在設定精靈中，掃描會持續到有裝置連線為止。

### 手動輸入位址

如果掃描找不到耳機，請在 **手動：** 欄位輸入耳機的藍牙位址，然後按一下 **使用**。常見的格式都可以，例如 `AA:BB:CC:DD:EE:FF` 或 `AABBCCDDEEFF`。

若要查看已與 Windows 配對的耳機位址，請開啟 **設定 > 藍牙與裝置**，按一下裝置，再按 **內容**。

### 匯入 Windows 的配對

Windows 透過這張介面卡配對的耳機，可以沿用原本的配對。

- 設定精靈中的 **匯入 Windows 的配對** 會列出這些裝置。匯入的裝置不必進入配對模式即可連線。
- Windows 會要求系統管理員權限。
- **仍要新增** 會把這類裝置當成新裝置重新配對。

新的耳機一開始使用 **自動** 編解碼器，並以系統音訊作為來源。其他內容請參閱 [使用方式](usage)。

---

## 韌體（Realtek 介面卡） {#firmware}

採用 Realtek 晶片的介面卡（例如 TP-Link UB500）需要 Realtek 的韌體。CSR 介面卡不需要韌體。其他晶片請參閱 [建議的介面卡](#adapters)。

{: .note }
沒有韌體時，Realtek 介面卡仍會開啟，看起來一切正常，但連線或串流會失敗。介面卡會保留已載入的韌體直到斷電為止，因此即使刪除檔案，在重新啟動或重新插拔之前都不會有影響。

### 在應用程式中（下載引導）

**介面卡** 畫面與設定精靈會顯示韌體狀態：

| 狀態 | 意義 |
|:--|:--|
| **韌體正常** | 韌體檔案已就緒 |
| **不需要 Realtek 檔案** | 晶片設為 **非 Realtek** |
| **找不到韌體** | 缺少檔案。狀態會列出檔案名稱 |

**下載韌體** 會從 linux-firmware (kernel.org) 下載檔案，檢查後儲存到韌體資料夾。這些檔案不屬於 BlueCaster，只有在您要求時才會下載。

### 手動下載

1. **開啟下載頁面** 會開啟 [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt)。請下載適用於您晶片的韌體與 config `.bin` 檔案（例如 `rtl8761bu_fw.bin` 與 `rtl8761bu_config.bin`）。
2. **開啟韌體資料夾** 會開啟 `%APPDATA%\BlueCaster\firmware`。請把兩個檔案放到這裡。

{: .note }
這些 Realtek 專有檔案來自 linux-firmware 專案。再散布條款請參閱 [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE)。

### 搭配 Realtek Windows 驅動程式的 RTL8761B

若已安裝 Realtek 的 Windows 驅動程式，RTL8761B 介面卡（例如 TP-Link UB500）就不需要下載韌體。BlueCaster 會使用該驅動程式的韌體。

若要改為載入韌體資料夾中的檔案，請在該介面卡的韌體區塊選取 **使用自訂韌體**。選取 **使用驅動程式的韌體** 即可切換回來。

### 其他廠商

其他廠商的介面卡會以標籤顯示韌體的來源：

| 標籤 | 廠商 | 備註 |
|:--|:--|:--|
| **來自 MediaTek 的驅動程式** | MediaTek | 請保留廠商的 Windows 驅動程式 |
| **來自 Qualcomm 的驅動程式** | Qualcomm | 請保留廠商的 Windows 驅動程式 |
| **來自 Wi-Fi 驅動程式** | Marvell | 請保持 Wi-Fi 開啟 |
| **來自韌體資料夾** | Intel | 請參閱 [Intel 詳細資訊](#intel-details) |
| **選用** | Broadcom | 請參閱 [Broadcom 詳細資訊](#broadcom-details) |
| **不需要** | CSR、Barrot、Actions、Realtek RTL8761C | |

載入後，標籤會顯示 **已載入** 或 **未載入**。

### 藍牙晶片設定

**介面卡** 畫面上的 **藍牙晶片** 清單，決定 BlueCaster 是否要上傳 Realtek 韌體：

| 選項 | 意義 |
|:-------|:--------|
| **自動**（預設） | 為已知的 Realtek 介面卡選擇晶片。其他介面卡不會上傳 Realtek 韌體 |
| **非 Realtek** | 一律不上傳 Realtek 韌體 |
| **RTL8761BU**、**RTL8822CU**、... | 適用於「自動」無法辨識的 Realtek 介面卡，例如 OEM 產品 |
| **Custom** | 上傳韌體資料夾中的 `custom_fw.bin` 與 `custom_config.bin`，取代晶片本身的檔案。僅適用於「自動」能辨識的 Realtek 介面卡 |

{: .warning }
請勿為非 Realtek 介面卡選擇 Realtek 晶片或 **Custom**，否則介面卡可能無法啟動。

---

## 建議的介面卡 {#adapters}

支援藍牙 5.0 以上的 USB 介面卡最適合 LDAC 等高位元率。使用者試過的介面卡與耳機，請參閱 [已驗證的硬體](hardware)。

| 晶片組 | 產品範例 | 韌體 | 備註 |
|:--------|:-----------------|:---------|:------|
| Realtek | TP-Link UB500, RTL8761BU | 來自 Realtek 的驅動程式，或 [下載](#firmware) | 測試最完整 |
| Realtek | RTL8852BD（`0BDA:B853`）、RTL8852BT、RTL8922A | 來自 Realtek 的 Windows 驅動程式，或記錄中列出的檔案 | 尚未在實際硬體上測試 |
| Realtek | RTL8761C 接收器（ASUS USB-BT540、USB-BT600、Edimax `7392:F611`） | 不需要 | 隨插即用 |
| Realtek | RTL8922D | – | 不支援（[協助加入支援](chip-support)） |
| CSR | CSR8510 接收器 | 不需要 | 隨插即用 |
| Barrot | Bluetooth 5.3 / 5.4 / 6.0 接收器（`33FA:0001`、`33FA:0010`、`33FA:0012`） | 不需要 | 目前有兩份使用者回報 |
| Barrot | Bluetooth 6.0 接收器（`33FA:0013`、`33FA:0014`） | 不需要 | 尚未在實際硬體上測試 |
| Marvell | Microsoft Surface Pro / Surface Book（88W8897） | 來自 Wi-Fi 驅動程式：請保持 Wi-Fi 開啟 | 尚未在實際硬體上測試 |
| Actions | ATS2851 接收器（`10D7:B012`） | 不需要 | 尚未在實際硬體上測試 |
| Broadcom | ASUS BT400 (BCM20702) 及其他 BCM20702 / BCM20703 / BCM43142 | 選用的修補檔（[詳細資訊](#broadcom-details)） | 沒有修補檔也能運作 |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc`（[詳細資訊](#intel-details)） | 從 Intel 驅動程式讀取檔案的功能尚未在實際硬體上測試 |
| MediaTek | MT7925、MT7927、MT7922、MT7921、MT7902（AMD RZ717、RZ738、RZ616、RZ608） | 來自 MediaTek 驅動程式的 `BT_RAM_CODE_MT*_hdr.bin`，或 linux-firmware `mediatek/` | MT7927 尚未在實際硬體上測試 |
| MediaTek | MT7663 | 來自 MediaTek 驅動程式的修補檔，或記錄中列出的檔案 | 尚未在實際硬體上測試 |
| Qualcomm | QCA61x4、QCA9377、WCN6855（FastConnect 6900）、WCN785x（FastConnect 7800） | 來自 Qualcomm 的驅動程式，或 linux-firmware `qca/` | 尚未在實際硬體上測試 |
| Qualcomm Atheros | AR3012 及其他 AR30xx（較舊的筆記型電腦） | 來自 Qualcomm Atheros 的驅動程式，或記錄中列出的檔案 | 尚未在實際硬體上測試 |
| MediaTek、Qualcomm | MT7935、MT7630、MT7650、QCA6290 | – | 不支援（[協助加入支援](chip-support)） |

從 linux-firmware 取得的檔案，或記錄中列出的檔案，請放入韌體資料夾。

### 在多張介面卡之間選擇

BlueCaster 會使用找到的第一張使用 WinUSB 的介面卡。若要使用另一張，請在 **介面卡** 畫面中該介面卡的卡片上按 **使用此介面卡**。

### Broadcom 詳細資訊 {#broadcom-details}

- 若已安裝 Broadcom 的 Windows 驅動程式，BlueCaster 會上傳該驅動程式中的修補檔。韌體資料夾中的 PatchRAM `.hcd` 會優先使用。
- 如果修補檔上傳失敗，BlueCaster 會請您重新插拔介面卡，之後就會略過修補檔。
- 驅動程式的修補檔尚未在實際硬體上測試。

### Intel 詳細資訊 {#intel-details}

- 冷開機後，介面卡需要記錄中列出的 `ibt-*.sfi` 與 `ibt-*.ddc` 檔案。
- 若已安裝 Intel 的 Windows 驅動程式，BlueCaster 會從中讀取這些檔案。否則，請將 linux-firmware `intel/` 內的檔案放入韌體資料夾。
- 7260 / 3160 / 7265 / 3165 / 3168 不需要檔案。
