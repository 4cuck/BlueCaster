---
title: 설치
layout: default
parent: 홈
nav_order: 1
---

# 설치
{: .no_toc }

## 목차
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## 준비 사항

- **Windows 10 / 11** (x64 또는 ARM64)
- **BlueCaster용 USB Bluetooth 어댑터.** 별도의 동글을 권장합니다. USB 방식의 내장 어댑터도 쓸 수 있지만, 그동안 Windows에서는 Bluetooth를 쓸 수 없습니다([2단계](#winusb) 참고).

BlueCaster가 WinUSB 드라이버를 직접 할당하므로 [Zadig](#zadig)는 필요하지 않습니다.

## BlueCaster 설치

각 [릴리스](https://github.com/SeiyaFunaokaJP/BlueCaster/releases)는 같은 파일을 두 가지 형식으로 제공합니다.

| | 설치 프로그램 | 포터블 |
|:--|:--|:--|
| 파일 (x64) | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| 파일 (ARM64) | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| 시작 방법 | 시작 메뉴 항목 **BlueCaster** | 원하는 위치에 압축을 풀고 `bluecaster.exe` 실행 |
| 업데이트 | **설정 > 업데이트 > 지금 업데이트** | 앱이 알려 주기만 함 |
| 프로그램 위치 | `%LOCALAPPDATA%\BlueCaster\` | 압축을 푼 위치 |

- 설치 프로그램은 관리자 권한이 필요 없으며, 제거 프로그램도 함께 설치합니다.
- 포터블 버전은 `bluecaster.exe`, `bluecaster-core.exe`, `bluecaster-driver.exe`를 같은 폴더에 두어야 합니다.
- 두 형식 모두 설정, 프로필, 링크 키, 펌웨어를 `%APPDATA%\BlueCaster`에 저장하므로 서로 바꿔 쓸 수 있습니다.

{: .warning }
제거할 때 **사용자 데이터 삭제**를 끄지 않으면 `%APPDATA%\BlueCaster`도 삭제됩니다.

v1이나 2.0.x(A2DP Windows Bridge)에서 업그레이드하시나요? 이전 버전이 설치된 상태에서 설치 프로그램을 실행하세요. 설정과 페어링이 그대로 이어집니다([자세히](upgrading#from-v1)).

## 1단계: 첫 실행 설정 {#first-run}

USB Bluetooth 어댑터를 꽂고 BlueCaster를 시작하세요. **설정 마법사**가 4단계로 첫 연결까지 안내합니다.

- 마법사는 오디오 장치가 아직 없거나, WinUSB가 설치된 어댑터가 없을 때 열립니다.
- **나중에 설정**을 누르면 나머지 단계를 건너뜁니다. **설정 > 고급 > 설정 마법사 실행**으로 마법사를 다시 열 수 있습니다.

### 1. 어댑터 선택

- 원하는 어댑터가 없으면 꽂은 다음 **새로 고침**을 누르세요.
- **지원되지 않음**으로 표시된 어댑터는 선택할 수 없습니다.

### 2. 드라이버 및 펌웨어

**이 어댑터 설정**을 누르면 어댑터의 드라이버를 WinUSB로 바꾸고([2단계](#winusb)), 필요한 Realtek 펌웨어를 다운로드합니다([펌웨어](#firmware)). Windows가 관리자 권한을 요청합니다.

{: .warning }
Windows에서 이 어댑터로 페어링한 장치(키보드, 마우스 등)는 BlueCaster가 어댑터를 쓰는 동안 Windows에서 작동하지 않습니다. **이 어댑터 설정**을 누르면 그 목록을 먼저 보여 주며, **취소**를 누르면 그대로 쓸 수 있습니다. 전용 USB 수신기를 쓰는 장치는 영향을 받지 않습니다.

### 3. 오디오 장치 찾기

1. 오디오 장치를 페어링 모드로 전환합니다. 검색이 자동으로 시작됩니다.
2. 장치 옆의 **연결**을 누릅니다. 또는 주소를 입력하고 **사용**을 누릅니다.
3. BlueCaster가 코덱을 자동(장치가 지원하는 최적의 코덱)으로 설정해 장치를 저장하고 연결합니다.

- **장치 추가**를 누르면 현재 장치의 연결을 끊고 다른 장치를 검색합니다.
- **Windows 페어링 가져오기**를 누르면 Windows에서 이 어댑터로 페어링한 장치를 가져옵니다([3단계](#headphones)).
- 장치가 없어도 **다음**을 누를 수 있습니다. 장치는 나중에 **오디오 장치**에서 추가할 수 있습니다.

#### 가상 케이블

새 장치는 **Hi-Fi Cable**이 설치되어 있으면 Hi-Fi Cable을, 없으면 VB-CABLE을 소스로 사용합니다.

| 케이블 | 권장 용도 | 설정 마법사에서 |
|:--|:--|:--|
| Hi-Fi Cable | 소리(지연이 가장 적음) | **다운로드**를 누르면 VB-Audio 페이지가 열림 |
| VB-CABLE | 헤드폰 마이크 | **설치**를 누르면 VB-Audio의 패키지(1.3 MB)를 다운로드해 설치함 |

- VB-CABLE의 관리자 권한 요청이 나타나지 않으면 Windows를 다시 시작하세요.
- BlueCaster가 새 케이블을 찾으면 **기본 장치**로 설정된 장치는 그 케이블로 바뀝니다.

{: .note }
두 케이블 모두 VB-Audio의 도네이션웨어입니다([vb-cable.com](https://vb-cable.com/)). BlueCaster에는 VB-CABLE이 들어 있지 않으며, 기부금은 VB-Audio에 전달됩니다. 회사 등 조직에서 쓸 때는 설치마다 라이선스가 필요합니다([라이선스](https://vb-audio.com/Services/licensing.htm)).

### 4. 일반 설정

설정 화면과 마찬가지로 테마, 시작, 알림, 업데이트 옵션을 선택합니다. 첫 설정에서는 **Windows 시작 시 실행**과 **트레이에서 시작**이 켜집니다.

## 2단계: 어댑터에 WinUSB 할당 {#winusb}

BlueCaster는 Windows에 포함된 범용 USB 드라이버인 WinUSB로 어댑터를 직접 제어합니다. **전용 어댑터**를 쓰면 내장 Bluetooth는 Windows에서 그대로 작동합니다.

설정 마법사의 **이 어댑터 설정**이 이 작업을 대신합니다. 직접 하려면 다음과 같이 합니다.

1. **어댑터** 화면을 엽니다.
2. **WinUSB 드라이버로 교체**를 클릭하고 관리자 권한 요청을 확인합니다.
3. 이제 드라이버 줄에 **WinUSB**가 표시됩니다.

드라이버 줄에 **다시 꽂거나 Windows 다시 시작**이 표시되면 어댑터를 뽑았다가 다시 꽂으세요(내장 어댑터라면 Windows를 다시 시작하세요). 그 전까지는 `failed to initialize WinUSB (error 50)`으로 연결에 실패합니다.

{: .warning }
WinUSB가 할당되어 있는 동안에는 Windows의 Bluetooth에서 이 어댑터를 쓸 수 없습니다. 내장 어댑터를 BlueCaster에 맡기면 드라이버를 복원할 때까지 **PC에서 Windows Bluetooth를 전혀 쓸 수 없습니다**(마우스, 키보드, 다른 오디오 장치).

### 어댑터를 Windows에 돌려주기

**어댑터** 화면의 **원래 드라이버 복원**을 누르면 어댑터를 Windows Bluetooth에 돌려줍니다.

- Windows는 한 번에 Bluetooth 어댑터 하나만 사용합니다. 다른 어댑터가 켜져 있으면 장치 관리자에서 사용 안 함으로 설정하고 이 어댑터를 다시 꽂으세요.
- Windows에서 이 어댑터로 페어링했던 헤드폰은 다시 페어링하지 않아도 Windows에서 연결됩니다. BlueCaster가 새 키를 Windows에 넘겨줍니다.
- LE 장치(LE Audio)는 Windows에서 다시 페어링해야 합니다. 개발자 모드에서는 LE 키 넘겨주기도 시험해 볼 수 있습니다([고급](advanced#developer-debug)).

### 제거할 때

| 항목 | 하는 일 | 기본값 |
|:--|:--|:--|
| **원래 블루투스 드라이버 복원** | BlueCaster가 WinUSB를 할당한 모든 어댑터를 복원합니다 | 켜짐 |
| **사용자 데이터 삭제** | `%APPDATA%\BlueCaster`의 설정, 코덱, 페어링, 펌웨어를 삭제합니다 | 켜짐 |
| **VB-CABLE 제거** | VB-CABLE이 설치된 경우에 표시됩니다 | 꺼짐(다른 앱에서 쓸 수 있으므로) |
| **Hi-Fi Cable 제거** | Hi-Fi Cable이 설치된 경우에 표시됩니다 | 꺼짐(다른 앱에서 쓸 수 있으므로) |

- Zadig로 설정한 어댑터에는 **원래 블루투스 드라이버 복원**이 꺼진 상태로 표시됩니다. 켜면 Windows가 드라이버를 고릅니다.
- 업데이트와 자동 제거(`/S`)에서는 WinUSB와 사용자 데이터가 그대로 유지됩니다.

### Zadig 사용하기 {#zadig}

[Zadig](https://zadig.akeo.ie/)로 설치한 WinUSB 드라이버도 똑같이 작동합니다.

1. Zadig에서 **Options > List All Devices**를 선택합니다.
2. USB Bluetooth 어댑터를 선택합니다.
3. **WinUSB**를 선택하고 **Replace Driver**를 클릭합니다.

### 장치 관리자에서 직접 하기 {#device-manager}

BlueCaster 목록에 어댑터가 없거나 **어댑터** 화면의 버튼이 실패하면 장치 관리자(**시작**을 마우스 오른쪽 버튼으로 클릭)를 사용하세요. 두 작업 모두 관리자 권한이 필요합니다.

**WinUSB 드라이버로 교체**

1. **Bluetooth** 아래에서 어댑터를 찾습니다. **보기 > 연결별 장치**를 선택하면 내장 Bluetooth와 구별하기 쉽습니다.
2. 어댑터를 마우스 오른쪽 버튼으로 클릭 > **드라이버 업데이트** > **내 컴퓨터에서 드라이버 찾아보기** > **컴퓨터의 사용 가능한 드라이버 목록에서 직접 선택**
3. 장치 유형을 물으면 **범용 직렬 버스 장치**를 선택합니다.
4. **호환 가능한 하드웨어 표시**의 선택을 해제하고, 제조업체와 모델 모두 **WinUsb 장치**를 선택한 다음 **다음**을 누르고 확인합니다.
5. BlueCaster를 다시 시작하거나 **어댑터** 화면을 다시 엽니다.

**원래 드라이버로 복원**

1. **범용 직렬 버스 장치** 아래의 어댑터를 마우스 오른쪽 버튼으로 클릭 > **디바이스 제거**. Zadig로 설치한 드라이버라면 **이 장치의 드라이버를 제거하려고 했습니다**도 선택하세요.
2. 어댑터를 뽑았다가 다시 꽂습니다. Windows가 자체 드라이버를 설치합니다.
3. 어댑터에 노란색 표시가 붙으면(예: 코드 31) **드라이버 업데이트** > **내 컴퓨터에서 드라이버 찾아보기** > **컴퓨터의 사용 가능한 드라이버 목록에서 직접 선택** > **일반 Bluetooth 어댑터**를 선택합니다.

## 3단계: 헤드폰 찾기 {#headphones}

헤드폰을 페어링 모드로 전환한 다음 **오디오 장치** 화면에서 **장치 검색**을 누르세요. 검색은 30초 동안 진행됩니다. 설정 마법사에서는 장치가 연결될 때까지 검색이 계속됩니다.

### 주소 직접 입력

검색으로 헤드폰을 찾지 못하면 **직접 입력:**에 Bluetooth 주소를 입력하고 **사용**을 클릭하세요. `AA:BB:CC:DD:EE:FF`나 `AABBCCDDEEFF` 같은 일반적인 형식은 모두 쓸 수 있습니다.

Windows와 페어링한 헤드폰의 주소는 **설정 > Bluetooth 및 장치**에서 장치를 클릭한 다음 **속성**에서 확인할 수 있습니다.

### Windows 페어링 가져오기

Windows에서 이 어댑터로 페어링한 헤드폰은 그 페어링을 그대로 쓸 수 있습니다.

- 설정 마법사의 **Windows 페어링 가져오기**에 이런 장치가 나열됩니다. 가져온 장치는 페어링 모드 없이 연결됩니다.
- Windows가 관리자 권한을 요청합니다.
- **그래도 추가**를 누르면 이런 장치를 새 장치로 다시 페어링합니다.

새 헤드폰은 코덱이 **자동**, 소스가 시스템 오디오로 설정된 상태로 시작합니다. 그 밖의 내용은 [사용법](usage)을 참고하세요.

---

## 펌웨어 (Realtek 어댑터) {#firmware}

Realtek 기반 어댑터(예: TP-Link UB500)에는 Realtek의 펌웨어가 필요합니다. CSR 어댑터는 펌웨어가 필요 없습니다. 다른 칩은 [권장 어댑터](#adapters)를 참고하세요.

{: .note }
펌웨어가 없어도 Realtek 어댑터는 열리고 정상처럼 보이지만, 연결이나 스트리밍은 실패합니다. 어댑터는 전원이 꺼질 때까지 로드된 펌웨어를 유지하므로, 파일을 지워도 다시 시작하거나 다시 꽂기 전까지는 효과가 없습니다.

### 앱에서 (안내형 다운로드)

**어댑터** 화면과 설정 마법사에 펌웨어 상태가 표시됩니다.

| 상태 | 의미 |
|:--|:--|
| **펌웨어 정상** | 펌웨어 파일이 있습니다 |
| **Realtek 파일이 필요 없습니다** | 칩이 **Realtek 아님**으로 설정되어 있습니다 |
| **펌웨어를 찾을 수 없음** | 파일이 없습니다. 상태에 필요한 파일 이름이 표시됩니다 |

**펌웨어 다운로드**를 누르면 linux-firmware(kernel.org)에서 파일을 다운로드하고 검사한 다음 펌웨어 폴더에 저장합니다. 이 파일들은 BlueCaster에 포함되어 있지 않으며, 요청할 때만 다운로드됩니다.

### 수동 다운로드

1. **다운로드 페이지 열기**를 누르면 [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt)가 열립니다. 칩에 맞는 펌웨어 및 config `.bin` 파일(예: `rtl8761bu_fw.bin`과 `rtl8761bu_config.bin`)을 다운로드합니다.
2. **펌웨어 폴더 열기**를 누르면 `%APPDATA%\BlueCaster\firmware`가 열립니다. 두 파일을 그 폴더에 넣습니다.

{: .note }
이 Realtek 독점 파일은 linux-firmware 프로젝트에서 배포합니다. 재배포 조건은 [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE)를 참고하세요.

### Realtek Windows 드라이버가 있는 RTL8761B

Realtek Windows 드라이버가 설치되어 있으면 RTL8761B 어댑터(예: TP-Link UB500)는 다운로드할 필요가 없습니다. BlueCaster가 드라이버의 펌웨어를 사용합니다.

펌웨어 폴더의 파일을 대신 불러오려면 어댑터의 펌웨어 영역에서 **사용자 지정 펌웨어 사용**을 선택하세요. **드라이버 펌웨어 사용**을 선택하면 다시 돌아갑니다.

### 다른 제조사

다른 제조사의 어댑터에는 펌웨어를 어디서 가져오는지 태그로 표시됩니다.

| 태그 | 제조사 | 참고 |
|:--|:--|:--|
| **MediaTek 드라이버에서** | MediaTek | 제조사의 Windows 드라이버를 제거하지 마세요 |
| **Qualcomm 드라이버에서** | Qualcomm | 제조사의 Windows 드라이버를 제거하지 마세요 |
| **Wi-Fi 드라이버에서** | Marvell | Wi-Fi를 켜 두세요 |
| **펌웨어 폴더에서** | Intel | [Intel 자세히](#intel-details) 참고 |
| **선택 사항** | Broadcom | [Broadcom 자세히](#broadcom-details) 참고 |
| **필요 없음** | CSR, Barrot, Actions, Realtek RTL8761C | |

펌웨어를 로드한 뒤에는 태그가 **로드됨** 또는 **로드 안 됨**으로 바뀝니다.

### Bluetooth 칩 설정

**어댑터** 화면의 **Bluetooth 칩** 목록에서 BlueCaster가 Realtek 펌웨어를 업로드할지 정합니다.

| 선택 | 의미 |
|:-----|:-----|
| **자동** (기본값) | 알려진 Realtek 어댑터에는 해당 칩을 선택합니다. 그 밖의 어댑터에는 Realtek 펌웨어를 업로드하지 않습니다 |
| **Realtek 아님** | Realtek 펌웨어를 업로드하지 않습니다 |
| **RTL8761BU**, **RTL8822CU**, ... | 자동이 인식하지 못하는 Realtek 어댑터(OEM 제품 등)에 사용합니다 |
| **Custom** | 칩 자체 파일 대신 펌웨어 폴더의 `custom_fw.bin`과 `custom_config.bin`을 업로드합니다. 자동으로 인식되는 Realtek 어댑터에서만 사용할 수 있습니다 |

{: .warning }
Realtek이 아닌 어댑터에는 Realtek 칩이나 **Custom**을 선택하지 마세요. 어댑터가 시작되지 않을 수 있습니다.

---

## 권장 어댑터 {#adapters}

LDAC 같은 고비트레이트 코덱에는 USB Bluetooth 5.0 이상 어댑터가 가장 좋습니다. 사용자가 시험한 어댑터와 헤드폰은 [검증된 하드웨어](hardware)에 있습니다.

| 칩셋 | 제품 예 | 펌웨어 | 참고 |
|:-----|:--------|:-------|:-----|
| Realtek | TP-Link UB500, RTL8761BU | Realtek 드라이버에서 읽거나 [다운로드](#firmware) | 가장 많이 테스트됨 |
| Realtek | RTL8852BD(`0BDA:B853`), RTL8852BT, RTL8922A | Realtek의 Windows 드라이버에서 읽거나, 로그에 표시된 파일 | 아직 실제 하드웨어에서 테스트하지 않음 |
| Realtek | RTL8761C 동글(ASUS USB-BT540, USB-BT600, Edimax `7392:F611`) | 필요 없음 | 바로 작동 |
| Realtek | RTL8922D | – | 미지원([지원 추가 돕기](chip-support)) |
| CSR | CSR8510 동글 | 필요 없음 | 바로 작동 |
| Barrot | Bluetooth 5.3 / 5.4 / 6.0 동글(`33FA:0001`, `33FA:0010`, `33FA:0012`) | 필요 없음 | 지금까지 사용자 보고 2건 |
| Barrot | Bluetooth 6.0 동글(`33FA:0013`, `33FA:0014`) | 필요 없음 | 아직 실제 하드웨어에서 테스트하지 않음 |
| Marvell | Microsoft Surface Pro / Surface Book(88W8897) | Wi-Fi 드라이버에서 읽음: Wi-Fi를 켜 두세요 | 아직 실제 하드웨어에서 테스트하지 않음 |
| Actions | ATS2851 동글(`10D7:B012`) | 필요 없음 | 아직 실제 하드웨어에서 테스트하지 않음 |
| Broadcom | ASUS BT400(BCM20702), 그 밖의 BCM20702 / BCM20703 / BCM43142 | 선택 사항인 패치([자세히](#broadcom-details)) | 패치 없이도 작동 |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc`([자세히](#intel-details)) | Intel 드라이버에서 파일을 읽는 기능은 아직 실제 하드웨어에서 테스트하지 않음 |
| MediaTek | MT7925, MT7927, MT7922, MT7921, MT7902(AMD RZ717, RZ738, RZ616, RZ608) | MediaTek 드라이버의 `BT_RAM_CODE_MT*_hdr.bin`, 또는 linux-firmware `mediatek/` | MT7927은 아직 실제 하드웨어에서 테스트하지 않음 |
| MediaTek | MT7663 | MediaTek 드라이버의 패치 파일, 또는 로그에 표시된 파일 | 아직 실제 하드웨어에서 테스트하지 않음 |
| Qualcomm | QCA61x4, QCA9377, WCN6855(FastConnect 6900), WCN785x(FastConnect 7800) | Qualcomm 드라이버에서 읽거나, linux-firmware `qca/` | 아직 실제 하드웨어에서 테스트하지 않음 |
| Qualcomm Atheros | AR3012 등 AR30xx(구형 노트북) | Qualcomm Atheros 드라이버에서 읽거나, 로그에 표시된 파일 | 아직 실제 하드웨어에서 테스트하지 않음 |
| MediaTek, Qualcomm | MT7935, MT7630, MT7650, QCA6290 | – | 미지원([지원 추가 돕기](chip-support)) |

linux-firmware에서 가져온 파일이나 로그에 표시된 파일은 펌웨어 폴더에 넣으세요.

### 여러 어댑터 중에서 고르기

BlueCaster는 WinUSB가 설치된 어댑터 중 처음 찾은 어댑터를 사용합니다. 다른 어댑터를 쓰려면 **어댑터** 화면에서 그 어댑터 카드의 **이 어댑터 사용**을 누르세요.

### Broadcom 자세히 {#broadcom-details}

- Broadcom의 Windows 드라이버가 설치되어 있으면 BlueCaster가 그 드라이버의 패치를 업로드합니다. 펌웨어 폴더에 PatchRAM `.hcd`가 있으면 이 파일이 우선합니다.
- 패치 적용에 실패하면 BlueCaster가 어댑터를 다시 꽂으라고 안내하고, 그 뒤로는 패치를 건너뜁니다.
- 드라이버의 패치는 아직 실제 하드웨어에서 테스트하지 않았습니다.

### Intel 자세히 {#intel-details}

- 콜드 부팅 뒤에는 로그에 표시된 `ibt-*.sfi`와 `ibt-*.ddc` 파일이 필요합니다.
- Intel의 Windows 드라이버가 설치되어 있으면 BlueCaster가 드라이버에서 이 파일을 읽습니다. 설치되어 있지 않으면 linux-firmware `intel/`의 파일을 펌웨어 폴더에 넣으세요.
- 7260 / 3160 / 7265 / 3165 / 3168은 파일이 필요 없습니다.
