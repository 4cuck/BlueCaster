---
title: 칩 지원 추가
layout: default
parent: 홈
nav_order: 3.5
---

# 칩 지원 추가

BlueCaster는 Bluetooth 어댑터를 WinUSB로 직접 다룹니다. 그래서 어댑터를 작동시키려면 제조사의 Windows 드라이버가 하는 일을 BlueCaster가 대신 해야 합니다. 많은 칩에서는 시작할 때마다 펌웨어를 로드해야 합니다.

| 제조사 | 지원 | 아직 실제 하드웨어에서 테스트하지 않음 | 아직 로더 없음 |
|:--|:--|:--|:--|
| Intel, Broadcom, CSR | 모두 | | |
| Realtek | 그 외 모두 | | RTL8922D |
| MediaTek | MT7925, MT7921 | MT7927, MT7922, MT7902, MT7663 | 그 밖의 (이전) MediaTek 칩 |
| Qualcomm | | QCA61x4, QCA9377, WCN6855, WCN785x, AR30xx | QCA6290 |

"테스트하지 않음" 칩에는 로더가 있지만, 아직 실제 어댑터에서 시험해 본 사람이 없습니다.

로더가 없는 칩은 아직 작동하지 않습니다. 아직 아무도 로더를 작성하지 않았기 때문입니다. 다른 MediaTek 칩을 지원하려면 `app/src/crates/bt-host/src/mediatek.rs`의 MT79xx 로더에서 시작하세요.

이 페이지에서는 로더를 추가하는 방법을 설명합니다.

- 해당 칩이 들어간 어댑터가 필요합니다. 메인테이너에게는 이런 어댑터가 없습니다.
- 코드를 쓰지 않더라도 도울 수 있습니다. 1단계와 2단계를 따르면 기여자에게 필요한 보고서가 만들어집니다.

{: .note }
이 구조의 설계와 남은 과제는 [개발자 노트](../chip-bringup-dev)에서 설명합니다.

## 목차
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## 준비 사항

- Windows 10 / 11 PC에 연결한 해당 어댑터
- BlueCaster 2.0.2 이상(아래 단계는 앱만 있으면 됩니다)
- 로더를 작성하려면: [빌드](building)에 나온 빌드 환경, 그리고 Windows 드라이버의 동작을 기록할 [USBPcap](https://desowin.org/usbpcap/)과 [Wireshark](https://www.wireshark.org/)

## 1단계: 어댑터를 BlueCaster에 맡기기

1. **설정 > 고급 > 개발자 모드**: 켬
2. **어댑터**: 해당 어댑터 카드에서 **WinUSB 드라이버로 교체**를 클릭합니다(Windows가 관리자 권한을 요청합니다). BlueCaster가 아직 사용할 수 없는 칩에서는 이 버튼이 개발자 모드에서만 활성화됩니다.
3. 카드에 **다시 꽂거나 Windows 다시 시작**이 표시되면 안내대로 합니다.

{: .warning }
어댑터에 WinUSB가 할당되어 있는 동안에는 Windows의 Bluetooth에서 이 어댑터를 쓸 수 없습니다. Bluetooth가 이 칩 하나뿐인 노트북이라면, Windows로 연결한 키보드, 마우스, 헤드셋이 작동하지 않습니다. 다시 쓰려면 같은 카드의 **원래 드라이버 복원**을 클릭하세요.

## 2단계: 칩의 응답 읽기(칩 프로브)

칩 프로브는 칩이 스스로 알려 주는 내용을 보고서로 저장합니다.

1. 어댑터 카드의 **펌웨어** 부분에서 **칩 정보 읽기**를 클릭합니다.
2. 프로브가 실행되는 동안 Bluetooth 스택이 잠시 멈춥니다.
3. 탐색기에 보고서가 표시됩니다. 보고서는 설정 폴더(`%APPDATA%\BlueCaster`)의 `logs\probe\`에 `probe-<date>_<time>.json`으로 저장되며, 최근 10개가 보관됩니다.

### 프로브가 읽는 내용

프로브는 읽기만 합니다. HCI Reset이나 벤더 명령은 보내지 않습니다.

| 요청 | 알 수 있는 내용 |
|:--|:--|
| Read Local Version Information | HCI / LMP 버전, 제조사(company ID), LMP subversion: 대개 ROM 또는 펌웨어 버전 |
| Read BD_ADDR | 어댑터의 주소(일부 칩은 펌웨어가 실행되기 전에는 0이나 임시 값) |
| Read Local Supported Commands / Features, Read Buffer Size | 실행 중인 코드가 제공하는 기능: ROM은 펌웨어보다 훨씬 적은 경우가 많음 |
| Read Local Name | 일부 ROM은 자체 이름을 알려 줌 |
| LE Read Local Supported Features, LE Read Buffer Size | LE에 대한 같은 정보 |
| USB 장치 디스크립터, 제조사 및 제품 문자열 | 기본 파이프로 보내는 표준 USB 요청 |

보고서에는 다음 내용도 기록됩니다.

- Windows가 보고하는 USB 구성(인터페이스, 엔드포인트)
- 칩이 요청 없이 보낸 이벤트
- 응답이 없는 요청. 펌웨어를 로드하기 전에는 아무 요청에도 응답하지 않는다는 것도 중요한 정보입니다.

### 명령줄에서

어댑터의 VID:PID 또는 인스턴스 ID(어댑터 카드에 표시됨)를 지정합니다.

```bat
"%LOCALAPPDATA%\BlueCaster\bluecaster-core.exe" --cli -u 0e8d:7961 --probe
```

먼저 트레이에서 BlueCaster를 종료하세요. 어댑터는 한 번에 한 프로그램만 쓸 수 있습니다.

### 보고서 보내기

**칩 정보 읽기**를 마치면 어댑터 카드에 읽은 내용과 **GitHub에 보고** 버튼이 표시됩니다.

1. **GitHub에 보고**를 클릭합니다. 버전, 어댑터, 요약, Windows 빌드와 보고서 내용이 미리 채워진 새 이슈가 열립니다.
2. 어댑터를 어디서 구했는지 적어 주세요. 노트북 내장 어댑터라면 노트북 모델을 적어 주세요.

보고서가 너무 길어 이슈에 들어가지 않으면 **Probe report** 칸이 비어 있고, 대신 탐색기에 파일이 표시됩니다. 파일을 이 칸에 끌어다 놓으세요. 파일이 없으면 GitHub에서 이슈를 만들 수 없습니다.

- 보고서는 `%APPDATA%\BlueCaster\logs\probe`에 있습니다. 이름의 날짜가 가장 최근인 파일이 최신 보고서입니다.
- 보고서에는 어댑터의 Bluetooth 주소와 이름이 들어 있습니다. 헤드폰에 관한 정보는 들어 있지 않습니다.
- HCI 캡처를 포함한 **진단 패키지**(**진단** 화면)에도 프로브 보고서가 `probe/` 아래에 들어 있습니다.

## 3단계: Windows 드라이버의 동작 기록

프로브는 칩의 상태를 보여 줄 뿐, 상태를 바꾸는 방법은 알려 주지 않습니다. 그 방법은 제조사의 Windows 드라이버에 있습니다. 드라이버의 동작을 한 번 기록해 두면, 로더는 같은 단계를 그대로 반복하면 됩니다.

1. 어댑터 카드에서 **원래 드라이버 복원**을 클릭해 Windows 드라이버가 다시 어댑터를 다루게 합니다.
2. USBPcap과 Wireshark를 설치합니다. Wireshark를 관리자 권한으로 실행해 어댑터가 연결된 USBPcap 인터페이스를 캡처합니다.
   - USBPcap 폴더의 `USBPcapCMD.exe`는 루트 허브마다 연결된 장치를 보여 줍니다.
   - 노트북 내장 어댑터는 내부 허브에 있으며, "USB Composite Device"나 VID:PID로만 표시되는 경우가 많습니다.
   - 잘 모르겠으면 모든 USBPcap 인터페이스를 한꺼번에 캡처하세요.
3. 드라이버가 펌웨어를 로드하게 합니다. 어댑터를 뽑았다가 다시 꽂으세요. 내장 어댑터라면 장치 관리자에서 **디바이스 사용 안 함**을 클릭한 다음 **디바이스 사용**을 클릭합니다. 다시 시작해도 펌웨어가 남는 칩은 시스템을 완전히 종료한 뒤에야 펌웨어를 로드할 수 있습니다.
4. Windows의 Bluetooth 설정에 어댑터가 나타나면 캡처를 멈춥니다.
5. 처음 몇 패킷에서 어댑터의 장치 디스크립터(VID:PID)를 찾습니다. 그 주소로 필터링하고(`usb.bus_id == <bus> && usb.device_address == <address>`) 캡처를 저장합니다.

### 찾아볼 내용

다음 순서로 찾아보세요.

- HCI 명령보다 앞선 **컨트롤 전송**: `bmRequestType` 0x40 / 0xC0(벤더, OUT / IN)과 그 `bRequest`, `wValue`, `wIndex`. 칩 ID를 읽거나 칩 일부를 리셋하는 경우가 많습니다.
- 옵코드 0xFC00~0xFFFF인 **HCI 명령**(클래스 요청, `bmRequestType` 0x20): 벤더 명령입니다.
  - 같은 옵코드가 큰 파라미터와 함께 길게 이어지면 펌웨어를 보내는 중입니다.
  - 응답을 보면 각 부분의 수신을 어떻게 확인하는지 알 수 있습니다.
- Command Complete / Status가 아닌 **이벤트**: 벤더 이벤트(코드 0xFF, 또는 0xE4처럼 벤더 고유의 코드). 예를 들어 "펌웨어 시작됨"이나, Command Complete 대신 각 펌웨어 부분에 대한 확인입니다.
- 첫 HCI Reset 이전의 **Bulk OUT** 데이터: 일부 칩은 ACL 파이프로 펌웨어를 받습니다.
- **파일의 출처**: 보낸 데이터를 다음 파일과 비교합니다.
  - 드라이버 폴더의 파일(장치 관리자 > 드라이버 세부 정보, 또는 `C:\Windows\System32\DriverStore\FileRepository\`)
  - [linux-firmware](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/)의 해당 칩 파일(`mediatek/`, `qca/`). 이 파일은 재배포가 허용되며 BlueCaster 사용자가 직접 다운로드할 수 있습니다.

드라이버가 단계 사이에 기다리는 시간도 적어 두세요(캡처의 타임스탬프 참고). 리셋 중인 칩은 응답하지 않습니다.

{: .warning }
캡처, 프로브 보고서, 제조사 문서를 바탕으로 작업하세요. Linux 커널의 `btmtk`나 `btqca` 드라이버 같은 GPL 코드를 복사하거나 비슷하게 따라 쓰지 마세요. BlueCaster는 Apache-2.0 또는 MIT 라이선스이므로, 이런 코드에서 파생된 로더는 포함할 수 없습니다.

## 빌드 없이 시험: 칩 스크립트 {#chip-scripts}

로더를 작성하기 전에, 캡처한 순서를 **칩 스크립트**로 어댑터에서 시험해 보세요. 칩 스크립트는 그 순서를 한 줄에 요청 하나씩 텍스트로 적은 것으로, Bluetooth 스택 대신 실행됩니다.

- 어댑터가 없는 사람이 스크립트를 써서 어댑터가 있는 사람에게 보낼 수 있습니다.
- 결과는 보고서로 돌아옵니다. 새로 빌드할 필요가 없습니다.

### 스크립트 실행

1. 개발자 모드에서 **도구 > 도구 선택**을 열고 **칩 도구 및 미지원 어댑터**를 켭니다. 그런 다음 **도구 > 칩**을 엽니다.
2. 어댑터(WinUSB 할당)를 고릅니다.
3. 스크립트를 입력하거나 파일을 엽니다.
4. **실행**을 클릭합니다. 각 줄의 응답이 아래에 표시됩니다.
5. **보고서 보기**를 누르면 `logs\probe\`의 `script-<date>_<time>.json`이 열립니다. 보고서에는 스크립트도 들어 있습니다.

명령줄에서는 `bluecaster-core --cli -u <adapter> --script <file>`을 실행합니다.

### 스크립트 줄

```text
# 한 줄에 요청 하나. 숫자는 16진수(0x 생략 가능)이며, wait, timeout=, chunk=만 예외
hci 1001                           # HCI 명령: 옵코드, 그다음 파라미터 바이트
hci fc05 ff
bulk fc09 00 01 02                 # 같은 것을 bulk OUT 파이프로
usb in vendor device 63 0 0 4      # 컨트롤 IN: 유형, 수신자, 요청, 값, 인덱스, 길이
usb out vendor device 64 0 0 01    # 컨트롤 OUT: ..., 그다음 데이터 바이트
wait 100                           # 밀리초
expect e4 02 01 timeout=5000       # 이벤트: 코드와 첫 파라미터 바이트
bootloader off                     # 부트로더 모드(처음부터 켜짐)
upload mediatek/patch.bin fc6f 01 01 chunk=240 ack=event:e4:02,01
upload-bulk patch.bin fc09 01      # 같은 것을 bulk OUT 파이프로
```

- `hci`와 `bulk`는 명령의 Command Complete 또는 Command Status를 기다리고(2초), status와 관계없이 기록합니다.
- `upload`는 펌웨어 폴더의 파일을 그 옵코드의 명령으로 나누어 보냅니다.
  - 각 명령에는 헤더 바이트와 파일의 최대 `chunk` 바이트(기본값 240)가 들어갑니다.
  - 명령마다 확인을 기다립니다: `ack=complete`(기본값: 그 옵코드의 status 0인 Command Complete 또는 Command Status) 또는 `ack=event:<code>[:<bytes>]`.
  - 오류 status이면 업로드를 멈춥니다.
- 스크립트는 처음 실패한 줄(응답 없음, 오류, 파일 없음)에서 멈추고 어느 줄인지 알려 줍니다.
- 어느 줄에도 해당하지 않는 이벤트도 보고서에 남습니다.

### 안전

- **확인 없이 실행**: 읽기 전용으로 알려진 요청만 해당합니다. 표준 HCI 읽기(정보 및 상태 파라미터, Read Local Name, LE 읽기), 표준 USB 디스크립터 요청, `wait`, `expect`, `bootloader`입니다.
- **허용할 때만 실행**: 그 밖의 줄이 있는 스크립트입니다. 해당 줄 목록 아래의 **실행 허용**을 클릭하거나, 명령줄에서 `--allow-writes`를 지정하세요.
- **절대 실행하지 않음**: 전원을 껐다 켜도 유지되는 칩 메모리에 쓸 수 있는 벤더 명령은 무엇을 허용하든 실행되지 않습니다. `app/src/crates/bt-host/src/chips.rs`의 `denied_opcodes`에 정리되어 있습니다(현재는 CSR의 BCCMD).
- 부트로더 모드가 처음부터 켜져 있으므로, 끝난 뒤 어댑터를 닫아도 HCI Reset을 보내지 않습니다.
- 칩의 RAM에 로드한 펌웨어는 어댑터를 다시 꽂으면 사라집니다.

## 4단계: 로더 작성

이후 경로는 모두 저장소 루트 기준입니다. 관련된 크레이트는 세 개입니다.

| 크레이트(패키지) | 폴더 | 내용 |
|:--|:--|:--|
| `bt-host` | `app/src/crates/bt-host` | Bluetooth 호스트: 로더, 프로브, 칩 감지 |
| `bluecaster-core`(라이브러리) | `app/src/crates/core` | 설정과 어댑터: 어떤 로더를 실행할지 |
| `bluecaster-core-exe` | `app/src/core` | 서비스 실행 파일(`bluecaster-core.exe`): 창의 요청, 어댑터 안내 문구 |

뒤의 두 크레이트는 이름에 모두 "core"가 들어 있습니다. `cargo -p`에는 위의 패키지 이름을 지정합니다.

로더는 직접 I/O를 하지 않는 상태 머신입니다.

- 로더는 컨트롤러의 이벤트, USB 요청의 결과, 타이머를 입력으로 받습니다.
- 로더는 앱이 실행할 **동작(action)**을 돌려줍니다.
- 그래서 칩 없이도 로더를 테스트할 수 있고, USB와 스레드 처리는 로더 밖에 둘 수 있습니다.

1. `app/src/crates/bt-host/src/bringup/sample.rs`를 `app/src/crates/bt-host/src/<vendor>.rs`(예: `mediatek.rs`)로 복사합니다. 샘플은 가상의 칩용 완전한 로더이며 테스트도 들어 있습니다.
2. `app/src/crates/bt-host/src/lib.rs`에 `pub mod <vendor>;`를 다른 모듈과 알파벳 순서에 맞춰 추가합니다.
3. 이름은 그대로 둡니다. 타입은 `Loader`(`<vendor>::Loader`로 사용)이고, `vendor()`는 벤더 이름을 돌려줍니다. 샘플처럼 테스트도 같은 파일에 둡니다.
4. 샘플에서 "made up"으로 표시된 부분을 모두 2, 3단계에서 확인한 내용으로 바꿉니다: 버전 확인, USB 요청, 파일 이름, 다운로드 명령과 그 확인 방식, 펌웨어 시작 방법.
5. 맨 위의 모듈 주석을 다시 씁니다: 칩에 필요한 것, 단계별 순서, 각 사실의 출처(직접 캡처한 Windows 드라이버의 동작, 제조사 문서, 프로브 보고서). 다른 드라이버의 소스 코드를 단계의 출처로 인용하지 마세요.

### 인터페이스

모든 정의는 `app/src/crates/bt-host/src/bringup.rs`에 있습니다.

| `ChipLoader` 메서드 | 호출 시점 |
|:--|:--|
| `vendor()` | 로그 줄용("MediaTek") |
| `start()` | 어댑터를 연 뒤 HCI 초기화 전에 한 번 |
| `on_event(event)` | 모든 HCI 이벤트마다: 코드, 길이, 파라미터 |
| `on_control(result)` | 마지막 `UsbControl`의 결과와 함께: 읽은 바이트 또는 실패 이유 |
| `on_timeout()` | 마지막 `Timer`의 타이머가 만료되었을 때 |
| `missing_file_hint(file)` | 로더가 `MissingFile`로 끝났을 때 로그용: 무엇을 어디에 둘지("x.bin from linux-firmware (mediatek/)") |
| `step()`, `progress()` | 각 동작 묶음 뒤에: 단계 이름("download")과 진행 정도(전체 중 보낸 명령 수). 어댑터가 시작하는 동안 어댑터 화면에 표시됩니다 |

`Done` 이후 앱은 로더를 폐기합니다. 늦게 도착한 응답은 로더에 전달되지 않습니다.

| `Action` | 동작 |
|:--|:--|
| `Command(bytes)` | 컨트롤 파이프로 HCI 명령(옵코드, 길이, 파라미터)을 보냅니다. HCI 캡처에 기록됩니다 |
| `BulkCommand(bytes)` | `Command`와 같은 바이트의 명령을 bulk OUT 파이프로 보냅니다. 일부 부트로더는 여기로 펌웨어를 받습니다 |
| `UsbControl(request)` | 기본 파이프의 컨트롤 전송(벤더 레지스터). 즉시 실행되며, 다음 동작 전에 `on_control`이 결과를 받습니다. HCI 캡처에 메모로 기록됩니다 |
| `Bootloader(on)` | 로더가 bulk IN 파이프로 응답하거나, HCI Reset을 받으면 안 되는 칩용(일부는 멈춥니다). 패턴 참고. HCI에 정상적으로 응답하는 ROM 칩에는 필요 없습니다 |
| `Timer(ms)` | 로더의 단일 타이머를 시작하거나 다시 시작합니다 |
| `Done(Ok(outcome))` | 완료: 이어서 HCI 초기화. `AlreadyRunning`, `Loaded { firmware, detail }`, `Rom`(`Probed`는 프로브 전용) |
| `Done(Err(error))` | 어댑터를 사용할 수 없음: `MissingFile(name)`, `BadFile { file, why }`, `Command { opcode, status }`, `Timeout(step)`, `Rejected(code)`, `BadVersion`, `UnsupportedVariant(v)`, `Unsupported(why)`, `Host(why)` |

바이트를 직접 해석하지 않아도 되도록 도우미 함수가 있습니다.

- `hci_command(opcode, params)`는 명령을 만듭니다.
- `parse_event(event)`는 다음 중 하나를 돌려줍니다.
  - `HciEvent::Complete { opcode, status, ret }`(status 뒤의 반환 파라미터)
  - `Status { opcode, status }`
  - `Vendor(params)`(이벤트 0xFF)
  - `Other { code, params }`(0xE4 같은 벤더 고유 코드를 포함한 그 밖의 코드)

**펌웨어 파일**: 로더는 `FileReader`를 받아 **폴더 없는 파일 이름**(`"BT_RAM_CODE_MT7961_1_2_hdr.bin"`)으로 파일을 요청합니다. 앱은 linux-firmware와 같은 구조로 두 곳에서 파일을 찾습니다.

- 펌웨어 폴더(`%APPDATA%\BlueCaster\firmware`)
- 그 안의 벤더 하위 폴더(`firmware\mediatek\`). 하위 폴더 이름은 6단계에서 정합니다.

### 패턴

샘플에 아래 패턴이 모두 들어 있습니다. 칩에 필요 없는 것은 빼세요.

#### 확인 응답

- **명령 하나, 확인 하나**: 명령을 보내고 타이머를 시작한 뒤, 대기 상태에서는 그 옵코드에 대한 확인만 받아들입니다. 확인은 Command Complete이거나, 결과가 나중에 오는 명령이라면 status 0인 Command Status입니다. 그 밖의 응답은 무시하므로, 늦게 온 응답 때문에 로더가 다음 단계로 넘어가지 않습니다.
- **벤더 이벤트로 확인**: 일부 칩은 펌웨어 조각마다 Command Complete 대신 자체 이벤트로 응답합니다.
  - 그 이벤트(코드와 이벤트를 식별하는 파라미터)만 기다립니다.
  - 그 상태에서는 해당 명령의 Command Complete나 status 0인 Command Status를 무시합니다. 하지만 어느 쪽이든 오류 status이면 종료합니다.
  - 샘플은 Command Complete와 Command Status를 같은 확인으로 다룹니다. 그래서 이 패턴에서는 `on_event`에서 상태와 이벤트를 함께 match해야 합니다.
- **두 번 응답하는 명령**(확인 다음에 "펌웨어 시작됨" 같은 벤더 이벤트): 상태를 두 개 두고, 두 번째 상태에 별도 타이머를 씁니다. 샘플의 `Launching`과 `Starting`이 이 방식입니다. 이벤트에 결과 코드가 있고 그 값이 잘못되었으면 `Rejected(code)`로 로더를 끝냅니다.
- Command Complete나 Command Status의 **오류 status**는 `Command { opcode, status }`로 로더를 끝냅니다.

#### 파일

- **여러 파일**(패치 다음에 구성 파일): 보내기 전에 모든 파일을 로드해 검사하고, 순서대로 보냅니다. 마지막 파일 이름을 `Loaded { firmware, .. }`에 넣습니다. 나머지 파일은 로그 줄에 나옵니다.
- **파일 먼저 검사**: 파일을 조금이라도 보내기 전에 전체를 해석하고 검사합니다(문제가 있으면 이유와 함께 `BadFile`). 파일이 없으면 정확한 파일 이름을 알려 줍니다.

#### 타이밍과 상태

- **의도적인 대기**(드라이버가 다음 단계 전에 100 ms 기다림): 대기용 상태를 추가하고 `Timer(100)`을 보냅니다. 그 상태의 `on_timeout`은 실패 처리 대신 다음 단계를 보냅니다. 테스트에서는 `SimRun::timeouts`가 이런 대기도 셉니다.
- **부트로더 모드**: 첫 명령 전, 버전 확인보다도 먼저 `Bootloader(true)`를 보냅니다.
  - 성공하면(`Loaded`뿐 아니라 `AlreadyRunning`도) `Done` 직전에 `Bootloader(false)`를 보내 HCI 초기화가 정상적으로 진행되게 합니다.
  - 실패하면 칩이 아직 부트로더 상태이므로 부트로더 모드를 켜 둡니다.
  - 샘플의 `finish()`가 이렇게 합니다.
- **이미 실행 중**: 버전이나 레지스터 값이 동작용 펌웨어가 실행 중임을 보여 주면 바로 `AlreadyRunning`으로 끝냅니다. 어댑터는 전원이 끊길 때까지 펌웨어를 유지하며, 다시 다운로드하면 실패할 수 있습니다.
- **해당 칩만**: 로더가 벤더 칩의 일부만 다룬다면, 무엇이든 보내기 전에 어댑터가 그중 하나인지 확인합니다. 칩 자체의 ID 레지스터나, `ControlRequest::device_descriptor()`로 읽은 USB ID를 쓰세요. 아니면 `Unsupported`로 끝냅니다.

#### 로그와 제한

- 칩에서 알아낸 내용(칩 ID, ROM 버전, 선택한 파일)은 `info` 수준으로 **로그**에 남깁니다. 보고서에 나오는 것은 이 줄들입니다.
- 칩의 플래시나 OTP 메모리에는 절대 쓰지 말고, 파일은 `FileReader`로만 읽으세요.

## 5단계: 시뮬레이션 컨트롤러로 테스트

테스트에는 `app/src/crates/bt-host/src/bringup/sim.rs`를 사용합니다.

1. 작은 시뮬레이션 칩(`impl SimController`)을 작성합니다. 시뮬레이션 칩은 캡처에 기록된 실제 칩처럼 명령과 컨트롤 전송에 응답합니다. bulk 명령에는 `bulk_command`에서 응답합니다.
2. `sim::run(&mut loader, &mut chip)`이 타이머까지 포함해 앱과 똑같이 로더를 구동합니다.
3. 결과(`SimRun`)를 확인합니다. 결과에는 다음 내용이 들어 있습니다.
   - 최종 결과
   - 보낸 모든 명령과 파이프(`commands[i].bulk`)
   - 모든 컨트롤 전송
   - 마지막 부트로더 모드(`bootloader`)
   - 타이머가 만료된 횟수

`sim::command_complete`, `command_status`, `vendor_event`, `event`(임의의 코드), `opcode`, `params`로 바이트를 만들고 읽습니다.

샘플처럼 최소한 다음 경우를 테스트하세요.

- 전체 다운로드, 보낸 명령(개수, 순서, 크기, 파이프) 확인
- 로더가 부트로더 모드를 쓴다면, 모든 경우의 마지막 부트로더 모드
- 이미 실행 중인 펌웨어
- 없는 파일과 손상된 파일(아무것도 보내지 않음)
- 거부된 명령(오류 status), 응답 없는 컨트롤러(타임아웃), 타임아웃될 수 있는 모든 대기
- 로더가 USB 전송을 쓴다면, 실패한 USB 전송

캡처에서 복사한 바이트가 가장 좋은 테스트 데이터입니다. 테스트는 다음 명령으로 실행합니다.

```bat
cargo test -p bt-host
```

## 6단계: 앱에 연결

이미 미지원으로 등록된 벤더(MediaTek, Qualcomm)든 새 벤더든, 고칠 파일은 아래가 전부입니다.

- 새 벤더라면 새 variant가 필요한 `match`는 컴파일러가 알려 줍니다.
- 그 밖의 곳은, 이미 등록된 벤더의 모든 변경을 포함해, 이 목록으로만 찾을 수 있습니다.

### 칩 일부인가, 벤더 전체인가?

로더는 보통 벤더 칩의 일부만 다룹니다(MT7921은 되지만 MT7925는 안 되는 식). 이때는 해당 칩만 "unsupported"에서 벗어나야 합니다.

- 그 칩들의 VID:PID를 `app/src/crates/bt-host/src/chips.rs`의 `LOADER_CHIPS`에 넣고, 벤더는 `listed_chips_only()`에 그대로 두세요.
- 그러면 `chips::chip_supported(vendor, vid, pid)`와 `chip_support_tag()`가 어댑터별로 판단합니다.
- 어댑터의 이름 태그, 어댑터 화면의 안내 문구, 그 화면의 WinUSB 할당 제공 여부, "구현되지 않음" 경고가 모두 그 판단을 따릅니다.

벤더를 `listed_chips_only()`에서 빼는 것은 로더가 벤더의 모든 칩을 다룰 때(Intel처럼)뿐입니다.

{: .note }
각 파일의 줄 끝 형식을 유지하세요. 일부 소스 파일은 CRLF, 다른 파일은 LF를 씁니다. 일부 편집기와 Git Bash의 `sed -i`는 이를 몰래 바꾸며, `cargo fmt`로는 되돌아오지 않습니다. `git diff --stat`으로 확인할 수 있습니다. 몇 군데만 고친 파일에서 모든 줄이 변경으로 잡히면 형식이 바뀐 것입니다. 이럴 때는 커밋하기 전에 파일을 원래 형식으로 되돌리세요(예: VS Code 상태 표시줄의 줄 끝 전환).

### 감지

`app/src/crates/bt-host/src/chips.rs`에서:

1. `ChipVendor`: 새 벤더에는 variant(문서 주석 한 줄 포함)와 `name()`의 arm을 추가합니다. 벤더와 관계없이 enum의 문서 주석(로더가 있는 벤더 목록)과 variant의 문서 주석("not supported")을 고칩니다.
2. 일부 칩: 해당 VID:PID를 `LOADER_CHIPS`에 넣고, 로더의 칩 확인(칩 ID, 버전)이 정확히 그 항목들만 받아들이는지 확인하는 테스트를 로더 모듈에 추가합니다. 벤더 전체: `listed_chips_only()`에서 뺍니다.
3. `vendor_for_usb()`: 벤더의 USB VID.
   - 다른 제조사도 쓰는 VID는 통째로가 아니라 `VID if pid == PID`로 매칭해야 합니다. 모듈 제조사의 VID를 쓰는 노트북 모듈(AzureWave 0x13D3, Foxconn 0x0489)과 pid.codes 0x1209 같은 공유 VID가 그렇습니다.
   - 여기 넣은 VID의 장치는 모두 `is_bluetooth_vendor_vid`에서 Bluetooth 어댑터로 취급됩니다.
   - BTstack의 Realtek 표나 `OEM_TABLE`(둘 다 이 파일의 `resolve_realtek_pid`에 있음)에 있는 VID:PID는 `vendor_for_usb`보다 먼저 Realtek으로 처리됩니다. 추가할 VID:PID가 어느 쪽에도 없는지 확인하세요.
4. `company_name()`: Read Local Version으로 읽은 Bluetooth SIG company ID가 아직 없다면 추가합니다.
5. 테스트: `app/src/crates/bt-host/tests/chips.rs`(VID:PID와 태그)

### 어댑터 열기

- Bluetooth 클래스 장치(클래스 E0/01/01)는 그대로 열립니다.
- ROM에서 벤더 클래스(FF)를 보고하는 칩은 `app/src/crates/core/src/adapter.rs`의 `BUILTIN_VENDOR_CLASS`에도 VID:PID를 넣어야 합니다. 클래스는 프로브 보고서의 `usb.interfaces` 줄에 나옵니다.

### 로더 시작

Intel과 같은 방식으로 합니다(`intel_loader`로 검색).

6. `app/src/crates/bt-host/src/lib.rs`:
   - `intel_loader` 같은 `HostConfig` 필드를 추가합니다. `HostConfig::new`의 기본값, `BtHost::launch`의 구조 분해, 디버그 줄도 함께 추가합니다.
   - `BtHost::launch`에 트랜스포트를 설치하고 `setup_hci_and_power_on` 대신 앱의 시작 함수를 호출하는 분기를 추가합니다. 이 분기는 H4가 아닐 때만 실행합니다(Intel처럼 `&& !tcp`). 에뮬레이터의 컨트롤러는 실제 칩이 아니기 때문입니다.
   - 시작할 때마다 로더는 하나만 실행됩니다. 두 벤더의 플래그가 모두 설정되면(두 어댑터 모두 WinUSB) 첫 번째 분기가 우선합니다. 그러니 테스트할 때는 자신의 어댑터에만 WinUSB를 할당하세요.
7. `app/src/crates/bt-host/src/app.rs`: `start_intel_loader` 같은 `start_<vendor>_loader`(`use crate::<vendor>;` 포함). 로더에 `read_firmware_file(&dir, "<vendor>", name)`(하위 폴더 이름은 linux-firmware와 같게)을 넘기고 `start_loader`를 호출합니다.
8. `app/src/crates/core/src/adapter.rs`, `configure()`:
   - `chips::chip_supported(a.vendor, a.device.vid, a.device.pid)`인 해당 벤더의 어댑터가 WinUSB이고 사용 중이 아닐 때 필드를 설정합니다(`config.intel_loader`처럼, 나머지에는 Intel의 "in use by another program" 로그).
   - 그곳의 `adapter:` 디버그 줄에 필드를 추가합니다.
   - 그 아래의 "firmware loading for this chip is not implemented" 경고는 이미 `chip_supported`를 따릅니다.
9. `app/src/crates/core/src/service.rs`, `host_config()`: 디버그 줄에 필드를 추가합니다.

### 창에 표시되는 내용

10. `app/src/core/src/state.rs`, `vendor_note()`: `MediaTek | Qualcomm` arm에서 분리해 새 키 `firmware.vendor_<vendor>`를 쓰는 arm과 그 테스트를 추가합니다.
    - 이 함수는 그 arm보다 앞에서 `chip_supported`가 거부하는 칩에 `firmware.vendor_unsupported`를 돌려줍니다. 그래서 벤더의 다른 칩은 그 문구를 유지합니다.
    - 어댑터 화면은 안내 문구가 `firmware.vendor_unsupported`가 아닌 모든 어댑터에 WinUSB 할당을 제공합니다.
11. `app/lang/*.json`(12개 언어 모두, 각 파일의 같은 줄): Intel의 키처럼("Intel 어댑터. …") 새 키를 추가합니다.
    - 버튼이나 폴더 이름이 나오면 같은 파일에 있는 그 언어의 표현을 쓰세요(펌웨어 폴더 버튼은 `firmware.open_folder`).
    - 벤더 전체: `firmware.vendor_unsupported`에서 벤더 이름을 뺍니다.
    - 일부 칩: 벤더의 다른 칩이 여전히 그 문구를 표시하므로 이름을 그대로 둡니다.
12. `app/src/crates/ui-model/src/links.rs`: 어댑터 화면에 파일을 받을 곳이 표시되도록 벤더의 펌웨어 페이지를 추가합니다(`LINKS`, `firmware_url()`, `vendor_firmware_url()`에, Intel의 linux-firmware 폴더처럼). 테스트도 같은 파일에 추가합니다.
    - 어댑터 화면은 안내 문구가 `firmware.vendor_unsupported`가 아닌 어댑터에만 이 페이지를 표시합니다. 그래서 벤더의 다른 칩에는 나타나지 않습니다.

### 문서

13. `docs/setup.md`와 `docs/*/setup.md`(모든 언어)의 칩 표: Intel과 같은 행을 추가합니다.
    - 행에는 다루는 칩, 펌웨어 파일, 그 위치를 적습니다. 위치는 펌웨어 폴더(`%APPDATA%\BlueCaster\firmware`) 또는 그 `<vendor>` 하위 폴더입니다.
    - 창의 버튼은 각 언어의 `app/lang/*.json`에 있는 대로 씁니다. 어댑터 화면은 `ui.nav.adapter`, 그 폴더를 여는 버튼은 `firmware.open_folder`입니다.
    - 벤더 전체: "Not supported" 행에서 뺍니다. 일부 칩: 벤더를 그대로 두고 아직 지원되지 않는 칩의 이름을 적습니다.
    - 펌웨어 섹션 맨 위의 문장("Intel, MediaTek MT79xx, Qualcomm, Broadcom 어댑터는 각자의 펌웨어 파일이 필요할 수 있습니다")에 벤더를 추가합니다.
14. 누군가 실제로 사용해 본 뒤에는 [검증된 하드웨어](hardware)(`docs/hardware.md`)를 고칩니다.
15. 로더가 없는 벤더를 적어 둔 이 페이지의 첫머리(`docs/chip-support.md`, 모든 언어)를 고칩니다(일부 칩: "the other <vendor> chips").

## 7단계: 어댑터에서 시험

1. 저장소 루트에서 빌드합니다: `cargo build --release -p bluecaster-core-exe`.
2. 설치된 앱을 (트레이 아이콘에서) 종료합니다.
3. HCI 캡처와 함께 명령줄에서 코어를 실행합니다.

   ```bat
   target\release\bluecaster-core.exe --cli -u 0e8d:7961 --scan 5 --hci-capture loader.pklg
   ```

4. 로그를 읽습니다. 로그에 각 단계가 표시됩니다. `loader.pklg`를 Wireshark에서 열면 모든 명령, 이벤트, 컨트롤 전송을 순서대로 볼 수 있습니다.
5. 어댑터를 뽑고(또는 PC를 종료하고) 다시 시도합니다. 다운로드는 콜드 상태의 칩에서 성공해야 하고, 펌웨어가 이미 실행 중일 때는 아무것도 하지 않아야 합니다.

{: .note }
WinUSB가 할당된 어댑터가 여러 개이면 `-u`를 지정해도 Realtek 어댑터가 우선되어 그 칩 설정이 적용됩니다. **어댑터 > Bluetooth 칩**을 **Realtek 아님**으로 설정하거나, 자신의 어댑터에만 WinUSB를 할당해 테스트하세요.

그다음 창에서 테스트합니다.

- 헤드폰으로 한동안 스트리밍해 봅니다.
- **Bluetooth 다시 시작**과 어댑터 다시 꽂기 후에도 어댑터가 정상으로 돌아오는지 확인합니다.
- 어댑터가 시작하는 동안 **어댑터** 화면의 Bluetooth 상태 아래에 로더의 상태("불러오는 중 42%" 또는 실패 내용)가 표시됩니다. 개발자 모드에서는 어댑터가 준비된 뒤에도 `step()` 이름과 최종 결과가 계속 표시됩니다.

## 8단계: 풀 리퀘스트 열기

풀 리퀘스트를 열기 전에 저장소 루트에서 다음 검사를 실행하세요(환경 준비는 [빌드](building) 참고). 6단계(12번 항목)의 `links.rs` 변경도 `cargo test`가 확인합니다.

```bat
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
python tools/check_lang.py
```

`pwsh ./build.ps1 -Test`를 실행하면 모든 검사를 한 번에 할 수 있습니다.

- Clippy는 이름도 검사합니다. `State`의 variant를 `PatchState`라고 지으면 `enum_variant_names`에 걸리므로 `Patch`로 하세요.
- `check_lang.py`가 변경 전부터 있던 "long hints left"를 보고할 수 있습니다. 직접 고쳐야 할 것은 오류와 누락된 키뿐입니다.
- MediaTek나 Qualcomm을 미지원으로 잠깐 언급하는 곳이 그 밖에도 있습니다(UI의 테스트, `view/adapter.rs`와 `probe.rs`의 주석, "Realtek 아님" 선택지). 그대로 두세요.

풀 리퀘스트에서는:

- 현재 `develop-v*` 브랜치를 기반으로 하세요.
- 테스트한 어댑터(제품, VID:PID, 칩)와 콜드 스타트·웜 스타트 결과를 적고, 프로브 보고서와 다운로드 과정의 HCI 캡처를 첨부하세요.
- 로더에 담긴 사실의 출처를 적어 주세요.
