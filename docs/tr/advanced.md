---
title: Gelişmiş özellikler ve geliştirici modu
layout: default
parent: Ana sayfa
nav_order: 2.3
---

# Gelişmiş özellikler ve geliştirici modu
{: .no_toc }

Cihazları test etmek, bağlantıda ince ayar yapmak ve BlueCaster'ın ne gönderdiğini denetlemek için araçlar. Çoğu kullanıcının bu araçlara hiç ihtiyacı olmaz.

- Bu araçların çoğu **Ayarlar > Gelişmiş > Geliştirici modu** gerektirir.
- Diğerleri uzmanlara yönelik araçlardır: komut satırı, HCI yakalamaları ve eş alıcı testi.

## İçindekiler
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Geliştirici modu {#developer-mode}

**Ayarlar > Gelişmiş > Geliştirici modu** yeniden başlatma gerektirmeden etkinleşir. Geliştirici modu şunları ekler:

- [Geliştirici](#developer) ve **Araçlar** ekranları
- Codec ayarlarında SBC **Çerçeve ayarları** (bkz. [Codec seçenekleri](#developer-codec-options))
- Günlükte daha fazla ayrıntı

Aşağıdakiler için ilgili ayarı da açmanız gerekir:

- **Opus (PipeWire)** codec'i: **Geliştirici > Akış > Codec ayarları** altında **Opus (PipeWire) codec'i**
- **Ses cihazları** ekranındaki **Hizmetler** etiketi ve eşleştirme anahtarları: **Geliştirici > Hata ayıklama** altında **Hizmetleri göster** ve **Eşleştirme anahtarlarını göster** (bkz. [Hizmetler ve eşleştirme anahtarları](#shared-pairing))
- **Bağdaştırıcılar** ekranında **Yonga bilgilerini oku**: **Araçlar > Araçları seçin** altında **Yonga araçları ve desteklenmeyen bağdaştırıcılar** (bkz. [Yonga](#developer-chip))

## Geliştirici {#developer}

**Geliştirici** ekranı, cihazları test etmek ve sorun gidermek içindir. Ekrandaki bazı ayarlar yalnızca belirli cihazlarla çalışır. Ekranda beş sekme bulunur: **Özellikler**, **Akış**, **Bağdaştırıcılar**, **Günlük kaydı** ve **Hata ayıklama**.

Geliştirici modunda menüde **Araçlar** ekranı da görünür. Bu ekranda hangi araçların bulunacağını **Araçlar > Araçları seçin** bölümünden belirleyebilirsiniz.

### Özellikler {#developer-app-settings}

**Özellikler** sekmesindeki ayarlar **Ses**, **Görünüm** ve **Güncelleştirmeler** grupları altında toplanır. Kapalı bir özellik gizlenir ve kullanılmaz.

| Ayar | Ne yapar | Varsayılan |
|:-----|:---------|:-----------|
| **Ses karıştırıcısını kullan** | **Ses karıştırıcısı** ekranını, açılır paneldeki uygulama listesini ve çıkışı sessize alma özelliğini açar (bkz. [Ses karıştırıcısı ve çıkışı sessize alma](#volume-mixer)). Önerilmez: Bilgisayarı sessiz tutmanın daha iyi yolu VB-CABLE'dır | Kapalı |
| **Kaynak listelerinde tüm ses cihazlarını göster** | **Ses cihazları** ekranındaki **Çıkış kaynağı** ve **Giriş kaynağı** listeleri, uygun olmayanlar dahil tüm cihazları sunar (bkz. [Kaynak listelerinde tüm ses cihazları](#every-audio-device)) | Kapalı |
| **Sanal ses cihazı uyarısını gizle** | Eksik VB-Audio kablosuyla ilgili uyarıyı kaldırır (bkz. [Sanal kablolar](usage#virtual-cables)) | Kapalı |
| **Güncelleştirme denetimine alfa sürümlerini dahil et** | Alfa sürümlerini de sunar: beta sürümler arasında çıkan, örneğin yeni yonga desteği içeren derlemeler. Alfa sürümleri daha sık yayımlanır ve daha az test edilir | Alfa derlemelerinde açık |

Sekmede ayrıca **Crossfeed** (bkz. [Crossfeed](#crossfeed)) ve **Bildirim alanı simgesinde pil düzeyini göster** (bkz. [Bildirim alanı ve pencere](usage#tray)) bulunur.

### Codec ayarları {#developer-codec-settings}

**Akış** sekmesinde, **Codec ayarları** altında:

- **Opus (PipeWire) codec'i**: **Codec'ler** ekranına **Opus (PipeWire)** kartını ekler (bkz. [Opus (PipeWire)](#opus-pipewire)).
- Bir cihazın neden sessiz kaldığını bulmaya yarayan anahtarlar: RTP işaret biti, AAC yapılandırması ve kodlayıcı seçenekleri.
- Kayıtlı her cihaz için **En büyük medya paketi boyutu** (bkz. [En büyük medya paketi boyutu](#max-packet)).
- **Codec otomatik seçildiğinde o codec'in ayarlarını kullan**: Otomatik seçim açıkken bir codec kartındaki **…** düğmesi, otomatik seçimi kapatmadan ayarları açar. Otomatik seçimin belirlediği codec bu durumda Otomatik'in ayarlarıyla değil, bu ayarlarla bağlanır.
- **Örnekleme hızını ve bit derinliğini bilgisayarın çıkışına uydur**: Otomatik'e ayarlı örnekleme hızı veya bit derinliği 48 kHz yerine Windows ses ayarlarındaki çıkış cihazının biçimini izler.
  - BlueCaster, cihazın codec için bildirdiği hızlar arasından bilgisayarın kendi hızını seçer. Bilgisayarın hızı listede yoksa aynı ailedeki en yakın hızı (44,1 veya 48 kHz'in katları), o da yoksa en yakın daha yüksek hızı seçer.
  - 16 bit çıkış 16 bit olarak aktarılır.
- **Cihazın en yüksek bit hızını yok say**: Cihaz daha düşük bir üst sınır bildirse bile her codec seçilen kalitenin bit hızıyla çalışır (LHDC V5, AAC veya Opus 05 bit hızı ya da SBC bitpool değeri).
  - **Codec'ler** ekranı bu durumda tüm kalite düzeylerini ve bitpool değerlerini sunar.
  - Cihaz, üst sınırının üzerinde ses kesintileri yaşayabilir veya sessiz kalabilir.
- **Daha yüksek bit hızlarıyla daha hızlı ABR**: ABR açıkken LHDC V5, 400 kbps'nin üzerine, 1000 kbps'ye veya cihazın üst sınırına kadar çıkar.
  - 400 kbps'nin üzerinde bağlantı zorlandığında LHDC V5 bit hızını her seferinde bir düzey düşürür.
  - LDAC kaliteyi 2 ila 6 saniyede bir yerine her saniye bir düzey yükseltir.
  - Zayıf bir bağlantıda daha fazla ses kesintisi bekleyin.
- **Gönderim kuyruğu sınırı** (bkz. [Gönderim kuyruğu sınırı](#send-queue-limit)).
- **Gönderme anında kodla**: Bağlantı takıldığında ses, kodlanmış paketler olarak değil, kodlanmamış hâlde bekler.
  - ABR açıkken (SBC, SBC XQ, LDAC, LHDC V5 ve aptX Adaptive) ses daha sonra, takılma başladığında kullanılan bit hızıyla değil, ABR'nin bu arada düşürdüğü bit hızıyla gönderilir.
  - Takılmanın kendisi kısalmaz: Radyo bağlantısı yeniden çalışana kadar hiçbir şey gönderilmez. Yalnızca sonrasında açığı kapatmak için daha az veri gerekir.
  - Gönderim kuyruğu sınırından uzun bekleyen ses her durumda atılır. Tanılama, bekleyen sesi gönderim kuyruğundaki bekleme süresine dahil eder.

**Codec'ler** ekranında AAC, LHDC V5, Opus ve Opus (PipeWire) ayarlarının **Geliştirici** sekmesinde **Kodlayıcı bit hızı (kbit/s)** bulunur:

- Kodlayıcı, seçilen kalitenin bit hızı yerine bu bit hızını kullanır. Kalitenin bit hızına dönmek için alanı boş bırakın.
- LHDC V5, yalnızca Android'in kullandığı adımları değil, 64 ile 1000 kbit/s arasındaki her bit hızını kabul eder. İki adım arasındaki bir bit hızı her pakete bir yerine iki çerçeve sığdırabilir. Kulaklık böylece yarı yarıya daha az paket alır.
- Cihazın sınırları ve medya paketi boyutu yine geçerlidir. Günlük, kullanılan bit hızını gösterir. LHDC V5 için paket başına çerçeve sayısını da gösterir.
- Bir bit hızı ayarlamak LHDC V5'in ABR'sini kapatır.
- Bazı kulaklıklar, Android'in hiç kullanmadığı bit hızlarında sessiz kalır.

Bu ayarların tümü varsayılan olarak kapalıdır ve bir sonraki akış başladığında etkinleşir. Herhangi bir anahtar açıkken bunu bildiren bir başlık görünür. **Tümünü kapat** tüm anahtarları sıfırlar.

### Üreticiler {#developer-vendors}

**Akış** sekmesindeki **Üreticiler** bölümü, BlueCaster'ın kulak içi kulaklıkların kendi protokollerini kullanıp kullanmayacağını belirler: LDAC ve düşük gecikme için Huawei, Hi-Res için OPPO, LE Audio için vivo, pil, gürültü denetimi, ekolayzer ve çoklu bağlantı için AirPods ve diğer birçok kulak içi kulaklık (bkz. [Codec'ler](usage#codecs)).

- Her üreticinin bir **Üretici protokolü** ayarı vardır:
  - **Otomatik** (varsayılan): Adı ne olursa olsun, üreticisi olarak bu üreticiyi bildiren kulak içi kulaklıklar
  - **Her zaman**: Tüm cihazlar
  - **Hiçbir zaman**
- OPPO'da ayrıca **Her bağlantıda Hi-Res iste (her seferinde yeniden bağlanır)** ayarı bulunur.
- vivo'da ayrıca **Her bağlantıda LE Audio'yu denetle** ayarı bulunur.
- Sony: LDAC'ı seçtiğinizde BlueCaster kulaklığın ses kalitesi modunu açar. Bu henüz gerçek kulaklıklarla denenmediği için yalnızca geliştirici modunda çalışır.
- Nothing (ve CMF): LDAC veya LHDC V5'i seçtiğinizde BlueCaster kulaklığın yüksek çözünürlüklü codec ayarında bu codec'i seçer. Bu henüz gerçek kulaklıklarla denenmediği için yalnızca geliştirici modunda çalışır.
- Soundcore: LDAC'ı seçtiğinizde BlueCaster kulaklığın LDAC ayarını açar. Bu henüz gerçek kulaklıklarla denenmediği için yalnızca geliştirici modunda çalışır.
- EarFun: LDAC'ı veya bir aptX codec'ini seçtiğinizde BlueCaster kulak içi kulaklığın codec ayarını buna göre değiştirir. Üreticisi olarak EarFun'ı bildirmeyen kulak içi kulaklıklar için **Her zaman**'ı seçin. Bu henüz gerçek kulak içi kulaklıklarla denenmediği için yalnızca geliştirici modunda çalışır.
- Technics, Edifier, Audio-Technica, UGREEN ve Cambridge Audio: LDAC'ı seçtiğinizde BlueCaster kulaklığın LDAC ayarını açar. Audio-Technica'da yalnızca bazı modeller desteklenir. Bu henüz gerçek kulaklıklarla denenmediği için yalnızca geliştirici modunda çalışır.
- FiiO alıcıları (BTR serisi): LDAC, aptX, aptX HD veya AAC'yi seçtiğinizde alıcı bu codec'i sunmuyorsa BlueCaster codec'i alıcıda açar. FiiO Control, işaretlenmemiş her codec'i kapatır. BlueCaster hiçbir codec'i kapatmaz. Codec yine de görünmezse BlueCaster önceki codec listesini geri yükler. Yalnızca BlueCaster'ın tanıdığı modeller değiştirilir. Bu henüz gerçek alıcılarla denenmediği için yalnızca geliştirici modunda çalışır.
- SoundPEATS, QCY ve Moondrop: LDAC'ı seçtiğinizde BlueCaster kulak içi kulaklığın LDAC ayarını açar. BlueCaster bu kulak içi kulaklıkları üreticisine göre tanıyamaz, bu nedenle **Otomatik** bunu hiçbir zaman kullanmaz. Bunun yerine o üretici için **Her zaman**'ı seçin. BlueCaster bu durumda yalnızca o üreticinin kulaklıkları gibi yanıt veren kulak içi kulaklıkları değiştirir, diğer cihazlara dokunmaz. SoundPEATS kulak içi kulaklıklarda Multipoint açıkken hiçbir şey değiştirilmez. QCY için LE Audio veya işitme cihazları açık olmalıdır, çünkü BlueCaster QCY kulak içi kulaklıklarını Bluetooth LE üzerinden bulur. Bu henüz gerçek kulak içi kulaklıklarla denenmediği için yalnızca geliştirici modunda çalışır.
- SoundPEATS, EarFun, UGREEN, 1MORE ve Moondrop: Gürültü denetimi için **Otomatik** ayarı bu kulak içi kulaklıkları verdikleri yanıttan tanıyabilir. Gürültü denetimi görünmezse üretici için **Her zaman**'ı seçin, ardından kulak içi kulaklığı yeniden bağlayın.
- Technics: Gürültü denetimi, pil düzeyi ve ekolayzer için **Her zaman**'ı seçin. Technics kulaklıklar üretici olarak Technics yerine yongalarının üreticisini bildirdiği için **Otomatik** bunları tanımaz. BlueCaster yalnızca EAH-AZ80 ve EAH-AZ100 modellerini denetler.
- Birden fazla üretici için **Her zaman**'ı seçerseniz BlueCaster gürültü denetimi için bu üreticileri sırayla dener. Kulak içi kulaklığın kendi bildirdiği üretici önce denenir.
- Değişiklikler bir sonraki akış başladığında etkinleşir. Değiştirilmiş bir ayar olduğu sürece bunu bildiren bir başlık görünür; **Tümünü kapat** ayarları sıfırlar.
- Geliştirici modu kapalıyken bu ayarlar kullanılmaz.

### Bağdaştırıcılar {#developer-adapters}

- **Wi-Fi kanallarından kaçınma için birleşik mod** (bkz. [Birleşik mod](#afh-blend)).
- **RTL8761B dışındaki Realtek yongalarında bağdaştırıcı sürücüsündeki üretici yazılımını kullan**.
- **Bluetooth bağdaştırıcısı olmayan cihazları da göster**: **Bağdaştırıcılar** listesinde görünmeyen bir bağdaştırıcı için.
- **MediaTek LE Audio**: MediaTek bağdaştırıcıları için deneyler.

### Günlük kaydı {#developer-logging}

- Günlük dosyalarının ne kadar süre saklanacağı (varsayılan 7 gün).
- Gün başına günlük boyutu sınırı (varsayılan 100 MB).
- Sürekli açık ayrıntılı günlük kaydı: 24 saatlik veya 1 saatlik sınır yoktur ve kayıt çekirdek başladığı andan itibaren etkindir.
- 10 saniyede bir yazılan akış durumu satırı.
- **İlk paketleri günlüğe yaz**: Her paketin boyutunu, zaman damgasını ve ilk baytlarını günlüğe yazar.
- **İşaret ekle**: Günlüğe numaralı bir satır yazar. Böylece o anı daha sonra bulabilirsiniz.

Geliştirici modu kapatıldığında varsayılanlar geri yüklenir.

### Eş alıcı testi {#developer-receiver}

Bu aracı kullanmak için **Araçlar > Araçları seçin** bölümünde **Eş alıcı testi** ayarını açın. Araç, başka bir bilgisayardaki ölçüm alıcısına akış yapar ve gönderilenle ulaşanı karşılaştırır (bkz. [Eş alıcı testi](#receiver)).

### Yonga {#developer-chip}

- Bu aracı kullanmak için **Araçlar > Araçları seçin** bölümünde **Yonga araçları ve desteklenmeyen bağdaştırıcılar** ayarını açın.
- Araç, WinUSB kullanan bir bağdaştırıcıda yonga betiği çalıştırır: yongaya gönderilen, elle yazılan veya dosyadan yüklenen istekler.
- Bu araç, bir yonga için destek ekleyenlere yöneliktir (bkz. [Yonga desteği ekleme](chip-support#chip-scripts)).
- Yongayı değiştirebilecek satırlar yalnızca **Bunları çalıştır** düğmesine tıkladıktan sonra çalışır.
- Bluetooth bu işlem için durur ve yeniden gerektiğinde tekrar başlar.

Aynı ayar açıkken **Bağdaştırıcılar** ekranında ayrıca şunlar bulunur:

- WinUSB kullanan bir bağdaştırıcıda **Yonga bilgilerini oku**: Yonganın birkaç okuma komutuna verdiği yanıtları, yonga için destek ekleyecek kişiler için `logs\probe\` klasörüne kaydeder. Bluetooth bu işlem için durur ve yeniden gerektiğinde tekrar başlar. Ardından **GitHub'da bildir**, bu bilgilerin önceden doldurulduğu bir sorun kaydı açar.
- BlueCaster'ın kullanamadığı bir bağdaştırıcı için WinUSB (bkz. [BlueCaster'ın kullanamadığı bağdaştırıcılar](usage#unsupported-adapters)).

### Hata ayıklama {#developer-debug}

Deneysel özellikler; tümü varsayılan olarak kapalıdır.

- **Hizmetleri göster** (bkz. [Hizmetler ve eşleştirme anahtarları](#shared-pairing)).

**Eşleştirme anahtarları ve Windows** altında:

- **Eşleştirme anahtarlarını göster** (bkz. [Eşleştirme anahtarları](#pairing-keys)).
- **Orijinal sürücü geri yüklenirken LE anahtarlarını da Windows'a kopyala**: **Orijinal sürücüyü geri yükle** sırasında BlueCaster'ın LE anahtarlarını (Long Term Key, EDIV, Rand, anahtar boyutu, Identity Resolving Key) Windows'a yazar.
  - Seçenek yalnızca, LE anahtarlarını Windows'un o bağdaştırıcı için zaten sakladığı cihazları etkiler.
  - Windows'un eski anahtarları, yalnızca sizin Windows kullanıcınızın okuyabildiği `pairing\replaced_windows_keys.json` dosyasına kaydedilir.
- **Windows ile karşılaştır** (yönetici izni gerekir): Bir bağdaştırıcı için, bağlantı anahtarları ve LE anahtarları BlueCaster'da ve Windows'ta aynı olan, farklı olan veya yalnızca bir tarafta bulunan cihazları sayar.
  - Sonuç yalnızca sayıları gösterir ve günlüğe yazar; hiçbir zaman adres veya anahtar göstermez. Bu nedenle sonucu güvenle paylaşabilirsiniz.
  - Sonuç ayrıca Windows'un bağdaştırıcı ve LE cihazları için sakladığı değerlerin adlarını, türlerini ve boyutlarını listeler; verilerini asla listelemez.

## Codec seçenekleri {#developer-codec-options}

### SBC çerçeve ayarları {#sbc-frame-setup}

SBC ve SBC XQ ayarlarındaki **Çerçeve ayarları**, geliştirici modu gerektirir.

- Blok sayısını, alt bantları, bit ayırma yöntemini ve SBC için kanal modunu belirler.
- Otomatik ayarında 16 blok, 8 alt bant, Loudness ve Joint stereo kullanılır.
- Cihaz bir değeri kabul etmezse BlueCaster bağlanırken o değer için Otomatik'i kullanır.
- Bir kullanıcının test ettiği bir Sony cihazında 12 blok sesi bozar ve bağlantının kesilmesine yol açabilir. Kodlayıcının çıktısı doğru çözülür ve diğer blok sayıları sorunsuz çalar.
- Seçimleriniz kayıtlı kalır, ancak geliştirici modu kapalıyken kullanılmaz.

### aptX Adaptive: Kaynak zamanlamalı {#aptx-adaptive-source-timed}

**Kaynak zamanlamalı** anahtarı, aptX Adaptive ve aptX Adaptive LL ayarlarındadır. Geliştirici modu gerekmez.

- Bu anahtar, Bose QC Ultra Headphones gibi aptX Adaptive ile sessiz kalan kulaklıklar içindir.
- BlueCaster her pakete, Bluetooth bağdaştırıcısının saatinden alınan çalma zamanını ekler.
- Bağdaştırıcının bu saati bildirebilmesi gerekir. Bildiremezse akış başlamaz ve nedeni günlüğe yazılır.

### Opus (PipeWire) {#opus-pipewire}

- **Opus (PipeWire)** kartı, PipeWire alıcıları için PipeWire'ın Opus 05 codec'idir. Kart yalnızca **Geliştirici > Akış > Codec ayarları > Opus (PipeWire) codec'i** açıkken görünür.
- BlueCaster, kartı nerede olursa olsun Opus 05'i yalnızca siz seçtiğinizde kullanır. Bu ayar kapalıyken Opus 05 seçilmiş olsa bile kullanılmaz.

#### Opus 05 ayrıntıları {#opus-05}

Opus 05, PipeWire'ın kendi A2DP Opus üretici codec'idir (vendor ID 0x000005F1, codec 0x1005; PipeWire'da `opus_05`). Yalnızca PipeWire bu codec'i uygular. Bu nedenle alıcının, PipeWire'ı A2DP alıcısı olarak çalıştıran bir bilgisayar olması gerekir.

- BlueCaster yalnızca stereo müzik gönderir (5.1 / 7.1 yok, dönüş kanalı yok).
- 48 kHz, 10 ms çerçeveler (alıcı yalnızca bunu destekliyorsa 20 ms).
- Opus ile aynı libopus kodlayıcısı ve bit hızları kullanılır; bit hızı alıcının sınırını aşmaz.
- Otomatik bu codec'i hiçbir zaman seçmez. **Codec'ler** ekranında (**Opus (PipeWire) codec'i** ayarı açıkken) veya `-c opus05` ile seçin.
- Opus 05, PipeWire'ın yeteneklerini sunan sanal bir alıcıya karşı uçtan uca testi geçer, ancak gerçek bir PipeWire alıcısıyla henüz denenmemiştir.

| Ubuntu | PipeWire | Çözdüğü codec'ler |
|:--|:--|:--|
| 24.04 LTS | 1.0.5 | Yalnızca Opus 05 |
| 25.10 | 1.4.7 | Opus 05 ve Android'in Opus'u |
| 26.04 LTS | 1.6.2 | Opus 05 ve Android'in Opus'u |

PipeWire, A2DP alıcısı olarak Opus 05'i 0.3.57 sürümünden, Android'in Opus'unu (`opus_g`) ise 1.2.0 sürümünden beri çözebiliyor. Bu codec'lerin hiçbiri BlueCaster ile henüz test edilmemiştir.

### SSC {#ssc}

- **SSC** kartı, Samsung'un Galaxy Buds için geliştirdiği codec'tir. SSC, Samsung Scalable Codec'in kısaltmasıdır; Samsung 24 bit modlara Samsung Seamless Codec adını verir.
- BlueCaster, kartı nerede olursa olsun SSC'yi yalnızca siz seçtiğinizde kullanır.
- SSC, Galaxy Buds 2'de çalışır (bkz. [Doğrulanmış donanım](hardware#headphones)). Diğer Galaxy Buds modelleri henüz test edilmemiştir.

| Örnekleme hızı | Bit derinliği | Bit hızı | ABR ile |
|:--|:--|:--|:--|
| 44,1 kHz | 16 bit | 192 kbps | 128'e, ardından 88 kbps'ye kadar düşer |
| 48 kHz | 16 veya 24 bit | 192 kbps | 128'e, ardından 88 kbps'ye kadar düşer |
| 96 kHz | 24 bit | 584 kbps | 291'e, ardından 152 kbps'ye kadar düşer |

- **Otomatik** ayarında SSC 48 kHz'de çalışır; kulak içi kulaklıklar 24 bit modu bildiriyorsa 24 bit kullanılır.
- 44,1 ve 48 kHz'de, kulak içi kulaklıklar 192 kbps bildirmiyorsa SSC 128 kbps'de çalışır.
- **ABR**, bağlantı tıkandığında bit hızını düşürür ve bağlantı düzeldiğinde yeniden yükseltir. Galaxy telefonlar da aynısını yapar.
- Komut satırında `-c ssc` kullanın. 96 kHz için `--rate 96000` ekleyin.
- 44,1 ve 48 kHz'de en yüksek bit hızı 192 kbps'dir. Yalnızca 96 kHz modu daha yükseğe çıkar ve bu modu yalnızca o modu bildiren kulak içi kulaklıklar kullanabilir.
- Galaxy Buds 2, 16 bitte 44,1 ve 48 kHz'i, 24 bitte 48 kHz'i bildirir, ancak 96 kHz modu bildirmez. Bu nedenle SSC bu kulak içi kulaklıklarda 48 kHz, 24 bit ve 192 kbps'de çalışır.
- BlueCaster'ın Samsung ile bir bağlantısı yoktur ve Samsung, BlueCaster'ın SSC desteğini onaylamamıştır.

### OPPO Hi-Res {#oppo-hi-res-again}

LHDC V5 ayarlarındaki **Hi-Res'i yeniden iste**, cihazın bildirdiklerini ve BlueCaster'ın daha önce istekte bulunduğunu unutur. Bir sonraki bağlantıda istek yeniden gönderilir (bkz. [OPPO Hi-Res](usage#oppo-hi-res)).

## Ses cihazı seçenekleri {#developer-audio-options}

### Crossfeed {#crossfeed}

**Geliştirici > Özellikler > Crossfeed** açıkken **Ses cihazları** ekranındaki her cihazın **Ekolayzer** altında bir **Crossfeed** ayarı bulunur. Bu ayar, kulaklığın sesini hoparlörlere daha çok benzetir: Ön ayarın frekansının altında her kulak diğer kanalı da biraz duyar.

- Ön ayarlar bs2b'den alınmıştır: **Varsayılan** (700 Hz, 4,5 dB), **Chu Moy** (700 Hz, 6 dB) ve **Jan Meier** (650 Hz, 9,5 dB).
- **Çok güçlü** (1000 Hz, 2 dB) ve **Güçlü** (700 Hz, 3 dB), diğer kanalı tüm bs2b ön ayarlarından daha fazla karıştırır.
- Açılır panelde, kullanılan cihaz için bir **Crossfeed** anahtarı bulunur. Anahtar kapatıldığında ön ayar korunur.
- Crossfeed yalnızca stereo akışları etkiler. Değişiklikler oynatma sırasında bile hemen uygulanır.

### Windows varsayılan cihazları {#developer-default-devices}

Geliştirici modu, **Ses cihazları** ekranında, geliştirici modu dışında her zaman açık olan iki anahtarı gösterir:

- Sanal bir cihaz veya ses cihazı için **Bağlıyken Windows varsayılan çıkışı yap** (bkz. [Bağlıyken Windows varsayılan çıkışı](usage#default-output-while-connected)). Windows'ta varsayılan cihazı değiştirmek için genel bir API yoktur. BlueCaster, diğer ses değiştirme araçları gibi belgelenmemiş IPolicyConfig arabirimini kullanır (Windows 10 ve 11).
- **Giriş kaynağı** altında **Bağlıyken Windows varsayılan girişi yap**: Cihaz bağlıyken kablonun kayıt tarafını (*CABLE Output*) Windows'un varsayılan mikrofonu yapar.

Mikrofonun **Açık** modu, mikrofonu açık tutar. Bu durumda bir çıkış cihazını kaydeden uygulama (örneğin OBS'nin ses çıkışı yakalaması) mikrofonun sesini oradan alabilir. **Otomatik**, bir ses kartını kimin dinlediğini anlayamaz. Geliştirici modu kapalıyken **Açık** olarak ayarlanmış bir cihaz **Otomatik** gibi davranır.

### Kaynak listelerinde tüm ses cihazları {#every-audio-device}

**Geliştirici > Özellikler > Kaynak listelerinde tüm ses cihazlarını göster** açıkken **Çıkış kaynağı** ve **Giriş kaynağı** listeleri tüm cihazları sunar:

- Kayıt tarafı olmayan çıkışlar (hoparlörler vb.) yalnızca mikrofonu çaldıkları için **Dinleme** altında görünür.
- VB-CABLE'ın 16 kanallı kablosu *CABLE Output · CABLE In 16ch* olarak görünür: Önce paylaştığı kayıt tarafının adı, ardından kendi adı gelir.
- Çıkış kaynağı olarak kullanılan kablo gri görünür ve adından sonra *(çıkış kaynağı olarak kullanılıyor)* yazar.

### Ses karıştırıcısı ve çıkışı sessize alma {#volume-mixer}

**Geliştirici > Özellikler > Ses karıştırıcısını kullan** açıkken BlueCaster bilgisayarın çıkışını sessize alabilir ve her uygulamanın ses düzeyini ayarlayabilir.

- **Bağlıyken Windows varsayılan çıkışını sessize al** (**Ses karıştırıcısı** ekranında; varsayılan olarak kapalı), akış sırasında varsayılan çıkışı sessize alır ve akış durduğunda sesi yeniden açar.
  - Sessize alma, test tonu dışındaki tüm yakalama kaynakları için geçerlidir.
  - Sessize alma, BlueCaster'ın yakaladığı sesi etkilemez.
- Sessize alma açıkken Windows'un sessize alma tuşu, cihaz yerine kulaklığı sessize alır: BlueCaster sessizlik gönderir. Sesi geri getirmek için tuşa yeniden basın. Cihaz sessiz kalır.
- Windows'ta sesi de açan ses düzeyi tuşları, cihazı sessiz tutar ve kulaklığın çalmaya devam etmesini sağlar.
- LE Audio cihazında sessize alma tuşu yalnızca cihazı sessiz tutar.
- Kendiniz sessize aldığınız bir cihaz sessiz kalır.
- Geliştirici modu kapalıyken, bu ayar ne olursa olsun sessize alma hiçbir zaman uygulanmaz.
- **Ses karıştırıcısı** ekranı ve açılır panel, sessize alma açık olsun veya olmasın her uygulamanın ses düzeyini ayarlar. Çıkış sessizken de çalışmaya devam ederler; bu durumda Windows karıştırıcısı sesi kesebilir.
- Windows'un varsayılan çıkışı sanal bir cihazsa, bu cihazı sessize almak akışı da sessizleştirebilir. Bu durumda sessize almayı kapatın.

{: .warning }
BlueCaster beklenmedik şekilde kapanırsa cihaz sessiz kalır. Sesi Windows'tan açın.

## En büyük medya paketi boyutu (cihaz başına) {#max-packet}

**En büyük medya paketi boyutu**, her Bluetooth paketindeki ses verisinin üst sınırını 679 ile 1679 bayt arasında belirler. Farklı bir değer gerektiren ses cihazlarına ayrı değer verebilirsiniz.

- Değeri **Geliştirici > Akış > Codec ayarları** bölümünde, kayıtlı her cihaz için bir alanda veya CLI modunda `--max-packet <bytes>` ile ayarlayın.
- Ses cihazının kendi sınırı (MTU) da her zaman geçerlidir ve BlueCaster ikisinden küçük olanı kullanır.
- Değişiklikler bir sonraki bağlantıdan itibaren geçerli olur.
- Değer kayıtlı kalır, ancak geliştirici modu kapalıyken kullanılmaz. Bu durumda varsayılan değer geçerli olur.

**1005 (varsayılan) önerilir.**

- 1005, tek bir Bluetooth temel bant paketine (3-DH5) sığar.
- Daha büyük değerler ek yükten yalnızca %1-2 tasarruf sağlar ve kaybolan her paketle daha fazla ses kaybolur.
- 679, tek bir 2-DH5 paketine sığar ve LDAC'ın kabul ettiği en küçük değerdir.

## Gönderim kuyruğu sınırı {#send-queue-limit}

**Geliştirici > Akış > Codec ayarları > Gönderim kuyruğu sınırı**, bir medya paketinin atılmadan önce gönderim kuyruğunda ne kadar bekleyebileceğini belirler: 50 ile 2000 ms arası (boş = 100 ms).

- Sınırın kendisi gecikme eklemez ve iyi bir bağlantıda hiçbir paket sınıra yaklaşmaz. Sınır, iyi bir bağlantıda gecikmeyi azaltmaz (bkz. [Gecikme](usage#latency)).
- Sınır yalnızca radyo bağlantısı takıldığında önem kazanır. Bu durumda daha kısa bir sınır, seste bir boşluk karşılığında sonrasında daha az gecikme sağlar.

## Eskimiş ses ve akışın yeniden başlatılması {#stale-audio}

- Bağdaştırıcı, 100 ms içinde iletemediği medya paketini atar. Yalnızca ses atılır: Denetim iletileri, AVRCP ve aramalar her zaman ulaşır. Bu özelliği olmayan bir bağdaştırıcı tüm paketleri tutar.
- `BLUECASTER_MEDIA_FLUSH_MS` ortam değişkeni, 1279 ms'ye kadar farklı bir sınır belirler. `0` atmayı kapatır ve gönderim kuyruğu sınırı 350 ms'ye döner (LHDC V5 düşük gecikmede 100 ms).
- 10 saniye içinde sesin %40'ı veya daha fazlası kaybolursa, bağlantı 5 saniye boyunca kayıpsız çalıştığında akış otomatik olarak yeniden başlar. Yeniden başlatma en fazla 30 saniyede bir yapılır. `BLUECASTER_RESYNC_LOSS_PCT` farklı bir eşik belirler, `0` ise yeniden başlatmayı kapatır.
- **Tanılama > Bağlantı kalitesi** ekranındaki **Atılan paketler**, bağdaştırıcının attığı paketleri de içerir.

## Medya akışını doğrulama (bluecaster_decode) {#verify-stream}

Çoğu kulaklık hangi codec'in kullanıldığını gösteremez. Bir HCI yakalaması, BlueCaster'ın gerçekte ne gönderdiğini denetlemenizi sağlar.

### Yakalama kaydetme {#hci-capture}

- **Tanılama > HCI yakalamayı başlat** / **HCI yakalamayı durdur**, bir HCI paket günlüğü kaydeder: Ayarlar klasörünün en üst düzeyinde `hci_<date>_<time>.pklg`.
- Günlük, codec anlaşmasını ve gönderilen her medya paketini içerir.
- CLI modunda `--hci-capture <file.pklg>` çalışmanın tamamını kaydeder.
- Yakalama varsayılan olarak maskelenir. Ses, Bluetooth adresleri, cihaz adları, eşleştirme anahtarları ve klavye ile fare girişleri yakalamada yer almaz. Paket boyutları ve zamanlama korunur.
- **Tanılama paketini kaydet**, maskelenmiş yakalamaları içerir.
- Sesi `bluecaster_decode` için korumak üzere, yakalamayı başlatmadan önce **Geliştirici > Günlük kaydı > HCI yakalamalarında sesi koru** seçeneğini açın. CLI modunda `--hci-capture-keep audio` ekleyin.
- **HCI yakalamalarında adresleri, anahtarları ve girişleri koru** cihaz adlarını da korur. Bu iki seçenekten biri açıkken kaydedilen yakalama tanılama paketine eklenmez.
- Yakalamayı bağlanmadan önce veya akış sürerken başlatabilirsiniz.
- Yakalamayı bir bağlantı sırasında başlatırsanız BlueCaster önce hatırladığı bağlantı kurulum paketlerini yazar (L2CAP kanal kurulumu ve codec anlaşması dahil AVDTP sinyalleşmesi). Böylece dosya yine de çözümlenebilir.
- Tanılama, kayıt sırasında ve kayıt durduktan sonra dosya yolunu gösterir.

{: .warning }
LDAC 990 kbps'de bir yakalama saatte yaklaşık 0,5 GB büyür. Yalnızca gerektiği kadar yakalayın.

### Yakalamayı denetleme {#check-capture}

Yakalamayı Wireshark'ta açın veya `bluecaster_decode` geliştirici aracıyla denetleyin (kaynaktan derlenir, bkz. [Derleme](building)):

```
bluecaster_decode "%APPDATA%\BlueCaster\hci_20260925_120000.pklg" -o C:\temp\check
```

Araç, AVDTP sinyalleşmesini izler (SET_CONFIGURATION / RECONFIGURE ve kulaklığın yapılandırmayı kabul edip etmediği). Ardından BlueCaster'ın gönderdiği medya paketlerini çıkarır ve paketlerin anlaşılan yapılandırmaya uyup uymadığını denetler:

| Codec | Denetlenenler | Çıktı |
|:------|:--------------|:------|
| SBC, SBC XQ, FastStream, AAC, aptX, aptX HD, aptX LL, Opus, Opus 05, SSC | Başvuru kod çözücüleriyle tam kod çözme; yapılandırmaya göre çerçeve parametreleri; medya yükü başlığındaki çerçeve sayısı | Dinlemek için `<prefix>.<n>.<codec>.wav` |
| LDAC | Yalnızca çerçeve başlıkları (eşitleme sözcüğü, örnekleme hızı, kanal modu, çerçeve uzunluğu), çerçeve sayısı, bit hızı. Açık kaynaklı bir LDAC kod çözücüsü yoktur | Yalnızca rapor |
| LHDC V5 | Yalnızca çerçeve başlıkları (medya yükü başlığındaki çerçeve sayısı, sıra numaraları), bit hızı. Açık kaynaklı bir kod çözücü yoktur | Yalnızca rapor |
| aptX Adaptive | Yalnızca kendi RTP başlığı (örnek sayısına dayalı zaman damgası, gecikme modu) ve codec paket başlığı. Açık kaynaklı bir kod çözücü yoktur | Yalnızca rapor |

- `bluecaster_decode --le-audio`, bir LE Audio yakalaması (CIS üzerinden LC3) için aynısını yapar.
- Araç her akış için ayrıca RTP sıra boşluklarını, RTP zaman damgasının ne hızla ilerlediğini, bit hızını ve Bluetooth denetleyicisinin kaç ACL paketini tamamlanmış olarak bildirdiğini raporlar.
- Son satır `RESULT: OK` veya `RESULT: PROBLEMS FOUND` olur (çıkış kodu 0 veya 1).

{: .note }
Rapor, BlueCaster'ın ne gönderdiğini ve gönderilen verinin anlaşılan codec için geçerli olduğunu gösterir. Alıcı yalnızca anlaşılan codec'i çözebildiğinden, kulaklıktan gelen doğru ses ile temiz bir rapor birlikte codec'in gerçekten kullanıldığının güçlü bir kanıtıdır.

## Radyo sekmesi ve Birleşik mod {#radio-and-blend}

### Radyo sekmesi {#radio-tab}

**Tanılama > Radyo**, bağdaştırıcının bağlantı için bildirdiği kanal haritasını çizer (Read AFH Channel Map). Böylece Wi-Fi'si olmayan bir bilgisayarda bile bağlantının nerede parazitle karşılaştığını görebilirsiniz.

- Kırmızı kanallar, bağdaştırıcının kendi AFH'sinin dışarıda bıraktığı kanallardır.
- Bir Wi-Fi kanalının genişliğinin büyük kısmı kırmızıysa sekme o kanalın adını verir.
- BlueCaster'ın bağdaştırıcıdan kaçınmasını istediği kanalların (Otomatik veya El ile, bkz. [Wi-Fi kanallarından kaçınma](usage#avoid-wifi)) çevresi çizilir.

Geliştirici modunda **Tara**, Windows'tan yeni bir Wi-Fi taraması ister ve her 2,4 GHz ağı bandın üzerine çizer; sinyal ne kadar güçlüyse ağ o kadar yukarıda görünür.

- Windows 11 24H2 ve sonraki sürümlerde bu liste konum verisi sayılır. Windows konum erişimi isteyebilir. **Masaüstü uygulamalarının konumunuza erişmesine izin ver** kapalıysa Windows liste döndürmez.
- Tarama AFH'yi değiştirmez: Otomatik yine yalnızca bilgisayarın kendi kanalından kaçınır (nedeni için bkz. [Wi-Fi kanallarından kaçınma](usage#avoid-wifi)).

Geliştirici modunda cihaz kartı ayrıca **Bildirilen üretici** satırını gösterir: kulaklığın bildirdiği üretici. Bu genellikle markanın değil, kulaklığın Bluetooth yongasının üreticisidir. Günlük bu üreticiyi her bağlantıda kaydeder. Bize bildirirseniz BlueCaster daha fazla kulaklığı tanıyabilir.

### Birleşik mod {#afh-blend}

**Geliştirici > Bağdaştırıcılar > Wi-Fi kanallarından kaçınma için birleşik mod** açıkken **Wi-Fi kanallarından kaçın** ayrıca **Hafif**, **Orta** veya **Güçlü** düzeyleriyle **Birleşik** seçeneğini sunar. Birleşik mod, Otomatik'in kaçındığı kanallara ek olarak iki sinyalin parazite işaret ettiği Bluetooth kanallarından da kaçınır:

- 11 MHz içinde duyulan Wi-Fi ağları: -90 dBm'den itibaren hesaba katılır, -50 dBm'de tam ağırlık taşır.
- Bağdaştırıcının kendisinin, kanalı son kanal haritalarının dışında ne sıklıkla bıraktığı.

| Ayar | Her zaman kullanımda kalan kanallar (79 kanaldan) |
|:-----|:--------------------------------------------------|
| **Hafif** | 56 |
| **Orta** | 48 |
| **Güçlü** | 40 |

- Ayar ne kadar sıkıysa bir kanaldan o kadar kolay kaçınılır ve her zaman kullanımda kalan kanal sayısı o kadar azalır.
- Hafif veya Orta düzeyde, bağdaştırıcı kanalı sorunsuz kullanmaya devam ediyorsa güçlü bir ağ tek başına yeterli olmaz.
- Birleşik mod etkinken BlueCaster 2 dakikada bir Wi-Fi taraması yapar. Tarama, **Tara** gibi konum erişimi gerektirir. Konum erişimi yoksa karar yalnızca bağdaştırıcının haritasına göre verilir.
- Bu ayar veya geliştirici modu kapalıyken Birleşik mod, Otomatik gibi çalışır.
- `settings.json` dosyasında ve `--afh` ile değerler `blend-mild`, `blend-medium` ve `blend-strong` olur.

{: .warning }
Birleşik mod henüz gerçek bağdaştırıcılarda ölçülmemiştir ve bağlantıyı Otomatik'ten daha kötü hâle getirebilir. Kullanmaya devam etmeden önce [eş alıcı testi](#receiver) ile karşılaştırın.

## Eş alıcı testi (tools/linux_sink) {#receiver}

Bağlantı kalitesi görünümü, BlueCaster'ın ne gönderdiğini gösterir. Gerçekte neyin ulaştığını görmek için Linux çalıştıran ikinci bir bilgisayarda `tools/linux_sink/bluecaster_sink.py` betiğini çalıştırın.

- Alıcı, o bilgisayarın sıradan Bluetooth bağdaştırıcısını doğrudan denetler (yerleşik bağdaştırıcı da kullanılabilir; HCI kullanıcı kanalı üzerinden Bumble).
- Alıcı, LDAC dahil tüm codec'ler için A2DP alıcısı olarak çalışır.
- Alıcı, ulaşan her medya paketini ölçer ve istatistikleri ağ üzerinden sunar.

### Komut satırından {#receiver-cli}

1. `tools/linux_sink` klasörünü Linux bilgisayara kopyalayın. Yalnızca bu klasör yeterlidir.
2. Linux bilgisayarda şunu çalıştırın:

   ```bash
   sh setup.sh      # bir kez: kod çözücü kitaplıkları, Python ortamı (Ubuntu / Debian, Python 3.11+)
   sudo sh run.sh   # alıcıyı başlat (root: Bluetooth bağdaştırıcısını devralır)
   ```

3. Windows bilgisayarda BlueCaster'dan çıkın (bildirim alanı > **Çıkış**) ve şunu çalıştırın:

   ```bash
   bluecaster-core.exe --cli --remote-sink auto -c ldac --test-tone
   ```

- `--remote-sink auto`, alıcıyı yerel ağda bulur ve `-d` başka bir cihaz belirtmedikçe alıcının Bluetooth bağdaştırıcısına akış yapar.
- `--remote-sink <host[:port]>`, alıcıyı aramak yerine doğrudan belirtir.
- `--test-tone` olmadan test, sistem sesini gönderir.
- Alıcının istatistikleri 5 saniyede bir ve sonda yazdırılır:
  - bit hızı
  - kaybolan ve geç kalan paketler (RTP sıra numaraları)
  - titreşim (jitter) ve boşluklar
  - modellenmiş bir oynatma arabelleğindeki ses kesintileri ve atlamalar
  - akış / kod çözme hataları
  - alıcıdaki RSSI, alıcının ideal alım aralığına göre: 0 = iyi, negatif = çok zayıf

### Pencereden {#receiver-window}

Önce hiçbir şeyden çıkmanız gerekmez: Pencere, çalışan BlueCaster'ı kullanır.

1. **Araçlar > Araçları seçin** bölümünde **Eş alıcı testi** ayarını açın. Ardından **Araçlar > Eş alıcı testi** aracını açın.
2. Alıcıyı yerel ağda bulmak için **Alıcı** alanını boş bırakın veya alıcının adresini girin. **Bağlan**, alıcının istatistiklerine bağlanır.
3. Codec'i, codec ayarlarını ve kaynağı (**Test tonu** veya **Sistem sesi**) seçin. Gerekirse alıcının sunduğu L2CAP MTU'sunu ve oynatma arabelleğini ayarlayın.
4. **Başlat**'a tıklayın. Test her adımı denetler ve bu bilgisayarın gönderdiklerini alıcının saydıklarıyla yan yana gösterir.

### Sonuçları yorumlama {#receiver-results}

- İki taraf da bir akışın paketlerini ilk paketinden itibaren sayar. Böylece gönderilen ve alınan paketler karşılaştırılabilir: Sayıların eşleşmesi gerekir.
- Bluetooth, kaybolan radyo paketlerini denetleyicilerin içinde yeniden iletir. Bağdaştırıcı, 100 ms içinde iletemediği sesi atar (bkz. [Eskimiş ses ve akışın yeniden başlatılması](#stale-audio)).
- Bu nedenle zayıf bir radyo bağlantısı, alıcıda boşluklar, titreşim ve ses kesintileri olarak, gönderen tarafta ise atılan paketler olarak görünür.
- İki taraf da denetleyicilerin ne sıklıkla yeniden ilettiğini göremez.
- Bağdaştırıcının başarısız temas sayısı, yalnızca bağdaştırıcının vazgeçtiği paketleri sayar. BlueCaster paketlerden vazgeçmediği için bu sayı normalde 0'da kalır.

Notlar:

- Araç çalışırken o bilgisayarın kendi Bluetooth yığını alıcının bağdaştırıcısını kullanamaz.
- Bulma işlemi 51201 numaralı bağlantı noktasında UDP yayını kullanır. Bu nedenle iki bilgisayarın aynı ağ kesiminde olması gerekir. Aksi takdirde adresi girin.
- Tüm seçenekler ve istatistik protokolü için `tools/linux_sink/README.md` dosyasına bakın.

## Hizmetler ve eşleştirme anahtarları {#shared-pairing}

**Geliştirici > Hata ayıklama > Hizmetleri göster** açıkken kayıtlı bir cihazın **Ses cihazları** ekranında bir **Hizmetler** etiketi bulunur.

- LE Audio girişinde etiket, cihazın son bağlantısındaki GATT hizmetlerini anahtarlar olmadan listeler.
- Klasik bir cihazda etiket, eşleştirme anahtarlarını (**Eşleştirme anahtarlarını göster** açıkken) ve hizmet listesini açar.

### Eşleştirme anahtarları {#pairing-keys}

**Geliştirici > Hata ayıklama > Eşleştirme anahtarlarını göster** açıkken en üstte **Eşleştirme anahtarları** bulunur; üzerine tıklayana kadar daraltılmış durur. Bölüm, hizmetler gibi bir **Ad** / **Değer** tablosudur:

| Ad | Değer |
|:---|:------|
| **Bağlantı anahtarı** | BlueCaster'ın cihaz için sakladığı bağlantı anahtarı ve türü |
| **Uzun Süreli Anahtar (LTK)** | Cihazın LE anahtarı ve boyutu (örneğin *Anahtar boyutu 16*) |
| **Kimlik Çözümleme Anahtarı (IRK)** | Cihazın diğer LE anahtarı |

LE anahtarlarının kaynağı:

- LE anahtarları bağlantı anahtarından elde edilir. BlueCaster bu anahtarları eşleştirmeden hemen sonra veya cihaz daha önce eşleştirildiyse bir sonraki bağlantıda cihazdan ister (Bluetooth her başladığında cihaz başına bir kez).
- İki taraf da Long Term Key'i bağlantı anahtarından türetir (aktarımlar arası anahtar türetme) ve cihaz kendi Identity Resolving Key'ini gönderir.
- LE anahtarlarını yalnızca bunu destekleyen cihazlar ve yalnızca BlueCaster'ın yönettiği bir bağlantıda (genellikle kendi açtığı bir bağlantı) sağlar. LE Audio'nun açık olması gerekmez.
- BlueCaster'da olmayan bir anahtar için hiçbir zaman uydurma bir değer değil, **Kullanılamıyor** gösterilir.
- LE anahtarları eksikse anahtarların altındaki bir satır nedenini açıklar: Henüz istenmemiştir (BlueCaster yalnızca kendi açtığı bir bağlantıda ister) veya cihazın yanıtı (sağlayamıyor, reddetti, yanıt vermedi).

Anahtarları kopyalama:

- Anahtarlar, Bluetooth'un gönderdiği bayt sırasıyla gösterilir (en az anlamlı bayt önce).
- Windows bir anahtarın türünü saklamaz. Bu nedenle Windows'tan içe aktarılan bir anahtar tür 4 alır.
- Bir anahtarın yanındaki kopyalama düğmesi anahtarı kopyalar. Örneğin aynı bilgisayardaki başka bir sisteme, aynı bağdaştırıcıyla aynı eşleştirmeyi verebilirsiniz.

{: .warning }
Bu anahtarlara sahip olan herkes cihazın kimliğine bürünebilir. Anahtarları paylaşmayın.

### Hizmetler {#services}

- Etiket, anahtarların altında (**Eşleştirme anahtarlarını göster** kapalıyken tek başına) cihazın sunduğu hizmetleri bir **Ad** / **GUID** tablosu olarak listeler.
- **Ad**, Bluetooth standardındaki addır; yoksa cihazın kendi verdiği ad, o da yoksa Qualcomm GAIA veya Google Fast Pair gibi bilinen bir üreticinin adıdır. Hiçbiri yoksa **Bilinmeyen hizmet** görünür.
- BlueCaster listeyi cihaz bağlıyken ister. Cihaz bağlı değilse etiket, cihazın son bağlantısındaki listeyi gösterir.

## aptX Adaptive kodlayıcısı {#aptx-adaptive-encoder}

- Kodlayıcı, [AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) projesinin saf Rust ile yazılmış aptX Adaptive kodlayıcısıdır (MIT).
- Kaynak proje kodlayıcıyı, sayısal tabloları yasal yollarla edinilmiş ticari Qualcomm ikili dosyalarından ve havadan alınan yakalamalardan yeniden oluşturulmuş bir temiz oda (clean-room) uygulaması olarak tanımlar. Hiçbir Qualcomm kodu, SDK'sı veya ikili dosyası dahil değildir (bkz. [Lisanslar](licenses)).
- aptX Adaptive birim testlerini, kaynak projenin bit düzeyinde birebir test paketini ve sanal Bluetooth alıcısına (`tools/emu`) karşı uçtan uca testi geçer.
- Uçtan uca test RTP başlığını, paket boyutlarını ve çerçeve türlerini denetler. Açık bir kod çözücü olmadığından ses çözülmez.
- Kaynak proje, kodlayıcının Linux / PipeWire üzerinde Bose QuietComfort Ultra (1. nesil) ve B&W Px7 S2e ile 48 kHz'de, Yüksek ve Düşük gecikme modlarında çalıştığını bildiriyor.

## Codec uygulama notları {#codec-implementation}

- **aptX HD ve aptX Low Latency**, Android / PipeWire uygulamalarını izler ve kodlama/kod çözme gidiş-dönüş testlerini geçer.
- **LHDC V5**: BlueCaster, Google'ın Android 17'ye eklediği LHDC V5 kodlayıcısının C'ye aktarılmış bir sürümünü kullanır (AOSP, Apache-2.0). Bu sürümün çıktısı AOSP Rust kodlayıcısıyla bit düzeyinde birebir aynıdır ve A2DP sinyalleşmesi Android'in `a2dp_vendor_lhdcv5` uygulamasını izler. LHDC V2/V3 ve kayıpsız "LHDC-RAW" modu için açık kaynaklı kodlayıcı yoktur.
- **aptX Adaptive**: Bkz. [aptX Adaptive kodlayıcısı](#aptx-adaptive-encoder). Düşük gecikme, R2 alıcılarında 270 kbps kullanır. 96 kHz için 96 kHz'i bildiren bir R2 alıcısı gerekir. Düşük gecikme hiçbir zaman 96 kHz kullanmaz, Otomatik ise 48 kHz aktarır. Komut satırında aptX Adaptive'i `-c aptxad` ile seçin.
- **Opus**: Android'in A2DP Opus üretici codec'i (Android 13+, vendor ID 0x000000E0 Google), 20 ms çerçeveler, libopus 1.6.1. Android'in istediği gibi 256 kbps stereo (Standard 192, Mobile 128 kbps). Sanal bir alıcıya karşı uçtan uca testi geçer.
- **SBC XQ**, 48 kHz'de dual channel ve bitpool 43 kullanır (552 kbps). SBC XQ için SBC'si bitpool 29 veya üzeriyle dual channel'a izin veren bir alıcı gerekir.
- **FastStream**, sanal bir alıcıya karşı uçtan uca testi geçer.

## Platform desteği {#platform-support}

| Bileşen | Windows 10 (x64 / ARM64) | Windows 11 (x64 / ARM64) | Linux (Ubuntu) |
|:----------|:----------------:|:----------------:|:--------------:|
| **BlueCaster** (pencere, bildirim alanı, CLI) | ✅ (gerçek donanımda henüz denenmedi) | ✅ | ❌ |
| [Kaynaktan derleme](building) (Rust, Visual Studio 2022+) | ✅ | ✅ | ❌ |
| `bluecaster_decode` (akış denetleyicisi) | ✅ | ✅ | ❌ |
| Uçtan uca test `tools/emu/run_test.py` | ✅ | ✅ | ❌ |
| Sanal bağdaştırıcı `tools/emu/emu_vhci.py` | ❌ | ❌ | ✅ |
| [Ölçüm alıcısı](#receiver) `tools/linux_sink` | ❌ | ❌ | ✅ |

- Linux araçları Python 3.11 veya sonraki bir sürümü gerektirir (Ubuntu 26.04'te doğrulandı).
- `setup.sh`, Ubuntu / Debian için hazırlanmıştır. Diğer dağıtımlarda paketlerin elle yüklenmesi gerekir.

## Bağdaştırıcı ayrıntıları {#adapter-details}

- **Intel AX211**: Üretici yazılımının önyükleyiciden yüklenmesi 1,5–1,7 sn sürer. `ibt-0180-0041` 0x1B varyantı, `ibt-1040-0041` 0x19 varyantıdır.
- **Intel 7260 / 3160 / 7265 / 3165 / 3168**: BlueCaster, varsa linux-firmware `intel/` klasöründeki uygun `ibt-hw-*.bseq` yamasını uygular.
- **Broadcom**: BlueCaster, Bluetooth sınıfı `E0/01/01` yerine üretici sınıfı `FF/01/01` bildiren bağdaştırıcıları da algılar (BCM20702 OEM USB bağdaştırıcıları).
- **Actions ATS2851**: Bağdaştırıcı, desteklemediği komutları listeler. BlueCaster bu komutları gizler.
- **"Realtek Bluetooth 6.0" USB bağdaştırıcısı (0BDA:A760)**: LMP subversion olarak 0x8761 bildirir.
- **Realtek üretici yazılımı**: linux-firmware'de bir yonga için yapılandırma dosyası yoksa **Üretici yazılımını indir** boş bir `_config.bin` kaydeder ve yonga kendi ayarlarını kullanır. BlueCaster her dosyayı beklenen SHA-256 karmasıyla denetler.
- **MediaTek MT7925'te LE Audio** (deneysel) yalnızca bazı testlerde ses çaldı.

## Test donanımı {#test-equipment}

| Ne | Kurulum | Codec'ler | Sonuç |
|:--|:--|:--|:--|
| Ölçüm alıcısı [`tools/linux_sink`](#receiver) | TP-Link UB500 → Ubuntu 26.04 (Intel AX201), kablosuz | SBC, AAC, aptX, aptX HD, aptX LL, LDAC | ✅ Kayıpsız alındı |
| Sanal bağlantı `tools/emu` (Bumble) | Radyo yok | Tüm codec'ler ve LE Audio | ✅ Uçtan uca test geçiyor |

## Tüm seçenekler {#all-options}

`bluecaster-core.exe --cli` komutunun tüm seçenekleri (temel kullanım: [CLI modu](usage#cli-mode)):

| Seçenek | Açıklama |
|:--------|:---------|
| `-d <addr>` | Kulaklığın / alıcının Bluetooth adresi (`AA:BB:CC:DD:EE:FF`; varsayılan: Windows ile eşleştirilmiş ilk ses cihazı) |
| `--device-name <name>` | `-d` ile birlikte, kayıtlı bir cihazdaki gibi cihazın adı |
| `--noise-control <mode>` | Gürültü denetimi olan kulak içi kulaklıklar: Kulaklıklar desteklediği anda bu gürültü denetimi moduna geçer (`off`, `anc`, `transparency`, `adaptive`) |
| `-l` | Windows ile eşleştirilmiş Bluetooth cihazlarını listeler ve çıkar |
| `-u <adapter>` | Birden çok bağdaştırıcıda WinUSB varsa kullanılacak USB bağdaştırıcısı: örnek kimliği, cihaz yolu veya `VID:PID` (örneğin `0bda:8771`) |
| `-c <codec>` | `ldac`, `aptxhd`, `aptxll`, `aptx`, `aptxad`, `aac`, `sbcxq`, `sbc`, `lhdcv5`, `opus`, `opus05`, `ssc`, `faststream`, `auto` (varsayılan: `auto`) |
| `-q <mode>` | Kalite: `hq` (Yüksek, varsayılan); LDAC ve LHDC V5 için ayrıca `sq` (Orta) ve `mq` (Düşük), LHDC V5 için ayrıca `mhq` (Orta-yüksek); aptX Adaptive için ayrıca `ll` (Düşük gecikme). Diğer codec'ler her düzeyi `hq` olarak çalıştırır |
| `-a` | ABR (LDAC, LHDC V5 ve aptX Adaptive; SBC / SBC XQ: uyarlanabilir bitpool) |
| `--fallback` | Kulaklık `-c` ile belirtilen codec'i sunmuyorsa hatayla durmak yerine, uygulamanın yaptığı gibi kulaklığın sunduğu en iyi codec'e geçer |
| `-m <mode>` | Yakalama modu: `loopback` (varsayılan), `virtual`, `app` |
| `--audio-device <id>` | `-m virtual` için kayıttan yürütme cihazı |
| `--app <exe>` | `-m app` için yürütülebilir dosya (örneğin `spotify.exe`) |
| `--headset-mic` | Kulaklık seti mikrofonu (bkz. [Giriş kaynağı](usage#input-source)): Kulaklığın mikrofonunu `--mic-output` çıkışına çalar; klasik bir cihaz bu sırada arama kalitesinde çalar. `--le-audio` ile birlikte, mikrofonu da taşıyan LE Audio yapılandırmasını kullanır |
| `--mic-output <name>` | Mikrofonun çalındığı çıkış cihazı, adının bir bölümüyle (örneğin `"CABLE Input"`; varsayılan: Windows'un varsayılan çıkışı) veya yazılacak bir `.wav` dosyası |
| `--voice-codec <cvsd\|msbc\|lc3_swb>` | `--headset-mic` ile, klasik bir cihazda: kullanılacak en iyi arama codec'i (kulaklık desteklemiyorsa bir alttaki; varsayılan: iki tarafın da desteklediği en iyisi) |
| `--mic-rate <Hz>` | `--headset-mic --le-audio` ile: mikrofonun örnekleme hızı (örneğin `16000`; kulaklık desteklemiyorsa desteklediği ilk hız kullanılır) |
| `--mic-gain <dB>` | `--headset-mic` ile: mikrofonun kazancı (-12 ile 24 arası; varsayılan 0) |
| `--mic-noise-suppression` | `--headset-mic` ile: mikrofondaki gürültüyü bastırır |
| `--rate <hz>` | Yakalama örnekleme hızı (varsayılan: 48 kHz veya cihazda 48 kHz yoksa cihazın bildirdiği başka bir hız) |
| `--bits <16\|24>` | Bit derinliği (varsayılan: codec destekliyorsa 24) |
| `--max-packet <bytes>` | En büyük medya paketi boyutu, 679-1679, varsayılan 1005 (bkz. [En büyük medya paketi boyutu](#max-packet)) |
| `--sbc-blocks <n>`, `--sbc-subbands <n>`, `--sbc-alloc <method>`, `--sbc-bitpool <n>` | SBC / SBC XQ çerçeve ayarları: bloklar 4/8/12/16 (varsayılan 16), alt bantlar 4/8 (varsayılan 8), bit ayırma `loudness` (varsayılan) veya `snr`, bitpool (varsayılan: kaliteye göre; 53'ün üzeri için `--unlisted-options` gerekir) |
| `--sbc-mode <mode>` | SBC kanal modu: `joint_stereo` (varsayılan), `stereo`, `mono` (dual channel için `-c sbcxq`) |
| `--afh <auto\|off\|6,11>` | AFH ana bilgisayar kanal sınıflandırması (bkz. [Bağlantı kalitesi ve AFH](usage#link-quality)) |
| `--remote-sink <host[:port]\|auto>` | Eş alıcının ne aldığını gösterir; `-d` olmadan o alıcıya akış yapar (bkz. [Eş alıcı testi](#receiver)) |
| `--scan [seconds]` | Yakındaki cihazları listeler ve çıkar (varsayılan 10 saniye) |
| `--probe` | BlueCaster'ın henüz kullanamadığı bağdaştırıcılar için, bağdaştırıcının okuma komutlarına verdiği yanıtları `logs\probe\` klasörüne kaydeder ve çıkar (bkz. [Yonga desteği ekleme](chip-support)) |
| `--script <file>`, `--allow-writes` | Bağdaştırıcıda bir yonga betiği çalıştırır, raporunu kaydeder ve çıkar; `--allow-writes`, yongayı değiştirebilecek satırların çalışmasına izin verir (bkz. [Yonga desteği ekleme](chip-support#chip-scripts)) |
| `-h` | Yardımı gösterir. Yardım, LE Audio seçeneklerini de listeler |
| `--services` | Akış başladığında cihazın SDP'de bildirdiği hizmetleri listeler |

### LE Audio seçenekleri {#le-audio-cli}

`bluecaster-core.exe --cli -h` tüm LE seçeneklerini listeler (bkz. [LE Audio](usage#le-audio)):

| Seçenek | Açıklama |
|:--------|:---------|
| `--le-audio -d <address>` | Bir LE Audio cihazına akış yapar |
| `--le-device <address>` | Gruptaki başka bir cihazı ekler (ikinci kulak içi kulaklık) |
| `--le-scan` | Yakındaki LE Audio cihazlarını listeler |
| `--le-low-latency` / `--le-preset <name>` | Yapılandırmayı seçer |

### Geliştirme ve test seçenekleri {#cli-dev-options}

Bkz. [Derleme](building#emu).

| Seçenek | Açıklama |
|:--------|:---------|
| `--hci-tcp <host:port>` | WinUSB bağdaştırıcısı yerine TCP üzerinden sanal bir denetleyici |
| `--test-tone` | Yakalanan ses yerine solda 1 kHz / sağda 1,5 kHz |
| `--duration <s>` | Bu kadar saniye sonra durur |
| `--sessions <n>` | Uygulamadaki Bağlantıyı kes / Bağlan gibi art arda n kez akış yapar |
| `--restart` | `--sessions` ile: oturumlar arasında Bluetooth'u yeniden başlatır |
| `--listen-idle` | İlk oturumdan önce Bluetooth'u başlatır ve kulaklığın bilgisayara kendiliğinden bağlanmasını bekler |
| `--restart-on-link` | Bağlantı kurulur kurulmaz oturumu yeniden başlatır; bağlanırken bir ayarın değiştirilmesi de aynı etkiyi yaratır |
| `--wait-off` | Kulaklığın kapatılması çalışmayı sonlandırmaz |
| `--eq <Hz>:<dB>[:<Q>[:<type>]],...` | Ekolayzeri bu noktalarla açar; tür `peak`, `lowshelf`, `highshelf`, `highpass` veya `lowpass` |
| `--hci-capture <file.pklg>` | Çalışmanın tamamının HCI yakalaması |
| `--hci-capture-keep <what>` | Yakalamanın koruduğu veriler: `audio`, `private` (adresler, adlar, anahtarlar, girişler) veya `all` |

### --cli olmadan çalıştırma {#without-cli}

- `--cli` olmadan `bluecaster-core.exe` arka planda sürekli çalışan program olarak çalışır ve pencereyi de başlatır.
- `--background` yalnızca bildirim alanı simgesini başlatır. **Bildirim alanında başlat** açıkken **Windows ile başlat** bu seçeneği kullanır.
- `bluecaster-core.exe --quit`, çalışan BlueCaster'dan akışı durdurup kapanmasını ister. Kurulum programı bu seçeneği kullanır.
- `bluecaster-core.exe --resync`, çalışan BlueCaster'ın akışını **Ses gecikmesini sıfırla** gibi yeniden başlatır.

## Ayar dosyaları {#settings-files}

- BlueCaster, `profiles.json` dosyasında her cihaz için bir giriş tutar: cihazın codec'i, her codec'in ayarları ve cihazın codec sırası. Bu dosyada giriş "*cihaz* | *codec*" olarak adlandırılır. Pencere ve bildirim alanı menüsü yalnızca cihazın adını gösterir.
- `settings.json`, uygulama ayarlarını tutar; örneğin **Wi-Fi kanallarından kaçın** ayarı `"afh"` olarak saklanır.
- **Windows ile başlat**, `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` altındaki `BlueCaster` değeridir. Değerin verisi `"<folder>\bluecaster-core.exe"` olur; **Bildirim alanında başlat** açıksa ardından `--background` gelir. Ayarı elle kapatmak için bu değeri silin.
