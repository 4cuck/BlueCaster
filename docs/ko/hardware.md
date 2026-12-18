---
title: 검증된 하드웨어
layout: default
parent: 홈
nav_order: 2.5
---

# 검증된 하드웨어
{: .no_toc }

BlueCaster에서 사용해 본 어댑터와 헤드폰입니다. 관리자의 테스트 결과와 사용자 보고를 정리했습니다.

| 표시 | 의미 |
|:--|:--|
| ✅ | 작동 |
| ⚠️ | 제한이 있거나 일부만 작동 |
| ❌ | 작동하지 않음 |
| ❓ | 확인되지 않음 |

{: .note }
다른 하드웨어를 사용해 보셨나요? [이슈](https://github.com/SeiyaFunaokaJP/BlueCaster/issues)(코덱은 [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11))로 알려 주세요. **진단 > 진단 정보 복사**로 복사한 텍스트도 붙여 주세요.

## 목차
{: .no_toc .text-delta }

1. TOC
{:toc}

## Bluetooth 어댑터

| 어댑터 | 칩 | USB ID | 종류 | 결과 | 참고 | 출처 |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | USB 동글 | ✅ 가장 많이 테스트됨 | 펌웨어 `rtl8761bu`. LE Audio 미지원 | 관리자; [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| 범용 RTL8761B 동글 | Realtek RTL8761BU | 0BDA:A729 | USB 동글 | ✅ | 펌웨어 `rtl8761bu`. LE Audio 미지원 | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66), [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| 노트북 내장 Realtek RTL8852BE | Realtek RTL8852BU | 0BDA:4853 | 내장 | ✅ | 펌웨어 `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | USB 동글 | ✅ | 펌웨어 파일 불필요 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek RTL8761C | 0B05:1D70 | USB 동글 | ✅ | LE Audio와 Auracast(동시에 최대 2개 브로드캐스트) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek RTL8761C | 0B05:1BEF | USB 동글 | ✅ | LE Audio(마이크 포함) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| "Realtek Bluetooth 6.0" 동글 | Realtek RTL8761B | 0BDA:A760 | USB 동글 | ✅ | LE Audio 미지원 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek RTL8761C | 7392:F611 | USB 동글 | ✅ | 펌웨어 파일 불필요. LE Audio와 Auracast(공개 브로드캐스트만 확인) | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| CSR8510 A10 동글 | CSR8510 | 0A12:0001 | USB 동글 | ✅ | 펌웨어 파일 불필요 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | 내장 | ✅ | AAC와 LDAC. 펌웨어는 linux-firmware `intel/`의 `ibt-0180-0041` 또는 `ibt-1040-0041`(로그에 파일 이름 표시) | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261), [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | 내장 | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | 내장 | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | 내장 | ✅ | 펌웨어는 MediaTek의 Windows 드라이버에서 읽음. LE Audio는 아직 불안정 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | 내장 | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| "MA530" 어댑터 | 알 수 없음 | – | USB 동글 | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3), [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| UGREEN Bluetooth 5.4 및 6.0 동글 | 알 수 없음 | – | USB 동글 | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

BlueCaster가 내장 어댑터를 사용하는 동안에는 Windows에서 Bluetooth를 쓸 수 없습니다. Qualcomm 어댑터는 아직 보고가 없습니다. [권장 어댑터](setup#adapters)를 참고하세요.

## 헤드폰 {#headphones}

| 헤드폰 | 어댑터 | 코덱 | 참고 | 버전 | 출처 |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps(최대 96 kHz) · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | 이 모델은 aptX 미지원. 멀티포인트를 켜면 LDAC을 쓸 수 없음 | 1.0 – 2.0 | 관리자 |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps, 48 kHz / 24비트 | Windows 10 22H2 | 1.0.12, 1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | 내장 RTL8852BU | ✅ LDAC 990 kbps, 48 kHz / 24비트(5분간 손실 패킷 없음) | 헤드폰의 LE Audio를 끄세요. 처음 연결할 때는 페어링 모드를 사용하세요 | 2.0.1, 2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | 내장 Intel 9560 | ✅ LDAC 990 kbps, 48 kHz / 24비트 | ABR 끔 | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | 내장 Intel AX211 | ✅ SSC 192 kbps, 48 kHz / 24비트 · ✅ AAC · ✅ SBC | 이어폰이 96 kHz 모드를 알리지 않음 | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1, 2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | "MA530" | ✅ aptX | aptX Adaptive는 아직 시험하지 않음 | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| LHDC V5 헤드폰 (모델 미상) | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | 헤드폰 앱에서 192 kHz 모드로 설정하세요. 96 kHz 모드에서는 400 kbps까지만 받음 | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz(10분간 손실 패킷 없음) | BlueCaster가 Hi-Res를 켜고 다시 연결함. Hi-Res가 없으면 이어폰이 48 kHz, 400 kbps까지만 허용 | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | 이어폰 앱에서 Hi-Res를 켜세요. 1000 kbps에서 패킷이 누락됨(근처 Wi-Fi 때문일 가능성이 높음) | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC (무음) | AAC 수정([#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89))은 이 모델에서 아직 확인되지 않음 | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43), [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | 프로필에서 LDAC을 선택하면(자동 선택 끔) BlueCaster가 이어폰을 "음질 우선"으로 바꿈. 아직 확인되지 않음. L2HC(독자 코덱) 미지원 | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | 일부 연결에서만 LDAC. Huawei 코덱(0x027D/0x4C36) 미지원 | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | 프로필에서 LDAC을 선택하세요(자동 선택 끔). 2.4 GHz Wi-Fi가 혼잡하면 AFH를 수동으로 공유기 채널에 맞추세요 | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB (듀얼 골드 라벨) | CSR8510 A10 | ✅ SBC · ❓ LDAC | LDAC 수정은 아직 확인되지 않음 | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | LDAC이 가장 안정적이었음. LHDC V5는 가끔 끊길 수 있음 | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | 알 수 없음 | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | 알 수 없음 | ✅ 재생됨 (코덱 알 수 없음) | BlueCaster에서 소음 제어 미지원 | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | 알 수 없음 | ✅ LDAC · ❌ LHDC V3 | 다른 코덱도 모두 작동함. LDAC에는 FiiO 베타 펌웨어가 필요함. 오픈 소스 인코더가 없어 LHDC V3는 미지원 | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ 게임 모드(48 kHz, 6.25 ms, 채널당 138 kbps) | 소음 제어도 작동함. 짧게만 테스트함 | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ 게임 모드 | 게임 모드를 선택해도 일반 10 ms 프레임으로 연결됨. 짧게만 테스트함 | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | 이어폰에서 LE Audio를 켜야 함. 짧은 끊김 있음. 이 이어폰의 LE Audio 자체가 불안정함 | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## 아직 검증되지 않음

- **실제 헤드폰에서의 코덱**: Opus, Opus 05, FastStream
- **LE Audio** (실험적): 실제 어댑터에서는 아직 불안정
- **ARM64용 Windows**와 **Windows 10에서의 v2 이상**

[BlueCaster 테스트 방법](advanced#test-equipment)도 참고하세요.
