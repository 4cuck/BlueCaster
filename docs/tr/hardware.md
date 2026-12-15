---
title: Doğrulanmış donanım
layout: default
parent: Ana sayfa
nav_order: 2.5
---

# Doğrulanmış donanım
{: .no_toc }

BlueCaster ile kullanılan bağdaştırıcılar ve kulaklıklar. Liste, geliştiricinin testlerine ve kullanıcı bildirimlerine dayanır.

| İşaret | Anlamı |
|:--|:--|
| ✅ | Çalışıyor |
| ⚠️ | Kısıtlamalarla veya kısmen çalışıyor |
| ❌ | Çalışmıyor |
| ❓ | Doğrulanmadı |

{: .note }
Başka bir donanım denediniz mi? Lütfen bir [issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues) açarak (codec'ler için [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11) numaralı konuya yazarak) bize bildirin ve **Tanılama > Tanılamayı kopyala** ile kopyalanan metni ekleyin.

## İçindekiler
{: .no_toc .text-delta }

1. TOC
{:toc}

## Bluetooth bağdaştırıcıları

| Bağdaştırıcı | Yonga | USB ID | Tür | Sonuç | Notlar | Kaynak |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | USB bağdaştırıcı | ✅ En çok test edilen | Üretici yazılımı `rtl8761bu`. LE Audio yok | Geliştirici; [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Markasız RTL8761B bağdaştırıcı | Realtek RTL8761BU | 0BDA:A729 | USB bağdaştırıcı | ✅ | Üretici yazılımı `rtl8761bu`. LE Audio yok | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66), [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Realtek RTL8852BE (dizüstü bilgisayar) | Realtek RTL8852BU | 0BDA:4853 | Yerleşik | ✅ | Üretici yazılımı `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | USB bağdaştırıcı | ✅ | Üretici yazılımı dosyası gerekmez | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek | 0B05:1D70 | USB bağdaştırıcı | ✅ | LE Audio ve Auracast (aynı anda en fazla iki yayın) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek | 0B05:1BEF | USB bağdaştırıcı | ✅ | Mikrofon dahil LE Audio | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| "Realtek Bluetooth 6.0" bağdaştırıcı | Realtek RTL8761B | 0BDA:A760 | USB bağdaştırıcı | ✅ | Henüz otomatik algılanmıyor. LE Audio yok | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek | 7392:F611 | USB bağdaştırıcı | ✅ | Üretici yazılımı dosyası gerekmez. LE Audio ve Auracast (yalnızca herkese açık yayınlar denendi) | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| CSR8510 A10 bağdaştırıcı | CSR8510 | 0A12:0001 | USB bağdaştırıcı | ✅ | Üretici yazılımı dosyası gerekmez | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | Yerleşik | ✅ | AAC ve LDAC. Üretici yazılımı: linux-firmware paketinin `intel/` klasöründeki `ibt-0180-0041` veya `ibt-1040-0041` (gereken dosya günlükte yazar) | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261), [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | Yerleşik | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | Yerleşik | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | Yerleşik | ✅ | Üretici yazılımı MediaTek'in Windows sürücüsünden alınır. LE Audio henüz güvenilir çalışmıyor | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | Yerleşik | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| "MA530" bağdaştırıcı | Belirtilmedi | – | USB bağdaştırıcı | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3), [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| UGREEN Bluetooth 5.4 ve 6.0 bağdaştırıcılar | Belirtilmedi | – | USB bağdaştırıcı | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

BlueCaster yerleşik bir bağdaştırıcıyı kullanırken Windows'ta Bluetooth kullanılamaz. Qualcomm bağdaştırıcıları için henüz bildirim yok. Bkz. [Önerilen bağdaştırıcılar](setup#adapters).

## Kulaklıklar {#headphones}

| Kulaklık | Bağdaştırıcı | Codec'ler | Notlar | Sürüm | Kaynak |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps (96 kHz'e kadar) · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | Bu modelde aptX yok. Multipoint açıkken LDAC kullanılamaz | 1.0 – 2.0 | Geliştirici |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps, 48 kHz / 24 bit | Windows 10 22H2 | 1.0.12, 1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | Yerleşik RTL8852BU | ✅ LDAC 990 kbps, 48 kHz / 24 bit (5 dakikada hiç paket kaybı yok) | Kulaklıkta LE Audio'yu kapatın. İlk bağlantı için eşleştirme modunu kullanın | 2.0.1, 2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | Yerleşik Intel 9560 | ✅ LDAC 990 kbps, 48 kHz / 24 bit | ABR kapalı | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | Yerleşik Intel AX211 | ✅ SSC 192 kbps, 48 kHz / 24 bit · ✅ AAC · ✅ SBC | Kulak içi kulaklık 96 kHz modu bildirmiyor | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1, 2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | "MA530" | ✅ aptX | aptX Adaptive henüz test edilmedi | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| LHDC V5 kulaklık (model belirtilmedi) | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | Kulaklığın uygulamasında 192 kHz modunu seçin. 96 kHz modunda yalnızca 400 kbps kullanılabilir | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz (10 dakikada hiç paket kaybı yok) | BlueCaster, Hi-Res'i açıp yeniden bağlanır. Hi-Res olmadan kulak içi kulaklık yalnızca 48 kHz ve 400 kbps'ye izin verir | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | Kulak içi kulaklığın uygulamasında Hi-Res'i açın. 1000 kbps'de paket kaybı oldu; nedeni büyük olasılıkla yakındaki Wi-Fi | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC (ses yok) | AAC düzeltmesi ([#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)) bu modelde henüz doğrulanmadı | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43), [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | Profilde LDAC'ı seçin (otomatik seçim kapalı): BlueCaster bu durumda kulak içi kulaklığı "önce ses kalitesi" moduna geçirir. Henüz doğrulanmadı. L2HC (tescilli codec) desteklenmez | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC yalnızca bazı bağlantılarda çalışıyor. Huawei codec'i (0x027D/0x4C36) desteklenmez | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | Profilde LDAC'ı seçin (otomatik seçim kapalı). 2,4 GHz Wi-Fi yoğunsa AFH'yi "El ile" olarak ayarlayıp yönlendiricinin kanalını seçin | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB (çift altın etiketli) | CSR8510 A10 | ✅ SBC · ❓ LDAC | LDAC düzeltmesi henüz doğrulanmadı | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | En kararlı codec LDAC oldu. LHDC V5'te rastgele ses kesintileri olabilir | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | Belirtilmedi | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | Belirtilmedi | ✅ Çalışıyor (codec belirtilmedi) | BlueCaster'da gürültü denetimi yok | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | Belirtilmedi | ✅ LDAC · ❌ LHDC V3 | Diğer tüm codec'ler de çalışır. LDAC için FiiO'nun beta yazılımı gerekir. Açık kaynaklı kodlayıcı olmadığından LHDC V3 yok | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ Oyun modu (48 kHz, 6,25 ms, kanal başına 138 kbps) | Gürültü denetimi çalışıyor. Yalnızca kısa süreliğine denendi | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ Oyun modu | Oyun modu seçiliyken kulaklık normal 10 ms çerçevelerle bağlanır. Yalnızca kısa süreliğine denendi | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | Kulaklıkta LE Audio'yu açın. Kısa takılmalar olur. Kulaklığın LE Audio desteği genel olarak kararsız | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## Henüz doğrulanmayanlar

- **Gerçek kulaklıklarda codec'ler**: Opus, Opus 05, FastStream
- **LE Audio** (deneysel): gerçek bağdaştırıcılarda henüz güvenilir çalışmıyor
- **ARM64 üzerinde Windows** ve **v2 veya sonrasıyla Windows 10**

Ayrıca bkz. [Test donanımı](advanced#test-equipment).
