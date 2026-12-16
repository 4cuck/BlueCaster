---
title: Hardware verificado
layout: default
parent: Inicio
nav_order: 2.5
---

# Hardware verificado
{: .no_toc }

Adaptadores y auriculares con los que se ha usado BlueCaster, según las pruebas del mantenedor y los informes de los usuarios.

| Marca | Significado |
|:--|:--|
| ✅ | Funciona |
| ⚠️ | Funciona con limitaciones, o en parte |
| ❌ | No funciona |
| ❓ | Sin confirmar |

{: .note }
¿Ha probado otro hardware? Cuéntenoslo en un [issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues) (o en [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11) para los códecs) e incluya el texto de **Diagnóstico > Copiar diagnóstico**.

## Contenido
{: .no_toc .text-delta }

1. TOC
{:toc}

## Adaptadores Bluetooth

| Adaptador | Chip | ID USB | Tipo | Resultado | Notas | Fuente |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | Llave USB | ✅ El más probado | Firmware `rtl8761bu`. Sin LE Audio | Mantenedor; [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Llave RTL8761B genérica | Realtek RTL8761BU | 0BDA:A729 | Llave USB | ✅ | Firmware `rtl8761bu`. Sin LE Audio | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66), [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Realtek RTL8852BE (portátil) | Realtek RTL8852BU | 0BDA:4853 | Integrado | ✅ | Firmware `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | Llave USB | ✅ | No necesita archivos de firmware | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek | 0B05:1D70 | Llave USB | ✅ | LE Audio y Auracast (hasta dos emisiones a la vez) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek | 0B05:1BEF | Llave USB | ✅ | LE Audio, micrófono incluido | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| Llave «Realtek Bluetooth 6.0» | Realtek RTL8761B | 0BDA:A760 | Llave USB | ✅ | Todavía no se detecta automáticamente. Sin LE Audio | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek | 7392:F611 | Llave USB | ✅ | No necesita archivos de firmware. LE Audio y Auracast (probado solo con emisiones públicas) | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Llave CSR8510 A10 | CSR8510 | 0A12:0001 | Llave USB | ✅ | No necesita archivos de firmware | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | Integrado | ✅ | AAC y LDAC. Firmware `ibt-0180-0041` o `ibt-1040-0041` de linux-firmware `intel/` (el registro indica cuál) | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261), [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | Integrado | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | Integrado | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | Integrado | ✅ | Firmware del controlador de Windows de MediaTek. LE Audio todavía no es fiable | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | Integrado | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| Adaptador «MA530» | No indicado | – | Llave USB | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3), [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Llaves UGREEN Bluetooth 5.4 y 6.0 | No indicado | – | Llave USB | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

Mientras BlueCaster usa un adaptador integrado, Windows se queda sin Bluetooth. Todavía no hay informes de adaptadores Qualcomm. Consulte [Adaptadores recomendados](setup#adapters).

## Auriculares {#headphones}

| Auriculares | Adaptador | Códecs | Notas | Versión | Fuente |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps (hasta 96 kHz) · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | Este modelo no tiene aptX. LDAC no está disponible mientras el multipunto está activado | 1.0 – 2.0 | Mantenedor |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps, 48 kHz / 24 bits | Windows 10 22H2 | 1.0.12, 1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | RTL8852BU integrado | ✅ LDAC 990 kbps, 48 kHz / 24 bits (sin paquetes perdidos en 5 minutos) | Desactive LE Audio en los auriculares. Use el modo de emparejamiento en la primera conexión | 2.0.1, 2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | Intel 9560 integrado | ✅ LDAC 990 kbps, 48 kHz / 24 bits | ABR desactivado | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | Intel AX211 integrado | ✅ SSC 192 kbps, 48 kHz / 24 bits · ✅ AAC · ✅ SBC | Los auriculares no anuncian ningún modo de 96 kHz | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1, 2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | «MA530» | ✅ aptX | aptX Adaptive aún no se ha probado | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Auriculares LHDC V5 (modelo no indicado) | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | Ponga la app de los auriculares en el modo de 192 kHz. El modo de 96 kHz solo admite 400 kbps | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz (sin paquetes perdidos en 10 minutos) | BlueCaster activa Hi-Res y se reconecta. Sin Hi-Res, los auriculares solo admiten 48 kHz y 400 kbps | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | Active Hi-Res en la app de los auriculares. Se perdieron paquetes a 1000 kbps, probablemente por una Wi-Fi cercana | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC (sin sonido) | La corrección de AAC ([#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)) aún no se ha confirmado con este modelo | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43), [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | Elija LDAC en el perfil (selección automática desactivada): BlueCaster pasa entonces los auriculares al modo «prioridad a la calidad de sonido». Aún sin confirmar. Sin L2HC (propietario) | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC solo en algunas conexiones. Sin el códec de Huawei (0x027D/0x4C36) | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | Elija LDAC en el perfil (selección automática desactivada). Con una Wi-Fi de 2.4 GHz muy cargada, ponga AFH en Manual con el canal del router | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB (etiqueta dorada doble) | CSR8510 A10 | ✅ SBC · ❓ LDAC | La corrección de LDAC aún no se ha confirmado | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | LDAC fue el más estable. LHDC V5 puede cortarse de forma aleatoria | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | No indicado | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | No indicado | ✅ Funciona (códec no indicado) | Sin control de ruido en BlueCaster | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | No indicado | ✅ LDAC · ❌ LHDC V3 | Todos los demás códecs también funcionan. LDAC requiere el firmware beta de FiiO. Sin LHDC V3, ya que no existe un codificador de código abierto | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ Modo juego (48 kHz, 6.25 ms, 138 kbps por canal) | El control de ruido funciona. Probado solo brevemente | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ Modo juego | Con el Modo juego elegido, los auriculares se conectan con tramas normales de 10 ms. Probado solo brevemente | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | Active LE Audio en los auriculares. Pequeños cortes. El LE Audio de estos auriculares es inestable en general | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## Pendiente de verificar

- **Códecs con auriculares reales**: Opus, Opus 05, FastStream
- **LE Audio** (experimental): todavía no es fiable con adaptadores reales
- **Windows en ARM64** y **Windows 10 con la v2 o posterior**

Consulte también [Cómo se prueba BlueCaster](advanced#test-equipment).
