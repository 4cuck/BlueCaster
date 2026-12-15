---
title: Hardware verificado
layout: default
parent: Início
nav_order: 2.5
---

# Hardware verificado
{: .no_toc }

Adaptadores e fones de ouvido usados com o BlueCaster, com base nos testes do mantenedor e nos relatos de usuários.

| Símbolo | Significado |
|:--|:--|
| ✅ | Funciona |
| ⚠️ | Funciona parcialmente ou com limitações |
| ❌ | Não funciona |
| ❓ | Não confirmado |

{: .note }
Testou outro hardware? Conte para nós em uma [issue](https://github.com/SeiyaFunaokaJP/BlueCaster/issues) (ou na [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11), no caso de codecs) e inclua o texto de **Diagnóstico > Copiar diagnóstico**.

## Conteúdo
{: .no_toc .text-delta }

1. TOC
{:toc}

## Adaptadores Bluetooth

| Adaptador | Chip | ID USB | Tipo | Resultado | Observações | Fonte |
|:--|:--|:--|:--|:--|:--|:--|
| TP-Link UB500 | Realtek RTL8761BU | 2357:0604 | Dongle USB | ✅ O mais testado | Firmware `rtl8761bu`. Sem LE Audio | Mantenedor; [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Dongle RTL8761B genérico | Realtek RTL8761BU | 0BDA:A729 | Dongle USB | ✅ | Firmware `rtl8761bu`. Sem LE Audio | [#66](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/66), [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Realtek RTL8852BE (notebook) | Realtek RTL8852BU | 0BDA:4853 | Integrado | ✅ | Firmware `rtl8852bu` | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| ASUS BT400 | Broadcom BCM20702 | 0B05:17CB | Dongle USB | ✅ | Não precisa de arquivos de firmware | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| ASUS USB-BT600 | Realtek | 0B05:1D70 | Dongle USB | ✅ | LE Audio e Auracast (até duas transmissões ao mesmo tempo) | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| ASUS USB-BT540 | Realtek | 0B05:1BEF | Dongle USB | ✅ | LE Audio, incluindo o microfone | [#498](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/498) |
| Dongle "Realtek Bluetooth 6.0" | Realtek RTL8761B | 0BDA:A760 | Dongle USB | ✅ | Ainda não é detectado automaticamente. Sem LE Audio | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Edimax Bluetooth 5.4 Nano USB Adapter | Realtek | 7392:F611 | Dongle USB | ✅ | Não precisa de arquivos de firmware. LE Audio e Auracast (testado só com transmissões públicas) | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Dongle CSR8510 A10 | CSR8510 | 0A12:0001 | Dongle USB | ✅ | Não precisa de arquivos de firmware | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| Intel AX211 | Intel AX211 | 8087:0033 | Integrado | ✅ | AAC e LDAC. Firmware `ibt-0180-0041` ou `ibt-1040-0041` da pasta `intel/` do linux-firmware (o registro indica qual) | [#261](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/261), [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel AX200 | Intel AX200 | 8087:0029 | Integrado | ✅ | LHDC V5 1000 kbps / 192 kHz | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| Intel Wireless-AC 9560 (9560NGW R) | Intel 9560 | 8087:0AAA | Integrado | ✅ | – | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| MediaTek MT7925 | MediaTek MT7925 | 0E8D:7925 | Integrado | ✅ | Firmware do driver da MediaTek para Windows. LE Audio ainda não é confiável | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| MediaTek MT7921 | MediaTek MT7921 | 13D3:3606 | Integrado | ✅ | – | [#432](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/432) |
| Adaptador "MA530" | Não informado | – | Dongle USB | ✅ | – | [#3](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/3), [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Dongles UGREEN Bluetooth 5.4 e 6.0 | Não informado | – | Dongle USB | ✅ | – | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |

Enquanto o BlueCaster usa um adaptador integrado, o Windows fica sem Bluetooth. Ainda não há relatos sobre adaptadores Qualcomm. Consulte [Adaptadores recomendados](setup#adapters).

## Fones de ouvido {#headphones}

| Fones de ouvido | Adaptador | Codecs | Observações | Versão | Fonte |
|:--|:--|:--|:--|:--|:--|
| Sony WH-1000XM4 | TP-Link UB500 | ✅ LDAC 990 kbps (até 96 kHz) · ✅ AAC · ✅ SBC · ✅ SBC XQ 552 kbps | Este modelo não tem aptX. Sem LDAC enquanto o multipoint estiver ativado | 1.0 – 2.0 | Mantenedor |
| Sony WH-1000XM4 | ASUS BT400 | ✅ LDAC 990 kbps, 48 kHz / 24 bits | Windows 10 22H2 | 1.0.12, 1.0.15 | [#18](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/18), [#27](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/27) |
| Sony WH-1000XM6 | RTL8852BU integrado | ✅ LDAC 990 kbps, 48 kHz / 24 bits (nenhum pacote perdido em 5 minutos) | Desative o LE Audio nos fones. Na primeira conexão, coloque os fones no modo de pareamento | 2.0.1, 2.0.2-beta.1 | [#81](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/81) |
| Sony ULT WEAR (WH-ULT900N) | Intel 9560 integrado | ✅ LDAC 990 kbps, 48 kHz / 24 bits | ABR desativado | 3.0.5-beta.10 | [#602](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/602) |
| Samsung Galaxy Buds 2 | Intel AX211 integrado | ✅ SSC 192 kbps, 48 kHz / 24 bits · ✅ AAC · ✅ SBC | Os fones não oferecem nenhum modo de 96 kHz | 3.0.5-beta.11 | [#700](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/700) |
| EarFun Air Pro 4+ | RTL8761B (0BDA:A729) | ✅ LDAC · ✅ AAC · ✅ SBC · ✅ SBC XQ · ✅ aptX · ✅ aptX Adaptive | | 2.0.2-beta.1, 2.0.2-beta.6 | [#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86) |
| Grado GW100x | "MA530" | ✅ aptX | O aptX Adaptive ainda não foi testado | 1.0.9 | [#9](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/9) |
| Fones LHDC V5 (modelo não informado) | RTL8761B | ✅ LHDC V5 1000 kbps / 192 kHz | No aplicativo dos fones, escolha o modo de 192 kHz. O modo de 96 kHz só permite 400 kbps | 1.1.1-beta.1 | [#50](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/50) |
| OPPO Enco Free4 | Intel AX200 | ✅ LHDC V5 1000 kbps / 192 kHz (nenhum pacote perdido em 10 minutos) | O BlueCaster ativa o Hi-Res e reconecta. Sem o Hi-Res, os fones só permitem 48 kHz e 400 kbps | 2.0.2-beta.17 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| OPPO Enco X4 | Intel AX211 | ⚠️ LHDC V5 1000 kbps | Ative o Hi-Res no aplicativo dos fones. Houve perda de pacotes a 1000 kbps, provavelmente por causa de uma rede Wi-Fi próxima | 2.0.2-beta.18 | [#237](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/237) |
| JBL Tune 510BT | TP-Link UB500 | ✅ SBC · ⚠️ AAC (sem som) | A correção do AAC ([#89](https://github.com/SeiyaFunaokaJP/BlueCaster/pull/89)) ainda não foi confirmada neste modelo | 2.0.1 | [#43](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/43), [#84](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/84), [#87](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/87) |
| Huawei FreeBuds Pro 4 | ASUS BT400 | ✅ AAC 256 kbps · ❓ LDAC | Escolha LDAC no perfil (seleção automática desativada): o BlueCaster passa os fones para o modo "prioridade à qualidade de som". Ainda não confirmado. Sem L2HC (proprietário) | 1.0.16 | [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| Huawei FreeBuds 5i | RTL8761B (0BDA:A760) | ✅ LDAC 990 / 660 kbps · ✅ AAC 256 kbps · ✅ SBC | LDAC só em algumas conexões. Sem o codec da Huawei (0x027D/0x4C36) | 2.0.1 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208) |
| Huawei FreeBuds Neo | RTL8761B (0BDA:A760) | ✅ LDAC 990 kbps · ✅ AAC 256 kbps · ✅ SBC | Escolha LDAC no perfil (seleção automática desativada). Em uma rede Wi-Fi de 2.4 GHz congestionada, defina o AFH como Manual, com o canal do roteador | 2.0.2-beta.13 | [#208](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/208), [#30](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/30) |
| EDIFIER W820NB (etiqueta dourada dupla) | CSR8510 A10 | ✅ SBC · ❓ LDAC | A correção do LDAC ainda não foi confirmada | 1.0.16 | [#32](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/32) |
| ROSESELSA Ceramics Ultra | UGREEN Bluetooth 5.4 / 6.0 | ✅ LDAC · ⚠️ LHDC V5 · ✅ AAC · ✅ SBC | O LDAC foi o mais estável. O LHDC V5 pode ter cortes aleatórios | 2.0.1 | [#11](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11#issuecomment-6563908711) |
| FiiO LC-BT2 | Não informado | ✅ aptX HD · ✅ aptX Low Latency | | 3.1.6 | [#867](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/867#issuecomment-7674402713) |
| beyerdynamic Free BYRD | Não informado | ✅ Funciona (codec não informado) | Sem controle de ruído no BlueCaster | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| FiiO FW5 | Não informado | ✅ LDAC · ❌ LHDC V3 | Todos os outros codecs também funcionam. O LDAC exige o firmware beta da FiiO. Sem LHDC V3, pois não existe um codificador de código aberto | – | [#931](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/931) |
| Moondrop Pudding | Edimax Bluetooth 5.4 Nano | ✅ LHDC | | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |
| Creative Aurvana Ace 2 | Edimax Bluetooth 5.4 Nano | ✅ aptX Adaptive · ✅ LE Audio · ✅ Modo jogo (48 kHz, 6.25 ms, 138 kbps por canal) | O controle de ruído funciona. Testado só por pouco tempo | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Creative Aurvana Ace Mimi | Edimax Bluetooth 5.4 Nano | ✅ LE Audio · ❌ Modo jogo | Com o Modo jogo escolhido, os fones se conectam com quadros normais de 10 ms. Testado só por pouco tempo | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936) |
| Moondrop Pills (ZZZ edition) | Edimax Bluetooth 5.4 Nano | ⚠️ LE Audio | Ative o LE Audio nos fones. Pequenos cortes no som. O LE Audio desses fones é instável em geral | 3.1.7-beta.2 | [#936](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/936#issuecomment-7739332558) |

## Ainda não verificado

- **Codecs com fones de ouvido reais**: Opus, Opus 05, FastStream
- **LE Audio** (experimental): ainda não é confiável com adaptadores reais
- **Windows em ARM64** e **Windows 10 com a v2 ou posterior**

Consulte também [Como o BlueCaster é testado](advanced#test-equipment).
