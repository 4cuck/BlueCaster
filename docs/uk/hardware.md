---
title: Перевірене обладнання
layout: default
parent: Головна
nav_order: 2.5
---

# Перевірене обладнання
{: .no_toc }

Адаптери й навушники, з якими працював BlueCaster, за тестами супровідника та звітами користувачів.

| Позначка | Значення |
|:--|:--|
| ✅ | Працює |
| ⚠️ | Працює з обмеженням або частково |
| ❌ | Не працює |
| ❓ | Не підтверджено |

{: .note }
Пробували BlueCaster з іншим обладнанням? Напишіть нам в [issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues) (або в [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11), якщо йдеться про кодеки). Додайте текст із **Діагностика > Копіювати діагностику**.

## Зміст
{: .no_toc .text-delta }

1. TOC
{:toc}

## Bluetooth-адаптери

| Адаптер | Мікросхема | USB ID | Тип | Результат | Примітки | Джерело |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | USB-донгл | ✅ Перевірено найкраще | Мікропрограма `rtl8761bu`. Без LE Audio | Супровідник; [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Типовий донгл RTL8761B | Realtek RTL8761BU | 0BDA:A729 | USB-донгл | ✅ | Мікропрограма `rtl8761bu`. Без LE Audio | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66), [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Realtek RTL8852BE (ноутбук) | Realtek RTL8852BU | 0BDA:4853 | Вбудований | ✅ | Мікропрограма `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | USB-донгл | ✅ | Файли мікропрограми не потрібні | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek | 0B05:1D70 | USB-донгл | ✅ | LE Audio і Auracast (до двох трансляцій одночасно) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek | 0B05:1BEF | USB-донгл | ✅ | LE Audio, разом із мікрофоном | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| Донгл «Realtek Bluetooth 6.0» | Realtek RTL8761B | 0BDA:A760 | USB-донгл | ✅ | Поки що не визначається автоматично. Без LE Audio | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek | 7392:F611 | USB-донгл | ✅ | Файли мікропрограми не потрібні. LE Audio і Auracast (перевірено лише відкриті трансляції) | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Донгл CSR8510 A10 | CSR8510 | 0A12:0001 | USB-донгл | ✅ | Файли мікропрограми не потрібні | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | Вбудований | ✅ | AAC і LDAC. Мікропрограма `ibt-0180-0041` або `ibt-1040-0041` з linux-firmware `intel/` (назву вказано в журналі) | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261), [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | Вбудований | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | Вбудований | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | Вбудований | ✅ | Мікропрограма з драйвера MediaTek для Windows. LE Audio поки що працює ненадійно | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | Вбудований | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| Адаптер «MA530» | Не вказано | – | USB-донгл | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3), [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Донгли UGREEN Bluetooth 5.4 і 6.0 | Не вказано | – | USB-донгл | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

Поки BlueCaster користується вбудованим адаптером, у Windows немає Bluetooth. Про адаптери Qualcomm звітів поки немає. Див. [Рекомендовані адаптери](setup#adapters).

## Навушники {#headphones}

| Навушники | Адаптер | Кодеки | Примітки | Версія | Джерело |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps (до 96 kHz) · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | Ця модель не підтримує aptX. Без LDAC, поки увімкнено multipoint | 1.0 – 2.0 | Супровідник |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps, 48 kHz / 24 біт | Windows 10 22H2 | 1.0.12, 1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | Вбудований RTL8852BU | ✅ LDAC 990 kbps, 48 kHz / 24 біт (5 хвилин без втрачених пакетів) | Вимкніть LE Audio на навушниках. Для першого підключення використайте режим сполучення | 2.0.1, 2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | Вбудований Intel 9560 | ✅ LDAC 990 kbps, 48 kHz / 24 біт | ABR вимкнено | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | Вбудований Intel AX211 | ✅ SSC 192 kbps, 48 kHz / 24 біт · ✅ AAC · ✅ SBC | Навушники не вказують режим 96 kHz | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1, 2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | «MA530» | ✅ aptX | aptX Adaptive ще не перевірено | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Навушники з LHDC V5 (модель не вказано) | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | Увімкніть у застосунку навушників режим 192 kHz. У режимі 96 kHz вони приймають лише 400 kbps | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz (10 хвилин без втрачених пакетів) | BlueCaster вмикає Hi-Res і перепідключається. Без Hi-Res навушники дозволяють лише 48 kHz і 400 kbps | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | Увімкніть Hi-Res у застосунку навушників. На 1000 kbps губилися пакети, імовірно через Wi-Fi поблизу | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC (без звуку) | Виправлення AAC ([#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)) на цій моделі ще не підтверджено | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43), [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | Виберіть LDAC у профілі (автовибір вимкнено): тоді BlueCaster перемикає навушники в режим «спершу якість звуку». Ще не підтверджено. Без L2HC (пропрієтарний кодек) | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC лише під час деяких підключень. Без кодека Huawei (0x027D/0x4C36) | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | Виберіть LDAC у профілі (автовибір вимкнено). У завантаженій мережі Wi-Fi 2,4 GHz виберіть для AFH «Вручну» з каналом маршрутизатора | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB (dual gold label) | CSR8510 A10 | ✅ SBC · ❓ LDAC | Виправлення LDAC ще не підтверджено | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | LDAC працював найстабільніше. LHDC V5 може випадково перериватися | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | Не вказано | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | Не вказано | ✅ Працює (кодек не вказано) | Керування шумом у BlueCaster недоступне | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | Не вказано | ✅ LDAC · ❌ LHDC V3 | Усі інші кодеки теж працюють. Для LDAC потрібна бета-прошивка FiiO. LHDC V3 немає: кодувальника з відкритим кодом не існує | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ Ігровий режим (48 kHz, 6,25 ms, 138 kbps на канал) | Керування шумом працює. Перевірялося недовго | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ Ігровий режим | Якщо вибрано ігровий режим, навушники підключаються зі звичайними кадрами 10 мс. Перевірялося недовго | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | Увімкніть LE Audio на навушниках. Звук ненадовго переривається. LE Audio цих навушників загалом працює нестабільно | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## Ще не перевірено

- **Кодеки на справжніх навушниках**: Opus, Opus 05, FastStream
- **LE Audio** (експериментально): на справжніх адаптерах поки що працює ненадійно
- **Windows на ARM64** і **Windows 10 з v2 або новішою**

Див. також [Як тестується BlueCaster](advanced#test-equipment).
