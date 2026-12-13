---
title: ホーム
layout: default
nav_order: 11
has_children: true
has_toc: false
---

# BlueCaster

Windows 向け Bluetooth A2DP オーディオストリーミングツール（全コーデック対応）
{: .fs-6 .fw-300 }

BlueCaster は、**LDAC@96 kHz**、**LHDC V5@192 kHz**、**aptX Adaptive** などの Hi-Fi コーデックで、ヘッドホンやイヤホンに音声を送信します。これらのコーデックは Windows 単体では使えません。

- **今ある Bluetooth をそのまま使えます。** 手ごろな USB ドングルでも、多くのノート PC に内蔵されている Intel・Realtek・MediaTek の Bluetooth でも動作します。アダプターはワンクリックで Windows に戻せます。
- **必要なときだけ動くヘッドセットマイク。** マイクはアプリが録音している間だけオンになるので、それ以外の時間は音楽を本来の音質で聴けます。ノイズ抑制も備えています。
- **追加のツールは不要です。** BlueCaster がアプリの中でアダプターを準備します。

![BlueCaster の「コーデック」画面。Sony WH-1000XM4 に LDAC 990 kbps / 96 kHz で送信中で、Windows のクイック設定の上に BlueCaster のカードが表示されている](../images/app_sample.png)

[セットアップ](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## 対応コーデック

| コーデック | ビットレート | サンプルレート | ビット深度 | レイテンシー |
|:-----------|:-------------|:---------------|:-----------|:-------------|
| LHDC V5 | 400/500/900/1000 kbps、ABR 160--400 kbps | 44.1/48/96/192 kHz | 16/24 bit | -- |
| LDAC | 330/660/990 kbps | 44.1--96 kHz | 16/24/32 bit | 約 200 ms |
| aptX Adaptive | 265/427 kbps（96 kHz: 646） | 48/96 kHz | 24 bit | -- |
| Opus | 256 kbps | 48 kHz | 16 bit | -- |
| aptX HD | 576 kbps | 44.1/48 kHz | 24 bit | 約 150 ms |
| aptX | 352/384 kbps | 44.1/48 kHz | 16 bit | -- |
| aptX Low Latency | 352 kbps | 44.1/48 kHz | 16 bit | 約 32 ms |
| AAC | 最大 256 kbps | 44.1/48 kHz | 16 bit | 約 150 ms |
| SBC XQ | 約 385/505/552 kbps | 44.1/48 kHz | 16 bit | 約 150 ms |
| SBC | 最大約 345 kbps | 44.1/48 kHz | 16 bit | 約 150 ms |
| FastStream | 198/216 kbps | 44.1/48 kHz | 16 bit | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bit | -- |
| SSC | 192 kbps（96 kHz: 584）、ABR で 88 まで（96 kHz: 152） | 44.1/48/96 kHz | 16/24 bit | -- |
| LC3（LE Audio） 🧪 | 1 チャネルあたり 32--124 kbps | 16/24/32/48 kHz | 16 bit | 約 140 ms |
| LC3 LL（LE Audio GMAP） 🧪 | 1 チャネルあたり 64--96 kbps | 32/48 kHz | 16 bit | 約 30 ms |

レイテンシーは一般的な目安で、BlueCaster で測定した値ではありません。

### プラットフォーム別のコーデック対応（ヘッドホンへの送信）

| コーデック | Windows 10 標準 | Windows 11 標準 | Ubuntu 標準（PipeWire） | **BlueCaster**（Windows 10 / 11） |
|:-----------|:---------------:|:---------------:|:-----------------------:|:-----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus（Android の A2DP Opus） | ❌ | ❌ | ✅ PipeWire 1.2 以降 | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅（ヘッドホンが受け付ける場合） |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅（音楽のみ。手動で選んだ場合） |
| Opus 05（PipeWire 独自の Opus） | ❌ | ❌ | ✅（相手も PipeWire の場合のみ） | ✅（開発者モード、[詳細](advanced#opus-05)） |
| SSC（Galaxy Buds 向けの Samsung のコーデック） | ❌ | ❌ | ❌ | 🧪（手動で選んだ場合、[詳細](advanced#ssc)） |
| LC3（LE Audio） | ❌ | ✅ LE Audio 対応のハードウェアのみ | ✅ | 🧪（[詳細](usage#le-audio)） |

✅ 対応 · 🧪 実験的 · ❌ 非対応。「標準」は、BlueCaster を使わない OS 自身の Bluetooth オーディオを指します。Ubuntu の列は Ubuntu 26.04 での対応状況です。

{: .note }
**クラシック aptX だけが必要なら**、Windows がすでに対応しているので、BlueCaster は不要です。

### コーデックについての補足

| コーデック | 補足 |
|:--|:--|
| LHDC V5 | 1000 kbps / 192 kHz で確認済み。ロッシーのみで、LHDC V2/V3 とロスレスモードには非対応。自動選択では最上位 |
| aptX Adaptive | 48 kHz、24 bit（44.1 kHz の音声も 48 kHz で送信）。高音質は 427 kbps で ABR 対応、低遅延は 265 kbps。手動で選び、ヘッドホンが対応していれば 96 kHz（646 kbps）。実際のヘッドホンで確認済み（[詳細](usage#aptx-compatibility)） |
| Opus | Android の A2DP Opus。48 kHz、ステレオ 256 kbps。自動選択では aptX Adaptive の次 |
| SBC XQ | Sony WH-1000XM4 で確認済み（552 kbps）。ヘッドホンが拒否した場合は SBC で接続 |
| FastStream | 音楽のみ。自動選択では選ばれない |
| SSC | Galaxy Buds 向け。Galaxy Buds 2 で確認済み（48 kHz、24 bit、192 kbps）。自動選択では選ばれない |

{: .warning }
**Opus・Opus 05・FastStream** は、実際のヘッドホンではまだ検証していません。

## オーディオキャプチャモード

| モード | BlueCaster が送る音 | 用途 |
|:-------|:-----|:-----|
| **既定のデバイス** | 既定の再生デバイスのすべての音 | シンプルな構成。すべての音をヘッドホンに送る |
| **仮想デバイス** | VB-CABLE や VoiceMeeter などの仮想オーディオデバイス | 一部のアプリだけを Bluetooth に送り、ほかの音はスピーカーから出す |
| **アプリ** | 1 つのアプリの音（Windows 11 / Windows 10 2004 以降） | 1 つのアプリ、またはイコライザーアプリの出力を送る |

**既定のデバイス** では、PC のスピーカーからも音が出続けます。詳しくは[キャプチャモード](usage#capture-modes)を参照してください。

## 主な機能

- **コーデックの自動選択**と、不安定な接続のための ABR（LDAC、LHDC V5、aptX Adaptive、SBC）
- **自動再接続**: 接続が切れたときと、スリープから復帰したとき
- **ウィンドウ・トレイ・コマンドライン**（[使い方](usage)）
- **ヘッドホン操作**: 音量の連動、再生/一時停止と曲送り・曲戻しのボタン（[使い方](usage#headphone-buttons)）
- **デバイスごとの設定**: オーディオデバイスごとにコーデックとソースを保存
- **通信品質と Wi-Fi チャネルの回避**（[使い方](usage#link-quality)）
- **自動更新**: オーディオデバイスが切断されるまで待ってから更新（[使い方](usage#updates)）
- **診断**: 不具合報告用
- **12 言語**: 英語、日本語、中国語（簡体字 / 繁体字）、韓国語、ドイツ語、フランス語、スペイン語、ウクライナ語、ロシア語、トルコ語、ポルトガル語（ブラジル）
- **LE Audio**（実験的）（[使い方](usage#le-audio)）

## 動作の仕組み

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["システムループバック"]
    s2["仮想デバイス"]
    s3["アプリ（プロセスループバック）"]
    s1 & s2 & s3 --> cap["WASAPI ループバックキャプチャ (PCM)"]
    cap --> enc["オーディオエンコーダー:<br>LDAC / aptX 系 / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack: A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → USB Bluetooth アダプター"]
    usb -.-> hp["ヘッドホン"]
```

BlueCaster は Windows の Bluetooth スタックを使いません。[BTstack](https://github.com/bluekitchen/btstack) が WinUSB を通して USB アダプターを直接制御します。ウィンドウを閉じても音は止まりません（[アーキテクチャ](architecture)）。

## その他のページ

- **[検証済みの機器](hardware)**: Sony WH-1000XM4、EarFun Air Pro 4+、TP-Link UB500、ノート PC の内蔵 Bluetooth など、ユーザーが試したアダプターとヘッドホン
- **[音切れと接続の問題](wireless)**: 問題を報告する前に行う確認
- **[連携するツール](works-with)**: イヤホンの操作アプリなど、サードパーティのアプリ
- **[詳細設定と開発者モード](advanced)**: 上級者向けのツール、診断、開発者向けの機能
