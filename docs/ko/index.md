---
title: 홈
layout: default
nav_order: 14
has_children: true
has_toc: false
---

# BlueCaster

모든 코덱을 지원하는 Windows용 고급 Bluetooth 오디오 송신기
{: .fs-6 .fw-300 }

BlueCaster는 **LDAC@96 kHz**, **LHDC V5@192 kHz**, **aptX Adaptive** 같은 Hi-Fi 코덱으로 헤드폰과 이어폰에 음악을 전송합니다. Windows 자체로는 이 코덱들을 사용할 수 없습니다.

- **지금 가진 Bluetooth를 그대로 사용합니다.** 저렴한 USB 동글도, 많은 노트북에 내장된 Intel, Realtek, MediaTek Bluetooth도 사용할 수 있습니다. 클릭 한 번으로 어댑터를 Windows에 되돌릴 수 있습니다.
- **필요할 때만 켜지는 헤드셋 마이크.** 앱이 녹음하는 동안에만 마이크가 켜지므로, 그 밖의 시간에는 음악을 원래 음질로 들을 수 있습니다. 소음 억제 기능도 들어 있습니다.
- **별도의 도구가 필요 없습니다.** BlueCaster가 앱 안에서 어댑터를 설정합니다.

![BlueCaster의 코덱 화면. Sony WH-1000XM4에 LDAC 990 kbps / 96 kHz로 전송 중이며, Windows 빠른 설정 위에 BlueCaster 카드가 표시되어 있음](../images/app_sample.png)

[시작하기](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## 지원 코덱

| 코덱 | 비트레이트 | 샘플링 속도 | 비트 심도 | 지연 시간 |
|:-----|:-----------|:------------|:----------|:----------|
| LHDC V5 | 400/500/900/1000 kbps, ABR 160--400 kbps | 44.1/48/96/192 kHz | 16/24 bit | -- |
| LDAC | 330/660/990 kbps | 44.1--96 kHz | 16/24/32 bit | 약 200 ms |
| aptX Adaptive | 265/427 kbps (96 kHz: 646) | 48/96 kHz | 24 bit | -- |
| Opus | 256 kbps | 48 kHz | 16 bit | -- |
| aptX HD | 576 kbps | 44.1/48 kHz | 24 bit | 약 150 ms |
| aptX | 352/384 kbps | 44.1/48 kHz | 16 bit | -- |
| aptX Low Latency | 352 kbps | 44.1/48 kHz | 16 bit | 약 32 ms |
| AAC | 최대 256 kbps | 44.1/48 kHz | 16 bit | 약 150 ms |
| SBC XQ | 약 385/505/552 kbps | 44.1/48 kHz | 16 bit | 약 150 ms |
| SBC | 최대 약 345 kbps | 44.1/48 kHz | 16 bit | 약 150 ms |
| FastStream | 198/216 kbps | 44.1/48 kHz | 16 bit | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bit | -- |
| SSC | 192 kbps (96 kHz: 584), ABR은 88까지 (96 kHz: 152) | 44.1/48/96 kHz | 16/24 bit | -- |
| LC3 (LE Audio) 🧪 | 채널당 32--124 kbps | 16/24/32/48 kHz | 16 bit | 약 140 ms |
| LC3 LL (LE Audio GMAP) 🧪 | 채널당 64--96 kbps | 32/48 kHz | 16 bit | 약 30 ms |

지연 시간은 일반적인 수치이며 BlueCaster로 측정한 값이 아닙니다.

### 플랫폼별 코덱 지원 (헤드폰으로 전송)

| 코덱 | Windows 10 기본 | Windows 11 기본 | Ubuntu 기본 (PipeWire) | **BlueCaster** (Windows 10 / 11) |
|:-----|:---------------:|:---------------:|:----------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus (Android의 A2DP Opus) | ❌ | ❌ | ✅ PipeWire 1.2 이상 | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅ (헤드폰이 허용하는 경우) |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅ (음악 전용, 직접 선택한 경우만) |
| Opus 05 (PipeWire 자체 Opus) | ❌ | ❌ | ✅ (PipeWire 장치로만) | ✅ (개발자 모드, [자세히](advanced#opus-05)) |
| SSC (Galaxy Buds용 Samsung 코덱) | ❌ | ❌ | ❌ | 🧪 (직접 선택한 경우만, [자세히](advanced#ssc)) |
| LC3 (LE Audio) | ❌ | ✅ LE Audio 하드웨어에서 | ✅ | 🧪 ([자세히](usage#le-audio)) |

✅ 지원 · 🧪 실험적 · ❌ 미지원. "기본"은 BlueCaster 없이 OS에 내장된 Bluetooth 오디오를 쓰는 경우입니다. Ubuntu 열은 Ubuntu 26.04 기준입니다.

{: .note }
**기본 aptX만 필요하신가요?** Windows가 이미 기본 aptX를 지원하므로 BlueCaster가 없어도 됩니다.

### 코덱별 참고 사항

| 코덱 | 참고 사항 |
|:--|:--|
| LHDC V5 | 1000 kbps / 192 kHz에서 동작을 확인했습니다. 손실 압축만 지원합니다(LHDC V2/V3와 무손실 모드 없음). 자동 선택에서 1순위입니다 |
| aptX Adaptive | 48 kHz, 24비트입니다(44.1 kHz 오디오도 48 kHz로 전송). 높음 모드는 ABR과 함께 427 kbps, 저지연 모드는 265 kbps를 씁니다. 직접 선택하고 헤드폰이 지원하면 96 kHz(646 kbps)로 전송합니다. 실제 헤드폰에서 확인했습니다([자세히](usage#aptx-compatibility)) |
| Opus | Android의 A2DP Opus, 48 kHz, 256 kbps 스테레오입니다. 자동 선택에서는 aptX Adaptive 다음 순위입니다 |
| SBC XQ | Sony WH-1000XM4(552 kbps)로 확인했습니다. 헤드폰이 거부하면 일반 SBC로 전환합니다 |
| FastStream | 음악 전용입니다. 자동 선택으로는 쓰이지 않습니다 |
| SSC | Galaxy Buds용입니다. Galaxy Buds 2(48 kHz, 24비트, 192 kbps)로 확인했습니다. 자동 선택으로는 쓰이지 않습니다 |

{: .warning }
**Opus, Opus 05, FastStream**은 아직 실제 헤드폰으로 시험하지 않았습니다.

## 오디오 캡처 모드

| 모드 | BlueCaster가 보내는 소리 | 용도 |
|:-----|:-----|:-----|
| **기본 장치** | 기본 재생 장치의 모든 소리 | 간단한 구성: 모든 소리를 헤드폰으로 |
| **가상 장치** | VB-CABLE이나 VoiceMeeter 같은 가상 오디오 장치 | 일부 앱만 Bluetooth로 보내고 나머지는 스피커로 출력 |
| **응용 프로그램** | 한 앱의 소리 (Windows 11 / Windows 10 2004 이상) | 한 앱만, 또는 이퀄라이저 앱의 출력 |

**기본 장치**에서는 소리가 PC 스피커에서도 계속 재생됩니다. [캡처 모드](usage#capture-modes)를 참고하세요.

## 주요 기능

- **코덱 자동 선택**과 불안정한 연결을 위한 ABR (LDAC, LHDC V5, aptX Adaptive, SBC)
- 연결이 끊기거나 절전 모드에서 깨어나면 **자동으로 다시 연결**
- **창, 트레이, 명령줄** ([사용법](usage))
- **헤드폰 제어**: 동기화되는 볼륨, 재생/일시 정지와 곡 이동 버튼 ([사용법](usage#headphone-buttons))
- **장치별 설정**: 오디오 장치마다 코덱과 소스를 따로 저장
- **연결 품질과 Wi-Fi 채널 회피** ([사용법](usage#link-quality))
- 오디오 장치 연결이 끊길 때까지 기다리는 **자동 업데이트** ([사용법](usage#updates))
- 버그 보고용 **진단**
- **12개 언어**: 영어, 일본어, 중국어 간체, 중국어 번체, 한국어, 독일어, 프랑스어, 스페인어, 우크라이나어, 러시아어, 튀르키예어, 포르투갈어(브라질)
- **LE Audio** (실험적) ([사용법](usage#le-audio))

## 작동 방식

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["시스템 루프백"]
    s2["가상 장치"]
    s3["응용 프로그램 (프로세스 루프백)"]
    s1 & s2 & s3 --> cap["WASAPI 루프백 캡처 (PCM)"]
    cap --> enc["오디오 인코더:<br>LDAC / aptX 계열 / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack: A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → USB Bluetooth 어댑터"]
    usb -.-> hp["헤드폰"]
```

BlueCaster는 Windows Bluetooth 스택을 거치지 않습니다. [BTstack](https://github.com/bluekitchen/btstack)이 WinUSB로 USB 어댑터를 직접 제어합니다. 창을 닫아도 오디오는 멈추지 않습니다([아키텍처](architecture)).

## 더 보기

- **[검증된 하드웨어](hardware)**: Sony WH-1000XM4, EarFun Air Pro 4+, TP-Link UB500, 노트북 내장 Bluetooth 등 사용자가 시험한 어댑터와 헤드폰
- **[끊김과 연결 문제](wireless)**: 문제를 보고하기 전에 확인할 항목
- **[함께 쓰는 도구](works-with)**: 이어폰 제어 앱 같은 타사 앱
- **[고급 기능과 개발자 모드](advanced)**: 전문가용 도구, 진단, 개발자 기능
