---
title: Mimari
layout: default
parent: Ana sayfa
nav_order: 4
---

# Mimari
{: .no_toc }

## İçindekiler
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Genel bakış

BlueCaster, yüksek kaliteli Bluetooth codec'lerini çekirdek modu sürücüsü olmadan Windows'a getirir.

- **Codec'ler**: LHDC V5, LDAC, aptX Adaptive, aptX HD, aptX Low Latency, aptX, Opus, AAC, SBC XQ ve SBC; ayrıca LE Audio üzerinden LC3 (deneysel).
- **Windows'un kendi Bluetooth yığını**: A2DP için yalnızca SBC, klasik aptX ve AAC'yi (yalnızca Windows 11'de) destekler. Diğer codec'leri BlueCaster ekler.
- **Aktarım**: **BTstack + WinUSB**. Her şey kullanıcı modunda çalışır, bu nedenle sürücü imzalamaya gerek yoktur.
- **Dil**: BlueCaster 2.0, Rust ile yazılmıştır.
  - Değiştirilemeyen C kitaplıkları (BTstack ve codec kodlayıcıları) kaynak koddan derlenir ve küçük FFI crate'leri üzerinden çağrılır.
  - SBC kodlayıcısı dahil geri kalan her şey Rust'tır.

## İşlemler

BlueCaster en fazla üç program olarak çalışır:

| Program | Ne zaman çalışır | Ne yapar |
|:--------|:-----|:-----|
| `bluecaster-core.exe` | BlueCaster çalıştığı sürece (pencere, Başlat menüsü veya **Windows ile başlat** tarafından başlatılır) | Bluetooth, ses yakalama ve kodlama, profiller ve ayarlar, bildirim alanı simgesi ve menüsü, IPC sunucusu. `--cli`, aynı çekirdeği bunun yerine bir konsolda çalıştırır |
| `bluecaster.exe` | Yalnızca bir pencere açıkken (son pencere kapatıldıktan 3 dakika sonra çıkar) | Ana pencere ve bildirim alanı açılır paneli (Rust, GPUI). Kendine ait durum tutmaz |
| `bluecaster-driver.exe` | Sürücü değişikliği veya anahtar içe aktarma için kısa süreliğine, yönetici haklarıyla (UAC) | Bir bağdaştırıcıya WinUSB atar, bağdaştırıcının önceki sürücüsünü geri yükler veya Windows Bluetooth'unun bir bağdaştırıcı için sakladığı bağlantı anahtarlarını okur (`windows-keys`), ardından çıkar |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TB
    ui["bluecaster.exe:<br>pencere ve bildirim alanı<br>açılır paneli<br>(GPUI)"]
    src["Windows sesi:<br>sistem geri döngüsü /<br>sanal cihaz /<br>tek uygulama"]
    subgraph core["bluecaster-core.exe"]
        ctl["Bildirim alanı menüsü /<br>IPC sunucusu / CLI (--cli)"] --> svc["Çekirdek hizmeti:<br>bağlantı durum makinesi,<br>codec seçimi, profiller,<br>yeniden bağlanma"]
        svc --> cap["WASAPI yakalama"]
        cap -- PCM --> enc["Kodlama hattı:<br>LDAC / aptX ailesi / LHDC V5 /<br>Opus / AAC / SBC"]
        enc --> bt["BTstack:<br>HCI / L2CAP / AVDTP /<br>A2DP / AVRCP"]
    end
    ui <-->|"kullanıcıya özel<br>adlandırılmış kanal"| ctl
    src --> cap
    bt -->|"WinUSB (nusb)"| usb["USB Bluetooth bağdaştırıcısı<br>(WinUSB sürücüsü)"]
    usb -. Bluetooth .-> hp["Kulaklık / hoparlör"]
    usb -.-|SetupAPI| drv["bluecaster-driver.exe<br>(yönetici haklarıyla):<br>WinUSB atama / geri yükleme,<br>Windows bağlantı anahtarlarını okuma"]
```

- **Çekirdek bir Windows hizmeti değildir.**
  - Çekirdek, oturum açmış kullanıcının sıradan bir işlemi olarak çalışır, çünkü WASAPI geri döngüsü o kullanıcının oturumundaki sesi yakalar.
  - Oturum başına bir mutex yalnızca tek bir örneğe izin verir. Çekirdek ikinci kez başlatıldığında pencere açılır.
- **Bildirim alanı çekirdeğe aittir.**
  - Bildirim alanı simgesinin sağ tık menüsü (aç, ilk 10 cihaz, bağlantıyı kes, çıkış) pencereyi başlatmadan anında açılır.
  - Sol tık, Ayarlar'a bağlı olarak açılır paneli veya ana pencereyi açar.
- **Pencere yalnızca durumu gösterir.**
  - Pencere, çekirdeğin durumunun bir anlık görüntüsünü, ardından her değişikliği alır.
  - Pencereyi kapatmak veya pencerenin çökmesi sesi durdurmaz.
  - Kapatma pencereyi yalnızca gizler, bu nedenle pencere bildirim alanından anında yeniden açılır.
- **Komut satırı aynı çekirdeği kullanır.** `bluecaster-core.exe --cli`, çekirdeği bildirim alanı ve IPC olmadan çalıştırır. Emülatör testi bu modu kullanır.

## Aktarım: BTstack + WinUSB

BlueCaster, Windows Bluetooth yığınını hiç kullanmaz ve doğrudan bir USB Bluetooth bağdaştırıcısıyla iletişim kurar.

- **WinUSB**: Microsoft'un imzalı genel USB sürücüsü.
- **BTstack**: kaynak kodu erişilebilir bir Bluetooth yığını (ticari olmayan lisans). BTstack; HCI, L2CAP, AVDTP ve A2DP'yi kullanıcı modunda uygular.

**Avantajlar**:
- Sürücü imzalama maliyeti yok
- Test imzalama modu gerekmez
- Secure Boot'u devre dışı bırakmak gerekmez
- Tüm kod kullanıcı modunda çalışır (hata ayıklama daha kolay)

**Dezavantajlar**:
- Ayrı bir USB Bluetooth bağdaştırıcısı gerekir (Windows'un yerleşik Bluetooth'undan bağımsız)
- Bağdaştırıcı WinUSB kullandığı sürece Windows'un kendi Bluetooth'u bu bağdaştırıcıyı kullanamaz
- USB bağdaştırıcısı cihazları bir taramayla (GAP inquiry) bulur veya kullanıcı cihazın adresini elle girer

**Nasıl çalışır**:
1. Kullanıcı bir USB Bluetooth bağdaştırıcısına uygulamada (**Bağdaştırıcılar > WinUSB sürücüsüyle değiştir**, bkz. [Sürücü atama](#driver-assignment)) veya Zadig ile WinUSB atar
2. `hci-transport` crate'i, bağdaştırıcıyı `nusb` ile WinUSB üzerinden açar ve HCI aktarımı olarak BTstack'e bağlar
3. BTstack, Bluetooth denetleyicisini başlatmak için HCI komutları gönderir
4. Realtek, Intel ve Broadcom bağdaştırıcılarına BlueCaster gerekirse üretici yazılımı yükler
5. BTstack bir ACL bağlantısı kurar ve L2CAP kanallarını açar (PSM 0x0019)
6. AVDTP sinyalleşmesi uzak cihazın SEP'lerini keşfeder ve codec üzerinde anlaşır
7. Kodlanmış ses, L2CAP üzerinden AVDTP medya paketleri olarak gönderilir

```mermaid
sequenceDiagram
    participant App as BlueCaster (BTstack)
    participant Ad as USB bağdaştırıcısı
    participant Sink as Kulaklık
    App->>Ad: WinUSB üzerinden açma,<br>HCI Reset / başlatma
    opt Realtek, Intel, Broadcom
        App->>Ad: Üretici yazılımı yükleme
    end
    App->>Sink: ACL bağlantısı
    Note over App,Sink: İlk bağlantıda SSP Just Works<br>(bağlantı anahtarı kaydedilir)
    App->>Sink: L2CAP kanalı, PSM 0x0019<br>(AVDTP sinyalleşmesi)
    App->>Sink: AVDTP DISCOVER / GET_CAPABILITIES
    Sink-->>App: Akış uç noktaları ve codec'ler
    App->>Sink: SET_CONFIGURATION<br>(seçilen codec), OPEN, START
    loop Akış sürerken
        App->>Sink: L2CAP üzerinden AVDTP medya paketleri
    end
```

### USB kurtarma adımları

USB aktarımı, gerçek bağdaştırıcıların v1'de ihtiyaç duyduğu kurtarma adımlarını korur. Böylece sonraki oturum boşta bir denetleyiciyle başlar:

- Bağdaştırıcıyı açarken olay ve ACL kanallarını sıfırlar
- Başarısız bir olay okumasını yeniden dener
- HCI komutlarına zaman aşımı uygular
- Bağdaştırıcıyı kapatırken HCI Reset gönderir (hâlâ önyükleyicisinde olan bir denetleyici hariç)

## Crate yapısı

Kod, beş katmandan oluşan tek bir Cargo çalışma alanıdır (`Cargo.toml` deponun kökünde).

- Her katman yalnızca altındaki katmanlara bağlıdır.
- **Kitaplıklar**: `app/src/crates/`.
- **Programlar**: `app/src/core`, `app/src/ui` ve `app/src/driver`.
- Depoya dahil edilmiş `aptx-adaptive` crate'i, `codec`'in yol bağımlılığıdır ve çalışma alanının dışında kalır.
- Yalnızca `*-sys` crate'leri ve `win-sys`, `unsafe` kod içerebilir. Diğer tüm crate'lerde `#![forbid(unsafe_code)]` bulunur.

| Katman | Crate | Ne yapar |
|:------|:------|:-----|
| 1. FFI | `btstack-sys` | BTstack'i `cc` (MSVC) ile derler; elle yazılmış FFI bildirimleri ve güvenli sarmalayıcılar, `btstack_config.h`. BTstack yalnızca kendi çalışma döngüsü iş parçacığında çağrılabilir; bunu `!Send` olan `Stack` belirteci zorunlu kılar |
| 1. FFI | `ldac-sys`, `openaptx-sys`, `fdkaac-sys`, `lhdcv5-sys`, `opus-sys`, `lc3-sys` | C kodlayıcılarını derler ve kullanıma sunar. Her kitaplık için ayrı bir crate vardır, böylece her lisans ayrı kalır |
| 1. FFI | `win-sys` | Rust kitaplığı olmayan Win32 API'leri: MMCSS, varsayılan ses cihazı (IPolicyConfig), WLAN API (AFH), güç bildirimleri, Run anahtarı, medya tuşları, kanalın DACL'si, yetki yükseltme, WinUSB sürücü ataması (SetupAPI) ve Windows'un kendi Bluetooth'u (radyoları, eşleştirilmiş cihazları ve bağlantı anahtarları) |
| 2. Bileşenler | `hci-transport` | `nusb` ile USB üzerinden HCI ("H2") ve sanal bir denetleyiciye (`tools/emu`) TCP üzerinden H4 |
| 2. Bileşenler | `aptx-adaptive` | Rust ile yazılmış aptX Adaptive kodlayıcısı (AKS-Logic/aptx-adaptive-linux'tan alınmıştır, MIT) |
| 2. Bileşenler | `codec` | `Encoder` trait'i, SBC kodlayıcısı (Bluedroid kodlayıcısının Rust'a aktarımı), C kodlayıcılarının güvenli sarmalayıcıları, Codec Information ayrıştırma ve codec seçimi |
| 2. Bileşenler | `audio-capture` | WASAPI yakalama (`wasapi` crate'i): sistem geri döngüsü, sanal cihaz, tek uygulama (işlem geri döngüsü); cihaz ve uygulama listeleri, test sesi, uygulama başına ses düzeyi (Ses karıştırıcısı) |
| 2. Bileşenler | `pcm-link` | İki işlem arasında PCM: paylaşılan bellekte kilitsiz bir halka arabellek ve bir uyandırma olayı |
| 2. Bileşenler | `voice-link` | Kulaklık seti mikrofonunun sesi (geliştirici modu): seçilen çıkış cihazına (WASAPI) çalınan mono PCM, yukarı bağlantı için monoya indirilen yakalama ve SCO yükleri üzerinden CVSD / mSBC / LC3-SWB ses codec'leri |
| 2. Bileşenler | `le-audio` | LE Audio: BTstack ve Windows olmadan mantık (atanmış numaralar, LTV, PACS / ASCS PDU'ları, ön ayarlar, CSIP / VCP / MCP / CCP modelleri) |
| 3. Motor | `session-host` | Oturuma bağlı işleri (cihaz listeleri, yakalama, çalma) tek bir cephe olan `SessionHost` arkasında, ya çekirdeğin işleminde ya da adlandırılmış kanal üzerinden oturum aracısında (`--session-agent`) çalıştırır |
| 3. Motor | `bt-host` | BTstack'i komutlar ve türü belirli olaylarla yönetilen kendi iş parçacığında çalıştırır: GAP, A2DP Source, AVRCP, SDP, doğrudan geçiş için RFCOMM kanalları (`rfcomm.*`), bağlantı anahtarları, bir cihazın SDP hizmetleri, AFH, üretici yazılımı yükleme ve yonga yükleyicileri (`bringup`), yonga yoklaması ve yonga betikleri, HCI yakalama (`.pklg`), LE Audio (`le/`) |
| 3. Motor | `pipeline` | PCM halka arabellekleri, biçim dönüştürme, kanal indirme, kodlama, medya yükleri, gönderim temposu, ABR |
| 4. Çekirdek | `bluecaster-core` (`core` klasörü) | Durum makinesi, yeniden bağlanmalar, uyku / devam etme, profiller, ayarlar ve v1'den geçiş, ses düzeyi eşitleme, çıkışı sessize alma, güncelleştirme denetimi, Realtek üretici yazılımı indirme, alıcı test istemcisi, istatistikler, üretici protokolleri (`vendor/`) |
| 4. Çekirdek | `ipc` | Çekirdek ve pencerenin paylaştığı protokol türleri (serde; TypeScript türleri `ts-rs` ile üretilir) ve kanal çerçeveleme |
| 4. Çekirdek | `ui-model` | Pencere olmadan pencerenin mantığı: çekirdeğin durumunun pencereden göründüğü hâli, çeviriler, biçimlendirme ve ekranların kuralları. Bunların tümünü düz `cargo test` kapsar |
| 4. Çekirdek | `ui-host` | Pencere işleminin arayüz dışı işleri: çekirdeğe bağlantı, uygulama içi güncelleştirmeler (imzalar `minisign-verify` ile denetlenir), hizmet eklentisi, tek örnek denetimi ve günlük |
| 5. Programlar | `bluecaster-core-exe` (`app/src/core`) | `bluecaster-core.exe`: çekirdek, bildirim alanı (`tao` olay döngüsü üzerinde `tray-icon`), IPC sunucusu, `--cli` |
| 5. Programlar | `bluecaster-ui` (`app/src/ui`) | `bluecaster.exe`: GPUI (`gpui-kit`) üzerine kurulu ekranlar, denetimler ve tema, ayrıca bildirim alanı açılır paneli |
| 5. Programlar | `bluecaster-driver` (`app/src/driver`) | `bluecaster-driver.exe`: yönetici haklarıyla çalışan yardımcı program |

## Ses yolu ve iş parçacıkları

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    out["Sistem ses çıkışı<br>(geri döngü / sanal cihaz /<br>tek uygulama)"]
    out --> cap["capture iş parçacığı:<br>WASAPI, olay güdümlü (genellikle float32, 44,1–96 kHz)"]
    cap -->|"kilitsiz halka<br>arabellek (PCM)"| enc["encode iş parçacığı:<br>dönüştürme, kanal indirme, kodlayıcı,<br>medya yükü + RTP üst bilgisi, ABR"]
    enc -->|"kilitsiz halka<br>arabellek (paketler)"| stack["bt-runloop iş parçacığı: BTstack → AVDTP → L2CAP → HCI"]
    stack --> usb["hci-transport → WinUSB → USB Bluetooth bağdaştırıcısı → radyo"]
    usb -.-> hp["Kulaklık / hoparlör"]
```

| İş parçacığı | Öncelik | İş |
|:-------|:---------|:-----|
| capture | MMCSS "Audio" | WASAPI'yi okur; sessiz aralıkları sessizlikle doldurur |
| encode | MMCSS "Pro Audio" | PCM'yi kodlayıcının giriş biçimine dönüştürür, tam kodlayıcı bloklarını kodlar (kalan kısım sonraki turu bekler) ve çerçeveleri medya yüklerine paketler. Paketlerin eşit aralıklarla gitmesi için yaklaşık 10 ms'lik turlarla çalışır |
| bt-runloop | -- | BTstack'in çalışma döngüsü; L2CAP gönderebildiği anda kuyruktaki bir paketi gönderir. Her paket kuyruğa eklendiğinde gönderim kuyruğu (64 paket), 100 ms (bağdaştırıcı paket atmıyorsa 350 ms) bekleyen paketleri en eskiden başlayarak atar. Yalnızca medya kanalının paketleri boşaltılabilir (flushable) olarak işaretlenir: bağdaştırıcı 100 ms içinde teslim edemediği paketi atar |
| USB | -- | WinUSB aktarımları: her IN kanalında (olaylar, ACL verileri) aynı anda üç okuma, komutlar için bir yazıcı ve ACL verileri için bir yazıcı (aynı anda en fazla 8 aktarım) |
| core | Normal | Durum makinesi, IPC (tokio; RFCOMM doğrudan geçişi için bağlantı başına kuyruklar), ayarlar, istatistikler (4 Hz), güncelleştirme denetimi |

- **Bellek ayırma ve kilit yok**: bir akış çalışmaya başladıktan sonra ses yolu bellek ayırmaz ve kilit almaz.
- **İstatistikler**: çekirdeğin saniyede dört kez okuduğu atomik sayaçlar.
- **BTstack erişimi**: BTstack iş parçacığı güvenli değildir, bu nedenle diğer iş parçacıkları BTstack'e bt-runloop iş parçacığında çalışan komutlar gönderir.

## Çekirdek ve IPC

Pencere, çekirdekle kullanıcının `\\.\pipe\bluecaster-<user SID>` adlandırılmış kanalı üzerinden iletişim kurar. Kanalın DACL'si yalnızca o kullanıcıya izin verir. İletiler, uzunluk önekli JSON çerçeveleridir.

### Bağlantı sırası

1. Pencere `hello { protocol, client }` gönderir.
   - Farklı bir protokol sürümüne sahip çekirdek `reject` ile yanıt verir. Pencere bu durumda iki programın farklı sürümlerden olduğunu bildirir.
   - Aksi hâlde çekirdek `welcome { protocol, server, features }` ile yanıt verir. `features`, protokole yapılan eklemeleri listeler (`rfcomm`).
2. Çekirdek bir `snapshot` gönderir: tüm durumu (bağdaştırıcı, cihazlar, akış, profiller, ayarlar, güncelleştirme) ve bir revizyon numarası.
3. Bundan sonra çekirdek değişiklikleri içeren `event` iletileri gönderir. Pencere bir revizyonu kaçırırsa yeni bir anlık görüntü ister.
4. Her eylem bir `request { id, method, params }` iletisidir ve `response { id, result | error }` ile yanıtlanır. Yöntem grupları şunlardır: `state.*`, `stream.*`, `device.*`, `profile.*`, `settings.*`, `adapter.*`, `audio.*`, `diag.*`, `receiver.*`, `rfcomm.*` ve `app.*`.

### Hatalar, abonelikler ve diğer istemciler

- **Diğer programlar** aynı kanalı kullanır; bkz. [Entegrasyon (IPC)](integration).
- **Eski kanal adı**: 3.0.0 öncesi sürümlerde kanalın adı `\\.\pipe\a2dpwb-<user SID>` idi. Çekirdek, 3.0.0'dan sonra en az 6 ay boyunca bu ada da hizmet verir.
- **Hatalar** metin değil, parametreli kodlardır (örneğin `adapter.driver_missing`). Pencere hataları çevirir ve çözümü iletinin yanında gösterir.
- **Yüksek hızlı veriler** (bağlantı kalitesi, günlük) yalnızca bir ekran bu verilere abone olduğu sürece gönderilir.

### Bağlantı durum makinesi

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting: Başlat
    Connecting --> Streaming: akış başladı
    Connecting --> Idle: durduruldu
    Connecting --> Error: başlatma / bağlantı /<br>codec hatası
    Streaming --> Reconnecting: bağlantı koptu
    Reconnecting --> Streaming: yeniden bağlandı
    Reconnecting --> Error: yeniden bağlanma<br>başarısız
    Streaming --> Idle: Durdur
    Error --> Connecting: Yeniden başlat
```

| Durum | Deneme sayısı |
|:----------|:---------|
| Başarısız bağlantı | En fazla 3 |
| Kopan bağlantı | En fazla 3 |
| Yığın yeniden başlatıldıktan sonra kopan bağlantı (uykudan sonra veya bir bağdaştırıcı çalışmayı bıraktıktan sonra) | En fazla 10 |

Bilgisayar uyku moduna geçtiğinde çekirdek, kopan bağlantıyı hata saymadan BTstack'i durdurur. Bilgisayar uyandıktan sonra çekirdek yeniden bağlanır.

## Sürücü atama {#driver-assignment}

Windows 8 ve sonraki sürümler, Microsoft tarafından imzalanmış WinUSB sürücüsünü (`winusb.inf`) içerir. `bluecaster-driver.exe`, Aygıt Yöneticisi'ndeki "Sürücüyü güncelleştir > Bilgisayarımdaki kullanılabilir sürücüler listesinden seçmeme izin ver > WinUsb Device" işleminin yaptığını SetupAPI üzerinden yapar:

1. Bağdaştırıcıyı cihaz örneği kimliğiyle açar.
2. WinUSB'nin bağdaştırıcı için bir cihaz arabirimi kaydetmesi amacıyla `Device Parameters` altına bir `DeviceInterfaceGUIDs` değeri yazar.
3. `%SystemRoot%\INF\winusb.inf` dosyasının "WinUsb Device" modelini seçer ve `DiInstallDevice` ile yükler.
   - Yerleşik sürücü imzalı olduğu için sertifika yüklenmez.
   - Zadig / libwdi ise ürettikleri INF'yi kendinden imzalı bir sertifikayla imzalar.
4. **Geri yükleme**: cihazı kaldırır (`DiUninstallDevice`) ve cihazları yeniden numaralandırır.
   - Windows, en yüksek dereceli sürücüyü yeniden seçer (normalde `BthUSB` veya üreticinin sürücüsü).
   - Bağdaştırıcının önceki sürücüsü ayarlar klasörüne (`driver\`) kaydedilir ve geri yüklemeden sonra sonuç bu kayıtla karşılaştırılır.
   - `restore --records <folder>`, kaydedilmiş tüm bağdaştırıcıları yönetici haklarıyla tek bir çalıştırmada geri yükler. Kaldırma programı bu komutu kullanıcıya sorduktan sonra kullanır.

**Yetki yükseltme**:
- Çekirdek hiçbir zaman yönetici olarak çalışmaz.
- Atama veya geri yükleme için çekirdek, yardımcı programı bir UAC istemiyle (`ShellExecuteEx` "runas") başlatır ve yardımcı programın JSON sonucunu okur.
- Bağdaştırıcıları ve sürücülerini listelemek için yönetici hakları gerekmez.

```mermaid
sequenceDiagram
    participant Core as bluecaster-core
    participant Drv as bluecaster-driver (yönetici haklarıyla)
    participant Win as Windows (SetupAPI)
    Core->>Drv: UAC istemiyle başlatma
    alt Atama
        Drv->>Win: Device Parameters altında<br>DeviceInterfaceGUIDs
        Drv->>Win: winusb.inf yükleme<br>(WinUsb Device)
    else Geri yükleme
        Drv->>Win: cihazı kaldırma<br>ve yeniden numaralandırma
        Win->>Win: en iyi sürücüsünü yeniden seçer
    end
    Drv-->>Core: sonuç (JSON)
```

## Temel modüller

### Codec seçimi (`codec::caps`)

`codec::caps`, uzak cihazın ne sunduğunu okur ve hangi codec, örnekleme hızı ve kaliteyle akış yapılacağına karar verir.

- **Uzak cihazın yetenekleri**: standart SBC ve AAC öğelerini ve üretici codec'lerini ayrıştırır.
  - aptX LL her iki üretici kimliğiyle de tanınır.
  - aptX Adaptive, R1 ve R2 alıcılarında tanınır ve yalnızca 48 kHz stereo ile kullanılabilir.
- **Codec seçimi**: Otomatik, uzak cihazın sunduğu codec'ler arasından ses kalitesi en yüksek olanı seçer.
  - Uzak cihaz istenen bir codec'i sunmuyorsa yerine Otomatik'in seçeceği codec geçer. Profiller her zaman bu şekilde geri döner (issue #86'dan beri). Komut satırı yalnızca `--fallback` ile geri döner, aksi hâlde hata bildirir.
  - Uzak cihaz sunmadığı hâlde kendi kartında seçilen bir codec (profilin `codec_forced` değeri) geri dönüş olmadan yine de istenir (`RemoteCaps::forcing`).
  - Kartı, uzak cihazın listelediğinden fazlasını sunan bir codec (`unlisted_options`), `RemoteCaps::unlisted` üzerinden yapılandırılır.
- **Otomatik seçim ayarı** (`auto_codec`, Codec'ler > En yüksek kaliteli codec'i otomatik seç): ayar açıkken her A2DP profili, Otomatik'in varsayılan ayarlarıyla Otomatik olarak akış yapar.
  - Şema 5'ten beri tüm cihazlar için tek bir ayardır.
  - Cihazın profili, ayar kapatıldığında kullanılmak üzere seçtiği codec'i saklar.
- **Codec sırası**: kullanıcının cihazın kartlarını sürükleyerek belirlediği sırayı izler (profilin `codec_order` değeri; `codec::AutoOrder`, boşsa en yüksek ses kalitesi önce).
  - Sıra hem Otomatik'in seçimi hem de seçilen bir codec'in geri dönüşü için geçerlidir; otomatik seçim açıkken de.
  - FastStream, Opus 05 ve SSC hiçbir zaman Otomatik tarafından seçilmez ve geri dönüş olarak kullanılmaz.
- **aptX ailesinin örnekleme hızı**: uzak cihazın bildirdiği hızlardan 44,1 veya 48 kHz. Yakalanan sesi WASAPI yeniden örnekler.
  - aptX Adaptive 48 kHz kullanır. 96 kHz seçildiğinde, kalite Yüksek olduğunda ve alıcı 96 kHz'i listeleyen bir R2 alıcısı olduğunda 96 kHz kullanır.
- **Örnekleme hızı Otomatik olarak ayarlandığında** (otomatik seçim açıkken de): 48 kHz istenir. Alıcı 48 kHz'i listelemiyorsa her codec'in seçicisi, alıcının listelediği en iyi hızı alır (issue #86: listelenen en yüksek hızı veya Windows karıştırma hızını değil).
- **Kalite**: profilin kalitesi, codec'in sunduğu düzeylere eşlenir (`Quality::for_codec`, issue #86):

  | Codec | Kalite düzeyleri |
  |:------|:----------|
  | LDAC | Yüksek / Orta (`sq`) / Düşük (`mq`) |
  | LHDC V5 | Yüksek / Orta-yüksek (`mhq`) / Orta (`sq`) / Düşük (`mq`) |
  | aptX Adaptive | Yüksek / Düşük gecikme |
  | Diğer tüm codec'ler | Yüksek (cihazın kabul ettiği en yüksek bit hızı) |

  Codec'te artık bulunmayan bir kalite (aptX Adaptive'in Standard / Mobile düzeyleri, AAC'nin düşük düzeyleri) Yüksek olarak çalışır.
- **Kaydedilen yetenekler**: `codec::caps`, cihazın sunduğu her codec için cihazın listelediği değerleri kaydeder (`KnownCodecs.caps`: örnekleme hızları, bit derinlikleri, en yüksek bit hızı; `RemoteCaps::listed_*`). Codec ayarları ardından yalnızca bu değerleri sunar. SBC'nin bitpool aralığı zaten kaydediliyordu.

<details markdown="1">
<summary>2.0.2 beta sürümlerinden yükseltme</summary>

2.0.2 beta sürümlerinde tüm cihazlar için tek bir codec sırası vardı: settings.json içindeki `auto_order`. Bu ayar artık yok sayılır.

</details>

### Bluetooth ana bilgisayarı (`bt-host`)

**Sorumluluklar**:

- **Yığın**
  - BTstack'i USB (veya TCP) HCI aktarımıyla kendi iş parçacığında çalıştırmak
  - Akış uç noktalarını kaydetmek: üretici codec'leri (LDAC, aptX HD, aptX, aptX LL, LHDC V5, FastStream, Opus, Opus 05, aptX Adaptive, SSC), ayrıca SBC (SBC XQ de kullanır) ve AAC: toplam 12 (BTstack'in `MAX_NR_AVDTP_STREAM_ENDPOINTS` değeri)
  - SDP kayıtlarını kaydetmek: A2DP Source, AVRCP Controller, AVRCP Target ve HFP Audio Gateway (yalnızca pil düzeyi için, ilgili ayar açıkken)
- **Bağlantılar**
  - SSP eşleştirmesini yönetmek (Just Works, General Bonding; bağlantı anahtarları kalıcı olarak saklanır)
  - Yeniden denemelerin çalışması için bağlantı zaman aşımından sonra yarı açık bir bağlantıyı kapatmak
  - Başarısız bir bağlantıyı yeniden denemek (en fazla 3 deneme) ve nedenleri birbirinden ayırmak: yanıt yok, sessiz bağlantı, bağlantıyı uzak cihaz sonlandırdı, kimlik doğrulama
  - Cihazın artık tanımadığı bir bağlantı anahtarını silmek ve yeniden eşleştirmek
  - Cihaz taraması için GAP inquiry
- **Ses denetimi ve bağlantı kalitesi**
  - AVRCP mutlak ses düzeyi ve kulaklığın düğmeleri
  - AFH ana bilgisayar kanal sınıflandırması ve bağlantı kalitesi görünümü için RSSI / AFH ölçümleri
- **Üretici yazılımı yükleme**
  - Realtek ve Broadcom: BTstack'in yonga seti sürücüleri üzerinden
  - Intel (eski ve TLV önyükleyicileri): ortak yonga yükleyici arabirimi (`bringup`) üzerinde Rust ile
  - Bağdaştırıcılar ekranı, bağdaştırıcı başlarken yükleme ilerlemesini gösterir
- **Geliştirici modu**
  - Yonga yoklaması: bir bağdaştırıcının standart okuma komutlarına verdiği yanıtlar, `logs\probe\` içinde bir JSON raporu olarak
  - Yonga betikleri: metin olarak yazılan ve WinUSB bağdaştırıcısında çalıştırılan istekler
  - Bağlı bir cihazın listelediği SDP hizmetleri
- **HCI yakalama** (`.pklg`); yakalama bağlantının ortasında başlasa bile bağlantı kurulumu dahil

**Kullanılan temel BTstack API'leri**:
- `a2dp_source_create_stream_endpoint()` — Codec uç noktalarını kaydeder
- `a2dp_source_establish_stream()` — A2DP alıcısına bağlanır
- `a2dp_source_set_config_other()` — Üreticiye özgü codec'i yapılandırır
- `a2dp_source_stream_send_media_payload_rtp()` — Kodlanmış sesi RTP üst bilgisiyle gönderir (LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus)
- `a2dp_source_stream_send_media_packet()` — Ham medya paketlerini RTP üst bilgisi olmadan (aptX, aptX LL, FastStream) veya BlueCaster'ın kendi RTP üst bilgisiyle (aptX Adaptive) gönderir

### Ses yakalama (`audio-capture`)

Windows Audio Session API ile sesi gerçek zamanlı olarak yakalar.

- **Kaynaklar**: varsayılan çıkış cihazının sistem geri döngüsü, seçilen (sanal) bir cihazın geri döngüsü veya tek bir uygulama ile alt işlemlerinin işlem geri döngüsü (Windows 10 derleme 19041 veya sonrası)
- **Biçim**: cihazın paylaşılan moddaki karıştırma biçimini (genellikle float32) verir. Kodlama hattı bu biçimi kodlayıcı için dönüştürür.
- **Uygulama modu**: uygulamanın başlamasını bekler ve uygulama yeniden başlatıldıktan sonra yakalamaya devam eder
- **Uygulama ses düzeyi** (`mixer`): Windows'un ses karıştırıcısı gibi, bir uygulamanın varsayılan çıkıştaki ses düzeyini ve sessize alma durumunu ayarlar.
  - Bir oturumun ses düzeyi geri döngü yakalamasına da uygulanır.
  - Bu kural, çekirdek **Varsayılan cihaz** kaynağıyla akış yaparken o çıkışı sessize aldığında da geçerlidir (`bluecaster-core::mute_output`).

### Üretici protokolleri (`bluecaster-core::vendor`)

Bazı kulak içi kulaklıklar bir codec'i veya bit hızını ancak üreticinin uygulaması, kulaklığın kendi RFCOMM hizmeti üzerinden bir modu açtıktan sonra sunar. Her üretici için bir modül, aynı işlemi BlueCaster'ın bağlantısı üzerinden yapar ve kulaklığı Device ID kaydındaki üretici kimliğinden tanır. Bu kayda sahip olmayan kulaklıklar için modül, yalnızca o üreticinin kulaklıklarında bulunan bir hizmeti arar. Kullanıcı cihazın adını değiştirebildiği için modül hiçbir zaman cihaz adına göre karar vermez.

| Üretici | Ne zaman çalışır | Modül ne yapar |
|:-------|:----------|:---------------------|
| **Huawei / Honor** | Bir profil LDAC ister ve kulaklık LDAC'ı listelemez. Otomatik için hiçbir zaman çalışmaz | Kulaklığın "önce ses kalitesi" modunu açar ve yeniden bağlanır. LDAC yine de görünmezse ve mod önceden kapalıysa modül, kulaklıktaki modu yeniden kapatır |
| **OPPO** | LHDC V5 akışı yapılırken (elle seçilmiş veya Otomatik tarafından) | Kulaklıktan bir kez Hi-Res ister ve kulaklığın ardından listelediği codec'leri okumak için bir kez yeniden bağlanır. Sonuç, `device.forget_codecs` silene kadar cihazın codec'leriyle (`device_codecs.json`) birlikte kaydedilir |

Geliştirici > Akış > Üreticiler bölümü, her modülün ne zaman çalışacağını (Otomatik, Her zaman, Hiçbir zaman) belirler ve üreticinin kendi seçeneklerini sunar.

### Eşleştirmeler (`link_keys`, `win-sys::bt_keys`)

- **Bağlantı anahtarları** `link_keys.txt` dosyasında saklanır.
- **Windows'tan içe aktarma**: cihazlar eklenirken çekirdek, Windows Bluetooth yığınının BlueCaster'ın artık kullandığı bağdaştırıcı için sakladığı anahtarları içe aktarabilir.
  - Anahtarları `bluecaster-driver.exe windows-keys` okur (tek bir UAC istemi).
  - BlueCaster'da zaten bulunan anahtarlar korunur.
  - İçe aktarılan ses cihazları Windows'taki adlarıyla kaydedilir.
- **Geliştirici modu**, bir cihazın bağlantı anahtarını ve cihazın listelediği SDP hizmetlerini gösterir.

#### Anahtar dosyası şifrelemesi

- `pairing\` içindeki anahtar dosyaları (bağlantı anahtarları, LE bağları, koordineli kümeler, Windows'tan alınan LE anahtarları, Windows'un değiştirilen anahtarları) Windows kullanıcısı için DPAPI ile şifrelenir (`win-sys::dpapi`).
- Bu dosyaları diğer kullanıcılar okuyamaz; dosyalar başka bir bilgisayara kopyalanırsa o bilgisayar da okuyamaz.
- Önceki sürümlerin düz metin dosyaları okunur ve şifrelenmiş olarak yeniden yazılır.
- Şifresi çözülemeyen bir dosya `<name>.undecryptable` olarak saklanır ve dosyadaki cihazlar yeniden eşleştirilir.
- BlueCaster, BTstack'in LE TLV'sini kendisi saklar (`btstack-sys` içindeki `TlvStore`; içeriği `btstack_tlv_windows`'un yazdığıyla aynıdır).
- Yönetici haklarıyla çalışan yardımcı programın geri yükleme sırasında okuduğu `keys_for_windows.json` düz metin olarak kalır, çünkü yardımcı program başka bir yönetici hesabıyla çalışabilir. Dosya, yardımcı program çıktığında silinir.

### Ses kodlayıcıları

| Kodlayıcı | Kitaplık | Bit hızı | Özellikler |
|---------|---------|---------|----------|
| LHDC V5 | lhdcv5-enc (AOSP kodlayıcısının C aktarımı) | 400/500/900/1000 kbps (Düşük/Orta/Orta-yüksek/Yüksek), en fazla alıcının listelediği üst sınır, ABR 160–400 kbps | 16/24 bit, 5 ms çerçeveler, 2 baytlık medya yükü üst bilgisi, RTP üst bilgisi; alıcı listeliyorsa düşük gecikme (20 yerine her 10 ms'de kodlar; ABR kapalıyken aşağıdaki kuyruk korumasını ekler) |
| LDAC | libldac (AOSP) | 330/660/990 kbps | Yüksek/Orta/Düşük (HQ/SQ/MQ) modları, ABR |
| aptX Adaptive | aptx-adaptive (AKS-Logic/aptx-adaptive-linux'un saf Rust kodlayıcısı, MIT) | Yüksek'te 427 kbps, Düşük gecikme'de 265 kbps (R2 alıcıları: 270); ABR 364/318'e iner (R2: 270/204) | 48 kHz stereo (seçildiğinde ve 96 kHz'i listeleyen bir R2 alıcısına Yüksek'te 96 kHz: 646/340/255 kbps), 24 bit; BlueCaster'ın kendi RTP üst bilgisinin arkasında medya paketi başına bir codec paketi; Yüksek'te ABR; Otomatik bu codec'i LHDC V5 ve LDAC'tan sonra seçer |
| Opus | libopus 1.6.1 | 256 kbps (stereo; mono yarısı) | Android'in A2DP Opus'u: 48 kHz, 20 ms çerçeveler (alıcıda yalnızca 10 ms varsa 10 ms), medya yüküyle sınırlanmış kısıtlı VBR, paket başına bir çerçeve, 1 baytlık medya yükü üst bilgisi, RTP üst bilgisi |
| SSC | ssc-enc (libopus 1.1'in CELT'i üzerine kurulu açık kaynak SSC kodlayıcısı) | 192 kbps (96 kHz: 584); ABR 128/88'e iner (96 kHz: 291/152); sınırsız bayrağı olmayan alıcıya en fazla 128 | Samsung Scalable / Seamless Codec: 44,1/48 kHz 16 bit, 48 kHz 24 bit, 96 kHz 24 bit, stereo; bit hızını belirten 4 baytlık üst bilgili 864 örneklik çerçeveler; paket başına bir çerçeve (291 ve 152 kbps'de iki), medya yükü üst bilgisi yok, zaman damgası paketleri sayan RTP üst bilgisi |
| aptX HD | libopenaptx | 576 kbps | 24 bit giriş, sabit hız, RTP üst bilgisi |
| aptX | libopenaptx | 352/384 kbps (44,1/48 kHz) | 16 bit stereo, RTP üst bilgisi yok |
| aptX LL | libopenaptx | 352 kbps | ~32 ms gecikme, RTP üst bilgisi yok, paketler ≤ ~7,5 ms |
| AAC | fdk-aac | 256 kbps'ye kadar (en fazla alıcının listelediği bit hızı) | AAC-LC, LATM aktarımı |
| SBC XQ | aynı SBC kodlayıcısı | ~385/505/552 kbps | Dual channel, 44,1 / 48 kHz'de bitpool 47 / 43 (Yüksek); yalnızca alıcının SBC'si dual channel'a ve en az 29 bitpool'a izin veriyorsa (bitpool bu durumda PipeWire'daki gibi alıcının üst sınırıyla sınırlanır); akış uç noktasını, medya yükü üst bilgisini ve RTP üst bilgisini SBC ile paylaşır |
| SBC | Bluedroid kodlayıcısının Rust aktarımı | ~345 kbps'ye kadar | Zorunlu A2DP temeli; C kodlayıcısıyla bit düzeyinde aynı (tüm yapılandırmalarda test edildi) |
| FastStream | aynı SBC kodlayıcısı | 198/216 kbps (44,1/48 kHz) | CSR üretici codec'i, yalnızca müzik yönü (ses geri kanalı yok): SBC joint stereo bitpool 29, 72 bayta doldurulmuş çerçeveler, paket başına 3, medya yükü üst bilgisi ve RTP üst bilgisi yok (PipeWire'daki gibi); Otomatik tarafından hiçbir zaman seçilmez |

#### LHDC V5 kuyruk koruması

Düşük gecikme açık ve ABR kapalıyken geçerlidir.

- **Düşürme**: gönderim kuyruğu bir saniye boyunca ortalama 12 veya daha fazla paket içerdiği sürece kodlayıcı, aralarında en az 2 s olacak şekilde bir düzey düşer (1000, 900, ardından 500 kbps).
- **Yükseltme**: sakin geçen bir dakikanın ardından kodlayıcı bir düzey geri yükselir.
- **Geri çekilme**: bir yükseltme 30 s dayanmazsa bekleme süresi iki katına çıkar (en fazla 10 dakika).

#### LHDC V5 ABR

- **Aşamalar**: Android'in aşamaları, 160 ile 400 kbps arası (96 ve 192 kHz'de 256 ile 400 arası).
- **Düşüş**: Android ile aynı. Gönderilen her 4 pakette bir, ortalama gönderim kuyruğu 0'ın üzerindeyse bit hızı en düşük aşamaya iner.
- **Akış başlangıcı**: bir akışın ilk 3 s'sinde bit hızı yalnızca kuyruk ortalaması 4 veya daha fazla paket olduğunda düşer.
- **Yükselme**: BlueCaster'ın kendi yöntemi. Android her aşamada 3000 paket (yaklaşık bir dakika) bekler. BlueCaster, kuyruğun boş kaldığı her 5 s için bir aşama yükselir.
- **Yeniden deneme**: kuyruğun dolduğu bir aşama, SBC ile aynı beklemeden sonra yeniden denenir: 10 s; o aşamadaki her yeni takılmada iki katına çıkar (en fazla 2 dakika).

#### Genişletilmiş ABR

Geliştirici modu, `abr_extended`.

- **LHDC V5**:
  - Kodlayıcının hızlarında 400 kbps'nin üzerinde ek aşamalar alır (480 / 500, 900, 1000 kbps); bu aşamalar alıcının üst sınırı ve MTU ile sınırlanır.
  - ABR yine 400 kbps'den başlar.
  - 400 kbps'nin üzerinde, bir saniye boyunca ortalama 12 veya daha fazla paket içeren kuyruk bir aşama düşüşe neden olur ve sonraki düşüş 1 s bekler.
  - 400 kbps'nin üzerinde yükselme, kuyrukta en fazla 3 pakete izin verir.
  - Daha kısa ani artışlar bu hızlarda normaldir ve takılma sayılmaz.
  - 400 kbps ve altında Android'in en düşük aşamaya düşüşü yine geçerlidir.
- **LDAC**: libldac'ın ABR'sini korur ve kendi yükselme yöntemini ekler.
  - Kuyruğun boş kaldığı her saniye için merdivende bir basamak yükselir (MQ, 396, 492 kbps, SQ, HQ).
  - Takılmaları SBC ile aynı şekilde hatırlar.

#### Kodlayıcı arabirimi

- Tüm kodlayıcılar `codec::Encoder` trait'ini uygular. Kodlayıcı, PCM biçimini ve tek bir çağrının tükettiği çerçeve sayısını belirtir ve codec çerçeveleri döndürür.
- libopenaptx, paketlenmiş 24 bit little-endian PCM olarak 4 stereo örneklik gruplar bekler.
  - aptX sarmalayıcıları 16 bit veya 32 bit örnekleri bu biçime dönüştürür.
  - Mono giriş her iki kanala kopyalanır.

## Üretici codec'lerinin Codec Information öğeleri

Standart dışı codec'ler AVDTP'de Vendor Specific olarak kaydedilir:

| Codec | Vendor ID | Codec ID |
|-------|-----------|----------|
| LHDC V5 | Savitech (0x0000053A) | 0x4C35 |
| LDAC | Sony (0x0000012D) | 0x00AA |
| aptX Adaptive | Qualcomm (0x000000D7) | 0x00AD |
| Opus | Google (0x000000E0) | 0x0001 |
| aptX HD | Qualcomm (0x000000D7) | 0x0024 |
| aptX | APT (0x0000004F) | 0x0001 |
| aptX Low Latency | CSR (0x0000000A) veya Qualcomm (0x000000D7) | 0x0002 |
| FastStream | CSR (0x0000000A) | 0x0001 |
| Opus 05 | The Linux Foundation (0x000005F1, PipeWire) | 0x1005 |
| SSC | Samsung (0x00000075) | 0x0103 |

AAC ve SBC, A2DP belirtiminde tanımlanan standart A2DP codec kimliklerini kullanır.

### Öğe boyutları ve düzeni

Codec Information öğelerinin boyutları (6 baytlık üretici / codec kimliği dahil):

- **aptX**: 7 bayt (bayt 6 = örnekleme hızı / kanal modu)
- **aptX HD**: 11 bayt (bayt 6 aptX'teki gibi, artı 4 ayrılmış bayt); stereo zorunludur
- **aptX LL**: 8 bayt; alıcı genişletilmiş ("new caps") bayrağını ayarlarsa 17 bayt.
  - BlueCaster tek bir aptX LL uç noktası kaydeder ve akışı alıcının kullandığı üretici kimliğiyle yapılandırır.
- **LHDC V5**: 11 bayt (Android `a2dp_vendor_lhdcv5_constants.h`). Yalnızca stereo.
  - Bayt 6: örnekleme hızları (0x20 44,1k, 0x10 48k, 0x04 96k, 0x01 192k)
  - Bayt 7: bit derinliği (0x04 16 bit, 0x02 24 bit) ve alıcının en düşük/en yüksek bit hızı sınırları
  - Bayt 8: codec alt sürümü (0x01 = V5 ver.1) ve 0x10 = 5 ms çerçeveler
  - Bayt 9-10: isteğe bağlı özellikler (low latency, lossless, JAS, AR, META)
  - LHDC V5 ayarlarında düşük gecikme açıksa ve alıcı bu özelliği listeliyorsa BlueCaster low latency ister (bayt 9, 0x40). BlueCaster diğer özelliklerin hiçbirini sunmaz.
  - Alıcının bit hızı sınırları, Android'deki gibi yapılandırmada geri gönderilir ve kodlayıcıya uygulanır.
  - Medya paketleri 2 baytlık bir yük üst bilgisi taşır: çerçeve sayısı << 2 (gecikme bitleri 0) ve bir sıra numarası.
- **FastStream**: 8 bayt (PipeWire `a2dp_faststream_t`).
  - Bayt 6: yön (0x01 sink = müzik, 0x02 source = ses)
  - Bayt 7: alt dört bitte alıcı hızları (0x2 44,1k, 0x1 48k), üst dört bitte kaynak hızı (0x2 16k)
  - BlueCaster yalnızca müzik yönünü sunar ve yapılandırır.
- **Opus**: 7 bayt (Android `a2dp_vendor_opus_constants.h`).
  - Bayt 6: bit 2..0 kanal modu (0x01 mono, 0x02 stereo, 0x04 dual mono), bit 4..3 çerçeve süresi (0x08 10 ms, 0x10 20 ms), bit 7 48 kHz
  - BlueCaster mono ve stereoyu, 10 ve 20 ms'yi sunar ve 20 ms stereo yapılandırır (mono yalnızca mono girişte ve monoyu destekleyen bir alıcıda).
  - Medya paketleri, 1 baytlık bir yük üst bilgisinin arkasında bir Opus paketi taşır (alt 4 bitte çerçeve sayısı 1).
- **aptX Adaptive**: 40 bayt.
  - BTstack'in yetenek olayı, alıcının codec bilgisini 30 bayta keser; bu 30 bayt BlueCaster'ın kullandığı her şeyi yine de içerir.
  - SET_CONFIGURATION: kaynak türü 2 ile 48 kHz (ana bilgisayar kodlayıcısı: çalma zamanlamasını alıcı kendisi belirler), stereo.
  - Bir R1 alıcısı kendi hedef gecikme baytlarını geri alır; LL0 en az 80 ms'ye yükseltilir ve sıfır olan HQ gecikmesi 200 ms ile değiştirilir.
  - Bir R2 alıcısı, kaynağın kendi R2 bloğunu alır.

### RTP üst bilgisi

**RTP ile veya RTP olmadan**:

| RTP üst bilgisi | Codec'ler |
|:-----------|:-------|
| 12 baytlık RTP üst bilgisi | LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus |
| RTP üst bilgisi **olmadan** (Android ve PipeWire'daki gibi), böylece L2CAP MTU'sunun tamamı aptX çerçevelerine kalır | aptX, aptX LL, FastStream |
| BlueCaster'ın kendi 12 baytlık RTP üst bilgisi (BTstack üst bilgi eklemez) | aptX Adaptive |

**aptX Adaptive**, BlueCaster'ın kendi RTP üst bilgisinin arkasında medya paketi başına bir codec paketi gönderir:

- Yük türü 96
- Sıra numarası her pakette +1
- Zaman damgası = paketteki kanal başına örnek sayısı (saat değil)
- SSRC = alıcının gecikme modu (0x000000A3 HQ, 0x000000A1 LL)
- Yükün bayt sırası 16 bitlik sözcükler içinde ters çevrilir.
- HQ paketleri 656 bayt (12 ms), LL paketleri 348 bayttır (10 ms).
- Otomatik, aptX Adaptive'i klasik aptX, Opus ve AAC'nin üstünde, LHDC V5 ve LDAC'ın altında sıralar (issue #86'daki sıra).

## Ayarlar ve dosyalar {#settings-and-files}

Her şey ayarlar klasöründe (`%APPDATA%\BlueCaster`) veya `BLUECASTER_CONFIG_DIR` ortam değişkeninin belirttiği klasörde saklanır.

| Yol | İçerik |
|:-----|:---------|
| `settings.json` | `schema_version` içeren uygulama ayarları; bilinmeyen anahtarlar korunur |
| `ui-state.json` | Başlatmalar arasında saklanan pencere durumu: **Daha sonra** ile ertelenen güncelleştirme, **Yalnızca desteklenen codec'leri göster** seçimi ve kapatılan bir bildirim |
| `profiles.json` | Profiller |
| `devices\devices.txt` | Bilinen cihazlar |
| `devices\le_audio_devices.txt` | LE Audio: cihaz listesindeki LE Audio girdileri |
| `devices\le_audio_sets.txt` | LE Audio: kaydedilen cihazların koordineli kümeleri (yalnızca üye adresleri; bir çiftin iki kulaklığı tek bir cihazdır) |
| `devices\device_codecs.json` | Her klasik cihazın son bağlantısında sunduğu codec'ler (ve OPPO kulaklıktan Hi-Res istenip istenmediği) |
| `pairing\link_keys.txt` | Bağlantı anahtarları: v1 veya 2.0.x ile eşleştirilmiş kulaklıklar yeniden eşleştirme olmadan bağlanır |
| `pairing\le_audio_bonds.tlv`, `pairing\le_audio_csip.txt` | LE Audio: LE bağları (GATT sunucusunun kalıcı CCC değerleriyle) ve koordineli kümeler |
| `pairing\windows_le_keys.txt`, `pairing\replaced_windows_keys.json` | Bir yığın ekleyene kadar Windows'tan alınan LE anahtarları; **Orijinal sürücüyü geri yükle** düğmesinin yerine yazdığı Windows anahtarları |
| `adapters\adapter_caps.json` | Yığının her bağdaştırıcı hakkında öğrendikleri (LE Audio desteği, adres, HCI sürümü, Windows'taki adı) |
| `adapters\driver\<instance id>.json` | WinUSB atanmış her bağdaştırıcının önceki sürücüsü |
| `firmware\` | Üretici yazılımı dosyaları (`*.bin`, `*.hcd`, `ibt-*`; Intel'in dosyaları linux-firmware düzeninde `firmware\intel\` içinde de bulunur); önceki sürümlerin doğrudan ayarlar klasöründe tuttuğu dosyalar buraya taşınır |
| `logs\<YYYY-MM-DD>\core.log`, `ui.log`, `driver.log` | Çekirdeğin, pencerenin ve sürücü yardımcı programının günlükleri, gün başına bir klasör (UTC); maskelenmez |
| `hci_<date>_<time>.pklg` | Kendiniz başlattığınız HCI yakalamaları (Tanılama). Eşleştirme anahtarlarını içerdikleri için tanılama paketlerine eklenmezler |
| `logs\hci\*.pklg` | HCI yakalamaları: bir akış başarısız olduğunda veya bağlantı koptuğunda uçuş kaydedicisinin yazdıkları (en yeni 10 tanesi) |
| `logs\probe\` | Yonga yoklaması ve yonga betiği raporları (en yeni 10 tanesi) |
| `logs\crash\` | Kilitlenme raporları: her kilitlenme için bir minidump (`*.dmp`) ve bir metin dosyası (her program için en yeni 5 tanesi) |
| `logs\bundles\*.zip` | Tanılama paketleri (en yeni 3 tanesi) |
| `backup\v1\` | v2'nin ilk başlatılmasında bir kez alınan v1 ayarlarının kopyası |
| `backup\v2\` | 3.0.0'ın ilk başlatılmasında bir kez alınan 2.0.x ayarlarının ve eşleştirmelerinin kopyası |
| `backup\profiles-before-codecs.json` | Codec'ler ekranı bir cihazın birden çok profilini tek profilde birleştirmeden önceki `profiles.json` (bir kez yazılır) |

### Diğer klasörler

- **Program klasörü**: `%LOCALAPPDATA%\BlueCaster\`. Üç programı, kaldırma programını ve `licenses\` klasörünü (`licenses\README.txt`, `licenses\bluecaster\LICENSE...`, `licenses\third-party\...`) içerir.
- **Üretici yazılımı indirme önbelleği**: `%TEMP%\bluecaster-cache`.

### Önceki sürümlerden yükseltme

- v1 ve 2.0.x dosyaları biçimlerini korur.
- 2.0.x, `%APPDATA%\A2DPWB` klasörünü kullanıyordu. 3.0.0 bu klasörü ilk başlatmada yeniden adlandırır ve dosyaları yukarıdaki klasörlere dağıtır.

## Derleme sistemi

- Programları **Cargo** derler; programlar için CMake gerekmez.
  - Her `-sys` crate'i, kendi C kitaplığını `extern/` içindeki git alt modülünden `build.rs` içinde MSVC ile derler.
  - CMake ile yalnızca geliştirici aracı `tools/a2dp_decode` derlenir.
- **Pencere** de geri kalan kod gibi Rust ile yazılmıştır, bu nedenle `bluecaster.exe` dosyasını tek başına Cargo derler.
- Üçüncü taraf araçlar için **TypeScript türleri**: `cargo test -p ipc export_bindings`, IPC protokolünün TypeScript türlerini Rust türlerinden `app/src/crates/ipc/bindings` içine üretir.
- **Dil dosyalarını** (`app/lang/*.json`) hem pencere hem de çekirdeğin bildirim alanı menüsü kullanır.
- **Sürüm**: `installer/build-release.ps1`, kurulum programını (Inno Setup, `installer/BlueCaster.iss`), taşınabilir zip dosyasını ve güncelleştirici bildirimini oluşturur. Bkz. [Derleme](building).

## Önemli noktalar

- **Bağdaştırıcı uyumluluğu**: Realtek (en iyi test edilen), CSR, Intel, Broadcom, MediaTek ve diğerleri ([Doğrulanmış donanım](hardware)).
  - Realtek bağdaştırıcıları ve önyükleyici modundaki Intel bağdaştırıcıları başlangıçta üretici yazılımı yüklemesi gerektirir.
  - Bazı bağdaştırıcıların üretici yazılımı ulaşılabilecek bit hızını sınırlar.
  - USB Bluetooth 5.0+ bağdaştırıcıları LDAC ile genellikle iyi çalışır.
- **Eşleştirme**: BlueCaster, General Bonding ile SSP Just Works kullanır. Bağlantı anahtarları yerel bir dosyaya kaydedilir veya bağdaştırıcı için Windows Bluetooth'undan içe aktarılır.
- **İkinci bağdaştırıcı önerilir**: Yerleşik Bluetooth'u Windows için bırakın ve BlueCaster için ayrı bir USB bağdaştırıcısı kullanın.
- **Otomatik codec seçimi önceliği** (ses kalitesine göre, issue #86): LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
  - FastStream, Opus 05 ve SSC yalnızca seçildiklerinde kullanılır.
  - Cihazın artık sunmadığı seçili bir codec'in yerine, cihazın sırasında cihazın sunduğu ilk codec geçer.
  - Cihaz sunmadığı hâlde kendi kartında seçilen bir codec yine de istenir (`codec_forced`, geri dönüş yok).
