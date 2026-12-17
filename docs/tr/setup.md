---
title: Kurulum
layout: default
parent: Ana sayfa
nav_order: 1
---

# Kurulum
{: .no_toc }

## İçindekiler
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Gereksinimler

- **Windows 10 / 11** (x64 veya ARM64)
- **BlueCaster için bir USB Bluetooth bağdaştırıcısı.** En iyisi ayrı bir USB bağdaştırıcıdır. Yerleşik bir USB bağdaştırıcısı da çalışır, ancak bu durumda Windows'un kendi Bluetooth'u kalmaz (bkz. [Adım 2](#winusb)).

BlueCaster, WinUSB sürücüsünü kendisi atadığı için [Zadig](#zadig) gerekmez.

## BlueCaster'ı yükleme

Her [sürüm](https://github.com/SeiyaFunaokaJP/BlueCaster/releases), aynı dosyaları içeren iki biçimde sunulur.

| | Kurulum programı | Taşınabilir sürüm |
|:--|:--|:--|
| Dosya (x64) | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| Dosya (ARM64) | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| Başlatma | Başlat menüsündeki **BlueCaster** girdisi | Arşivi istediğiniz yere ayıklayıp `bluecaster.exe` dosyasını çalıştırın |
| Güncelleştirmeler | **Ayarlar > Güncelleştirmeler > Şimdi güncelleştir** | Uygulama yalnızca bildirir |
| Program konumu | `%LOCALAPPDATA%\BlueCaster\` | Arşivi ayıkladığınız yer |

- Kurulum programı yönetici hakları gerektirmez ve bir kaldırma programı ekler.
- Taşınabilir sürümde `bluecaster.exe`, `bluecaster-core.exe` ve `bluecaster-driver.exe` aynı klasörde olmalıdır.
- İki biçim de ayarları, profilleri, bağlantı anahtarlarını ve üretici yazılımını `%APPDATA%\BlueCaster` içinde tutar. Bu sayede biçimler arasında geçiş yapabilirsiniz.

{: .warning }
**Kullanıcı verilerini sil** seçeneğinin işaretini kaldırmazsanız kaldırma işlemi `%APPDATA%\BlueCaster` klasörünü siler.

v1 veya 2.0.x (A2DP Windows Bridge) sürümünden mi yükseltiyorsunuz? Kurulum programını eski sürümün üzerine çalıştırın. Ayarlarınız ve eşleştirmeleriniz korunur ([ayrıntılar](upgrading#from-v1)).

## Adım 1: İlk çalıştırmada kurulum {#first-run}

USB Bluetooth bağdaştırıcısını takın ve BlueCaster'ı başlatın. **Kurulum sihirbazı**, dört adımda ilk bağlantınızı kurmanızı sağlar.

- Henüz ses cihazı yoksa veya WinUSB atanmış bir bağdaştırıcı yoksa sihirbaz açılır.
- **Daha sonra kur** kalan adımları atlar. Sihirbazı yeniden açmak için **Ayarlar > Gelişmiş > Kurulumu başlat** seçeneğini kullanın.

### 1. Bağdaştırıcıyı seçin

- Bağdaştırıcınız listede yoksa bağdaştırıcıyı takın ve **Yenile** düğmesine basın.
- **Desteklenmiyor** olarak işaretlenen bağdaştırıcılar seçilemez.

### 2. Sürücü ve üretici yazılımı

**Bu bağdaştırıcıyı kur**, bağdaştırıcının sürücüsünü WinUSB ile değiştirir ([Adım 2](#winusb)) ve gereken Realtek üretici yazılımını indirir ([Üretici yazılımı](#firmware)). Windows yönetici izni ister.

{: .warning }
Windows'un bu bağdaştırıcı üzerinden eşleştirdiği klavye veya fare gibi cihazlar, BlueCaster bağdaştırıcıyı kullandığı sürece Windows'ta çalışmaz. **Bu bağdaştırıcıyı kur** önce bu cihazları listeler. **İptal** düğmesine basarsanız cihazlar çalışmaya devam eder. Kendi USB alıcısı olan cihazlar bundan etkilenmez.

### 3. Ses cihazlarınızı bulun

1. Ses cihazını eşleştirme moduna alın. Tarama otomatik olarak başlar.
2. Cihazın yanındaki **Bağlan** düğmesine basın veya cihazın adresini yazıp **Kullan** düğmesine basın.
3. BlueCaster cihazı kaydeder ve bağlanır. Codec, Otomatik (cihazın desteklediği en iyi codec) olarak ayarlanır.

- **Cihaz ekle**, geçerli cihazın bağlantısını keser ve başka bir cihazı tarar.
- **Eşleştirmeleri Windows'tan içe aktar**, Windows'un bu bağdaştırıcı üzerinden eşleştirdiği cihazları aktarır ([Adım 3](#headphones)).
- **İleri** düğmesine cihaz eklemeden de basabilirsiniz. Cihazları daha sonra **Ses cihazları** ekranından ekleyebilirsiniz.

#### Sanal ses kabloları

Yeni cihazlar, yüklüyse **Hi-Fi Cable** kablosunu, değilse VB-CABLE kablosunu kaynak olarak kullanır.

| Kablo | Önerilen kullanım | Sihirbazda |
|:--|:--|:--|
| Hi-Fi Cable | Ses (en az gecikmeyi ekler) | **İndir**, VB-Audio'nun sayfasını açar |
| VB-CABLE | Kulaklığın mikrofonu | **Yükle**, VB-Audio'nun paketini (1,3 MB) indirip yükler |

- VB-CABLE için yönetici izni istemi görünmezse Windows'u yeniden başlatın.
- BlueCaster yeni bir kablo bulduğunda, kaynağı **Varsayılan cihaz** olan cihazlar bu kabloya geçer.

{: .note }
İki kablo da VB-Audio'nun bağış yazılımıdır ([vb-cable.com](https://vb-cable.com/)). BlueCaster, VB-CABLE'ı içermez ve bağışlar VB-Audio'ya gider. Şirketler ve diğer kuruluşlar her yükleme için lisans almalıdır ([lisanslama](https://vb-audio.com/Services/licensing.htm)).

### 4. Genel ayarlar

Tema, başlangıç, bildirim ve güncelleştirme seçeneklerini Ayarlar'daki gibi belirleyin. İlk kurulum **Windows ile başlat** ve **Bildirim alanında başlat** seçeneklerini açar.

## Adım 2: Bağdaştırıcıya WinUSB atama {#winusb}

BlueCaster, bağdaştırıcıyı Windows'la birlikte gelen genel USB sürücüsü WinUSB üzerinden doğrudan denetler. **Ayrı bir bağdaştırıcı** kullanırsanız yerleşik Bluetooth Windows'ta çalışmaya devam eder.

Sihirbazdaki **Bu bağdaştırıcıyı kur** düğmesi bu işlemi sizin için yapar. İşlemi el ile yapmak için:

1. **Bağdaştırıcılar** ekranını açın.
2. **WinUSB sürücüsüyle değiştir** düğmesine tıklayın ve yönetici izni istemini onaylayın.
3. Sürücü satırında artık **WinUSB** yazar.

Sürücü satırında **Yeniden takın veya Windows'u yeniden başlatın** yazıyorsa bağdaştırıcıyı çıkarıp yeniden takın (yerleşik bağdaştırıcıda Windows'u yeniden başlatın). Bu yapılana kadar bağlantı `failed to initialize WinUSB (error 50)` hatasıyla başarısız olur.

{: .warning }
Bağdaştırıcıya WinUSB atanmışken Windows'un kendi Bluetooth'u bu bağdaştırıcıyı kullanamaz. BlueCaster'a yerleşik bağdaştırıcıyı verirseniz, sürücüsünü geri yükleyene kadar **bilgisayarda hiç Windows Bluetooth'u olmaz** (fare, klavye veya başka ses cihazı kullanılamaz).

### Bağdaştırıcıyı Windows'a geri verme

**Bağdaştırıcılar** ekranındaki **Orijinal sürücüyü geri yükle** düğmesi, bağdaştırıcıyı Windows Bluetooth'una geri verir.

- Windows aynı anda yalnızca bir Bluetooth bağdaştırıcısı kullanır. Başka bir bağdaştırıcı etkinse o bağdaştırıcıyı Aygıt Yöneticisi'nde devre dışı bırakın ve bu bağdaştırıcıyı çıkarıp yeniden takın.
- Windows'un bu bağdaştırıcı üzerinden eşleştirdiği kulaklıklar, yeniden eşleştirme gerekmeden Windows'ta bağlanır. BlueCaster yeni anahtarı Windows'a aktarır.
- LE cihazlarını (LE Audio) Windows'ta yeniden eşleştirmeniz gerekir. Geliştirici modu LE anahtarlarını da aktarmayı deneyebilir ([Hata ayıklama](advanced#developer-debug)).

### Kaldırma sırasında

| Seçenek | Ne yapar | Varsayılan |
|:--|:--|:--|
| **Orijinal Bluetooth sürücüsünü geri yükle** | BlueCaster'ın WinUSB'ye geçirdiği her bağdaştırıcının sürücüsünü geri yükler | Açık |
| **Kullanıcı verilerini sil** | `%APPDATA%\BlueCaster` içindeki ayarları, codec'leri, eşleştirmeleri ve üretici yazılımını siler | Açık |
| **Kaldır: VB-CABLE** | VB-CABLE yüklüyse gösterilir | Kapalı, çünkü başka uygulamalar da kabloyu kullanıyor olabilir |
| **Kaldır: Hi-Fi Cable** | Hi-Fi Cable yüklüyse gösterilir | Kapalı, çünkü başka uygulamalar da kabloyu kullanıyor olabilir |

- Zadig ile kurulan bağdaştırıcılarda **Orijinal Bluetooth sürücüsünü geri yükle** varsayılan olarak kapalıdır. Bu seçeneği açarsanız bu bağdaştırıcıların sürücüsünü Windows seçer.
- Güncelleştirmeler ve sessiz kaldırma (`/S`), WinUSB'yi ve kullanıcı verilerinizi korur.

### Bunun yerine Zadig kullanma {#zadig}

[Zadig](https://zadig.akeo.ie/) ile kurulan bir WinUSB sürücüsü de aynı şekilde çalışır:

1. Zadig'de **Options > List All Devices** seçeneğini belirleyin.
2. USB Bluetooth bağdaştırıcınızı seçin.
3. **WinUSB** seçeneğini belirleyin ve **Replace Driver** düğmesine tıklayın.

### Aygıt Yöneticisi'nde el ile {#device-manager}

Bağdaştırıcı BlueCaster'ın listesinde yoksa veya **Bağdaştırıcılar** ekranındaki bir düğme başarısız olursa Aygıt Yöneticisi'ni kullanın (**Başlat**'a sağ tıklayın). İki işlem de yönetici hakları gerektirir.

**WinUSB sürücüsüyle değiştir**

1. Bağdaştırıcıyı **Bluetooth** altında bulun. **Görünüm > Bağlantıya göre cihazlar**, bağdaştırıcıyı yerleşik Bluetooth'tan ayırt etmenize yardımcı olur.
2. Bağdaştırıcıya sağ tıklayın > **Sürücüyü güncelleştir** > **Sürücüler için bilgisayarıma gözat** > **Bilgisayarımdaki kullanılabilir sürücüler listesinden seçmeme izin ver**.
3. Windows cihaz türünü sorarsa **Evrensel Seri Veri Yolu cihazları** seçeneğini belirleyin.
4. **Uyumlu donanımı göster** seçeneğinin işaretini kaldırın, hem üretici hem model olarak **WinUsb Device** seçeneğini belirleyin, **İleri** düğmesine tıklayın ve onaylayın.
5. BlueCaster'ı yeniden başlatın veya **Bağdaştırıcılar** ekranını yeniden açın.

**Orijinal sürücüyü geri yükleme**

1. **Evrensel Seri Veri Yolu cihazları** altında bağdaştırıcıya sağ tıklayın > **Cihazı kaldır**. Sürücü Zadig'den geldiyse **Bu cihazın sürücüsünü kaldırmayı dene** onay kutusunu da işaretleyin.
2. Bağdaştırıcıyı çıkarıp yeniden takın. Windows kendi sürücüsünü yükler.
3. Bağdaştırıcıda bundan sonra sarı bir işaret görünürse (örneğin Kod 31) **Sürücüyü güncelleştir** > **Sürücüler için bilgisayarıma gözat** > **Bilgisayarımdaki kullanılabilir sürücüler listesinden seçmeme izin ver** > **Generic Bluetooth Adapter** seçeneğini belirleyin.

## Adım 3: Kulaklığınızı bulun {#headphones}

Kulaklığı eşleştirme moduna alın, ardından **Ses cihazları** ekranında **Cihazları tara** düğmesine basın. Tarama 30 saniye sürer. Sihirbazda tarama, bir cihaz bağlanana kadar devam eder.

### Adresi el ile girme

Tarama kulaklığı bulamazsa kulaklığın Bluetooth adresini **Elle:** alanına girip **Kullan** düğmesine tıklayın. `AA:BB:CC:DD:EE:FF` veya `AABBCCDDEEFF` gibi yaygın biçimlerin tümü kabul edilir.

Windows ile eşleştirilmiş bir kulaklığın adresini bulmak için **Ayarlar > Bluetooth ve cihazlar** sayfasını açın, cihaza ve ardından **Özellikler**'e tıklayın.

### Eşleştirmeleri Windows'tan içe aktarma

Windows'un bu bağdaştırıcı üzerinden eşleştirdiği kulaklıklar bu eşleştirmeyi koruyabilir.

- Sihirbazdaki **Eşleştirmeleri Windows'tan içe aktar** bu kulaklıkları listeler. İçe aktarılan cihazlar eşleştirme modu olmadan bağlanır.
- Windows yönetici izni ister.
- **Yine de ekle**, böyle bir cihazı yeni bir cihaz olarak yeniden eşleştirir.

Yeni kulaklıklarda codec **Otomatik**, kaynak ise sistem sesidir. Diğer her şey için [Kullanım](usage) sayfasına bakın.

---

## Üretici yazılımı (Realtek bağdaştırıcıları) {#firmware}

Realtek tabanlı bağdaştırıcılar (TP-Link UB500 gibi) Realtek'in üretici yazılımına ihtiyaç duyar. CSR bağdaştırıcıları üretici yazılımı gerektirmez. Diğer yongalar için [Önerilen bağdaştırıcılar](#adapters) bölümüne bakın.

{: .note }
Realtek bağdaştırıcısı üretici yazılımı olmadan da açılır ve sorunsuz görünür, ancak bağlantı veya akış başarısız olur. Bağdaştırıcı, yüklenen üretici yazılımını gücü kesilene kadar tutar. Bu nedenle dosyaları silmek ancak bilgisayarı yeniden başlattıktan veya bağdaştırıcıyı yeniden taktıktan sonra etkili olur.

### Uygulamada (adım adım indirme)

**Bağdaştırıcılar** ekranı ve sihirbaz, üretici yazılımının durumunu gösterir:

| Durum | Anlamı |
|:--|:--|
| **Üretici yazılımı hazır** | Üretici yazılımı dosyaları yerinde |
| **Realtek dosyası gerekmez** | Yonga **Realtek değil** olarak ayarlanmış |
| **Üretici yazılımı bulunamadı** | Dosyalar eksik. Durum satırı eksik dosyaların adlarını listeler |

**Üretici yazılımını indir**, dosyaları linux-firmware'den (kernel.org) indirir, denetler ve üretici yazılımı klasörüne kaydeder. Bu dosyalar BlueCaster'ın parçası değildir ve yalnızca siz istediğinizde indirilir.

### El ile indirme

1. **İndirme sayfasını aç**, [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt) sayfasını açar. Yonganız için üretici yazılımı ve yapılandırma `.bin` dosyalarını indirin (örneğin `rtl8761bu_fw.bin` ve `rtl8761bu_config.bin`).
2. **Üretici yazılımı klasörünü aç**, `%APPDATA%\BlueCaster\firmware` klasörünü açar. İki dosyayı da bu klasöre koyun.

{: .note }
Bu tescilli Realtek dosyaları linux-firmware projesinden gelir. Yeniden dağıtım koşulları için [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE) dosyasına bakın.

### Realtek'in Windows sürücüsüyle RTL8761B

Realtek'in Windows sürücüsü yüklüyse RTL8761B bağdaştırıcısı (TP-Link UB500 gibi) için indirme gerekmez. BlueCaster sürücünün üretici yazılımını kullanır.

Bunun yerine üretici yazılımı klasöründeki dosyaları yüklemek için bağdaştırıcının üretici yazılımı kutusunda **Özel üretici yazılımı kullan** seçeneğini belirleyin. **Sürücünün üretici yazılımını kullan** önceki duruma döndürür.

### Diğer üreticiler

Diğer üreticilerde bir etiket, üretici yazılımının nereden geldiğini gösterir:

| Etiket | Üretici | Notlar |
|:--|:--|:--|
| **MediaTek sürücüsünden** | MediaTek | Üreticinin Windows sürücüsünü kaldırmayın |
| **Qualcomm sürücüsünden** | Qualcomm | Üreticinin Windows sürücüsünü kaldırmayın |
| **Wi-Fi sürücüsünden** | Marvell | Wi-Fi'yi açık tutun |
| **Üretici yazılımı klasöründen** | Intel | Bkz. [Intel ayrıntıları](#intel-details) |
| **İsteğe bağlı** | Broadcom | Bkz. [Broadcom ayrıntıları](#broadcom-details) |
| **Gerekmiyor** | CSR, Barrot, Actions, Realtek RTL8761C | |

Yüklemeden sonra etikette **Yüklendi** veya **Yüklenmedi** yazar.

### Bluetooth yongası ayarı

**Bağdaştırıcılar** ekranındaki **Bluetooth yongası** listesi, BlueCaster'ın Realtek üretici yazılımı yükleyip yüklemeyeceğini belirler:

| Seçenek | Anlamı |
|:-------|:--------|
| **Otomatik** (varsayılan) | Bilinen Realtek bağdaştırıcıları için yongayı seçer. Diğer bağdaştırıcılara Realtek üretici yazılımı yüklenmez |
| **Realtek değil** | Realtek üretici yazılımı hiçbir zaman yüklenmez |
| **RTL8761BU**, **RTL8822CU**, ... | Otomatik'in tanımadığı bir Realtek bağdaştırıcısı için (örneğin bir OEM ürünü) |
| **Custom** | Yonganın dosyaları yerine üretici yazılımı klasöründeki `custom_fw.bin` ve `custom_config.bin` dosyalarını yükler. Yalnızca Otomatik'in tanıdığı Realtek bağdaştırıcılarında çalışır |

{: .warning }
Realtek olmayan bir bağdaştırıcı için Realtek yongası veya **Custom** seçmeyin. Bağdaştırıcı başlatılamayabilir.

---

## Önerilen bağdaştırıcılar {#adapters}

LDAC gibi yüksek bit hızları için en iyi sonucu USB Bluetooth 5.0 ve üzeri bağdaştırıcılar verir. Kullanıcıların denediği bağdaştırıcılar ve kulaklıklar [Doğrulanmış donanım](hardware) sayfasında listelenir.

| Yonga seti | Örnek ürünler | Üretici yazılımı | Notlar |
|:--------|:-----------------|:---------|:------|
| Realtek | TP-Link UB500, RTL8761BU | Realtek'in sürücüsünden veya [indirin](#firmware) | En çok test edilen |
| Realtek | RTL8852BD (`0BDA:B853`), RTL8852BT, RTL8922A | Realtek'in Windows sürücüsünden veya günlükte adı geçen dosya | Henüz gerçek donanımda test edilmedi |
| Realtek | RTL8761C USB bağdaştırıcıları (ASUS USB-BT540, USB-BT600, Edimax `7392:F611`) | Gerekmez | Kutudan çıktığı gibi çalışır |
| Realtek | RTL8922D | – | Desteklenmiyor ([eklenmesine yardım edin](chip-support)) |
| CSR | CSR8510 USB bağdaştırıcıları | Gerekmez | Kutudan çıktığı gibi çalışır |
| Barrot | Bluetooth 5.3 / 5.4 / 6.0 USB bağdaştırıcıları (`33FA:0001`, `33FA:0010`, `33FA:0012`) | Gerekmez | Şimdiye kadar iki kullanıcı bildirimi |
| Barrot | Bluetooth 6.0 USB bağdaştırıcıları (`33FA:0013`, `33FA:0014`) | Gerekmez | Henüz gerçek donanımda test edilmedi |
| Marvell | Microsoft Surface Pro / Surface Book (88W8897) | Wi-Fi sürücüsünden: Wi-Fi'yi açık tutun | Henüz gerçek donanımda test edilmedi |
| Actions | ATS2851 USB bağdaştırıcıları (`10D7:B012`) | Gerekmez | Henüz gerçek donanımda test edilmedi |
| Broadcom | ASUS BT400 (BCM20702), diğer BCM20702 / BCM20703 / BCM43142 | İsteğe bağlı yama ([ayrıntılar](#broadcom-details)) | Yama olmadan da çalışır |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc` ([ayrıntılar](#intel-details)) | Dosyaların Intel'in sürücüsünden okunması henüz gerçek donanımda test edilmedi |
| MediaTek | MT7925, MT7927, MT7922, MT7921, MT7902 (AMD RZ717, RZ738, RZ616, RZ608) | MediaTek'in sürücüsünden `BT_RAM_CODE_MT*_hdr.bin` veya linux-firmware `mediatek/` | MT7927 henüz gerçek donanımda test edilmedi |
| MediaTek | MT7663 | MediaTek'in sürücüsündeki yama dosyası veya günlükte adı geçen dosya | Henüz gerçek donanımda test edilmedi |
| Qualcomm | QCA61x4, QCA9377, WCN6855 (FastConnect 6900), WCN785x (FastConnect 7800) | Qualcomm'un sürücüsünden veya linux-firmware `qca/` | Henüz gerçek donanımda test edilmedi |
| Qualcomm Atheros | AR3012 ve diğer AR30xx (eski dizüstü bilgisayarlar) | Qualcomm Atheros'un sürücüsünden veya günlükte adı geçen dosyalar | Henüz gerçek donanımda test edilmedi |
| MediaTek, Qualcomm | MT7935, MT7630, MT7650, QCA6290 | – | Desteklenmiyor ([eklenmesine yardım edin](chip-support)) |

linux-firmware'den alınan dosyaları veya günlükte adı geçen dosyaları üretici yazılımı klasörüne koyun.

### Birden çok bağdaştırıcı arasında seçim yapma

BlueCaster, bulduğu ilk WinUSB bağdaştırıcısını kullanır. Başka bir bağdaştırıcıyı kullanmak için **Bağdaştırıcılar** ekranında o bağdaştırıcının kartındaki **Bu bağdaştırıcıyı kullan** düğmesine basın.

### Broadcom ayrıntıları {#broadcom-details}

- Broadcom'un Windows sürücüsü yüklüyse BlueCaster yamayı bu sürücüden yükler. Üretici yazılımı klasöründeki bir PatchRAM `.hcd` dosyası önceliklidir.
- Yama başarısız olursa BlueCaster bağdaştırıcıyı çıkarıp yeniden takmanızı ister ve ardından yamayı atlar.
- Sürücünün yaması henüz gerçek donanımda test edilmedi.

### Intel ayrıntıları {#intel-details}

- Soğuk başlatmadan sonra bağdaştırıcı, günlükte adı geçen `ibt-*.sfi` ve `ibt-*.ddc` dosyalarına ihtiyaç duyar.
- Intel'in Windows sürücüsü yüklüyse BlueCaster bu dosyaları sürücüden okur. Yüklü değilse linux-firmware `intel/` klasöründeki dosyaları üretici yazılımı klasörüne koyun.
- 7260 / 3160 / 7265 / 3165 / 3168 için dosya gerekmez.
