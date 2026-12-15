---
title: Проверенное оборудование
layout: default
parent: Главная
nav_order: 2.5
---

# Проверенное оборудование
{: .no_toc }

Адаптеры и наушники, с которыми работал BlueCaster, по тестам сопровождающего и сообщениям пользователей.

| Значок | Значение |
|:--|:--|
| ✅ | Работает |
| ⚠️ | Работает с ограничениями или частично |
| ❌ | Не работает |
| ❓ | Не подтверждено |

{: .note }
Пробовали другое оборудование? Расскажите об этом в [issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues) (или в [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11), если речь о кодеках) и приложите текст из **Диагностика > Копировать диагностику**.

## Содержание
{: .no_toc .text-delta }

1. TOC
{:toc}

## Адаптеры Bluetooth

| Адаптер | Чип | USB ID | Тип | Результат | Примечания | Источник |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | USB-адаптер | ✅ Проверен лучше всего | Прошивка `rtl8761bu`. Нет LE Audio | Сопровождающий; [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Безымянный адаптер на RTL8761B | Realtek RTL8761BU | 0BDA:A729 | USB-адаптер | ✅ | Прошивка `rtl8761bu`. Нет LE Audio | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66), [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Realtek RTL8852BE (ноутбук) | Realtek RTL8852BU | 0BDA:4853 | Встроенный | ✅ | Прошивка `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | USB-адаптер | ✅ | Файлы прошивки не нужны | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek | 0B05:1D70 | USB-адаптер | ✅ | LE Audio и Auracast (до двух трансляций одновременно) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek | 0B05:1BEF | USB-адаптер | ✅ | LE Audio, включая микрофон | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| Адаптер «Realtek Bluetooth 6.0» | Realtek RTL8761B | 0BDA:A760 | USB-адаптер | ✅ | Пока не определяется автоматически. Нет LE Audio | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek | 7392:F611 | USB-адаптер | ✅ | Файлы прошивки не нужны. LE Audio и Auracast (проверены только открытые трансляции) | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Адаптер CSR8510 A10 | CSR8510 | 0A12:0001 | USB-адаптер | ✅ | Файлы прошивки не нужны | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | Встроенный | ✅ | AAC и LDAC. Прошивка `ibt-0180-0041` или `ibt-1040-0041` из папки `intel/` пакета linux-firmware (нужный файл указан в журнале) | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261), [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | Встроенный | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | Встроенный | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | Встроенный | ✅ | Прошивка из драйвера MediaTek для Windows. LE Audio пока работает ненадёжно | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | Встроенный | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| Адаптер «MA530» | Не указан | – | USB-адаптер | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3), [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Адаптеры UGREEN Bluetooth 5.4 и 6.0 | Не указан | – | USB-адаптер | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

Пока BlueCaster использует встроенный адаптер, Bluetooth в Windows недоступен. Об адаптерах Qualcomm сообщений пока нет. См. [Рекомендуемые адаптеры](setup#adapters).

## Наушники {#headphones}

| Наушники | Адаптер | Кодеки | Примечания | Версия | Источник |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps (до 96 kHz) · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | У этой модели нет aptX. Пока включён multipoint, LDAC недоступен | 1.0 – 2.0 | Сопровождающий |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps, 48 kHz / 24 бит | Windows 10 22H2 | 1.0.12, 1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | Встроенный RTL8852BU | ✅ LDAC 990 kbps, 48 kHz / 24 бит (5 минут без потерянных пакетов) | Выключите LE Audio на наушниках. Для первого подключения нужен режим сопряжения | 2.0.1, 2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | Встроенный Intel 9560 | ✅ LDAC 990 kbps, 48 kHz / 24 бит | ABR выключен | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | Встроенный Intel AX211 | ✅ SSC 192 kbps, 48 kHz / 24 бит · ✅ AAC · ✅ SBC | Наушники не сообщают режим 96 kHz | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1, 2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | «MA530» | ✅ aptX | aptX Adaptive пока не проверен | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Наушники с LHDC V5 (модель не указана) | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | Переключите приложение наушников в режим 192 kHz. В режиме 96 kHz доступно только 400 kbps | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz (10 минут без потерянных пакетов) | BlueCaster включает Hi-Res и подключается заново. Без Hi-Res наушники допускают только 48 kHz и 400 kbps | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | Включите Hi-Res в приложении наушников. На 1000 kbps терялись пакеты, вероятно, из-за Wi-Fi поблизости | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC (тишина) | Исправление AAC ([#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)) на этой модели пока не подтверждено | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43), [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | Выберите LDAC в профиле (автовыбор выключен): тогда BlueCaster включает на наушниках режим «приоритет качества звука». Пока не подтверждено. L2HC (закрытый кодек) не поддерживается | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC только при некоторых подключениях. Кодек Huawei (0x027D/0x4C36) не поддерживается | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | Выберите LDAC в профиле (автовыбор выключен). При загруженном Wi-Fi 2,4 GHz выберите для AFH «Вручную» с каналом роутера | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB (с двумя золотыми знаками) | CSR8510 A10 | ✅ SBC · ❓ LDAC | Исправление LDAC пока не подтверждено | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | LDAC работал стабильнее всего. LHDC V5 иногда прерывается без видимой причины | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | Не указан | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | Не указан | ✅ Работает (кодек не указан) | Управление шумом в BlueCaster недоступно | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | Не указан | ✅ LDAC · ❌ LHDC V3 | Все остальные кодеки тоже работают. Для LDAC нужна бета-прошивка FiiO. LHDC V3 нет: кодировщика с открытым исходным кодом не существует | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ Игровой режим (48 kHz, 6,25 ms, 138 kbps на канал) | Управление шумом работает. Проверялось недолго | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ Игровой режим | При выборе игрового режима наушники подключаются с обычными кадрами 10 мс. Проверялось недолго | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | Включите LE Audio на наушниках. Звук ненадолго прерывается. LE Audio у этих наушников в целом работает нестабильно | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## Ещё не проверено

- **Кодеки на реальных наушниках**: Opus, Opus 05, FastStream
- **LE Audio** (экспериментально): на реальных адаптерах пока работает ненадёжно
- **Windows на ARM64** и **Windows 10 с v2 и новее**

См. также [Как тестируется BlueCaster](advanced#test-equipment).
