---
title: 検証済みの機器
layout: default
parent: ホーム
nav_order: 2.5
---

# 検証済みの機器
{: .no_toc }

BlueCaster で使われたアダプターとヘッドホンの一覧です。メンテナー自身のテストとユーザーの報告をもとにしています。

| マーク | 意味 |
|:--|:--|
| ✅ | 動作 |
| ⚠️ | 制限付き、または一部だけ動作 |
| ❌ | 動作しない |
| ❓ | 未確認 |

{: .note }
ほかの機器で試しましたか？ **診断 > 診断情報をコピー** のテキストを添えて、[issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues)（コーデックについては [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11)）で教えてください。

## 目次
{: .no_toc .text-delta }

1. TOC
{:toc}

## Bluetooth アダプター {#bluetooth-adapters}

| アダプター | チップ | USB ID | 種類 | 結果 | 備考 | 出典 |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | USB ドングル | ✅ 最も検証済み | ファームウェア `rtl8761bu`。LE Audio は不可 | メンテナー、[#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84)、[#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| 汎用 RTL8761B ドングル | Realtek RTL8761BU | 0BDA:A729 | USB ドングル | ✅ | ファームウェア `rtl8761bu`。LE Audio は不可 | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66)、[#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| ノート PC 内蔵の Realtek RTL8852BE | Realtek RTL8852BU | 0BDA:4853 | 内蔵 | ✅ | ファームウェア `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | USB ドングル | ✅ | ファームウェアのファイルは不要 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18)、[#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27)、[#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek RTL8761C | 0B05:1D70 | USB ドングル | ✅ | LE Audio と Auracast（同時ブロードキャストは 2 つまで） | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek RTL8761C | 0B05:1BEF | USB ドングル | ✅ | LE Audio（マイクも使える） | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| 「Realtek Bluetooth 6.0」ドングル | Realtek RTL8761B | 0BDA:A760 | USB ドングル | ✅ | LE Audio は不可 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek RTL8761C | 7392:F611 | USB ドングル | ✅ | ファームウェアのファイルは不要。LE Audio と Auracast（確認したのは公開ブロードキャストのみ） | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| CSR8510 A10 ドングル | CSR8510 | 0A12:0001 | USB ドングル | ✅ | ファームウェアのファイルは不要 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | 内蔵 | ✅ | AAC と LDAC。ファームウェアは linux-firmware の `intel/` の `ibt-0180-0041` または `ibt-1040-0041`（ファイル名はログに出る） | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261)、[#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | 内蔵 | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | 内蔵 | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | 内蔵 | ✅ | ファームウェアは MediaTek の Windows ドライバーから。LE Audio はまだ安定しない | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | 内蔵 | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| 「MA530」アダプター | 不明 | – | USB ドングル | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3)、[#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| UGREEN Bluetooth 5.4 / 6.0 ドングル | 不明 | – | USB ドングル | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

BlueCaster が内蔵アダプターを使っている間は、Windows の Bluetooth が使えません。Qualcomm のアダプターはまだ報告がありません。[推奨アダプター](setup#adapters)も参照してください。

## ヘッドホン {#headphones}

| ヘッドホン | アダプター | コーデック | 備考 | バージョン | 出典 |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps（最大 96 kHz） · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | この機種は aptX 非対応。マルチポイントがオンの間は LDAC が使えない | 1.0 – 2.0 | メンテナー |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps、48 kHz / 24 bit | Windows 10 22H2 | 1.0.12、1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18)、[#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | 内蔵 RTL8852BU | ✅ LDAC 990 kbps、48 kHz / 24 bit（5 分間、パケット損失 0） | ヘッドホンの LE Audio はオフにする。最初の接続にはペアリングモードを使う | 2.0.1、2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | 内蔵 Intel 9560 | ✅ LDAC 990 kbps、48 kHz / 24 bit | ABR オフ | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | 内蔵 Intel AX211 | ✅ SSC 192 kbps、48 kHz / 24 bit · ✅ AAC · ✅ SBC | イヤホンは 96 kHz のモードを提示しない | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B（0BDA:A729） | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1、2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | 「MA530」 | ✅ aptX | aptX Adaptive は未検証 | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| LHDC V5 対応ヘッドホン（機種不明） | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | ヘッドホンのアプリで 192 kHz モードにする。96 kHz モードでは 400 kbps しか受け付けない | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz（10 分間、パケット損失 0） | BlueCaster が Hi-Res をオンにして接続し直す。Hi-Res なしでは、イヤホンは 48 kHz と 400 kbps しか受け付けない | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | イヤホンのアプリで Hi-Res をオンにする。1000 kbps でパケットが欠落した（近くの Wi-Fi が原因と思われる） | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC（無音） | AAC の修正（[#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)）はこの機種では未確認 | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43)、[#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84)、[#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | プロファイルで LDAC を選ぶ（自動選択はオフ）と、BlueCaster がイヤホンを「音質優先」に切り替える。まだ未確認。L2HC（独自仕様）は非対応 | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B（0BDA:A760） | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC は一部の接続でだけ使える。Huawei のコーデック（0x027D/0x4C36）は非対応 | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B（0BDA:A760） | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | プロファイルで LDAC を選ぶ（自動選択はオフ）。混雑した 2.4 GHz の Wi-Fi 環境では、AFH を手動にしてルーターのチャネルに合わせる | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208)、[#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB（デュアルゴールドラベル） | CSR8510 A10 | ✅ SBC · ❓ LDAC | LDAC の修正は未確認 | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | 最も安定していたのは LDAC。LHDC V5 はランダムに途切れることがある | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | 不明 | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | 不明 | ✅ 再生可（コーデック不明） | BlueCaster ではノイズコントロール非対応 | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | 不明 | ✅ LDAC · ❌ LHDC V3 | ほかのコーデックもすべて動作。LDAC には FiiO のベータ版ファームウェアが必要。LHDC V3 はオープンソースのエンコーダーがないため非対応 | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ ゲームモード（48 kHz、6.25 ms、1 チャンネルあたり 138 kbps） | ノイズコントロールも動作。短時間しか試していない | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ ゲームモード | ゲームモードを選んでも、通常の 10 ms フレームで接続される。短時間しか試していない | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | イヤホン側で LE Audio をオンにする。短い途切れあり。このイヤホンの LE Audio 自体が不安定 | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## まだ検証していないもの {#not-verified-yet}

- **実際のヘッドホンでのコーデック**: Opus、Opus 05、FastStream
- **LE Audio**（実験的）: 実際のアダプターではまだ安定して動作しません
- **ARM64 版 Windows** と **v2 以降での Windows 10**

[BlueCaster のテスト方法](advanced#test-equipment)も参照してください。
