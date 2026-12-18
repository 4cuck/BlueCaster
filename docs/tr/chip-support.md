---
title: Yonga desteği ekleme
layout: default
parent: Ana sayfa
nav_order: 3.5
---

# Yonga desteği ekleme

BlueCaster, Bluetooth bağdaştırıcısını doğrudan (WinUSB üzerinden) yönetir. Bu nedenle bağdaştırıcının çalışması için üreticinin Windows sürücüsünün yaptığı işleri BlueCaster'ın kendisi yapmalıdır. Birçok yongada bu, her başlangıçta üretici yazılımının yüklenmesi anlamına gelir.

| Üretici | Desteklenen | Henüz donanımda test edilmedi | Henüz yükleyici yok |
|:--|:--|:--|:--|
| Intel, Broadcom, CSR | Tümü | | |
| Realtek | Diğerlerinin tümü | | RTL8922D |
| MediaTek | MT7925, MT7921 | MT7927, MT7922, MT7902, MT7663 | Diğer (eski) MediaTek yongaları |
| Qualcomm | | QCA61x4, QCA9377, WCN6855, WCN785x, AR30xx | QCA6290 |

"Test edilmedi" sütunundaki yongaların yükleyicisi var, ancak yükleyici henüz gerçek bir bağdaştırıcıda denenmedi.

Yükleyicisi olmayan yongalar henüz çalışmaz, çünkü kimse bu yongalar için yükleyici yazmadı. Başka bir MediaTek yongası için `app/src/crates/bt-host/src/mediatek.rs` dosyasındaki MT79xx yükleyicisinden başlayın.

Bu sayfada yükleyicinin nasıl ekleneceği açıklanır.

- Bu yongaya sahip bir bağdaştırıcınız olmalıdır. Proje geliştiricilerinde böyle bir bağdaştırıcı yok.
- Kod yazmasanız da yardımcı olabilirsiniz: 1. ve 2. adımlar, katkıda bulunacak kişinin ihtiyaç duyduğu raporu oluşturur.

{: .note }
Bu yapının ardındaki tasarım ve açık konular [geliştirici notunda](../chip-bringup-dev) anlatılır.

## İçindekiler
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Gerekenler

- Windows 10 / 11 yüklü bir bilgisayara takılı bağdaştırıcı
- BlueCaster 2.0.2 veya sonrası (aşağıdaki adımlar için yalnızca uygulama yeterlidir)
- Yükleyiciyi yazmak için: [Derleme](building) sayfasında anlatılan derleme ortamı ve Windows'un kendi sürücüsünün yaptıklarını kaydetmek için [USBPcap](https://desowin.org/usbpcap/) ile [Wireshark](https://www.wireshark.org/)

## Adım 1: Bağdaştırıcıyı BlueCaster'a verin

1. **Ayarlar > Gelişmiş > Geliştirici modu** seçeneğini açın.
2. **Bağdaştırıcılar** ekranında bağdaştırıcının kartındaki **WinUSB sürücüsüyle değiştir** düğmesine tıklayın (Windows yönetici izni ister). BlueCaster'ın henüz kullanamadığı bir yongada bu düğme yalnızca geliştirici modunda etkindir.
3. Kartta **Yeniden takın veya Windows'u yeniden başlatın** yazıyorsa bunu yapın.

{: .warning }
Bağdaştırıcı WinUSB kullandığı sürece Windows'un kendi Bluetooth'u bu bağdaştırıcıyı kullanamaz. Tek Bluetooth'u bu yonga olan bir dizüstü bilgisayarda, Windows üzerinden bağlanan klavyeler, fareler ve kulaklık setleri çalışmayı bırakır. Bunları geri getirmek için aynı karttaki **Orijinal sürücüyü geri yükle** düğmesine tıklayın.

## Adım 2: Yonganın bildirdiklerini okuyun (yonga yoklaması)

Yonga yoklaması, yonganın kendisi hakkında bildirdiklerini bir rapora kaydeder.

1. Bağdaştırıcı kartının **Üretici yazılımı** bölümünde **Yonga bilgilerini oku** düğmesine tıklayın.
2. Yoklama çalışırken Bluetooth yığını kısa bir süre durur.
3. Dosya Gezgini raporu açar: ayarlar klasöründeki (`%APPDATA%\BlueCaster`) `logs\probe\` içinde `probe-<date>_<time>.json`. En yeni 10 rapor saklanır.

### Yoklamanın okudukları

Yoklama yalnızca okur. Yoklama HCI Reset ve üreticiye özgü komut göndermez.

| İstek | Gösterdiği |
|:--|:--|
| Read Local Version Information | HCI / LMP sürümü, üretici (company ID), LMP subversion: çoğu zaman ROM veya üretici yazılımı sürümü |
| Read BD_ADDR | Bağdaştırıcının adresi (bazı yongalarda üretici yazılımı çalışmadan önce sıfır veya yer tutucu bir değer) |
| Read Local Supported Commands / Features, Read Buffer Size | Çalışan kodun sunduğu özellikler: ROM çoğu zaman üretici yazılımından çok daha azını sunar |
| Read Local Name | Bazı ROM'lar kendi adını bildirir |
| LE Read Local Supported Features, LE Read Buffer Size | Aynı bilgiler, LE için |
| USB cihaz tanımlayıcısı, üretici ve ürün dizeleri | Varsayılan kanal üzerinden standart USB istekleri |

Rapor ayrıca şunları kaydeder:

- Windows'un bildirdiği USB yapılandırması (arabirimler, uç noktalar)
- yonganın kendiliğinden gönderdiği tüm olaylar
- yanıtsız kalan her istek. Üretici yazılımı yüklenene kadar hiçbir şeye yanıt vermeyen bir yonga da başlı başına bir bulgudur.

### Komut satırından

Bağdaştırıcının VID:PID değerini veya örnek kimliğini kullanın (ikisi de bağdaştırıcı kartında görünür):

```bat
"%LOCALAPPDATA%\BlueCaster\bluecaster-core.exe" --cli -u 0e8d:7961 --probe
```

Önce bildirim alanındaki simgeyi kullanarak BlueCaster'dan çıkın. Bağdaştırıcıyı aynı anda yalnızca bir program kullanabilir.

### Rapor gönderme

**Yonga bilgilerini oku** işleminden sonra bağdaştırıcının kartında okunan bilgiler ve **GitHub'da bildir** düğmesi görünür.

1. **GitHub'da bildir** düğmesine tıklayın. Şu bilgilerin önceden doldurulduğu yeni bir issue açılır: sürüm, bağdaştırıcı, özet, Windows derlemeniz ve raporun kendisi.
2. Bağdaştırıcıyı nereden edindiğinizi ekleyin. Dizüstü bilgisayarın yerleşik bağdaştırıcısı için dizüstü bilgisayarın modelini yazın.

Rapor issue için fazla uzunsa **Probe report** alanı boş kalır ve Dosya Gezgini rapor dosyasını gösterir. Dosyayı bu alana sürükleyin; dosya olmadan GitHub issue'yu oluşturmaz.

- Raporlar `%APPDATA%\BlueCaster\logs\probe` klasöründedir. En yeni raporun adında en son tarih bulunur.
- Rapor, bağdaştırıcının Bluetooth adresini ve adını içerir. Rapor, kulaklıklarınız hakkında hiçbir bilgi içermez.
- HCI kayıtlarını içeren bir **tanılama paketi** (**Tanılama** ekranı), yoklama raporlarını da `probe/` altında içerir.

## Adım 3: Windows sürücüsünün yaptıklarını kaydedin

Yoklama yonganın durumunu gösterir, ama durumun nasıl değiştirileceğini göstermez. Bunu üreticinin Windows sürücüsü bilir. Sürücünün yaptıklarını bir kez kaydedin; böylece yükleyici aynı adımları tekrarlayabilir.

1. Bağdaştırıcının kartındaki **Orijinal sürücüyü geri yükle** düğmesine tıklayın. Böylece bağdaştırıcıyı yeniden Windows sürücüsü yönetir.
2. USBPcap ve Wireshark'ı yükleyin. Wireshark'ı yönetici olarak başlatın ve bağdaştırıcının bağlı olduğu USBPcap arabiriminde kayıt alın.
   - `USBPcapCMD.exe` (USBPcap klasöründe), her kök hub'daki cihazları listeler.
   - Dizüstü bilgisayarın yerleşik bağdaştırıcısı dahili bir hub'a bağlıdır ve çoğu zaman yalnızca "USB Bileşik Aygıtı" olarak veya VID:PID değeriyle listelenir.
   - Emin değilseniz tüm USBPcap arabirimlerini aynı anda kaydedin.
3. Sürücünün üretici yazılımını yüklemesini sağlayın: bağdaştırıcıyı çıkarıp yeniden takın. Yerleşik bağdaştırıcı için Aygıt Yöneticisi'nde **Cihazı devre dışı bırak**'a, ardından **Cihazı etkinleştir**'e tıklayın. Yeniden başlatmada korunan bir üretici yazılımı, ancak bilgisayar tamamen kapatıldıktan sonra yüklenebilir.
4. Bağdaştırıcı Windows'un Bluetooth ayarlarında görününce kaydı durdurun.
5. İlk paketler arasında bağdaştırıcının cihaz tanımlayıcısını (VID:PID değerini) bulun. Kaydı bağdaştırıcının adresine göre filtreleyin (`usb.bus_id == <bus> && usb.device_address == <address>`) ve kaydedin.

### Nelere bakmalı

Şu sırayla:

- Herhangi bir HCI komutundan önceki **denetim aktarımları** (control transfers): `bRequest`, `wValue`, `wIndex` değerleriyle birlikte `bmRequestType` 0x40 / 0xC0 (vendor, OUT / IN). Bunlar çoğu zaman yonga kimliğini okur veya yonganın bir bölümünü sıfırlar.
- 0xFC00 ile 0xFFFF arasında işlem kodlarına sahip **HCI komutları** (class istekleri, `bmRequestType` 0x20): üreticiye özgü komutlar.
  - Büyük parametrelerle uzun süre tekrarlanan aynı işlem kodu, üretici yazılımının gönderildiğini gösterir.
  - Yanıtlar, her parçanın nasıl onaylandığını gösterir.
- Command Complete / Status dışındaki **olaylar**: üreticiye özgü olaylar (kod 0xFF veya üreticinin kendi kodu, örneğin 0xE4). Örnekler: "üretici yazılımı başlatıldı" ya da Command Complete yerine her üretici yazılımı parçasının onayı.
- İlk HCI Reset'ten önceki **Bulk OUT** verileri: bazı yongalar üretici yazılımını ACL kanalından alır.
- **Dosyanın kaynağı**: gönderilen verileri şu dosyalarla karşılaştırın:
  - sürücünün klasöründeki dosyalar (Aygıt Yöneticisi > sürücü ayrıntıları veya `C:\Windows\System32\DriverStore\FileRepository\`)
  - yonganın [linux-firmware](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/) içindeki dosyaları (`mediatek/`, `qca/`). Bu dosyalar yeniden dağıtılabilir ve BlueCaster kullanıcıları bunları indirebilir.

Sürücünün adımlar arasında beklediği süreleri not edin (kayıttaki zaman damgalarına bakın). Sıfırlanması henüz bitmemiş bir yonga yanıt vermez.

{: .warning }
Kayıtlardan, yoklama raporlarından ve üretici belgelerinden yararlanın. Linux çekirdeğinin `btmtk` veya `btqca` sürücüleri gibi GPL lisanslı kodu kopyalamayın ve yakından izlemeyin: BlueCaster, Apache-2.0 veya MIT lisansıyla dağıtılır ve bu kodlardan türetilen bir yükleyici projeye eklenemez.

## Derlemeden deneyin: yonga betikleri {#chip-scripts}

Yükleyiciyi yazmadan önce, kaydedilen diziyi bir **yonga betiği** ile bağdaştırıcıda deneyin. Yonga betiği, her satırda bir istek olacak şekilde metin olarak yazılmış dizidir. Betik, Bluetooth yığınının yerine çalışır.

- Bağdaştırıcısı olmayan biri bir betik yazıp bağdaştırıcısı olan birine gönderebilir.
- Sonuç bir rapor olarak geri gelir; yeni bir derleme gerekmez.

### Betik çalıştırma

1. Geliştirici modunda **Araçlar > Araçları seçin** bölümünde **Yonga araçları ve desteklenmeyen bağdaştırıcılar** ayarını açın. Ardından **Araçlar > Yonga** aracını açın.
2. WinUSB kullanan bağdaştırıcıyı seçin.
3. Betiği yazın veya bir dosya açın.
4. **Çalıştır** düğmesine tıklayın. Her satırın yanıtı aşağıda görünür.
5. **Raporu göster**, `logs\probe\` içindeki `script-<date>_<time>.json` dosyasını açar. Rapor, betiği de içerir.

Komut satırından: `bluecaster-core --cli -u <adapter> --script <file>`.

### Betik satırları

```text
# her satırda bir istek; wait, timeout= ve chunk= dışındaki sayılar onaltılıktır (0x isteğe bağlı)
hci 1001                           # bir HCI komutu: işlem kodu, ardından parametre baytları
hci fc05 ff
bulk fc09 00 01 02                 # aynısı, bulk OUT kanalında
usb in vendor device 63 0 0 4      # denetim IN: tür, alıcı, istek, değer, dizin, uzunluk
usb out vendor device 64 0 0 01    # denetim OUT: ..., ardından veri baytları
wait 100                           # milisaniye
expect e4 02 01 timeout=5000       # bir olay: kodu ve ilk parametre baytları
bootloader off                     # önyükleyici modu (başlangıçtan itibaren açık)
upload mediatek/patch.bin fc6f 01 01 chunk=240 ack=event:e4:02,01
upload-bulk patch.bin fc09 01      # aynısı, bulk OUT kanalında
```

- `hci` ve `bulk`, komutun Command Complete veya Command Status yanıtını bekler (2 sn) ve durumu ne olursa olsun yanıtı kaydeder.
- `upload`, üretici yazılımı klasöründeki bir dosyayı bu işlem koduna sahip komutlarla gönderir.
  - Her komut, başlık baytlarını ve dosyanın en fazla `chunk` baytını taşır (varsayılan 240).
  - `upload` her onayı bekler: `ack=complete` (varsayılan: bu işlem kodunun durumu 0 olan Command Complete veya Command Status yanıtı) ya da `ack=event:<code>[:<bytes>]`.
  - Hata durumu gönderimi durdurur.
- Betik, başarısız olan ilk satırda (yanıt yok, hata, eksik dosya) durur ve hangi satır olduğunu bildirir.
- Hiçbir satıra yanıt olmayan olaylar da rapora kaydedilir.

### Güvenlik

- **Sormadan çalışır**: yalnızca salt okunur olduğu bilinen istekler. Bunlar standart HCI okumaları (bilgi ve durum parametreleri, Read Local Name, LE okumaları), standart USB tanımlayıcı istekleri, `wait`, `expect` ve `bootloader` satırlarıdır.
- **Yalnızca izin verdiğinizde çalışır**: başka herhangi bir satır içeren betik. Bu satırların listesinin altındaki **Bunları çalıştır** düğmesine tıklayın veya komut satırında `--allow-writes` kullanın.
- **Hiçbir zaman çalışmaz**: yonganın güç kesildiğinde de koruduğu belleğe yazabilen üreticiye özgü komutlar. Ne kadar izin verirseniz verin bu komutlar çalışmaz. Liste `app/src/crates/bt-host/src/chips.rs` içindeki `denied_opcodes` alanındadır (şimdilik CSR'nin BCCMD komutu).
- Önyükleyici modu baştan açıktır; bu nedenle betikten sonra bağdaştırıcı kapatılırken HCI Reset gönderilmez.
- Yonganın RAM'ine yüklenen üretici yazılımı, bağdaştırıcı çıkarılıp takılınca silinir.

## Adım 4: Yükleyiciyi yazın

Buradan sonra yollar depo köküne göredir. Üç crate önemlidir:

| Crate (paket) | Klasör | İçeriği |
|:--|:--|:--|
| `bt-host` | `app/src/crates/bt-host` | Bluetooth ana bilgisayarı: yükleyiciler, yoklama, yonga algılama |
| `bluecaster-core` (kitaplık) | `app/src/crates/core` | Ayarlar ve bağdaştırıcılar: hangi yükleyicinin çalışacağı |
| `bluecaster-core-exe` | `app/src/core` | Hizmetin yürütülebilir dosyası (`bluecaster-core.exe`): pencerenin istekleri, bağdaştırıcı notları |

Son ikisinin adında "core" geçer. `cargo -p`, yukarıdaki paket adlarını alır.

Yükleyici, kendi G/Ç işlemi olmayan bir durum makinesidir:

- Yükleyici, denetleyicinin olaylarını, kendi USB isteklerinin sonuçlarını ve zamanlayıcısını alır.
- Yükleyici, uygulamanın yürüteceği **eylemler** döndürür.
- Böylece yükleyici yonga olmadan test edilebilir ve USB ile iş parçacığı ayrıntıları yükleyicinin dışında kalır.

1. `app/src/crates/bt-host/src/bringup/sample.rs` dosyasını `app/src/crates/bt-host/src/<vendor>.rs` olarak kopyalayın (örneğin `mediatek.rs`). Örnek dosya, uydurma bir yonga için testleriyle birlikte eksiksiz bir yükleyicidir.
2. `app/src/crates/bt-host/src/lib.rs` dosyasına, diğer modüllerle alfabetik sırada `pub mod <vendor>;` ekleyin.
3. Adları değiştirmeyin: tür `Loader` (`<vendor>::Loader` olarak kullanılır), `vendor()` ise üreticinin adını döndürür. Testleri, örnekte olduğu gibi aynı dosyada tutun.
4. Örnekte "made up" olarak işaretlenen her şeyi 2. ve 3. adımlarda gördüklerinizle değiştirin: sürüm denetimi, USB isteği, dosya adı, indirme komutu ve bu komutun nasıl onaylandığı, üretici yazılımının nasıl başlatıldığı.
5. Baştaki modül açıklamasını yeniden yazın: yonganın neye ihtiyaç duyduğu, sırasıyla adımlar ve her bilginin kaynağı (Windows sürücüsünden aldığınız kayıt, üretici belgeleri, yoklama raporları). Bir adımın kaynağı olarak başka sürücülerin kaynak kodunu göstermeyin.

### Arabirim

Her şey `app/src/crates/bt-host/src/bringup.rs` dosyasındadır.

| `ChipLoader` yöntemi | Ne zaman çağrılır |
|:--|:--|
| `vendor()` | Günlük satırları için ("MediaTek") |
| `start()` | Bir kez, açık bağdaştırıcıda, HCI başlatılmadan önce |
| `on_event(event)` | Her HCI olayı için: kod, uzunluk, parametreler |
| `on_control(result)` | Son `UsbControl` isteğinin sonucuyla: okunan baytlar veya başarısızlık nedeni |
| `on_timeout()` | Son `Timer` ile kurulan zamanlayıcı dolduğunda |
| `missing_file_hint(file)` | Yükleyici `MissingFile` ile bittiğinde günlük için: hangi dosyanın nereye konacağı ("x.bin from linux-firmware (mediatek/)") |
| `step()`, `progress()` | Her eylem grubundan sonra: adımın adı ("download") ve ilerleme durumu (toplam komutlardan kaçının gönderildiği). Bağdaştırıcı başlarken Bağdaştırıcılar ekranında gösterilir |

`Done` sonrasında uygulama yükleyiciyi bırakır: geç gelen bir yanıt yükleyiciye hiç ulaşmaz.

| `Action` | Yaptığı |
|:--|:--|
| `Command(bytes)` | Denetim kanalı üzerinden bir HCI komutu (işlem kodu, uzunluk, parametreler) gönderir; HCI kaydına yazılır |
| `BulkCommand(bytes)` | `Command` ile aynı baytlardan oluşan bir komutu, bazı önyükleyicilerin üretici yazılımını aldığı bulk OUT kanalı üzerinden gönderir |
| `UsbControl(request)` | Varsayılan kanal üzerinden bir denetim aktarımı (üretici yazmaçları). Hemen çalışır ve `on_control` sonucu sonraki eylemden önce alır. HCI kaydına not olarak yazılır |
| `Bootloader(on)` | Yükleyicisi bulk IN kanalı üzerinden yanıt veren veya HCI Reset almaması gereken yongalar için (bazıları HCI Reset alınca takılır); kalıplara bakın. HCI'ye normal yanıt veren ROM'lu bir yongaya gerekmez |
| `Timer(ms)` | Yükleyicinin tek zamanlayıcısını başlatır veya yeniden başlatır |
| `Done(Ok(outcome))` | Tamamlandı: ardından HCI başlatılır. `AlreadyRunning`, `Loaded { firmware, detail }`, `Rom` (`Probed` yalnızca yoklamaya aittir) |
| `Done(Err(error))` | Bağdaştırıcı kullanılamaz: `MissingFile(name)`, `BadFile { file, why }`, `Command { opcode, status }`, `Timeout(step)`, `Rejected(code)`, `BadVersion`, `UnsupportedVariant(v)`, `Unsupported(why)`, `Host(why)` |

Yükleyicinin baytları elle ayrıştırması gerekmesin diye yardımcı işlevler vardır:

- `hci_command(opcode, params)` bir komut oluşturur.
- `parse_event(event)` şunlardan birini döndürür:
  - `HciEvent::Complete { opcode, status, ret }` (durumdan sonraki dönüş parametreleri)
  - `Status { opcode, status }`
  - `Vendor(params)` (0xFF olayı)
  - `Other { code, params }` (üreticinin kendi kodu dahil başka herhangi bir kod, örneğin 0xE4)

**Üretici yazılımı dosyaları**: yükleyici bir `FileReader` alır ve ondan dosyayı **klasörsüz adıyla** ister (`"BT_RAM_CODE_MT7961_1_2_hdr.bin"`). Uygulama, linux-firmware düzeninde olduğu gibi iki yere bakar:

- üretici yazılımı klasörü (`%APPDATA%\BlueCaster\firmware`)
- bu klasördeki üretici alt klasörü (`firmware\mediatek\`). Bu alt klasörü 6. adım belirler.

### Kalıplar

Örnek dosya bunların her birini gösterir; yonganızın ihtiyaç duymadıklarını çıkarın.

#### Onaylar

- **Bir komut, bir onay**: komutu gönderin, zamanlayıcıyı başlatın ve bekleme durumunda yalnızca o işlem kodunun onayını kabul edin. Bu onay bir Command Complete ya da sonucu daha sonra gelen bir komut için durumu 0 olan bir Command Status yanıtıdır. Diğer her şey yok sayılır; böylece geç gelen bir yanıt yükleyiciyi ilerletmez.
- **Üreticiye özgü olayla onay**: bazı yongalar her üretici yazılımı parçasına Command Complete yerine kendi olaylarıyla yanıt verir.
  - Yalnızca bu olayı bekleyin (olayın kodu ve olayı tanımlayan parametreleri).
  - Bu durumda o komutun Command Complete veya durumu 0 olan Command Status yanıtını yok sayın, ancak ikisinden birinde hata durumu gelirse yine de sonlandırın.
  - Örnek dosya Command Complete ile Command Status'u aynı onay olarak ele alır. Bu nedenle bu kalıp için `on_event` işlevinde hem duruma hem de olaya göre bir eşleştirme gerekir.
- **İki kez yanıtlanan komut** (önce bir onay, ardından "üretici yazılımı başlatıldı" gibi üreticiye özgü bir olay): iki durum kullanın; ikinci durumun kendi zamanlayıcısı olsun. Örnekteki `Launching` ve `Starting` bunu yapar. Olay bir sonuç kodu taşıyorsa hatalı bir kod yükleyiciyi `Rejected(code)` ile sonlandırır.
- Command Complete veya Command Status içindeki bir **hata durumu**, yükleyiciyi `Command { opcode, status }` ile sonlandırır.

#### Dosyalar

- **Birden çok dosya** (önce yama, sonra yapılandırma): herhangi birini göndermeden önce hepsini yükleyip denetleyin ve sırayla gönderin. Sonuncuyu `Loaded { firmware, .. }` içinde belirtin; diğerleri günlük satırlarında yer alır.
- **Önce dosyayı denetleyin**: herhangi bir bölümünü göndermeden önce dosyanın tamamını ayrıştırıp denetleyin (nedeniyle birlikte `BadFile`). Eksik dosyanın tam adını belirtin.

#### Zamanlama ve durum

- **Kasıtlı bekleme** (sürücü sonraki adımdan önce 100 ms bekliyorsa): bekleme için bir durum ekleyin ve `Timer(100)` gönderin. Bu durumda `on_timeout` hata vermek yerine sonraki adımı gönderir. Testlerde `SimRun::timeouts` bu beklemeleri de sayar.
- **Önyükleyici modu**: ilk komuttan önce, sürüm denetiminden bile önce `Bootloader(true)` gönderin.
  - Başarı durumunda (`Loaded` ve ayrıca `AlreadyRunning`), HCI başlatma işleminin normal çalışması için `Done` öncesinde `Bootloader(false)` gönderin.
  - Başarısızlıktan sonra önyükleyici modunu açık bırakın; yonga hâlâ önyükleyicisindedir.
  - Örnekteki `finish()` bunu yapar.
- **Zaten çalışıyor**: sürüm veya bir yazmaç, çalışan üretici yazılımının zaten yüklü olduğunu gösteriyorsa hemen `AlreadyRunning` ile bitirin. Bağdaştırıcı, gücü kesilene kadar üretici yazılımını korur ve ikinci bir indirme başarısız olabilir.
- **Yalnızca sizin yonganız**: yükleyici bir üreticinin yongalarından yalnızca bazılarını kapsıyorsa herhangi bir şey göndermeden önce bağdaştırıcının bunlardan biri olduğunu denetleyin. Yonganın kendi yonga kimliği yazmacını veya `ControlRequest::device_descriptor()` ile USB kimliklerini kullanın. Bağdaştırıcı uymuyorsa `Unsupported` ile bitirin.

#### Günlük ve sınırlar

- Yongadan öğrendiklerinizi `info` düzeyinde **günlüğe yazın** (yonga kimliği, ROM sürümü, seçilen dosya). Raporlarda görünen satırlar bunlardır.
- Yonganın flash veya OTP belleğine hiçbir zaman yazmayın. Dosyaları yalnızca `FileReader` üzerinden okuyun.

## Adım 5: Benzetimli bir denetleyiciyle test edin

Testler `app/src/crates/bt-host/src/bringup/sim.rs` dosyasını kullanır.

1. Küçük bir benzetimli yonga yazın (`impl SimController`). Benzetimli yonga, komutlara ve denetim aktarımlarına gerçek yonganın kaydınızda yanıt verdiği gibi yanıt verir. Bulk komutlarını `bulk_command` içinde yanıtlayın.
2. `sim::run(&mut loader, &mut chip)`, zamanlayıcı dahil yükleyiciyi tam olarak uygulamanın yaptığı gibi çalıştırır.
3. Sonucu (`SimRun`) denetleyin. Sonuç şunları içerir:
   - sonuç durumu
   - gönderilen her komut ve kanalı (`commands[i].bulk`)
   - her denetim aktarımı
   - sondaki önyükleyici modu (`bootloader`)
   - zamanlayıcının kaç kez dolduğu

`sim::command_complete`, `command_status`, `vendor_event`, `event` (herhangi bir kod), `opcode` ve `params` baytları oluşturur ve okur.

Örnekte olduğu gibi en azından şunları kapsayın:

- gönderilen komutları (sayı, sıra, boyut, kanal) denetleyerek tam indirme
- yükleyici önyükleyici modunu kullanıyorsa her durumun sonundaki önyükleyici modu
- zaten çalışan üretici yazılımı
- eksik bir dosya ve bozuk bir dosya (hiçbir bölümü gönderilmemiş)
- reddedilen bir komut (hata durumu), sessiz bir denetleyici (zaman aşımı) ve zaman aşımına uğrayabilecek her bekleme
- yükleyici USB aktarımı kullanıyorsa başarısız bir USB aktarımı

En iyi test verisi, kaydınızdan kopyalanan baytlardır. Testleri şu komutla çalıştırın:

```bat
cargo test -p bt-host
```

## Adım 6: Uygulamaya bağlayın

Aşağıda, desteklenmeyen olarak listelenmiş bir üretici (MediaTek, Qualcomm) veya yeni bir üretici için değiştirilmesi gereken tüm dosyalar yer alır.

- Yeni bir üretici için derleyici, üreticinin varyantını gerektiren `match` ifadelerini gösterir.
- Listelenmiş bir üreticinin tüm değişiklikleri dahil diğer her şey için yalnızca bu liste yol gösterir.

### Tek yonga mı, üreticinin tümü mü?

Bir yükleyici genellikle bir üreticinin yongalarından yalnızca bazılarını kapsar (MT7921 evet, MT7925 hayır). Bu durumda "desteklenmiyor" durumu yalnızca bu yongalardan kaldırılabilir:

- Bu yongaların VID:PID değerlerini `app/src/crates/bt-host/src/chips.rs` içindeki `LOADER_CHIPS` listesine ekleyin ve üreticiyi `listed_chips_only()` içinde bırakın.
- Bundan sonra `chips::chip_supported(vendor, vid, pid)` ve `chip_support_tag()` her bağdaştırıcı için ayrı yanıt verir.
- Şunlar bu yanıtlara göre belirlenir: bağdaştırıcının ad etiketi, Bağdaştırıcılar ekranındaki notu, bu ekranın WinUSB sunup sunmadığı ve "not implemented" uyarısı.

Bir üreticiyi `listed_chips_only()` dışına yalnızca tüm yongalarını kapsayan bir yükleyici için çıkarın (Intel'inki gibi).

{: .note }
Her dosyanın satır sonlarını koruyun: bazı kaynak dosyalar CRLF, bazıları LF kullanır. Bazı düzenleyiciler ve Git Bash'teki `sed -i`, satır sonlarını fark ettirmeden değiştirir; `cargo fmt` de bunları geri getirmez. Bu durum `git diff --stat` ile anlaşılır: birkaç yerde değiştirdiğiniz bir dosyanın her satırı değişmiş görünür. Böyle olursa commit işleminden önce dosyayı eski satır sonlarına döndürün (örneğin VS Code'un durum çubuğundaki satır sonu seçicisiyle).

### Algılama

`app/src/crates/bt-host/src/chips.rs` içinde:

1. `ChipVendor`: yeni bir üretici, bir varyant (bir belge satırıyla) ve `name()` içinde bir kol alır. Her üretici için numaralandırmanın belge açıklamasını (hangi üreticilerin yükleyicisi olduğu) ve varyantın belge satırını ("not supported") güncelleyin.
2. Bazı yongalar: bunların VID:PID değerleri `LOADER_CHIPS` içine; ayrıca yükleyicinin modülünde, kendi yonga denetiminin (yonga kimliği, sürüm) tam olarak bu girdileri kabul ettiğini doğrulayan bir test. Üreticinin tümü: üreticiyi `listed_chips_only()` dışına çıkarın.
3. `vendor_for_usb()`: üreticinin USB VID değerleri.
   - Başka üreticilerin de kullandığı bir VID, hiçbir zaman tamamen değil, `VID if pid == PID` olarak eşleştirilmelidir. Bu kural, modül üreticisinin VID'iyle gelen dizüstü bilgisayar modüllerini (AzureWave 0x13D3, Foxconn 0x0489) ve pid.codes 0x1209 gibi ortak VID'leri kapsar.
   - Burada listelenen her VID, `is_bluetooth_vendor_vid` işlevinin o üreticinin cihazlarını Bluetooth bağdaştırıcısı saymasına da yol açar.
   - BTstack'in Realtek tablosundaki veya `OEM_TABLE` içindeki (ikisi de bu dosyanın `resolve_realtek_pid` işlevinde) bir VID:PID, `vendor_for_usb` işlevine bakılmadan önce Realtek sayılır. Sizinkinin ikisinde de olmadığını denetleyin.
4. `company_name()`: henüz yoksa Read Local Version'dan gelen Bluetooth SIG company ID.
5. Testler: `app/src/crates/bt-host/tests/chips.rs` (VID:PID değerleri ve etiket).

### Bağdaştırıcıyı açma

- Bluetooth sınıfı cihazlar (sınıf E0/01/01) değişiklik gerekmeden açılır.
- ROM'unda üreticiye özgü bir sınıf (FF) bildiren bir yonganın VID:PID değerleri ayrıca `app/src/crates/core/src/adapter.rs` içindeki `BUILTIN_VENDOR_CLASS` listesine eklenmelidir. Sınıf, yoklama raporunun `usb.interfaces` satırında görünür.

### Yükleyiciyi başlatma

Bunu Intel'in yaptığı gibi yapın (kodda `intel_loader` arayın):

6. `app/src/crates/bt-host/src/lib.rs`:
   - `intel_loader` gibi bir `HostConfig` alanı ekleyin: varsayılan değeri `HostConfig::new` içinde, ayrıştırması `BtHost::launch` içinde ve hata ayıklama satırıyla birlikte.
   - `BtHost::launch` içine, aktarımı kuran ve `setup_hci_and_power_on` yerine uygulamanın başlatma işlevini çağıran dalı ekleyin. Dala yalnızca H4 üzerinde değilken girin (Intel'deki gibi `&& !tcp`): öykünücünün denetleyicisi gerçek bir yonga değildir.
   - Her başlangıçta yalnızca bir yükleyici çalışır. İki üreticinin bayrakları ayarlıysa (iki bağdaştırıcı da WinUSB kullanıyorsa) ilk dal kazanır. Bu nedenle test sırasında yalnızca sizin bağdaştırıcınız WinUSB kullanmalıdır.
7. `app/src/crates/bt-host/src/app.rs`: `start_intel_loader` gibi bir `start_<vendor>_loader` (`use crate::<vendor>;` ile). Bu işlev yükleyiciye `read_firmware_file(&dir, "<vendor>", name)` verir (alt klasör adı linux-firmware'deki gibidir) ve `start_loader` işlevini çağırır.
8. `app/src/crates/core/src/adapter.rs`, `configure()`:
   - Üreticinin `chips::chip_supported(a.vendor, a.device.vid, a.device.pid)` koşulunu sağlayan bir bağdaştırıcısı WinUSB kullanıyor ve kullanımda değilse alanı ayarlayın (`config.intel_loader` gibi; diğerleri için Intel'in "in use by another program" günlük satırıyla).
   - Alanı oradaki `adapter:` hata ayıklama satırına ekleyin.
   - Bunun altındaki "firmware loading for this chip is not implemented" uyarısı zaten `chip_supported` sonucuna göre davranır.
9. `app/src/crates/core/src/service.rs`, `host_config()`: alanı hata ayıklama satırına ekleyin.

### Pencerenin gösterdikleri

10. `app/src/core/src/state.rs`, `vendor_note()`: `MediaTek | Qualcomm` kolundan ayrılan, yeni `firmware.vendor_<vendor>` anahtarlı bir kol ve bu kolun testi.
    - Bu koldan önce işlev, `chip_supported` tarafından reddedilen yongalar için `firmware.vendor_unsupported` döndürür; böylece üreticinin diğer yongaları bu notu korur.
    - Bağdaştırıcılar ekranı, notu `firmware.vendor_unsupported` olmayan her bağdaştırıcıya WinUSB sunar.
11. `app/lang/*.json` (12 dilin tümü, her birinde aynı satır): Intel'inki gibi yeni anahtar ("Intel adapter. …").
    - Metin bir düğmeyi veya klasörü adlandırıyorsa aynı dosyadaki o dilin kendi sözcüklerini kullanın (üretici yazılımı klasörünün düğmesi `firmware.open_folder`).
    - Üreticinin tümü: üreticinin adını `firmware.vendor_unsupported` metninden çıkarın.
    - Bazı yongalar: adı orada bırakın, çünkü üreticinin diğer yongaları bu metni göstermeye devam eder.
12. `app/src/crates/ui-model/src/links.rs`: üreticinin üretici yazılımı sayfası (`LINKS`, `firmware_url()` ve `vendor_firmware_url()` içinde, Intel'in linux-firmware klasörü gibi). Böylece Bağdaştırıcılar ekranı dosyaların nereden alınacağını gösterir. Testleri aynı dosyaya ekleyin.
    - Bağdaştırıcılar ekranı bu sayfayı yalnızca notu `firmware.vendor_unsupported` olmayan bağdaştırıcılar için gösterir; böylece üreticinin diğer yongalarında sayfa görünmez.

### Belgeler

13. `docs/setup.md` ve `docs/*/setup.md` (tüm diller) içindeki yonga tablosu: Intel'inki gibi bir satır ekleyin.
    - Satır, kapsadığı yongaları, üretici yazılımı dosyalarını ve dosyaların nereye konacağını belirtir: üretici yazılımı klasörü (`%APPDATA%\BlueCaster\firmware`) veya klasörün `<vendor>` alt klasörü.
    - Pencerenin düğmelerini her dilin `app/lang/*.json` dosyasındaki gibi adlandırın: Bağdaştırıcılar ekranı için `ui.nav.adapter`, bu klasörü açan düğme için `firmware.open_folder`.
    - Üreticinin tümü: üreticiyi "Not supported" satırından çıkarın. Bazı yongalar: üreticiyi orada bırakın ve hâlâ desteklenmeyen yongaları belirtin.
    - Üreticiyi, Üretici yazılımı bölümünün başındaki cümleye ekleyin ("Intel, MediaTek MT79xx, Qualcomm ve Broadcom bağdaştırıcıları kendi üretici yazılımı dosyalarına ihtiyaç duyabilir").
14. Biri bağdaştırıcıyı kullandıktan sonra [Doğrulanmış donanım](hardware) (`docs/hardware.md`).
15. Bu sayfanın girişi (`docs/chip-support.md`, tüm diller): yükleyicisi olmayan üreticiler burada adlandırılır (bazı yongalar: "the other <vendor> chips").

## Adım 7: Bağdaştırıcıda deneyin

1. Depo kökünde derleyin: `cargo build --release -p bluecaster-core-exe`.
2. Yüklü uygulamadan (bildirim alanındaki simgesinden) çıkın.
3. Çekirdeği komut satırından bir HCI kaydıyla çalıştırın:

   ```bat
   target\release\bluecaster-core.exe --cli -u 0e8d:7961 --scan 5 --hci-capture loader.pklg
   ```

4. Günlüğü okuyun: günlük her adımı gösterir. `loader.pklg`, Wireshark'ta her komut, olay ve denetim aktarımıyla sırasıyla açılır.
5. Bağdaştırıcıyı çıkarın (veya bilgisayarı kapatın) ve yeniden deneyin. İndirme soğuk bir yongada çalışmalı, üretici yazılımı zaten çalışıyorsa hiçbir şey yapmamalıdır.

{: .note }
Birden çok bağdaştırıcı WinUSB kullanıyorsa BlueCaster, `-u` ile bile bir Realtek bağdaştırıcısını tercih eder ve onun yonga kurulumunu uygular. **Bağdaştırıcılar > Bluetooth yongası** ayarını **Realtek değil** olarak belirleyin veya test sırasında WinUSB'yi yalnızca kendi bağdaştırıcınızda bırakın.

Ardından pencereyle test edin:

- Kulaklığa bir süre ses aktarın.
- **Bluetooth'u yeniden başlat** ile de, bağdaştırıcıyı çıkarıp takarak da bağdaştırıcının yeniden çalıştığını denetleyin.
- Bağdaştırıcı başlarken **Bağdaştırıcılar** ekranı, Bluetooth durumunun altında yükleyicinin durumunu gösterir ("yükleniyor %42" veya bir hata). Geliştirici modunda bu durum, bağdaştırıcı hazır olduktan sonra da `step()` adlarınız ve sonuçla birlikte görünür kalır.

## Adım 8: Pull request açın

Açmadan önce depo kökünde şu denetimleri çalıştırın (hazırlık için [Derleme](building) sayfasına bakın). `cargo test`, 6. adımda (12. madde) `links.rs` dosyasında yaptığınız değişikliği de denetler.

```bat
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
python tools/check_lang.py
```

`pwsh ./build.ps1 -Test` hepsini çalıştırır.

- Clippy adları da denetler: `PatchState` adlı bir `State` varyantı `enum_variant_names` denetiminden geçemez; varyantı `Patch` olarak adlandırın.
- `check_lang.py`, değişikliğinizden önce de var olan "long hints left" uyarılarını bildirebilir. Yalnızca hataları ve eksik anahtarları düzeltmeniz gerekir.
- Başka yerlerde de MediaTek veya Qualcomm geçerken desteklenmeyen olarak anılır (arayüz testleri, `view/adapter.rs` ve `probe.rs` içindeki açıklamalar, "Not Realtek" seçeneği). Bunları olduğu gibi bırakın.

Pull request'te:

- Pull request'i güncel `develop-v*` dalını temel alarak açın.
- Hangi bağdaştırıcıları (ürün, VID:PID, yonga) soğuk ve sıcak başlangıçta test ettiğinizi belirtin ve bir yoklama raporu ile bir indirmenin HCI kaydını ekleyin.
- Yükleyicideki bilgilerin nereden geldiğini belirtin.
