---
title: Ana sayfa
layout: default
nav_order: 20
has_children: true
has_toc: false
---

# BlueCaster

Windows için tam codec desteğine sahip gelişmiş Bluetooth ses vericisi.
{: .fs-6 .fw-300 }

BlueCaster, **LDAC@96 kHz**, **LHDC V5@192 kHz** ve **aptX Adaptive** gibi Hi-Fi codec'lerle kulaklığınıza ve kulak içi kulaklığınıza ses aktarır. Windows bu codec'lerin hiçbirini kendisi desteklemez.

- **Mevcut Bluetooth'unuzla çalışır.** Ucuz bir USB bağdaştırıcısı ya da birçok dizüstü bilgisayardaki yerleşik Intel, Realtek veya MediaTek Bluetooth'u kullanabilirsiniz. Bağdaştırıcıyı tek tıklamayla Windows'a geri verebilirsiniz.
- **Yalnızca gerektiğinde açılan kulaklık seti mikrofonu.** Mikrofon yalnızca bir uygulama kayıt yaparken açılır. Böylece müzik geri kalan zamanda tam kalitede çalar. Gürültü bastırma yerleşiktir.
- **Ek araç gerekmez.** BlueCaster bağdaştırıcıyı doğrudan uygulamanın içinden kurar.

![BlueCaster'ın Codec'ler ekranı: Sony WH-1000XM4'e LDAC 990 kbps / 96 kHz akışı, BlueCaster kartı Windows Hızlı Ayarlar'ın üzerinde](../images/app_sample.png)

[Başlarken](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## Desteklenen codec'ler

| Codec | Bit hızı | Örnekleme hızı | Bit derinliği | Gecikme |
|:------|:--------|:------------|:----------|:--------|
| LHDC V5 | 400/500/900/1000 kbps, ABR 160--400 kbps | 44,1/48/96/192 kHz | 16/24 bit | -- |
| LDAC | 330/660/990 kbps | 44,1--96 kHz | 16/24/32 bit | ~200 ms |
| aptX Adaptive | 265/427 kbps (96 kHz: 646) | 48/96 kHz | 24 bit | -- |
| Opus | 256 kbps | 48 kHz | 16 bit | -- |
| aptX HD | 576 kbps | 44,1/48 kHz | 24 bit | ~150 ms |
| aptX | 352/384 kbps | 44,1/48 kHz | 16 bit | -- |
| aptX Low Latency | 352 kbps | 44,1/48 kHz | 16 bit | ~32 ms |
| AAC | 256 kbps'ye kadar | 44,1/48 kHz | 16 bit | ~150 ms |
| SBC XQ | ~385/505/552 kbps | 44,1/48 kHz | 16 bit | ~150 ms |
| SBC | ~345 kbps'ye kadar | 44,1/48 kHz | 16 bit | ~150 ms |
| FastStream | 198/216 kbps | 44,1/48 kHz | 16 bit | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bit | -- |
| SSC | 192 kbps (96 kHz: 584), ABR ile 88'e kadar (96 kHz: 152) | 44,1/48/96 kHz | 16/24 bit | -- |
| LC3 (LE Audio) 🧪 | Kanal başına 32--124 kbps | 16/24/32/48 kHz | 16 bit | ~140 ms |
| LC3 LL (LE Audio GMAP) 🧪 | Kanal başına 64--96 kbps | 32/48 kHz | 16 bit | ~30 ms |

Gecikme değerleri tipik değerlerdir, BlueCaster ile ölçülmemiştir.

### Platformlara göre codec desteği (kulaklığa gönderme)

| Codec | Windows 10 yerleşik | Windows 11 yerleşik | Ubuntu yerleşik (PipeWire) | **BlueCaster** (Windows 10 / 11) |
|:------|:-------------------:|:-------------------:|:--------------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus (Android'in A2DP Opus'u) | ❌ | ❌ | ✅ PipeWire 1.2+ | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅ (kulaklık izin veriyorsa) |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅ (yalnızca müzik, siz seçtiğinizde) |
| Opus 05 (PipeWire'ın kendi Opus'u) | ❌ | ❌ | ✅ (yalnızca PipeWire cihazlarına) | ✅ (geliştirici modu, [ayrıntılar](advanced#opus-05)) |
| SSC (Samsung'un Galaxy Buds codec'i) | ❌ | ❌ | ❌ | 🧪 (siz seçtiğinizde, [ayrıntılar](advanced#ssc)) |
| LC3 (LE Audio) | ❌ | ✅ LE Audio donanımıyla | ✅ | 🧪 ([ayrıntılar](usage#le-audio)) |

✅ desteklenir · 🧪 deneysel · ❌ desteklenmez. "Yerleşik", BlueCaster olmadan işletim sisteminin kendi Bluetooth ses desteği anlamına gelir. Ubuntu sütunu Ubuntu 26.04'ü gösterir.

{: .note }
**Yalnızca klasik aptX mi gerekiyor?** Windows klasik aptX'i zaten destekler. Bunun için BlueCaster'a ihtiyacınız yoktur.

### Codec notları

| Codec | Notlar |
|:--|:--|
| LHDC V5 | 1000 kbps / 192 kHz'de doğrulandı. Yalnızca kayıplı: LHDC V2/V3 veya kayıpsız mod yok. Otomatik bu codec'i ilk sıraya koyar |
| aptX Adaptive | 48 kHz, 24 bit (44,1 kHz ses 48 kHz olarak gönderilir). Yüksek mod ABR ile 427 kbps, Düşük gecikme modu 265 kbps kullanır. Siz seçerseniz ve kulaklık destekliyorsa 96 kHz (646 kbps). Gerçek kulaklıklarda doğrulandı ([ayrıntılar](usage#aptx-compatibility)) |
| Opus | Android'in A2DP Opus'u, 48 kHz, 256 kbps stereo. Otomatik bu codec'i aptX Adaptive'in altına koyar |
| SBC XQ | Sony WH-1000XM4 ile doğrulandı (552 kbps). Kulaklık reddederse SBC'ye geri döner |
| FastStream | Yalnızca müzik. Otomatik bu codec'i hiçbir zaman seçmez |
| SSC | Galaxy Buds için. Galaxy Buds 2 ile doğrulandı (48 kHz, 24 bit, 192 kbps). Otomatik bu codec'i hiçbir zaman seçmez |

{: .warning }
**Opus, Opus 05 ve FastStream** henüz gerçek kulaklıklarla test edilmedi.

## Ses yakalama modları

| Mod | BlueCaster'ın gönderdiği | Kullanım alanı |
|:-----|:------------|:---------|
| **Varsayılan cihaz** | Varsayılan kayıttan yürütme cihazındaki tüm sesler | Basit kurulum: her ses kulaklığa gider |
| **Sanal cihaz** | VB-CABLE veya VoiceMeeter gibi bir sanal ses cihazı | Bazı uygulamaları Bluetooth'a gönderip diğerlerini hoparlörlerde tutmak |
| **Uygulama** | Tek bir uygulamanın sesi (Windows 11 / Windows 10 2004+) | Tek bir uygulama veya bir ekolayzer uygulamasının çıkışı |

**Varsayılan cihaz** modunda ses bilgisayarın hoparlörlerinden de çalmaya devam eder. Bkz. [Yakalama modları](usage#capture-modes).

## Özellikler

- Kararsız bağlantılar için ABR ile **otomatik codec seçimi** (LDAC, LHDC V5, aptX Adaptive, SBC)
- Bağlantı koptuktan ve uyku modundan sonra **otomatik yeniden bağlanma**
- **Pencere, bildirim alanı ve komut satırı** ([Kullanım](usage))
- **Kulaklık denetimleri**: eşitlenmiş ses düzeyi, yürüt/duraklat ve parça düğmeleri ([Kulaklık düğmeleri](usage#headphone-buttons))
- **Cihaz başına ayarlar**: her ses cihazının kendi codec'i ve kaynağı vardır
- **Bağlantı kalitesi ve Wi-Fi kanallarından kaçınma** ([Bağlantı kalitesi ve AFH](usage#link-quality))
- Ses cihazının bağlantısı kesilene kadar bekleyen **otomatik güncelleştirmeler** ([Güncelleştirmeler](usage#updates))
- Hata raporları için **Tanılama**
- **12 dil**: İngilizce, Japonca, Basitleştirilmiş / Geleneksel Çince, Korece, Almanca, Fransızca, İspanyolca, Ukraynaca, Rusça, Türkçe ve Brezilya Portekizcesi
- **LE Audio** (deneysel) ([LE Audio](usage#le-audio))

## Nasıl çalışır?

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["Sistem geri döngüsü"]
    s2["Sanal cihaz"]
    s3["Uygulama (işlem geri döngüsü)"]
    s1 & s2 & s3 --> cap["WASAPI geri döngü yakalaması (PCM)"]
    cap --> enc["Ses kodlayıcı:<br>LDAC / aptX ailesi / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack: A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → USB Bluetooth bağdaştırıcısı"]
    usb -.-> hp["Kulaklık"]
```

BlueCaster, Windows Bluetooth yığınını kullanmaz: [BTstack](https://github.com/bluekitchen/btstack), USB bağdaştırıcısını WinUSB üzerinden doğrudan denetler. Pencereyi kapatmak sesi durdurmaz ([Mimari](architecture)).

## Daha fazla bilgi

- **[Doğrulanmış donanım](hardware)**: Sony WH-1000XM4, EarFun Air Pro 4+, TP-Link UB500 ve dizüstü bilgisayarların yerleşik Bluetooth'u gibi kullanıcıların denediği bağdaştırıcılar ve kulaklıklar
- **[Ses kesintileri ve bağlantı sorunları](wireless)**: Sorun bildirmeden önce yapılacak denetimler
- **[Uyumlu araçlar](works-with)**: Kulak içi kulaklık denetim uygulamaları gibi üçüncü taraf uygulamalar
- **[Gelişmiş özellikler ve geliştirici modu](advanced)**: Uzman araçları, tanılama ve geliştirici özellikleri
