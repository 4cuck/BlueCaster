---
title: アーキテクチャ
layout: default
parent: ホーム
nav_order: 4
---

# アーキテクチャ
{: .no_toc }

## 目次
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## 概要 {#overview}

BlueCaster は、カーネルドライバーを使わずに、Windows で高音質の Bluetooth コーデックを使えるようにします。

- **コーデック**: LHDC V5、LDAC、aptX Adaptive、aptX HD、aptX Low Latency、aptX、Opus、AAC、SBC XQ、SBC。LE Audio の LC3 にも実験的に対応しています。
- **Windows 標準の Bluetooth スタック**: A2DP で対応するのは、SBC、クラシック aptX、AAC（Windows 11 のみ）だけです。BlueCaster がそれ以外のコーデックを追加します。
- **トランスポート**: **BTstack + WinUSB**。すべてユーザーモードで動作するので、ドライバー署名は不要です。
- **言語**: BlueCaster 2.0 は Rust で書かれています。
  - 置き換えられない C ライブラリ（BTstack と各コーデックのエンコーダー）はソースからビルドし、小さな FFI クレートを通して呼び出します。
  - それ以外は、SBC エンコーダーも含めてすべて Rust です。

## プロセス {#processes}

BlueCaster は、最大 3 つのプログラムで構成されます。

| プログラム | 動いている間 | 役割 |
|:--------|:-----|:-----|
| `bluecaster-core.exe` | BlueCaster の実行中（ウィンドウ、スタートメニュー、**Windows 起動時に開始** から起動） | Bluetooth、音声の取り込みとエンコード、プロファイルと設定、トレイのアイコンとそのメニュー、IPC サーバー。`--cli` を付けると、同じコアをコンソールで動かします |
| `bluecaster.exe` | ウィンドウを開いている間だけ（最後のウィンドウを閉じてから 3 分で終了） | メインウィンドウとトレイのフライアウト（Rust、GPUI）。独自の状態は持ちません |
| `bluecaster-driver.exe` | ドライバーの変更やキーの取り込みのときだけ、管理者権限（UAC）で短時間 | アダプターへの WinUSB の割り当て、元のドライバーへの復元、または Windows の Bluetooth がそのアダプター用に保持しているリンクキーの読み取り（`windows-keys`）を行い、終了します |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TB
    ui["bluecaster.exe:<br>ウィンドウと<br>トレイのフライアウト<br>（GPUI）"]
    src["Windows の音声:<br>システムループバック /<br>仮想デバイス / アプリ単位"]
    subgraph core["bluecaster-core.exe"]
        ctl["トレイのメニュー /<br>IPC サーバー / CLI (--cli)"] --> svc["コアサービス:<br>接続の状態機械、コーデック選択、<br>プロファイル、再接続"]
        svc --> cap["WASAPI キャプチャ"]
        cap -- PCM --> enc["エンコード経路:<br>LDAC / aptX 系 / LHDC V5 /<br>Opus / AAC / SBC"]
        enc --> bt["BTstack:<br>HCI / L2CAP / AVDTP /<br>A2DP / AVRCP"]
    end
    ui <-->|"ユーザーごとの<br>名前付きパイプ"| ctl
    src --> cap
    bt -->|"WinUSB (nusb)"| usb["USB Bluetooth アダプター<br>（WinUSB ドライバー）"]
    usb -. Bluetooth .-> hp["ヘッドホン / スピーカー"]
    usb -.-|SetupAPI| drv["bluecaster-driver.exe（昇格）:<br>WinUSB の割り当て / 復元、<br>Windows のリンクキーの読み取り"]
```

- **コアは Windows サービスではありません。**
  - コアは、サインインしたユーザーの通常のプロセスとして動きます。WASAPI ループバックで取り込むのが、そのユーザーのセッションの音声だからです。
  - セッションごとの mutex でインスタンスを 1 つに制限しています。コアをもう一度起動すると、ウィンドウが開きます。
- **トレイはコアが管理します。**
  - トレイアイコンの右クリックメニュー（開く、最初の 10 台のデバイス、切断、終了）は、ウィンドウを起動せずにすぐ開きます。
  - 左クリックでは、設定に応じてフライアウトかメインウィンドウが開きます。
- **ウィンドウは状態を表示するだけです。**
  - ウィンドウは、コアの状態のスナップショットを受け取り、その後は変化だけを受け取ります。
  - ウィンドウを閉じても、ウィンドウがクラッシュしても、音は止まりません。
  - 閉じたウィンドウは非表示になるだけなので、トレイからすぐに開き直せます。
- **コマンドラインも同じコアを使います。** `bluecaster-core.exe --cli` は、トレイと IPC なしでコアを動かします。エミュレーターテストもこのモードを使います。

## トランスポート: BTstack + WinUSB {#transport-btstack--winusb}

BlueCaster は Windows の Bluetooth スタックをまったく使わず、USB Bluetooth アダプターと直接通信します。

- **WinUSB**: Microsoft 署名済みの汎用 USB ドライバーです。
- **BTstack**: ソースが公開された Bluetooth スタック（非商用ライセンス）です。BTstack が、HCI、L2CAP、AVDTP、A2DP をユーザーモードで実装します。

**利点**:
- ドライバー署名のコストが不要
- テスト署名モードが不要
- Secure Boot の無効化が不要
- すべてのコードがユーザーモードで動作（デバッグが容易）

**トレードオフ**:
- 専用の USB Bluetooth アダプターが必要（Windows の内蔵 Bluetooth とは別）
- アダプターが WinUSB を使っている間、Windows 自身の Bluetooth はそのアダプターを使えない
- デバイスは USB アダプターでの検索（GAP inquiry）で見つけるか、ユーザーがアドレスを手入力する

**動作の流れ**:
1. ユーザーが USB Bluetooth アダプターに WinUSB を割り当てる。アプリで（**アダプター > WinUSB ドライバーに置き換える**、[ドライバーの割り当て](#driver-assignment)を参照）、または Zadig で
2. `hci-transport` クレートが `nusb` を使い WinUSB 経由でアダプターを開いて、BTstack の HCI トランスポートとして接続する
3. BTstack が HCI コマンドを送って Bluetooth コントローラーを初期化する
4. Realtek、Intel、Broadcom のアダプターでは、必要に応じて BlueCaster がファームウェアをアップロードする
5. BTstack が ACL 接続を確立し、L2CAP チャネル（PSM 0x0019）を開く
6. AVDTP シグナリングでリモートの SEP を検出し、コーデックをネゴシエーションする
7. エンコードした音声を、L2CAP 上の AVDTP メディアパケットとして送る

```mermaid
sequenceDiagram
    participant App as BlueCaster (BTstack)
    participant Ad as USB アダプター
    participant Sink as ヘッドホン
    App->>Ad: WinUSB で開く、<br>HCI リセット / 初期化
    opt Realtek、Intel、Broadcom
        App->>Ad: ファームウェアのアップロード
    end
    App->>Sink: ACL 接続
    Note over App,Sink: 初回の接続は SSP Just Works<br>（リンクキーを保存）
    App->>Sink: L2CAP チャネル、PSM 0x0019<br>（AVDTP シグナリング）
    App->>Sink: AVDTP DISCOVER / GET_CAPABILITIES
    Sink-->>App: ストリームエンドポイントとコーデック
    App->>Sink: SET_CONFIGURATION<br>（選んだコーデック）、OPEN、START
    loop ストリーミング中
        App->>Sink: L2CAP 上の AVDTP メディアパケット
    end
```

### USB の復旧処理 {#usb-recovery-steps}

USB トランスポートには、v1 で実機のアダプターに必要だった復旧処理がそのまま入っています。これにより、次のセッションはアイドル状態のコントローラーから始められます。

- アダプターを開くときに、イベントと ACL のパイプをリセットする
- 失敗したイベントの読み取りを再試行する
- HCI コマンドにタイムアウトを設ける
- アダプターを閉じるときに HCI Reset を送る（ブートローダーのままのコントローラーを除く）

## クレート構成 {#crate-structure}

コードは 1 つの Cargo workspace（リポジトリ直下の `Cargo.toml`）で、5 つの層に分かれています。

- 各層は、下の層にだけ依存します。
- **ライブラリ**: `app/src/crates/`。
- **プログラム**: `app/src/core`、`app/src/ui`、`app/src/driver`。
- 取り込んだ `aptx-adaptive` クレートは `codec` のパス依存で、workspace には含めていません。
- `unsafe` コードを含められるのは `*-sys` クレートと `win-sys` だけです。それ以外のクレートには `#![forbid(unsafe_code)]` が付いています。

| 層 | クレート | 役割 |
|:------|:------|:-----|
| 1. FFI | `btstack-sys` | BTstack を `cc`（MSVC）でビルドし、手書きの FFI 宣言と安全なラッパー、`btstack_config.h` を持つ。BTstack を呼べるのはランループのスレッドだけで、`!Send` の `Stack` トークンでこれを強制する |
| 1. FFI | `ldac-sys`、`openaptx-sys`、`fdkaac-sys`、`lhdcv5-sys`、`opus-sys`、`lc3-sys` | C のエンコーダーをビルドして提供する。ライブラリごとに 1 クレートにして、それぞれのライセンスを分けておく |
| 1. FFI | `win-sys` | Rust のライブラリがない Win32 API: MMCSS、既定のオーディオデバイス（IPolicyConfig）、WLAN API（AFH）、電源通知、Run キー、メディアキー、パイプの DACL、昇格、WinUSB ドライバーの割り当て（SetupAPI）、Windows 自身の Bluetooth（その無線、ペアリング済みのデバイス、リンクキー） |
| 2. 部品 | `hci-transport` | `nusb` による HCI over USB（"H2"）と、仮想コントローラー（`tools/emu`）への H4 over TCP |
| 2. 部品 | `aptx-adaptive` | Rust の aptX Adaptive エンコーダー（AKS-Logic/aptx-adaptive-linux から取り込み、MIT） |
| 2. 部品 | `codec` | `Encoder` トレイト、SBC エンコーダー（Bluedroid 版の Rust 移植）、C エンコーダーの安全なラッパー、Codec Information の解析とコーデックの選択 |
| 2. 部品 | `audio-capture` | `wasapi` クレートによる WASAPI キャプチャ: システムループバック、仮想デバイス、アプリ単位（プロセスループバック）。デバイスとアプリの一覧、テストトーン、アプリごとの音量（音量ミキサー） |
| 2. 部品 | `pcm-link` | 2 つのプロセス間での PCM の受け渡し: 共有メモリ上のロックフリーのリングと、起床用のイベント |
| 2. 部品 | `voice-link` | ヘッドセットマイクの音声（開発者モード）: 選んだ出力デバイスへのモノラル PCM の再生（WASAPI）、上り方向のためのキャプチャのモノラル化、SCO ペイロード上の音声コーデック CVSD / mSBC / LC3-SWB |
| 2. 部品 | `le-audio` | LE Audio: BTstack にも Windows にも依存しないロジック（Assigned Numbers、LTV、PACS / ASCS の PDU、プリセット、CSIP / VCP / MCP / CCP のモデル） |
| 3. エンジン | `session-host` | セッションに結び付いた処理（デバイスの一覧、キャプチャ、再生）を、1 つの窓口 `SessionHost` の裏で動かす。コアのプロセス内か、名前付きパイプでつないだセッションエージェント（`--session-agent`）で動く |
| 3. エンジン | `bt-host` | BTstack を専用スレッドで動かし、コマンドと型付きイベントで操作する: GAP、A2DP Source、AVRCP、SDP、パススルー用の RFCOMM チャネル（`rfcomm.*`）、リンクキー、デバイスの SDP サービス、AFH、ファームウェアの読み込みとチップのローダー（`bringup`）、チップのプローブとチップスクリプト、HCI キャプチャ（`.pklg`）、LE Audio（`le/`） |
| 3. エンジン | `pipeline` | PCM のリング、形式変換、ダウンミックス、エンコード、メディアペイロード、送信ペース、ABR |
| 4. コア | `bluecaster-core`（ディレクトリ `core`） | 状態機械、再接続、スリープと復帰、プロファイル、設定と v1 からの移行、音量の連動、出力のミュート、更新チェック、Realtek のファームウェアのダウンロード、受信機テストのクライアント、統計、ベンダーのプロトコル（`vendor/`） |
| 4. コア | `ipc` | コアとウィンドウで共有するプロトコルの型（serde。TypeScript の型は `ts-rs` で生成）とパイプのフレーム |
| 4. コア | `ui-model` | ウィンドウ本体から切り離した、ウィンドウのロジック: ウィンドウから見たコアの状態、翻訳、表示の書式、各画面のルール。すべて通常の `cargo test` でテストできる |
| 4. コア | `ui-host` | ウィンドウのプロセスの、UI 以外の処理: コアとの接続、アプリ内の更新（署名は `minisign-verify` で確認）、サービスのアドオン、多重起動の防止、ログ |
| 5. プログラム | `bluecaster-core-exe`（`app/src/core`） | `bluecaster-core.exe`: コア、トレイ（`tao` のイベントループ上の `tray-icon`）、IPC サーバー、`--cli` |
| 5. プログラム | `bluecaster-ui`（`app/src/ui`） | `bluecaster.exe`: GPUI（`gpui-kit`）で作った画面、コントロール、テーマと、トレイのフライアウトのウィンドウ |
| 5. プログラム | `bluecaster-driver`（`app/src/driver`） | `bluecaster-driver.exe`: 昇格ヘルパー |

## 音声の経路とスレッド {#audio-path-and-threads}

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    out["システムの音声出力<br>（ループバック / 仮想デバイス / アプリ単位）"]
    out --> cap["capture スレッド:<br>WASAPI、イベント駆動（通常 float32、44.1–96 kHz）"]
    cap -->|"ロックフリーのリング<br>（PCM）"| enc["encode スレッド:<br>形式変換、ダウンミックス、エンコーダー、<br>メディアペイロード + RTP ヘッダー、ABR"]
    enc -->|"ロックフリーのリング<br>（パケット）"| stack["bt-runloop スレッド: BTstack → AVDTP → L2CAP → HCI"]
    stack --> usb["hci-transport → WinUSB → USB Bluetooth アダプター → 無線"]
    usb -.-> hp["ヘッドホン / スピーカー"]
```

| スレッド | 優先度 | 仕事 |
|:-------|:---------|:-----|
| capture | MMCSS "Audio" | WASAPI を読む。無音の区間は無音で埋める |
| encode | MMCSS "Pro Audio" | エンコーダーの入力形式に変換し、エンコーダーのブロック単位でエンコードし（残りは次の回へ）、フレームをメディアペイロードに詰める。約 10 ms ずつ処理して、パケットを均等に送り出す |
| bt-runloop | -- | BTstack のランループ。L2CAP が送れる状態になるたびに、キューのパケットを送る。送信キュー（64 パケット）は、パケットを入れるたびに、100 ms（アダプターがパケットを破棄しない場合は 350 ms）待ったパケットを古い順に捨てる。フラッシュ可能（flushable）なのはメディアチャネルのパケットだけで、100 ms 以内に届けられなかったパケットはアダプターが破棄する |
| USB | -- | WinUSB の転送: 各 IN パイプ（イベント、ACL データ）で 3 本の読み取りを並行して待ち、書き込みはコマンド用と ACL データ用に 1 つずつ（同時に最大 8 本の転送） |
| core | 通常 | 状態機械、IPC（tokio。RFCOMM パススルーの接続ごとのキュー）、設定、統計（4 Hz）、更新チェック |

- **メモリの確保もロックもなし**: 配信が始まったあとの音声の経路では、メモリの確保もロックも行いません。
- **統計**: アトミックなカウンターで、コアが 1 秒に 4 回読み取ります。
- **BTstack へのアクセス**: BTstack はスレッドセーフではないので、ほかのスレッドはコマンドを送り、bt-runloop スレッドがそれを実行します。

## コアと IPC {#core-and-ipc}

ウィンドウとコアは、ユーザーごとの名前付きパイプ `\\.\pipe\bluecaster-<user SID>` で通信します。パイプの DACL はそのユーザーだけを許可します。メッセージは、長さを先頭に付けた JSON フレームです。

### 接続の流れ {#connection-sequence}

1. ウィンドウが `hello { protocol, client }` を送ります。
   - プロトコルのバージョンが違う場合、コアは `reject` で応答します。ウィンドウは、2 つのプログラムのバージョンが異なることを表示します。
   - それ以外の場合、コアは `welcome { protocol, server, features }` で応答します。`features` は、プロトコルへの追加（`rfcomm`）を示します。
2. コアが `snapshot` を送ります。状態全体（アダプター、デバイス、ストリーム、プロファイル、設定、更新）とリビジョン番号です。
3. 以降、コアは変化を `event` で送ります。リビジョンを取りこぼした場合、ウィンドウはスナップショットを取得し直します。
4. 操作は `request { id, method, params }` で送り、`response { id, result | error }` が返ります。メソッドのグループは `state.*`、`stream.*`、`device.*`、`profile.*`、`settings.*`、`adapter.*`、`audio.*`、`diag.*`、`receiver.*`、`rfcomm.*`、`app.*` です。

### エラー、購読、ほかのクライアント {#errors-subscriptions-and-other-clients}

- **ほかのプログラム**も同じパイプを使います。[連携（IPC）](integration)を参照してください。
- **古いパイプ名**: 3.0.0 より前のバージョンでは、パイプの名前は `\\.\pipe\a2dpwb-<user SID>` でした。コアは 3.0.0 のリリース後も少なくとも 6 か月は、その名前でも待ち受けます。
- **エラー**は文章ではなく、パラメーター付きのコード（例: `adapter.driver_missing`）で返します。ウィンドウがそれを翻訳し、メッセージの横に対処方法を表示します。
- **高頻度のデータ**（通信品質、ログ）は、画面が購読している間だけ送ります。

### 接続の状態機械 {#connection-state-machine}

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting: 開始
    Connecting --> Streaming: ストリーム開始
    Connecting --> Idle: 停止
    Connecting --> Error: 初期化 / 接続 /<br>コーデックの失敗
    Streaming --> Reconnecting: 接続断
    Reconnecting --> Streaming: 再接続成功
    Reconnecting --> Error: 再接続失敗
    Streaming --> Idle: 停止
    Error --> Connecting: 再度開始
```

| 状況 | 試行回数 |
|:----------|:---------|
| 接続の失敗 | 最大 3 回 |
| リンクの切断 | 最大 3 回 |
| スタックの再起動後のリンクの切断（スリープのあと、またはアダプターが動かなくなったあと） | 最大 10 回 |

PC がスリープに入るときは、コアは切れたリンクを失敗と数えずに BTstack を停止します。PC の復帰後に、コアが再接続します。

## ドライバーの割り当て {#driver-assignment}

Windows 8 以降には、Microsoft 署名済みの WinUSB ドライバー（`winusb.inf`）が標準で入っています。`bluecaster-driver.exe` は、デバイス マネージャーの「ドライバーの更新 > 一覧から選択 > WinUsb デバイス」と同じ操作を、SetupAPI で行います。

1. デバイスインスタンス ID でアダプターを開きます。
2. `Device Parameters` に `DeviceInterfaceGUIDs` の値を書き込み、WinUSB がデバイスインターフェイスを登録できるようにします。
3. `%SystemRoot%\INF\winusb.inf` の "WinUsb Device" のモデルを選び、`DiInstallDevice` でインストールします。
   - 標準の署名済みドライバーなので、証明書はインストールしません。
   - これに対して Zadig / libwdi は、生成した INF を自己署名の証明書で署名します。
4. **復元**: デバイスを削除（`DiUninstallDevice`）して再列挙します。
   - Windows が、最も順位の高いドライバー（通常は `BthUSB` かメーカーのドライバー）を選び直します。
   - 割り当て前のドライバーは設定フォルダー（`driver\`）に記録しておき、復元後の結果と照合します。
   - `restore --records <folder>` は、記録のあるアダプターを 1 回の昇格でまとめて復元します。アンインストーラーは、ユーザーに確認したうえでこれを使います。

**昇格**:
- コアが管理者として動くことはありません。
- 割り当てと復元のときは、コアが UAC の確認付きでヘルパーを起動し（`ShellExecuteEx` の "runas"）、ヘルパーが返す JSON の結果を読みます。
- アダプターとそのドライバーの一覧表示には、昇格は不要です。

```mermaid
sequenceDiagram
    participant Core as bluecaster-core
    participant Drv as bluecaster-driver（昇格）
    participant Win as Windows (SetupAPI)
    Core->>Drv: UAC のプロンプトで起動
    alt 割り当て
        Drv->>Win: Device Parameters に<br>DeviceInterfaceGUIDs
        Drv->>Win: winusb.inf<br>（WinUsb Device）をインストール
    else 復元
        Drv->>Win: デバイスを削除して再列挙
        Win->>Win: 最適なドライバーを選び直す
    end
    Drv-->>Core: 結果（JSON）
```

## 主要モジュール {#key-modules}

### コーデックの選択（`codec::caps`） {#codec-choice-codeccaps}

`codec::caps` は、リモートが提示する内容を読み、どのコーデック、サンプルレート、音質で配信するかを決めます。

- **リモートの能力**: 標準の SBC と AAC の要素、ベンダーコーデックを解析します。
  - aptX LL は、両方の Vendor ID で認識します。
  - aptX Adaptive は R1 と R2 のシンクで認識し、48 kHz ステレオでのみ使えます。
- **コーデックの選択**: 自動では、リモートが提示するコーデックのうち最も音質の高いものを選びます。
  - 要求したコーデックをリモートが提示しない場合は、自動で選ばれるコーデックに置き換えます。プロファイルでは（issue #86 以降）常にこのフォールバックを行います。コマンドラインでは `--fallback` のときだけフォールバックし、それ以外はエラーにします。
  - リモートが提示していないのにカードで選んだコーデック（プロファイルの `codec_forced`）は、フォールバックなしでそのまま要求します（`RemoteCaps::forcing`）。
  - リモートの通知より多くの選択肢をカードに表示しているコーデック（`unlisted_options`）は、`RemoteCaps::unlisted` から設定します。
- **自動選択の設定**（`auto_codec`、**コーデック > 対応するコーデックのうち最も音質の高いものを自動で選ぶ**）: この設定がオンの間、すべての A2DP プロファイルを、自動の既定の設定を使って自動として配信します。
  - schema 5 以降は、すべてのデバイスで 1 つの設定です。
  - デバイスに選んだコーデックは、設定がオフのときのためにプロファイルに残ります。
- **コーデックの順番**: ユーザーがデバイスのカードをドラッグして決めた順番に従います（プロファイルの `codec_order`。`codec::AutoOrder`。空なら音質の高い順）。
  - この順番は、自動の選択と、選んだコーデックのフォールバックに使います（自動選択がオンの間も）。
  - FastStream、Opus 05、SSC は、自動の選択にもフォールバックにもなりません。
- **aptX 系のサンプルレート**: リモートが通知するレートから 44.1 / 48 kHz を選びます。キャプチャのリサンプリングは WASAPI が行います。
  - aptX Adaptive は 48 kHz を使います。96 kHz を選び、音質が High で、シンクが 96 kHz を通知する R2 のシンクなら 96 kHz を使います。
- **サンプルレートが自動のとき**（自動選択がオンのときも）: 48 kHz を要求します。シンクが 48 kHz を通知していなければ、コーデックごとの選択処理が、シンクの通知するレートから最良のものを選びます（issue #86: シンクが通知する最高のレートでも、Windows のミックスのレートでもない）。
- **音質**: プロファイルの音質を、そのコーデックが持つ段階に対応させます（`Quality::for_codec`、issue #86）。

  | コーデック | 音質 |
  |:------|:----------|
  | LDAC | High / Medium（`sq`）/ Low（`mq`） |
  | LHDC V5 | High / Medium-High（`mhq`）/ Medium（`sq`）/ Low（`mq`） |
  | aptX Adaptive | High / Low Latency |
  | ほかのすべてのコーデック | High（デバイスが受け付ける最高のビットレート） |

  そのコーデックにもうない音質（aptX Adaptive の Standard / Mobile、AAC の下位の段階）は High として扱います。
- **記録した能力**: デバイスが提示した各コーデックについて、デバイスが通知した内容を記録します（`KnownCodecs.caps`: サンプルレート、ビット深度、最大ビットレート。`RemoteCaps::listed_*`）。コーデックの設定では、その値だけを選べます。SBC の bitpool の範囲は以前から記録しています。

<details markdown="1">
<summary>2.0.2 のベータからの更新</summary>

2.0.2 のベータでは、すべてのデバイスに共通のコーデックの順番が settings.json の `auto_order` にありました。この設定は現在は無視します。

</details>

### Bluetooth ホスト（`bt-host`） {#bluetooth-host-bt-host}

**責務**:

- **スタック**
  - USB（または TCP）の HCI トランスポートで、BTstack を専用スレッドで動かす
  - ストリームエンドポイントの登録: ベンダーコーデック（LDAC、aptX HD、aptX、aptX LL、LHDC V5、FastStream、Opus、Opus 05、aptX Adaptive、SSC）と SBC（SBC XQ も使う）、AAC。合わせて 12 個（BTstack の `MAX_NR_AVDTP_STREAM_ENDPOINTS`）
  - SDP レコードの登録: A2DP Source、AVRCP Controller、AVRCP Target。その設定がオンの間は、バッテリー残量のためだけに HFP Audio Gateway も
- **接続**
  - SSP ペアリングの管理（Just Works、General Bonding。リンクキーを永続化）
  - 接続がタイムアウトしたら半開きの接続を切断し、再試行できるようにする
  - 失敗した接続を再試行し（最大 3 回）、原因（応答なし、無通信のリンク、相手からの切断、認証）を区別する
  - デバイス側にもうないリンクキーは削除して、ペアリングし直す
  - デバイス検索のための GAP inquiry
- **音声の操作と通信品質**
  - AVRCP の絶対音量とヘッドホンのボタン
  - AFH のホストチャネル分類と、通信品質の表示のための RSSI / AFH の読み取り
- **ファームウェアの読み込み**
  - Realtek と Broadcom は BTstack のチップセットドライバーで行う
  - Intel（レガシーと TLV のブートローダー）は、共通のチップローダーのインターフェイス（`bringup`）上の Rust のコードで行う
  - 読み込みの進捗は、アダプターの起動中にアダプター画面に表示する
- **開発者モード**
  - チップのプローブ: アダプターが標準の読み取りコマンドに何を答えるか。`logs\probe\` に JSON のレポートを保存する
  - チップスクリプト: テキストで書いた要求を、WinUSB のアダプターで実行する
  - 接続中のデバイスが公開する SDP サービス
- **HCI キャプチャ**（`.pklg`）。接続中にキャプチャを始めた場合も、接続時のやり取りを含める

**使用している主な BTstack API**:
- `a2dp_source_create_stream_endpoint()` — コーデックのエンドポイントを登録
- `a2dp_source_establish_stream()` — A2DP シンクに接続
- `a2dp_source_set_config_other()` — ベンダー固有のコーデックを設定
- `a2dp_source_stream_send_media_payload_rtp()` — エンコードした音声を RTP ヘッダー付きで送信（LDAC、aptX HD、AAC、SBC、SBC XQ、LHDC V5、Opus）
- `a2dp_source_stream_send_media_packet()` — RTP ヘッダーなしの生のメディアパケット（aptX、aptX LL、FastStream）、または BlueCaster 自身の RTP ヘッダー付きのメディアパケット（aptX Adaptive）を送信

### 音声の取り込み（`audio-capture`） {#audio-capture-audio-capture}

Windows Audio Session API（WASAPI）で、音声をリアルタイムに取り込みます。

- **ソース**: 既定の出力デバイスのシステムループバック、選んだ（仮想）デバイスのループバック、またはアプリとその子プロセスのプロセスループバック（Windows 10 build 19041 以降）
- **形式**: デバイスの共有モードのミックスフォーマット（通常は float32）で渡します。エンコーダー向けの変換は pipeline が行います。
- **アプリのモード**: アプリの起動を待ち、アプリが再起動しても取り込みを再開します。
- **アプリの音量**（`mixer`）: Windows の音量ミキサーと同じように、既定の出力でのアプリの音量とミュートを設定します。
  - セッションの音量は、ループバックのキャプチャに反映されます。
  - システムループバックでの配信中に、コアがその出力をミュートしている間（`bluecaster-core::mute_output`）も同様です。

### ベンダーのプロトコル（`bluecaster-core::vendor`） {#vendor-protocols-bluecaster-corevendor}

イヤホンによっては、純正アプリがイヤホン独自の RFCOMM サービスでモードを切り替えるまで、特定のコーデックやビットレートを提示しません。ベンダーごとのモジュールが、BlueCaster のリンクを使って同じ切り替えを行います。対象のイヤホンは、Device ID レコードにあるメーカーの ID で判別します。Device ID レコードがないイヤホンは、そのメーカーのイヤホンだけが持つサービスで判別します。デバイス名はユーザーが変更できるため、判別には使いません。

| ベンダー | 動作するとき | モジュールが行うこと |
|:-------|:----------|:---------------------|
| **Huawei / Honor** | プロファイルが LDAC を要求していて、イヤホンが LDAC を通知しないとき。自動のときは行わない | イヤホンの「音質優先」モードをオンにして、接続し直す。それでも LDAC が出てこなければ、もともとこのモードがオフだったイヤホンではオフに戻す |
| **OPPO** | LHDC V5 で配信するとき（選んだときも自動のときも） | イヤホンに 1 回だけ Hi-Res を要求し、その後に通知される内容を読むために 1 回だけ接続し直す。結果はデバイスのコーデックの情報（`device_codecs.json`）と一緒に記録され、`device.forget_codecs` で消すまで残る |

**開発者 > ストリーム > ベンダー** では、各モジュールを使う条件（自動、常に、使わない）を変更でき、ベンダーごとのオプションも設定できます。

### ペアリング（`link_keys`、`win-sys::bt_keys`） {#pairings-link_keys-win-sysbt_keys}

- **リンクキー**は `link_keys.txt` に保存します。
- **Windows からの取り込み**: デバイスを追加するとき、BlueCaster が使用中のアダプター用に Windows の Bluetooth スタックが保持していたキーを、コアが取り込めます。
  - `bluecaster-driver.exe windows-keys` がキーを読み取ります（UAC の確認は 1 回）。
  - BlueCaster がすでに持っているキーは、そのまま残します。
  - 取り込んだオーディオデバイスは、Windows での名前で保存します。
- **開発者モード**では、デバイスのリンクキーと、デバイスが公開する SDP サービスを表示します。

#### 鍵のファイルの暗号化 {#key-file-encryption}

- `pairing\` の鍵のファイル（リンクキー、LE のボンディング情報、コーディネートセット、Windows から引き継いだ LE のキー、置き換えた Windows のキー）は、DPAPI で Windows のユーザーごとに暗号化します（`win-sys::dpapi`）。
- ほかのユーザーは読み取れません。ファイルを別の PC にコピーしても、その PC では読み取れません。
- 以前のバージョンの平文のファイルは、読み込んだあと暗号化して書き直します。
- 復号できないファイルは `<名前>.undecryptable` として残し、そのデバイスはペアリングし直します。
- BTstack の LE の TLV は、BlueCaster 自身が保持します（`btstack-sys` の `TlvStore`。内容は `btstack_tlv_windows` が書いていたものと同じ）。
- 復元のときに管理者権限のヘルパーが読む `keys_for_windows.json` は、平文のままです。ヘルパーが別の管理者アカウントで動くことがあるためです。このファイルはヘルパーの終了時に削除します。

### オーディオエンコーダー {#audio-encoders}

| エンコーダー | ライブラリ | ビットレート | 特徴 |
|---------|---------|---------|----------|
| LHDC V5 | lhdcv5-enc（AOSP エンコーダーの C 移植） | 400/500/900/1000 kbps（Low/Medium/Medium-High/High）、シンクが通知する最大以下、ABR 160–400 kbps | 16/24 bit、5 ms フレーム、2 バイトのメディアペイロードヘッダー、RTP ヘッダー。シンクが通知していれば低遅延（20 ms ではなく 10 ms ごとにエンコード。ABR がオフなら、下記のキューガードも加わる） |
| LDAC | libldac (AOSP) | 330/660/990 kbps | High/Medium/Low（HQ/SQ/MQ）モード、ABR |
| aptX Adaptive | aptx-adaptive（AKS-Logic/aptx-adaptive-linux の純 Rust のエンコーダー、MIT） | High 427 kbps、Low Latency 265 kbps（R2 のシンク: 270）。ABR で 364/318 に下がる（R2: 270/204） | 48 kHz ステレオ（選んだときは、96 kHz を通知する R2 のシンクへ High で 96 kHz: 646/340/255 kbps）、24 bit。メディアパケット 1 つにコーデックのパケット 1 つ、BlueCaster 自身の RTP ヘッダー付き。High で ABR。自動では LHDC V5 と LDAC の次に選ぶ |
| Opus | libopus 1.6.1 | 256 kbps（ステレオ。モノラルは半分） | Android の A2DP Opus: 48 kHz、20 ms フレーム（シンクが 10 ms だけならそれ）、メディアペイロードに収まる上限付きの制約付き VBR、1 パケットに 1 フレーム、1 バイトのメディアペイロードヘッダー、RTP ヘッダー |
| SSC | ssc-enc（オープンソースの SSC エンコーダー。libopus 1.1 の CELT がベース） | 192 kbps（96 kHz: 584）。ABR で 128/88 に下がる（96 kHz: 291/152）。無制限フラグのないシンクへは最大 128 | Samsung Scalable / Seamless Codec: 44.1/48 kHz 16 bit、48 kHz 24 bit、96 kHz 24 bit、ステレオ。864 サンプルのフレームで、4 バイトのヘッダーがビットレートを示す。1 パケットに 1 フレーム（291 kbps と 152 kbps では 2 フレーム）、メディアペイロードヘッダーなし、RTP ヘッダー（タイムスタンプはパケット数を数える） |
| aptX HD | libopenaptx | 576 kbps | 24 bit 入力、固定レート、RTP ヘッダー |
| aptX | libopenaptx | 352/384 kbps（44.1/48 kHz） | 16 bit ステレオ、RTP ヘッダーなし |
| aptX LL | libopenaptx | 352 kbps | 約 32 ms の遅延、RTP ヘッダーなし、パケットは約 7.5 ms 以下 |
| AAC | fdk-aac | 最大 256 kbps（シンクが通知するビットレート以下） | AAC-LC、LATM トランスポート |
| SBC XQ | 同じ SBC エンコーダー | 約 385/505/552 kbps | デュアルチャネル、bitpool 47 / 43（44.1 / 48 kHz、High）。シンクの SBC がデュアルチャネルと 29 以上の bitpool を許すときだけ（bitpool は PipeWire と同じくシンクの最大で抑える）。SBC のストリームエンドポイント、メディアペイロードヘッダー、RTP ヘッダーを共用 |
| SBC | Bluedroid エンコーダーの Rust 移植 | 最大約 345 kbps | A2DP の必須のベースライン。C 版とビット単位で一致（すべての設定でテスト） |
| FastStream | 同じ SBC エンコーダー | 198/216 kbps（44.1/48 kHz） | CSR のベンダーコーデック、音楽の方向のみ（音声の戻りのチャネルなし）: SBC ジョイントステレオ bitpool 29、フレームを 72 バイトに埋め、1 パケットに 3 フレーム、メディアペイロードヘッダーも RTP ヘッダーもなし（PipeWire と同じ）。自動では選ばない |

#### LHDC V5 のキューガード {#lhdc-v5-queue-guard}

低遅延がオンで、ABR がオフのときに働きます。

- **下げる**: 送信キューのパケットが 1 秒間の平均で 12 個以上の間、エンコーダーはビットレートを 1 段下げます（1000、900、500 kbps の順。間隔は 2 s 以上）。
- **上げる**: 落ち着いた状態が 1 分続くと、エンコーダーは 1 段上げます。
- **待ち時間の延長**: 上げた段が 30 s もたなければ、次に上げるまでの待ち時間を 2 倍にします（最長 10 分）。

#### LHDC V5 の ABR {#lhdc-v5-abr}

- **段階**: Android と同じ段階で、160〜400 kbps です（96 kHz と 192 kHz では 256〜400 kbps）。
- **下げる**: Android と同じです。4 パケット送るごとに、送信キューの平均が 0 を超えていれば、ビットレートを最も低い段階まで下げます。
- **配信の開始時**: 配信の最初の 3 s は、キューの平均が 4 パケット以上のときだけビットレートを下げます。
- **上げる**: BlueCaster 独自の方法です。Android は 1 段階ごとに 3000 パケット（約 1 分）待ちます。BlueCaster は、キューが空の状態が 5 s 続くごとに 1 段階上げます。
- **再試行**: キューが詰まった段階は、SBC と同じ待ち時間のあとに再試行します。待ち時間は 10 s で、その段階で詰まるたびに 2 倍になり、最長 2 分です。

#### 拡張 ABR {#extended-abr}

開発者モードの `abr_extended` です。

- **LHDC V5**:
  - 400 kbps より上に、エンコーダーのレート（480 / 500、900、1000 kbps）の段階が加わります。上限はシンクの最大と MTU です。
  - ABR は、引き続き 400 kbps から始まります。
  - 400 kbps より上では、キューの平均が 1 秒間で 12 パケット以上になると 1 段階下げ、次に下げるまで 1 s 待ちます。
  - 400 kbps より上では、キューに 3 パケットまでたまっていても上げます。
  - これより短いバーストは、このレートでは普通のことなので、詰まりとは数えません。
  - 400 kbps 以下では、引き続き Android と同じく最も低い段階まで下げます。
- **LDAC**: libldac の ABR をそのまま使い、独自の上げ方を加えます。
  - キューが空のまま 1 秒経つごとに、段階（MQ、396、492 kbps、SQ、HQ）を 1 つ上げます。
  - SBC と同じ方法で、詰まった段階を記憶します。

#### エンコーダーのインターフェイス {#encoder-interface}

- すべてのエンコーダーは `codec::Encoder` トレイトを実装しています。エンコーダーは、入力の PCM 形式と 1 回の呼び出しで使うフレーム数を示し、コーデックのフレームを返します。
- libopenaptx は、4 ステレオサンプル単位でパックされた 24 bit リトルエンディアン PCM を受け取ります。
  - aptX のラッパーが、16 bit または 32 bit のサンプルをこの形式に変換します。
  - モノラルの入力は、両チャネルに複製します。

## ベンダーコーデックの情報要素 {#vendor-codec-information-elements}

標準以外のコーデックは、AVDTP で Vendor Specific として登録します。

| コーデック | Vendor ID | Codec ID |
|-------|-----------|----------|
| LHDC V5 | Savitech (0x0000053A) | 0x4C35 |
| LDAC | Sony (0x0000012D) | 0x00AA |
| aptX Adaptive | Qualcomm (0x000000D7) | 0x00AD |
| Opus | Google (0x000000E0) | 0x0001 |
| aptX HD | Qualcomm (0x000000D7) | 0x0024 |
| aptX | APT (0x0000004F) | 0x0001 |
| aptX Low Latency | CSR (0x0000000A) または Qualcomm (0x000000D7) | 0x0002 |
| FastStream | CSR (0x0000000A) | 0x0001 |
| Opus 05 | The Linux Foundation（0x000005F1、PipeWire） | 0x1005 |
| SSC | Samsung (0x00000075) | 0x0103 |

AAC と SBC は、A2DP の仕様で定義された標準のコーデック ID を使います。

### 要素のサイズと構成 {#element-sizes-and-layout}

コーデック情報要素のサイズ（6 バイトの Vendor ID / Codec ID を含む）:

- **aptX**: 7 バイト（バイト 6 = サンプルレート / チャネルモード）
- **aptX HD**: 11 バイト（バイト 6 は aptX と同じ、加えて予約の 4 バイト）。ステレオが必須
- **aptX LL**: 8 バイト。シンクが拡張（"new caps"）フラグを立てていれば 17 バイト。
  - BlueCaster は aptX LL のエンドポイントを 1 つだけ登録し、シンクが使った Vendor ID でストリームを設定します。
- **LHDC V5**: 11 バイト（Android `a2dp_vendor_lhdcv5_constants.h`）。ステレオのみ。
  - バイト 6: サンプルレート（0x20 44.1k、0x10 48k、0x04 96k、0x01 192k）
  - バイト 7: ビット深度（0x04 16 bit、0x02 24 bit）と、シンクの最小 / 最大ビットレートの制限
  - バイト 8: コーデックのサブバージョン（0x01 = V5 ver.1）と 0x10 = 5 ms フレーム
  - バイト 9-10: オプションの機能（低遅延、ロスレス、JAS、AR、META）
  - LHDC V5 の設定で低遅延がオンになっていて、シンクが低遅延を通知していれば、BlueCaster は低遅延を要求します（バイト 9、0x40）。ほかの機能はどれも提示しません。
  - シンクのビットレートの制限は、Android と同じく設定にそのまま返し、エンコーダーにも適用します。
  - メディアパケットには 2 バイトのペイロードヘッダーが付きます: フレーム数 << 2（遅延のビットは 0）とシーケンス番号。
- **FastStream**: 8 バイト（PipeWire `a2dp_faststream_t`）。
  - バイト 6: 方向（0x01 シンク = 音楽、0x02 ソース = 音声）
  - バイト 7: 下位 4 ビットがシンクのレート（0x2 44.1k、0x1 48k）、上位 4 ビットがソースのレート（0x2 16k）
  - BlueCaster は音楽の方向だけを提示し、設定します。
- **Opus**: 7 バイト（Android `a2dp_vendor_opus_constants.h`）。
  - バイト 6: ビット 2..0 がチャネルモード（0x01 モノラル、0x02 ステレオ、0x04 デュアルモノラル）、ビット 4..3 がフレーム長（0x08 10 ms、0x10 20 ms）、ビット 7 が 48 kHz
  - BlueCaster はモノラルとステレオ、10 ms と 20 ms を提示し、20 ms ステレオで設定します（モノラルは、モノラルの入力をそれに対応するシンクへ送るときだけ）。
  - メディアパケットには、1 バイトのペイロードヘッダー（下位 4 ビットがフレーム数 1）に続けて Opus のパケットを 1 つ入れます。
- **aptX Adaptive**: 40 バイト。
  - BTstack の能力のイベントではシンクのコーデック情報が 30 バイトに切られますが、BlueCaster が使う値はすべてその中にあります。
  - SET_CONFIGURATION: 48 kHz でソースタイプ 2（ホストのエンコーダー: 再生のタイミングはシンク自身が決める）、ステレオ。
  - R1 のシンクにはシンク自身の目標遅延のバイトを返します。LL0 は少なくとも 80 ms に上げ、HQ の遅延が 0 なら 200 ms にします。
  - R2 のシンクには、ソース自身の R2 ブロックを送ります。

### RTP ヘッダー {#rtp-header}

**RTP ヘッダーの有無**:

| RTP ヘッダー | コーデック |
|:-----------|:-------|
| 12 バイトの RTP ヘッダー | LDAC、aptX HD、AAC、SBC、SBC XQ、LHDC V5、Opus |
| RTP ヘッダー **なし**（Android や PipeWire と同じ）。L2CAP MTU 全体を aptX のフレームに使える | aptX、aptX LL、FastStream |
| BlueCaster 自身の 12 バイトの RTP ヘッダー（BTstack は付けない） | aptX Adaptive |

**aptX Adaptive** は、メディアパケット 1 つにコーデックのパケットを 1 つ入れ、BlueCaster 自身の RTP ヘッダーを付けて送ります。

- ペイロードタイプ 96
- シーケンス番号はパケットごとに +1
- タイムスタンプ = パケットのチャネルあたりのサンプル数（時刻ではない）
- SSRC = シンクの遅延モード（HQ 0x000000A3、LL 0x000000A1）
- ペイロードは 16 ビット単位でバイトを入れ替えます。
- HQ のパケットは 656 バイト（12 ms）、LL のパケットは 348 バイト（10 ms）です。
- 自動選択では、クラシック aptX、Opus、AAC よりも優先し、LHDC V5 と LDAC の次に選びます（issue #86 の順番）。

## 設定とファイル {#settings-and-files}

すべてのファイルは、設定フォルダー `%APPDATA%\BlueCaster`（または環境変数 `BLUECASTER_CONFIG_DIR` で指定したフォルダー）に保存します。

| パス | 内容 |
|:-----|:---------|
| `settings.json` | アプリの設定。`schema_version` 付き。不明なキーも削除せずに残す |
| `ui-state.json` | 起動をまたいで残すウィンドウの状態: **後で** で先送りした更新、**対応しているコーデックのみ表示** の選択、閉じたお知らせ |
| `profiles.json` | プロファイル |
| `devices\devices.txt` | 既知のデバイス |
| `devices\le_audio_devices.txt` | LE Audio: デバイス一覧の LE Audio の項目 |
| `devices\le_audio_sets.txt` | LE Audio: 保存済みデバイスのコーディネートセット（メンバーのアドレスのみ。左右のイヤホンは 1 台のデバイスとして扱う） |
| `devices\device_codecs.json` | クラシックの各デバイスが前回の接続で提示した内容（と、OPPO のイヤホンに Hi-Res を求めたかどうか） |
| `pairing\link_keys.txt` | リンクキー。v1 や 2.0.x でペアリングしたヘッドホンは、ペアリングし直さずに再接続する |
| `pairing\le_audio_bonds.tlv`、`pairing\le_audio_csip.txt` | LE Audio: LE のボンディング情報（GATT サーバーが保持する CCC の値を含む）とコーディネートセット |
| `pairing\windows_le_keys.txt`、`pairing\replaced_windows_keys.json` | Windows から引き継いだ LE のキー（スタックが取り込むまで）と、**元のドライバーに戻す** で置き換えた Windows のキー |
| `adapters\adapter_caps.json` | スタックが各アダプターについて知ったこと（LE Audio への対応、アドレス、HCI のバージョン、Windows でのアダプターの名前） |
| `adapters\driver\<instance id>.json` | WinUSB を割り当てた各アダプターの、元のドライバー |
| `firmware\` | ファームウェアのファイル（`*.bin`、`*.hcd`、`ibt-*`。Intel のものは linux-firmware と同じ配置で `firmware\intel\` にも）。以前のバージョンが設定フォルダーに直接置いていたファイルはここに移す |
| `logs\<YYYY-MM-DD>\core.log`、`ui.log`、`driver.log` | コア、ウィンドウ、ドライバーのヘルパーのログ。1 日 1 フォルダー（UTC）。マスクはしない |
| `hci_<date>_<time>.pklg` | 自分で開始した HCI キャプチャ（診断）。ペアリングキーが含まれるため、診断パッケージには入らない |
| `logs\hci\*.pklg` | HCI キャプチャ: ストリームが失敗したときや接続が切れたときに書き出すフライトレコーダーのもの（最新の 10 個） |
| `logs\probe\` | チップのプローブとチップスクリプトのレポート（最新の 10 個） |
| `logs\crash\` | クラッシュレポート: クラッシュごとにミニダンプ（`*.dmp`）とテキストファイル（プログラムごとに最新の 5 個） |
| `logs\bundles\*.zip` | 診断パッケージ（最新の 3 個） |
| `backup\v1\` | v2 の初回起動時に一度だけ作る、v1 の設定のコピー |
| `backup\v2\` | 3.0.0 の初回起動時に一度だけ作る、2.0.x の設定とペアリングのコピー |
| `backup\profiles-before-codecs.json` | コーデック画面が 1 台のデバイスの複数のプロファイルを 1 つにまとめる前の `profiles.json`（一度だけ書き出す） |

### ほかのフォルダー {#other-folders}

- **プログラムのフォルダー**: `%LOCALAPPDATA%\BlueCaster\`。3 つのプログラム、アンインストーラー、`licenses\`（`licenses\README.txt`、`licenses\bluecaster\LICENSE...`、`licenses\third-party\...`）が入っています。
- **ファームウェアのダウンロードのキャッシュ**: `%TEMP%\bluecaster-cache`。

### 以前のバージョンからの更新 {#upgrading-from-earlier-versions}

- v1 と 2.0.x からあるファイルは、形式を変えていません。
- 2.0.x は `%APPDATA%\A2DPWB` を使っていました。3.0.0 は初回起動時にそのフォルダーの名前を変え、ファイルを上の表のフォルダーに振り分けます。

## ビルドシステム {#build-system}

- **Cargo** でプログラムをビルドします。CMake は不要です。
  - 各 `-sys` クレートが、`build.rs` で `extern/` の git サブモジュールにある C ライブラリを MSVC でコンパイルします。
  - CMake でビルドするのは、開発者向けツールの `tools/a2dp_decode` だけです。
- **ウィンドウ**もほかの部分と同じく Rust で書かれているので、`bluecaster.exe` は Cargo だけでビルドできます。
- **TypeScript の型**（サードパーティのツール向け）: `cargo test -p ipc export_bindings` が Rust の型から IPC プロトコルの TypeScript の型を生成し、`app/src/crates/ipc/bindings` に出力します。
- **言語ファイル**（`app/lang/*.json`）: ウィンドウとコアのトレイメニューの両方で使います。
- **リリース**: `installer/build-release.ps1` が、インストーラー（Inno Setup、`installer/BlueCaster.iss`）、ポータブル zip、更新用のマニフェストを作成します。[ビルド](building)を参照してください。

## 重要な注意事項 {#important-considerations}

- **アダプターの互換性**: Realtek（最も検証済み）、CSR、Intel、Broadcom、MediaTek など（[検証済みの機器](hardware)）。
  - Realtek のアダプターと、ブートローダーモードの Intel のアダプターは、起動時にファームウェアのアップロードが必要です。
  - 一部のアダプターは、ファームウェアによって出せるビットレートが制限されます。
  - Bluetooth 5.0 以上の USB アダプターは、一般に LDAC で安定して動作します。
- **ペアリング**: BlueCaster は SSP Just Works と General Bonding を使います。リンクキーはローカルのファイルに保存するか、そのアダプターについて Windows の Bluetooth から取り込みます。
- **2 つ目のアダプターを推奨**: Windows には内蔵の Bluetooth を残し、BlueCaster には専用の USB アダプターを使います。
- **自動のコーデック選択の優先順位**（音質順、issue #86）: LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC。
  - FastStream、Opus 05、SSC は、選んだときだけ使います。
  - 選んだコーデックをデバイスがもう提示しない場合は、デバイスごとの順番で、デバイスが提示する最初のコーデックにフォールバックします。
  - デバイスが提示していないのにカードで選んだコーデックは、そのまま要求します（`codec_forced`、フォールバックなし）。
