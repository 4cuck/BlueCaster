---
title: 아키텍처
layout: default
parent: 홈
nav_order: 4
---

# 아키텍처
{: .no_toc }

## 목차
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## 개요

BlueCaster는 커널 드라이버 없이 Windows에서 고음질 Bluetooth 코덱을 쓸 수 있게 해 줍니다.

- **코덱**: LHDC V5, LDAC, aptX Adaptive, aptX HD, aptX Low Latency, aptX, Opus, AAC, SBC XQ, SBC, 그리고 LE Audio를 통한 LC3(실험적).
- **Windows 자체 Bluetooth 스택**: A2DP에서 SBC, 기본 aptX, AAC(Windows 11만)만 지원합니다. 나머지는 BlueCaster가 추가합니다.
- **전송 계층**: **BTstack + WinUSB**. 모든 것이 사용자 모드에서 실행되므로 드라이버 서명이 필요 없습니다.
- **언어**: BlueCaster 2.0은 Rust로 작성되었습니다.
  - 대체할 수 없는 C 라이브러리(BTstack과 코덱 인코더)는 소스에서 컴파일해 작은 FFI 크레이트로 호출합니다.
  - SBC 인코더를 포함한 나머지는 모두 Rust입니다.

## 프로세스

BlueCaster는 최대 세 개의 프로그램으로 실행됩니다.

| 프로그램 | 실행 시점 | 역할 |
|:---------|:----------|:-----|
| `bluecaster-core.exe` | BlueCaster가 실행 중인 동안 (창, 시작 메뉴 또는 **Windows 시작 시 실행**으로 시작) | Bluetooth, 오디오 캡처와 인코딩, 프로필과 설정, 트레이 아이콘과 그 메뉴, IPC 서버. `--cli`를 지정하면 같은 코어를 콘솔에서 실행 |
| `bluecaster.exe` | 창이 열려 있는 동안만 (마지막 창을 닫고 3분 후 종료) | 기본 창과 트레이 플라이아웃 (Rust, GPUI). 자체 상태를 갖지 않음 |
| `bluecaster-driver.exe` | 드라이버 변경이나 키 가져오기 때 잠깐, 관리자 권한(UAC)으로 | 어댑터에 WinUSB를 할당하거나, 이전 드라이버를 복원하거나, Windows의 Bluetooth가 어댑터용으로 저장한 링크 키를 읽고(`windows-keys`) 종료 |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TB
    ui["bluecaster.exe:<br>창과 트레이 플라이아웃<br>(GPUI)"]
    src["Windows 오디오:<br>시스템 루프백 / 가상 장치 /<br>한 응용 프로그램"]
    subgraph core["bluecaster-core.exe"]
        ctl["트레이 메뉴 / IPC 서버 /<br>CLI (--cli)"] --> svc["코어 서비스:<br>연결 상태 머신, 코덱 선택,<br>프로필, 다시 연결"]
        svc --> cap["WASAPI 캡처"]
        cap -- PCM --> enc["인코더 파이프라인:<br>LDAC / aptX 계열 / LHDC V5 /<br>Opus / AAC / SBC"]
        enc --> bt["BTstack:<br>HCI / L2CAP / AVDTP /<br>A2DP / AVRCP"]
    end
    ui <-->|"사용자별 named pipe"| ctl
    src --> cap
    bt -->|"WinUSB (nusb)"| usb["USB Bluetooth 어댑터<br>(WinUSB 드라이버)"]
    usb -. Bluetooth .-> hp["헤드폰 / 스피커"]
    usb -.-|SetupAPI| drv["bluecaster-driver.exe (관리자 권한):<br>WinUSB 할당 / 복원,<br>Windows 링크 키 읽기"]
```

- **코어는 Windows 서비스가 아닙니다.**
  - WASAPI 루프백은 로그인한 사용자 세션의 오디오를 캡처하므로, 코어는 그 사용자의 일반 프로세스로 실행됩니다.
  - 세션별 뮤텍스로 인스턴스를 하나만 허용합니다. 코어를 다시 시작하면 창이 열립니다.
- **트레이는 코어에 속합니다.**
  - 트레이 아이콘의 오른쪽 클릭 메뉴(열기, 처음 10개 장치, 연결 끊기, 종료)는 창을 띄우지 않고 바로 열립니다.
  - 왼쪽 클릭하면 설정에 따라 플라이아웃이나 기본 창이 열립니다.
- **창은 상태만 표시합니다.**
  - 창은 코어 상태의 스냅샷을 받은 뒤 변경 사항을 하나씩 받습니다.
  - 창을 닫거나 창이 비정상 종료되어도 오디오는 멈추지 않습니다.
  - 창을 닫으면 숨겨질 뿐이므로, 트레이에서 다시 열면 바로 표시됩니다.
- **명령줄도 같은 코어를 사용합니다.** `bluecaster-core.exe --cli`는 트레이와 IPC 없이 코어를 실행합니다. 에뮬레이터 테스트도 이 모드를 씁니다.

## 전송 계층: BTstack + WinUSB

BlueCaster는 Windows Bluetooth 스택을 전혀 거치지 않고 USB Bluetooth 어댑터와 직접 통신합니다.

- **WinUSB**: Microsoft가 서명한 범용 USB 드라이버입니다.
- **BTstack**: 소스 공개 Bluetooth 스택(비상업적 라이선스)입니다. BTstack이 HCI, L2CAP, AVDTP, A2DP를 사용자 모드에서 구현합니다.

**장점**:
- 드라이버 서명 비용 없음
- 테스트 서명 모드 불필요
- 보안 부팅 비활성화 불필요
- 모든 코드가 사용자 모드에서 실행됨 (디버깅이 쉬움)

**단점**:
- 전용 USB Bluetooth 어댑터 필요 (Windows 내장 Bluetooth와 별도)
- WinUSB가 점유하는 동안 Windows 자체 Bluetooth에서 어댑터를 사용할 수 없음
- 장치는 USB 어댑터로 검색(GAP inquiry)해 찾거나 주소를 직접 입력함

**작동 방식**:
1. 앱(**어댑터 > WinUSB 드라이버로 교체**, [드라이버 할당](#driver-assignment) 참고) 또는 Zadig로 USB Bluetooth 어댑터에 WinUSB를 할당
2. `hci-transport` 크레이트가 `nusb`로 WinUSB를 통해 어댑터를 열고, BTstack의 HCI 전송으로 연결
3. BTstack이 HCI 명령을 보내 Bluetooth 컨트롤러를 초기화
4. Realtek, Intel, Broadcom 어댑터는 필요하면 BlueCaster가 펌웨어를 업로드
5. BTstack이 ACL 연결을 설정하고 L2CAP 채널(PSM 0x0019)을 엶
6. AVDTP 시그널링으로 원격 SEP를 검색하고 코덱을 협상
7. 인코딩된 오디오를 L2CAP를 통해 AVDTP 미디어 패킷으로 전송

```mermaid
sequenceDiagram
    participant App as BlueCaster (BTstack)
    participant Ad as USB 어댑터
    participant Sink as 헤드폰
    App->>Ad: WinUSB로 열기, HCI reset / 초기화
    opt Realtek, Intel, Broadcom
        App->>Ad: 펌웨어 업로드
    end
    App->>Sink: ACL 연결
    Note over App,Sink: 첫 연결 시 SSP Just Works<br>(링크 키 저장)
    App->>Sink: L2CAP 채널, PSM 0x0019<br>(AVDTP 시그널링)
    App->>Sink: AVDTP DISCOVER / GET_CAPABILITIES
    Sink-->>App: 스트림 엔드포인트와 코덱
    App->>Sink: SET_CONFIGURATION<br>(선택한 코덱), OPEN, START
    loop 스트리밍 중
        App->>Sink: L2CAP를 통한 AVDTP 미디어 패킷
    end
```

### USB 복구 절차

USB 전송 계층에는 v1에서 실제 어댑터 때문에 필요했던 복구 절차가 그대로 남아 있습니다. 그래서 다음 세션은 유휴 상태의 컨트롤러로 시작합니다.

- 어댑터를 열 때 이벤트 파이프와 ACL 파이프를 재설정
- 실패한 이벤트 읽기를 재시도
- HCI 명령에 시간 제한을 둠
- 어댑터를 닫을 때 HCI Reset을 보냄(아직 부트로더 상태인 컨트롤러는 제외)

## 크레이트 구조

코드는 Cargo 워크스페이스 하나(저장소 루트의 `Cargo.toml`)로, 다섯 계층으로 나뉩니다.

- 각 계층은 그 아래 계층에만 의존합니다.
- **라이브러리**: `app/src/crates/`.
- **프로그램**: `app/src/core`, `app/src/ui`, `app/src/driver`.
- 외부에서 가져온 `aptx-adaptive` 크레이트는 `codec`의 경로 종속성이며 워크스페이스에는 포함되지 않습니다.
- `unsafe` 코드는 `*-sys` 크레이트와 `win-sys`에만 허용됩니다. 그 밖의 모든 크레이트에는 `#![forbid(unsafe_code)]`가 지정되어 있습니다.

| 계층 | 크레이트 | 역할 |
|:-----|:---------|:-----|
| 1. FFI | `btstack-sys` | `cc`(MSVC)로 BTstack 빌드, 직접 작성한 FFI 선언과 안전한 래퍼, `btstack_config.h`. BTstack은 자체 run loop 스레드에서만 호출할 수 있으며, `!Send`인 `Stack` 토큰이 이를 강제함 |
| 1. FFI | `ldac-sys`, `openaptx-sys`, `fdkaac-sys`, `lhdcv5-sys`, `opus-sys`, `lc3-sys` | C 인코더를 빌드하여 제공. 라이브러리마다 크레이트 하나씩이므로 각 라이선스가 분리됨 |
| 1. FFI | `win-sys` | Rust 라이브러리가 없는 Win32 API: MMCSS, 기본 오디오 장치(IPolicyConfig), WLAN API(AFH), 전원 알림, Run 키, 미디어 키, 파이프의 DACL, 권한 상승, WinUSB 드라이버 할당(SetupAPI), 그리고 Windows 자체 Bluetooth(무선 장치, 페어링된 장치, 링크 키) |
| 2. 부품 | `hci-transport` | `nusb`를 사용한 USB를 통한 HCI("H2"), 가상 컨트롤러(`tools/emu`)로의 TCP를 통한 H4 |
| 2. 부품 | `aptx-adaptive` | Rust로 작성된 aptX Adaptive 인코더 (AKS-Logic/aptx-adaptive-linux에서 가져옴, MIT) |
| 2. 부품 | `codec` | `Encoder` 트레이트, SBC 인코더(Bluedroid 인코더의 Rust 포팅), C 인코더의 안전한 래퍼, Codec Information 구문 분석과 코덱 선택 |
| 2. 부품 | `audio-capture` | WASAPI 캡처(`wasapi` 크레이트): 시스템 루프백, 가상 장치, 한 응용 프로그램(프로세스 루프백), 장치 및 앱 목록, 테스트 톤, 앱별 볼륨(볼륨 믹서) |
| 2. 부품 | `pcm-link` | 두 프로세스 사이의 PCM: 공유 메모리의 lock-free 링 버퍼와 깨우기 이벤트 |
| 2. 부품 | `voice-link` | 헤드셋 마이크의 오디오(개발자 모드): 선택한 출력 장치로 모노 PCM 재생(WASAPI), 업링크용 캡처 다운믹스, SCO 페이로드로 전송하는 음성 코덱 CVSD / mSBC / LC3-SWB |
| 2. 부품 | `le-audio` | LE Audio: BTstack이나 Windows에 의존하지 않는 로직(할당 번호, LTV, PACS / ASCS PDU, 프리셋, CSIP / VCP / MCP / CCP 모델) |
| 3. 엔진 | `session-host` | 세션에 묶인 작업(장치 목록, 캡처, 재생)을 하나의 파사드 `SessionHost` 뒤에서 실행. 코어 프로세스 안에서 실행하거나, named pipe를 통해 세션 에이전트(`--session-agent`)에서 실행 |
| 3. 엔진 | `bt-host` | BTstack을 전용 스레드에서 실행하고, 명령과 타입이 지정된 이벤트로 구동: GAP, A2DP Source, AVRCP, SDP, 패스스루용 RFCOMM 채널(`rfcomm.*`), 링크 키, 장치의 SDP 서비스, AFH, 펌웨어 로딩과 칩 로더(`bringup`), 칩 프로브와 칩 스크립트, HCI 캡처(`.pklg`), LE Audio(`le/`) |
| 3. 엔진 | `pipeline` | PCM 링 버퍼, 형식 변환, 다운믹스, 인코딩, 미디어 페이로드, 전송 속도 조절, ABR |
| 4. 코어 | `bluecaster-core` (디렉터리 `core`) | 상태 머신, 다시 연결, 절전 / 복귀, 프로필, 설정과 v1 마이그레이션, 볼륨 동기화, 출력 음소거, 업데이트 확인, Realtek 펌웨어 다운로드, 수신기 테스트 클라이언트, 통계, 제조사 프로토콜(`vendor/`) |
| 4. 코어 | `ipc` | 코어와 창이 공유하는 프로토콜 타입(serde, `ts-rs`로 TypeScript 타입 생성)과 파이프 프레이밍 |
| 4. 코어 | `ui-model` | 창 없이 동작하는 창의 로직: 창이 보는 코어 상태, 번역, 서식, 각 화면의 규칙. 모두 일반 `cargo test`로 테스트됨 |
| 4. 코어 | `ui-host` | 창 프로세스의 UI 외 작업: 코어 연결, 앱 내 업데이트(`minisign-verify`로 서명 확인), 서비스 추가 기능, 단일 인스턴스 처리, 로그 |
| 5. 프로그램 | `bluecaster-core-exe` (`app/src/core`) | `bluecaster-core.exe`: 코어, 트레이(`tao` 이벤트 루프 위의 `tray-icon`), IPC 서버, `--cli` |
| 5. 프로그램 | `bluecaster-ui` (`app/src/ui`) | `bluecaster.exe`: GPUI(`gpui-kit`)로 만든 화면, 컨트롤, 테마와 트레이 플라이아웃 창 |
| 5. 프로그램 | `bluecaster-driver` (`app/src/driver`) | `bluecaster-driver.exe`: 관리자 권한으로 실행되는 도우미 |

## 오디오 경로와 스레드

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    out["시스템 오디오 출력<br>(루프백 / 가상 장치 / 한 응용 프로그램)"]
    out --> cap["capture 스레드:<br>WASAPI, 이벤트 기반 (보통 float32, 44.1–96 kHz)"]
    cap -->|"lock-free 링 (PCM)"| enc["encode 스레드:<br>변환, 다운믹스, 인코더, 미디어 페이로드 + RTP 헤더, ABR"]
    enc -->|"lock-free 링 (패킷)"| stack["bt-runloop 스레드: BTstack → AVDTP → L2CAP → HCI"]
    stack --> usb["hci-transport → WinUSB → USB Bluetooth 어댑터 → 무선"]
    usb -.-> hp["헤드폰 / 스피커"]
```

| 스레드 | 우선순위 | 작업 |
|:-------|:---------|:-----|
| capture | MMCSS "Audio" | WASAPI를 읽음. 소리가 없는 구간은 무음으로 채움 |
| encode | MMCSS "Pro Audio" | PCM을 인코더 입력 형식으로 변환하고, 인코더 블록 단위로 인코딩하고(남은 부분은 다음 회차로), 프레임을 미디어 페이로드로 묶음. 패킷이 고르게 나가도록 약 10 ms 단위로 처리 |
| bt-runloop | -- | BTstack의 run loop. L2CAP가 보낼 수 있을 때마다 대기 중인 패킷을 전송. 패킷을 넣을 때마다 전송 대기열(64패킷)에서 100 ms(어댑터가 패킷을 버리지 않으면 350 ms) 넘게 기다린 패킷을 오래된 것부터 버림. 미디어 채널의 패킷만 flushable이며, 어댑터는 100 ms 안에 전달하지 못한 패킷을 버림 |
| USB | -- | WinUSB 전송: IN 파이프(이벤트, ACL 데이터)마다 읽기 세 개를 동시에 진행. 쓰기는 명령용 하나, ACL 데이터용 하나(최대 8개 전송을 동시에 진행) |
| core | Normal | 상태 머신, IPC(tokio. 연결별 RFCOMM 패스스루 대기열 포함), 설정, 통계(4 Hz), 업데이트 확인 |

- **할당 없음, 잠금 없음**: 스트림이 시작된 뒤에는 오디오 경로에서 메모리 할당도, 잠금도 일어나지 않습니다.
- **통계**: 원자적 카운터이며, 코어가 1초에 네 번 읽습니다.
- **BTstack 접근**: BTstack은 스레드 안전하지 않습니다. 그래서 다른 스레드는 명령을 보내기만 하고, 명령은 bt-runloop 스레드에서 실행됩니다.

## 코어와 IPC

창은 사용자별 named pipe `\\.\pipe\bluecaster-<user SID>`로 코어와 통신합니다. 이 파이프의 DACL은 해당 사용자만 허용합니다. 메시지는 앞에 길이가 붙은 JSON 프레임입니다.

### 연결 순서

1. 창이 `hello { protocol, client }`를 보냅니다.
   - 프로토콜 버전이 다른 코어는 `reject`로 응답합니다. 그러면 창에 두 프로그램의 버전이 다르다고 표시됩니다.
   - 버전이 같으면 코어는 `welcome { protocol, server, features }`로 응답합니다. `features`는 프로토콜에 추가된 기능(`rfcomm`)을 나타냅니다.
2. 코어가 `snapshot`을 보냅니다. 전체 상태(어댑터, 장치, 스트림, 프로필, 설정, 업데이트)와 리비전 번호가 담겨 있습니다.
3. 그 뒤로 코어는 변경 사항을 `event`로 보냅니다. 리비전이 빠지면 창은 새 스냅샷을 가져옵니다.
4. 작업은 `request { id, method, params }`로 요청하고 `response { id, result | error }`로 응답받습니다. 메서드 그룹은 `state.*`, `stream.*`, `device.*`, `profile.*`, `settings.*`, `adapter.*`, `audio.*`, `diag.*`, `receiver.*`, `rfcomm.*`, `app.*`입니다.

### 오류, 구독, 다른 클라이언트

- **다른 프로그램**도 같은 파이프를 사용합니다. [연동 (IPC)](integration)을 참고하세요.
- **이전 파이프 이름**: 3.0.0 이전 버전의 파이프 이름은 `\\.\pipe\a2dpwb-<user SID>`였습니다. 코어는 3.0.0 이후 최소 6개월 동안 이 이름으로도 연결을 받습니다.
- **오류**는 텍스트가 아니라 매개변수가 붙은 코드(예: `adapter.driver_missing`)입니다. 창이 코드를 번역하고, 메시지 옆에 해결 방법을 보여 줍니다.
- **자주 갱신되는 데이터**(연결 품질, 로그)는 화면이 구독하는 동안에만 보냅니다.

### 연결 상태 머신

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting: 시작
    Connecting --> Streaming: 스트림 시작됨
    Connecting --> Idle: 중지됨
    Connecting --> Error: 초기화 / 연결 /<br>코덱 실패
    Streaming --> Reconnecting: 연결 끊김
    Reconnecting --> Streaming: 다시 연결됨
    Reconnecting --> Error: 다시 연결 실패
    Streaming --> Idle: 중지
    Error --> Connecting: 다시 시작
```

| 상황 | 시도 횟수 |
|:-----|:----------|
| 연결 실패 | 최대 3회 |
| 연결 끊김 | 최대 3회 |
| 스택을 다시 시작한 뒤의 연결 끊김(절전 후, 또는 어댑터가 작동을 멈춘 뒤) | 최대 10회 |

PC가 절전 모드로 전환되면 코어는 끊어진 연결을 실패로 세지 않고 BTstack을 중지합니다. PC가 깨어나면 코어가 다시 연결합니다.

## 드라이버 할당 {#driver-assignment}

Windows 8 이상에는 Microsoft가 서명한 WinUSB 드라이버(`winusb.inf`)가 포함되어 있습니다. `bluecaster-driver.exe`는 장치 관리자의 "드라이버 업데이트 > 직접 선택 > WinUsb Device"와 같은 작업을 SetupAPI로 합니다.

1. 장치 인스턴스 ID로 어댑터를 엽니다.
2. WinUSB가 장치 인터페이스를 등록하도록 어댑터의 `Device Parameters`에 `DeviceInterfaceGUIDs` 값을 기록합니다.
3. `%SystemRoot%\INF\winusb.inf`의 "WinUsb Device" 모델을 선택하고 `DiInstallDevice`로 설치합니다.
   - 기본 제공 드라이버는 서명되어 있으므로 인증서를 설치하지 않습니다.
   - 반면 Zadig / libwdi는 생성한 INF에 자체 제작 인증서로 서명합니다.
4. **복원**: 장치를 제거하고(`DiUninstallDevice`) 다시 열거합니다.
   - 그러면 Windows가 다시 가장 순위가 높은 드라이버(보통 `BthUSB` 또는 제조사 드라이버)를 선택합니다.
   - 어댑터가 이전에 쓰던 드라이버는 설정 폴더(`driver\`)에 기록해 두고, 복원 후 결과와 비교합니다.
   - `restore --records <folder>`는 기록된 모든 어댑터를 관리자 권한 실행 한 번으로 복원합니다. 제거 프로그램은 사용자에게 확인한 뒤 이 기능을 씁니다.

**권한 상승**:
- 코어는 관리자 권한으로 실행되지 않습니다.
- 할당이나 복원이 필요하면 코어가 UAC 프롬프트로 도우미를 시작하고(`ShellExecuteEx` "runas") 도우미의 JSON 결과를 읽습니다.
- 어댑터와 드라이버 목록을 가져오는 데는 권한 상승이 필요 없습니다.

```mermaid
sequenceDiagram
    participant Core as bluecaster-core
    participant Drv as bluecaster-driver (관리자 권한)
    participant Win as Windows (SetupAPI)
    Core->>Drv: UAC 프롬프트로 시작
    alt 할당
        Drv->>Win: Device Parameters에<br>DeviceInterfaceGUIDs 기록
        Drv->>Win: winusb.inf (WinUsb Device) 설치
    else 복원
        Drv->>Win: 장치를 제거하고 다시 열거
        Win->>Win: 가장 알맞은 드라이버를 다시 선택
    end
    Drv-->>Core: 결과 (JSON)
```

## 주요 모듈

### 코덱 선택 (`codec::caps`)

`codec::caps`는 원격 장치가 제공하는 내용을 읽고, 어떤 코덱, 샘플링 속도, 음질로 스트리밍할지 정합니다.

- **원격 장치의 기능**: 표준 SBC·AAC 요소와 벤더 코덱을 해석합니다.
  - aptX LL은 두 벤더 ID 모두로 인식합니다.
  - aptX Adaptive는 R1·R2 싱크에서 인식하며, 48 kHz 스테레오에서만 사용할 수 있습니다.
- **코덱 고르기**: 자동은 원격 장치가 제공하는 코덱 중 음질이 가장 높은 코덱을 고릅니다.
  - 요청한 코덱을 원격 장치가 제공하지 않으면 자동이 고를 코덱으로 대체합니다. 프로필은 항상 이렇게 대체합니다(issue #86 이후). 명령줄은 `--fallback`을 지정했을 때만 대체하고, 그렇지 않으면 오류를 알립니다.
  - 원격 장치가 제공하지 않는데 카드에서 선택한 코덱(프로필의 `codec_forced`)은 대체 없이 그대로 요청합니다(`RemoteCaps::forcing`).
  - 원격 장치가 알리는 것보다 많은 옵션을 카드에서 제공하는 코덱(`unlisted_options`)은 `RemoteCaps::unlisted`로 구성합니다.
- **자동 선택 설정**(`auto_codec`, **코덱 > 지원하는 코덱 중 음질이 가장 높은 코덱 자동 선택**): 이 설정이 켜져 있으면 모든 A2DP 프로필을 자동과 자동의 기본 설정으로 스트리밍합니다.
  - schema 5부터 모든 장치에 공통인 설정 하나입니다.
  - 장치에 선택한 코덱은 설정을 끌 때를 위해 프로필에 그대로 남습니다.
- **코덱 순서**: 사용자가 장치의 카드를 끌어서 정한 순서를 따릅니다(프로필의 `codec_order`, `codec::AutoOrder`. 비어 있으면 음질이 높은 순).
  - 이 순서는 자동의 선택과 선택한 코덱의 대체 모두에 적용됩니다. 자동 선택이 켜져 있어도 마찬가지입니다.
  - FastStream, Opus 05, SSC는 자동의 선택이나 대체 대상이 되지 않습니다.
- **aptX 계열의 샘플링 속도**: 원격 장치가 알리는 속도 중 44.1 또는 48 kHz. 캡처는 WASAPI가 리샘플링합니다.
  - aptX Adaptive는 48 kHz를 씁니다. 96 kHz를 선택했고, 음질이 높음이며, 싱크가 96 kHz를 알리는 R2 싱크이면 96 kHz를 씁니다.
- **샘플링 속도가 자동일 때**(자동 선택에서도): 48 kHz를 요청합니다. 싱크가 48 kHz를 알리지 않으면 각 코덱의 선택 로직이 싱크가 알리는 속도 중 가장 알맞은 것을 고릅니다(issue #86: 알리는 속도 중 가장 높은 것도, Windows 믹스 속도도 아님).
- **음질**: 프로필의 음질을 코덱이 제공하는 단계에 맞춥니다(`Quality::for_codec`, issue #86).

  | 코덱 | 음질 |
  |:-----|:-----|
  | LDAC | 높음 / 중간(`sq`) / 낮음(`mq`) |
  | LHDC V5 | 높음 / 중상(`mhq`) / 중간(`sq`) / 낮음(`mq`) |
  | aptX Adaptive | 높음 / 저지연 |
  | 그 밖의 모든 코덱 | 높음(장치가 받는 가장 높은 비트레이트) |

  코덱에 더 이상 없는 음질(aptX Adaptive의 표준 / 모바일, AAC의 낮은 단계)은 높음으로 실행합니다.
- **기록한 기능**: 장치가 제공한 코덱마다 장치가 알리는 내용을 기록합니다(`KnownCodecs.caps`: 샘플링 속도, 비트 심도, 최대 비트레이트. `RemoteCaps::listed_*`). 그러면 코덱 설정에서 그 값만 보여 줍니다. SBC의 비트풀 범위는 전부터 기록하고 있었습니다.

<details markdown="1">
<summary>2.0.2 베타에서 업그레이드</summary>

2.0.2 베타에는 모든 장치에 공통인 코덱 순서 하나(settings.json의 `auto_order`)가 있었습니다. 이 설정은 지금은 무시됩니다.

</details>

### Bluetooth 호스트 (`bt-host`)

**역할**:

- **스택**
  - USB(또는 TCP) HCI 전송으로 BTstack을 전용 스레드에서 실행
  - 스트림 엔드포인트 등록: 벤더 코덱(LDAC, aptX HD, aptX, aptX LL, LHDC V5, FastStream, Opus, Opus 05, aptX Adaptive, SSC), SBC(SBC XQ도 사용), AAC 등 모두 12개 (BTstack의 `MAX_NR_AVDTP_STREAM_ENDPOINTS`)
  - SDP 레코드 등록: A2DP Source, AVRCP Controller, AVRCP Target, 그리고 해당 설정이 켜져 있으면 배터리 잔량 전용 HFP Audio Gateway
- **연결**
  - SSP 페어링 관리 (Just Works, General Bonding, 링크 키 저장)
  - 연결 시간 초과 후 반쯤 열린 연결을 정리해 재시도가 되도록 함
  - 실패한 연결을 재시도하고(최대 3회) 원인을 구분: 응답 없음, 데이터 없는 연결, 원격 장치가 연결 종료, 인증
  - 장치가 더 이상 모르는 링크 키는 삭제하고 다시 페어링
  - 장치 검색을 위한 GAP inquiry
- **오디오 제어와 연결 품질**
  - AVRCP 절대 볼륨과 헤드폰 버튼
  - AFH 호스트 채널 분류 및 연결 품질 화면용 RSSI / AFH 읽기
- **펌웨어 로딩**
  - Realtek과 Broadcom은 BTstack의 칩셋 드라이버로 처리
  - Intel(레거시 및 TLV 부트로더)은 공통 칩 로더 인터페이스(`bringup`) 위의 Rust 코드로 처리
  - 어댑터가 시작되는 동안 어댑터 화면에 진행 상황이 표시됨
- **개발자 모드**
  - 칩 프로브: 어댑터가 표준 읽기 명령에 어떻게 응답하는지 `logs\probe\`에 JSON 보고서로 남김
  - 칩 스크립트: 텍스트로 작성한 요청을 WinUSB 어댑터에서 실행
  - 연결된 장치가 알리는 SDP 서비스
- **HCI 캡처**(`.pklg`). 연결 도중에 캡처를 시작하면 연결 설정 과정도 포함

**사용하는 주요 BTstack API**:
- `a2dp_source_create_stream_endpoint()` — 코덱 엔드포인트 등록
- `a2dp_source_establish_stream()` — A2DP 싱크에 연결
- `a2dp_source_set_config_other()` — 벤더별 코덱 구성
- `a2dp_source_stream_send_media_payload_rtp()` — 인코딩된 오디오를 RTP 헤더와 함께 전송 (LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus)
- `a2dp_source_stream_send_media_packet()` — RTP 헤더 없이 원시 미디어 패킷 전송 (aptX, aptX LL, FastStream), 또는 BlueCaster 자체 RTP 헤더와 함께 전송 (aptX Adaptive)

### 오디오 캡처 (`audio-capture`)

Windows Audio Session API로 오디오를 실시간 캡처합니다.

- **소스**: 기본 출력 장치의 시스템 루프백, 선택한 (가상) 장치의 루프백, 또는 한 응용 프로그램과 그 하위 프로세스의 프로세스 루프백(Windows 10 빌드 19041 이상)
- **형식**: 장치의 공유 모드 믹스 형식(보통 float32)을 그대로 넘깁니다. 파이프라인이 인코더용으로 변환합니다.
- **응용 프로그램 모드**: 응용 프로그램이 시작되기를 기다리고, 다시 시작되면 캡처를 재개합니다.
- **앱 볼륨**(`mixer`): Windows 볼륨 믹서처럼 기본 출력에서 앱의 볼륨과 음소거를 설정합니다.
  - 세션 볼륨은 루프백 캡처에도 반영됩니다.
  - System Loopback 스트림 중 코어가 그 출력을 음소거하고 있을 때도 마찬가지입니다(`bluecaster-core::mute_output`).

### 제조사 프로토콜 (`bluecaster-core::vendor`)

일부 이어폰은 제조사 앱이 이어폰의 RFCOMM 서비스로 모드를 바꿔야만 특정 코덱이나 비트레이트를 제공합니다. 제조사마다 모듈이 하나씩 있어, BlueCaster의 연결을 통해 같은 작업을 하고, 이어폰의 Device ID 레코드에 있는 제조사 ID로 대상을 알아봅니다. Device ID 레코드가 없는 이어폰은 해당 제조사 이어폰에만 있는 서비스로 알아봅니다. 장치 이름은 사용자가 바꿀 수 있으므로 이름으로는 판단하지 않습니다.

| 제조사 | 동작 시점 | 모듈이 하는 일 |
|:-------|:----------|:---------------|
| **Huawei / Honor** | 프로필이 LDAC을 요청했는데 이어폰이 LDAC을 알리지 않을 때. 자동에서는 동작하지 않음 | 이어폰의 "음질 우선" 모드를 켜고 다시 연결합니다. 그래도 LDAC이 나오지 않으면, 원래 이 모드가 꺼져 있던 이어폰은 다시 끕니다 |
| **OPPO** | LHDC V5로 스트리밍할 때(직접 선택했든 자동이든) | 이어폰에 Hi-Res를 한 번 요청하고, 이어폰이 새로 알리는 내용을 읽기 위해 한 번 다시 연결합니다. 이 결과는 `device.forget_codecs`로 지울 때까지 장치의 코덱 정보(`device_codecs.json`)와 함께 보관됩니다 |

**개발자 > 스트림 > 제조사**에서 각 모듈을 언제 쓸지(자동, 항상, 사용 안 함) 정할 수 있고, 제조사별 옵션도 설정할 수 있습니다.

### 페어링 (`link_keys`, `win-sys::bt_keys`)

- **링크 키**는 `link_keys.txt`에 저장됩니다.
- **Windows에서 가져오기**: 장치를 추가할 때 코어는, BlueCaster가 지금 쓰는 어댑터용으로 Windows의 Bluetooth 스택이 저장한 키를 가져올 수 있습니다.
  - 키는 `bluecaster-driver.exe windows-keys`가 읽습니다(UAC 프롬프트 한 번).
  - BlueCaster에 이미 있는 키는 그대로 유지됩니다.
  - 가져온 오디오 장치는 Windows에서 쓰던 이름으로 저장됩니다.
- **개발자 모드**에서는 장치의 링크 키와 그 장치가 알리는 SDP 서비스를 볼 수 있습니다.

#### 키 파일 암호화

- `pairing\`의 키 파일(링크 키, LE 본딩 정보, 조정 세트, Windows에서 가져온 LE 키, 교체된 Windows 키)은 DPAPI로 Windows 사용자별로 암호화됩니다(`win-sys::dpapi`).
- 다른 사용자는 읽을 수 없고, 다른 PC에 복사해도 읽을 수 없습니다.
- 이전 버전의 평문 파일은 읽은 뒤 암호화해서 다시 씁니다.
- 복호화할 수 없는 파일은 `<이름>.undecryptable`로 남겨 두고, 해당 장치는 다시 페어링합니다.
- BTstack의 LE TLV는 BlueCaster가 직접 보관합니다(`btstack-sys`의 `TlvStore`, 내용은 `btstack_tlv_windows`가 쓰던 것과 같음).
- 복원할 때 관리자 권한 도우미가 읽는 `keys_for_windows.json`은 평문으로 남습니다. 도우미가 다른 관리자로 실행될 수 있기 때문입니다. 이 파일은 도우미가 끝나면 삭제됩니다.

### 오디오 인코더

| 인코더 | 라이브러리 | 비트레이트 | 특징 |
|---------|---------|---------|----------|
| LHDC V5 | lhdcv5-enc (AOSP 인코더의 C 포팅) | 400/500/900/1000 kbps (낮음/중간/중상/높음), 싱크가 알리는 최대값 이하, ABR 160–400 kbps | 16/24비트, 5 ms 프레임, 2바이트 미디어 페이로드 헤더, RTP 헤더. 싱크가 알리면 저지연 지원 (20 ms 대신 10 ms마다 인코딩. ABR이 꺼져 있으면 아래 대기열 보호도 적용) |
| LDAC | libldac (AOSP) | 330/660/990 kbps | 높음/중간/낮음 (HQ/SQ/MQ) 모드, ABR |
| aptX Adaptive | aptx-adaptive (AKS-Logic/aptx-adaptive-linux의 순수 Rust 인코더, MIT) | 높음 427 kbps, 저지연 265 kbps (R2 싱크: 270). ABR은 364/318 (R2: 270/204)까지 낮춤 | 48 kHz 스테레오(선택했고 R2 싱크가 96 kHz를 알리면 높음에서 96 kHz: 646/340/255 kbps), 24비트. 미디어 패킷당 코덱 패킷 하나, BlueCaster 자체 RTP 헤더. 높음에서 ABR. 자동은 LHDC V5와 LDAC 다음으로 선택 |
| Opus | libopus 1.6.1 | 256 kbps (스테레오, 모노는 절반) | Android의 A2DP Opus: 48 kHz, 20 ms 프레임(싱크가 10 ms만 지원하면 10 ms), 미디어 페이로드에 맞춘 상한이 있는 constrained VBR, 패킷당 프레임 하나, 1바이트 미디어 페이로드 헤더, RTP 헤더 |
| SSC | ssc-enc (오픈 소스 SSC 인코더, libopus 1.1의 CELT 기반) | 192 kbps (96 kHz: 584). ABR은 128/88 (96 kHz: 291/152)까지 낮춤. 무제한 플래그가 없는 싱크로는 최대 128 | Samsung Scalable / Seamless Codec: 44.1/48 kHz 16비트, 48 kHz 24비트, 96 kHz 24비트, 스테레오. 864샘플 프레임, 비트레이트를 알리는 4바이트 헤더. 패킷당 프레임 하나(291 kbps와 152 kbps에서는 둘), 미디어 페이로드 헤더 없음, RTP 헤더(타임스탬프는 패킷 수를 셈) |
| aptX HD | libopenaptx | 576 kbps | 24비트 입력, 고정 비트레이트, RTP 헤더 |
| aptX | libopenaptx | 352/384 kbps (44.1/48 kHz) | 16비트 스테레오, RTP 헤더 없음 |
| aptX LL | libopenaptx | 352 kbps | 약 32 ms 지연, RTP 헤더 없음, 패킷 ≤ 약 7.5 ms |
| AAC | fdk-aac | 최대 256 kbps (싱크가 알리는 비트레이트 이하) | AAC-LC, LATM 전송 |
| SBC XQ | 같은 SBC 인코더 | 약 385/505/552 kbps | 듀얼 채널, 44.1 / 48 kHz에서 비트풀 47 / 43 (높음). 싱크의 SBC가 듀얼 채널과 비트풀 29 이상을 허용할 때만 사용(이때 비트풀은 PipeWire처럼 싱크의 최대값으로 제한). SBC의 스트림 엔드포인트, 미디어 페이로드 헤더, RTP 헤더를 공유 |
| SBC | Bluedroid 인코더의 Rust 포팅 | 최대 약 345 kbps | A2DP 필수 기본 코덱. C 인코더와 비트 단위로 일치 (모든 구성에서 테스트) |
| FastStream | 같은 SBC 인코더 | 198/216 kbps (44.1/48 kHz) | CSR 벤더 코덱, 음악 방향만 (음성 백채널 없음): SBC joint stereo bitpool 29, 프레임을 72바이트로 패딩, 패킷당 3개, 미디어 페이로드 헤더와 RTP 헤더 없음 (PipeWire와 동일). 자동에서는 선택되지 않음 |

#### LHDC V5 대기열 보호

저지연이 켜져 있고 ABR이 꺼져 있을 때 적용됩니다.

- **낮추기**: 전송 대기열의 패킷이 1초 평균 12개 이상인 동안 인코더는 비트레이트를 한 단계 낮춥니다(1000, 900, 500 kbps 순, 최소 2 s 간격).
- **올리기**: 안정된 상태가 1분 이어지면 한 단계 올립니다.
- **대기 늘리기**: 올린 단계가 30 s를 버티지 못하면 대기 시간이 두 배가 되며, 최대 10분까지 늘어납니다.

#### LHDC V5 ABR

- **단계**: Android의 단계와 같은 160~400 kbps(96 kHz와 192 kHz에서는 256~400).
- **낮추기**: Android와 같습니다. 패킷을 4개 보낼 때마다 평균 전송 대기열이 0보다 크면 비트레이트를 가장 낮은 단계로 낮춥니다.
- **스트림 시작**: 스트림의 처음 3초 동안은 대기열 평균이 4패킷 이상일 때만 비트레이트를 낮춥니다.
- **올리기**: BlueCaster 고유의 방식입니다. Android는 단계마다 3000패킷(약 1분)을 기다립니다. BlueCaster는 대기열이 비어 있는 5초마다 한 단계씩 올립니다.
- **다시 시도**: 대기열이 밀렸던 단계는 SBC와 같은 대기 후 다시 시도합니다. 처음에는 10초이고, 그 단계에서 새로 밀릴 때마다 두 배가 되며, 최대 2분입니다.

#### 확장 ABR

개발자 모드, `abr_extended`.

- **LHDC V5**:
  - 400 kbps 위로 인코더의 비트레이트(480 / 500, 900, 1000 kbps)에 맞춘 단계가 더 생깁니다. 싱크의 최대값과 MTU로 제한됩니다.
  - ABR은 여전히 400 kbps에서 시작합니다.
  - 400 kbps 위에서는 대기열이 1초 평균 12패킷 이상이면 한 단계 낮추고, 다음 낮추기는 1초를 기다립니다.
  - 400 kbps 위에서는 올릴 때 대기열에 패킷이 3개까지 있어도 허용합니다.
  - 이 비트레이트에서는 그보다 짧은 밀림이 정상이므로 정체로 세지 않습니다.
  - 400 kbps 이하에서는 여전히 Android처럼 가장 낮은 단계로 낮춥니다.
- **LDAC**: libldac의 ABR을 유지하면서 자체 올리기를 더합니다.
  - 대기열이 비어 있는 1초마다 사다리(MQ, 396, 492 kbps, SQ, HQ)를 한 단계씩 올립니다.
  - 정체를 SBC와 같은 방식으로 기억합니다.

#### 인코더 인터페이스

- 모든 인코더는 `codec::Encoder` 트레이트를 구현합니다. 각 인코더는 PCM 형식과 한 번 호출할 때 소비하는 프레임 수를 밝히고, 코덱 프레임을 반환합니다.
- libopenaptx는 스테레오 샘플 4개 단위의 packed 24-bit little-endian PCM을 입력으로 받습니다.
  - aptX 래퍼는 16비트 또는 32비트 샘플을 이 형식으로 변환합니다.
  - 모노 입력은 양쪽 채널에 복제합니다.

## 벤더 코덱 정보 요소

비표준 코덱은 AVDTP에서 Vendor Specific으로 등록됩니다.

| 코덱 | Vendor ID | Codec ID |
|-------|-----------|----------|
| LHDC V5 | Savitech (0x0000053A) | 0x4C35 |
| LDAC | Sony (0x0000012D) | 0x00AA |
| aptX Adaptive | Qualcomm (0x000000D7) | 0x00AD |
| Opus | Google (0x000000E0) | 0x0001 |
| aptX HD | Qualcomm (0x000000D7) | 0x0024 |
| aptX | APT (0x0000004F) | 0x0001 |
| aptX Low Latency | CSR (0x0000000A) 또는 Qualcomm (0x000000D7) | 0x0002 |
| FastStream | CSR (0x0000000A) | 0x0001 |
| Opus 05 | The Linux Foundation (0x000005F1, PipeWire) | 0x1005 |
| SSC | Samsung (0x00000075) | 0x0103 |

AAC와 SBC는 A2DP 사양에 정의된 표준 A2DP 코덱 ID를 사용합니다.

### 요소 크기와 구성

코덱 정보 요소 크기 (6바이트 vendor/codec ID 포함):

- **aptX**: 7바이트 (바이트 6 = 샘플링 속도 / 채널 모드)
- **aptX HD**: 11바이트 (바이트 6은 aptX와 동일, 예약 바이트 4개 추가). 스테레오 필수
- **aptX LL**: 8바이트, 싱크가 확장("new caps") 플래그를 설정하면 17바이트.
  - BlueCaster는 aptX LL 엔드포인트를 하나만 등록하고, 싱크가 쓴 vendor ID로 스트림을 구성합니다.
- **LHDC V5**: 11바이트 (Android `a2dp_vendor_lhdcv5_constants.h`). 스테레오만 지원.
  - 바이트 6: 샘플링 속도(0x20 44.1k, 0x10 48k, 0x04 96k, 0x01 192k)
  - 바이트 7: 비트 심도(0x04 16-bit, 0x02 24-bit)와 싱크의 최소/최대 비트레이트 제한
  - 바이트 8: 코덱 하위 버전(0x01 = V5 ver.1)과 0x10 = 5 ms 프레임
  - 바이트 9-10: 선택 기능(low latency, lossless, JAS, AR, META)
  - LHDC V5 설정에서 저지연이 켜져 있고 싱크가 이를 알리면 BlueCaster는 저지연을 요청합니다(바이트 9, 0x40). 다른 기능은 제공하지 않습니다.
  - 싱크의 비트레이트 제한은 Android와 마찬가지로 구성에 그대로 반영되고 인코더에 적용됩니다.
  - 미디어 패킷에는 2바이트 페이로드 헤더가 포함됩니다: frame count << 2 (지연 비트 0)와 시퀀스 번호.
- **FastStream**: 8바이트 (PipeWire `a2dp_faststream_t`).
  - 바이트 6: 방향(0x01 sink = 음악, 0x02 source = 음성)
  - 바이트 7: 하위 니블은 sink 속도(0x2 44.1k, 0x1 48k), 상위 니블은 source 속도(0x2 16k)
  - BlueCaster는 음악 방향만 제공하고 구성합니다.
- **Opus**: 7바이트 (Android `a2dp_vendor_opus_constants.h`).
  - 바이트 6: 비트 2..0은 채널 모드(0x01 모노, 0x02 스테레오, 0x04 듀얼 모노), 비트 4..3은 프레임 길이(0x08 10 ms, 0x10 20 ms), 비트 7은 48 kHz
  - BlueCaster는 모노와 스테레오, 10 ms와 20 ms를 제공하고, 20 ms 스테레오로 구성합니다(모노는 모노 입력이고 싱크가 모노를 지원할 때만).
  - 미디어 패킷에는 1바이트 페이로드 헤더(하위 4비트에 frame count 1) 뒤에 Opus 패킷 하나가 담깁니다.
- **aptX Adaptive**: 40바이트.
  - BTstack의 기능 이벤트는 싱크의 코덱 정보를 30바이트로 자르지만, BlueCaster가 사용하는 값은 모두 그 안에 있습니다.
  - SET_CONFIGURATION: 48 kHz, source type 2(호스트 인코더: 재생 타이밍은 싱크가 직접 맞춤), 스테레오.
  - R1 싱크에는 싱크가 보낸 목표 지연 바이트를 그대로 돌려주되, LL0은 80 ms 이상으로 올리고 HQ 지연이 0이면 200 ms로 바꿉니다.
  - R2 싱크에는 소스 자체의 R2 블록을 보냅니다.

### RTP 헤더

**RTP 사용 여부**:

| RTP 헤더 | 코덱 |
|:---------|:-----|
| 12바이트 RTP 헤더 | LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus |
| RTP 헤더 **없음**(Android 및 PipeWire와 마찬가지). L2CAP MTU 전체를 aptX 프레임에 사용 | aptX, aptX LL, FastStream |
| BlueCaster 자체의 12바이트 RTP 헤더(BTstack은 붙이지 않음) | aptX Adaptive |

**aptX Adaptive**는 미디어 패킷 하나에 코덱 패킷 하나를 BlueCaster 자체 RTP 헤더 뒤에 담아 보냅니다.

- 페이로드 타입 96
- 시퀀스 번호는 패킷마다 +1
- 타임스탬프 = 패킷의 채널당 샘플 수(시계 값이 아님)
- SSRC = 싱크의 지연 모드(HQ 0x000000A3, LL 0x000000A1)
- 페이로드는 16비트 워드 단위로 바이트 순서를 바꿉니다.
- HQ 패킷은 656바이트(12 ms), LL 패킷은 348바이트(10 ms)입니다.
- 자동 선택에서는 기본 aptX, Opus, AAC보다 앞서고 LHDC V5와 LDAC보다는 뒤입니다(issue #86의 순서).

## 설정과 파일 {#settings-and-files}

모든 데이터는 설정 폴더 `%APPDATA%\BlueCaster`(또는 `BLUECASTER_CONFIG_DIR` 환경 변수로 지정한 폴더)에 저장됩니다.

| 경로 | 내용 |
|:-----|:-----|
| `settings.json` | 앱 설정 (`schema_version` 포함). 알 수 없는 키는 유지됨 |
| `ui-state.json` | 다음 실행 때도 유지되는 창 상태: **나중에**로 미룬 업데이트, **지원되는 코덱만 표시** 선택, 닫은 알림 |
| `profiles.json` | 프로필 |
| `devices\devices.txt` | 알려진 장치 |
| `devices\le_audio_devices.txt` | LE Audio: 장치 목록의 LE Audio 항목 |
| `devices\le_audio_sets.txt` | LE Audio: 저장된 장치의 조정 세트(구성원 주소만 저장하며, 한 쌍의 이어폰은 장치 하나로 취급) |
| `devices\device_codecs.json` | 각 클래식 장치가 마지막으로 연결했을 때 제공한 내용 (그리고 OPPO 이어폰에 Hi-Res를 요청했는지 여부) |
| `pairing\link_keys.txt` | 링크 키: v1이나 2.0.x에서 페어링한 헤드폰은 다시 페어링하지 않고 다시 연결됨 |
| `pairing\le_audio_bonds.tlv`, `pairing\le_audio_csip.txt` | LE Audio: LE 본딩 정보(GATT 서버가 유지하는 CCC 값 포함)와 조정 세트 |
| `pairing\windows_le_keys.txt`, `pairing\replaced_windows_keys.json` | Windows에서 가져온 LE 키(스택이 추가할 때까지)와 **원래 드라이버 복원**이 교체한 Windows의 키 |
| `adapters\adapter_caps.json` | 스택이 각 어댑터에 대해 알아낸 내용 (LE Audio 지원, 주소, HCI 버전, Windows에서의 이름) |
| `adapters\driver\<instance id>.json` | WinUSB를 할당한 각 어댑터의 이전 드라이버 |
| `firmware\` | 펌웨어 파일 (`*.bin`, `*.hcd`, `ibt-*`. Intel 파일은 linux-firmware의 배치처럼 `firmware\intel\`에도 둠). 이전 버전이 설정 폴더에 그냥 두었던 파일은 이곳으로 옮겨짐 |
| `logs\<YYYY-MM-DD>\core.log`, `ui.log`, `driver.log` | 코어, 창, 드라이버 도우미의 로그. 하루에 폴더 하나(UTC). 가려지지 않음 |
| `hci_<date>_<time>.pklg` | 직접 시작한 HCI 캡처(진단). 페어링 키가 들어 있어 진단 패키지에는 포함되지 않음 |
| `logs\hci\*.pklg` | HCI 캡처: 스트림이 실패하거나 연결이 끊겼을 때 기록되는 플라이트 레코더의 캡처(최신 10개) |
| `logs\probe\` | 칩 프로브와 칩 스크립트 보고서 (최신 10개) |
| `logs\crash\` | 충돌 보고서: 충돌마다 미니덤프(`*.dmp`)와 텍스트 파일 (프로그램별 최신 5개) |
| `logs\bundles\*.zip` | 진단 패키지 (최신 3개) |
| `backup\v1\` | v2를 처음 시작할 때 한 번 만드는 v1 설정 사본 |
| `backup\v2\` | 3.0.0을 처음 시작할 때 한 번 만드는 2.0.x 설정과 페어링 사본 |
| `backup\profiles-before-codecs.json` | 코덱 화면이 한 장치의 여러 프로필을 하나로 합치기 전의 `profiles.json` (한 번만 기록됨) |

### 그 밖의 폴더

- **프로그램 폴더**: `%LOCALAPPDATA%\BlueCaster\`. 세 프로그램, 제거 프로그램, `licenses\`(`licenses\README.txt`, `licenses\bluecaster\LICENSE...`, `licenses\third-party\...`)가 들어 있습니다.
- **펌웨어 다운로드 캐시**: `%TEMP%\bluecaster-cache`.

### 이전 버전에서 업그레이드

- v1과 2.0.x 때부터 있던 파일은 형식이 그대로입니다.
- 2.0.x는 `%APPDATA%\A2DPWB`를 썼습니다. 3.0.0은 처음 시작할 때 이 폴더의 이름을 바꾸고 파일을 위 폴더로 나누어 옮깁니다.

## 빌드 시스템

- 프로그램은 **Cargo**로 빌드하며 CMake가 필요 없습니다.
  - 각 `-sys` 크레이트는 `build.rs`에서 `extern/`의 git 서브모듈에 있는 C 라이브러리를 MSVC로 컴파일합니다.
  - CMake로 빌드하는 것은 개발자 도구 `tools/a2dp_decode`뿐입니다.
- **창**도 다른 부분처럼 Rust로 작성되어 있어, Cargo만으로 `bluecaster.exe`를 빌드합니다.
- **타사 도구용 TypeScript 타입**: `cargo test -p ipc export_bindings`가 Rust 타입에서 IPC 프로토콜의 TypeScript 타입을 생성해 `app/src/crates/ipc/bindings`에 둡니다.
- **언어 파일**(`app/lang/*.json`): 창과 코어의 트레이 메뉴가 함께 씁니다.
- **릴리스**: `installer/build-release.ps1`이 설치 프로그램(Inno Setup, `installer/BlueCaster.iss`), 포터블 zip, 업데이터 매니페스트를 만듭니다. [빌드](building)를 참고하세요.

## 중요 고려 사항

- **어댑터 호환성**: Realtek(가장 많이 테스트됨), CSR, Intel, Broadcom, MediaTek 등([검증된 하드웨어](hardware)).
  - Realtek 어댑터와 부트로더 모드의 Intel 어댑터는 시작 시 펌웨어 업로드가 필요합니다.
  - 일부 어댑터는 펌웨어 때문에 낼 수 있는 비트레이트가 제한됩니다.
  - USB Bluetooth 5.0 이상 어댑터는 일반적으로 LDAC에서 잘 작동합니다.
- **페어링**: SSP Just Works와 General Bonding을 사용합니다. 링크 키는 로컬 파일에 저장하거나, 해당 어댑터용으로 Windows의 Bluetooth에 저장된 키를 가져옵니다.
- **두 번째 어댑터 권장**: 내장 Bluetooth는 Windows용으로 유지하고, BlueCaster에는 전용 USB 어댑터를 사용하세요.
- **자동 코덱 선택 우선순위**(음질 순, issue #86): LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
  - FastStream, Opus 05, SSC는 직접 선택한 경우에만 사용합니다.
  - 선택한 코덱을 장치가 더 이상 제공하지 않으면, 장치의 코덱 순서에서 장치가 제공하는 첫 코덱으로 대체합니다.
  - 장치가 제공하지 않는데 카드에서 선택한 코덱은 그대로 요청합니다(`codec_forced`, 대체 없음).
