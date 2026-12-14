---
title: Início
layout: default
nav_order: 21
has_children: true
has_toc: false
---

# BlueCaster

Transmissor de áudio Bluetooth avançado para Windows, compatível com todos os codecs.
{: .fs-6 .fw-300 }

O BlueCaster transmite codecs Hi-Fi como **LDAC@96 kHz**, **LHDC V5@192 kHz** e **aptX Adaptive** para os seus fones de ouvido. O Windows não oferece suporte a nenhum desses codecs por conta própria.

- **Funciona com o Bluetooth que você já tem.** Use um adaptador USB barato ou o Bluetooth integrado Intel, Realtek ou MediaTek de muitos notebooks. Com um clique, o adaptador volta para o Windows.
- **Um microfone de headset que não atrapalha.** O microfone só é ativado enquanto um aplicativo está gravando, então a música mantém a qualidade máxima no resto do tempo. A supressão de ruído já vem incluída.
- **Nenhuma ferramenta extra.** O BlueCaster configura o adaptador no próprio aplicativo.

![Tela Codecs do BlueCaster transmitindo LDAC 990 kbps / 96 kHz para um Sony WH-1000XM4, com o cartão do BlueCaster sobre as Configurações rápidas do Windows](../images/app_sample.png)

[Introdução](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## Codecs compatíveis

| Codec | Taxa de bits | Taxa de amostragem | Profundidade de bits | Latência |
|:------|:--------|:------------|:----------|:--------|
| LHDC V5 | 400/500/900/1000 kbps, ABR 160--400 kbps | 44.1/48/96/192 kHz | 16/24 bits | -- |
| LDAC | 330/660/990 kbps | 44.1--96 kHz | 16/24/32 bits | ~200 ms |
| aptX Adaptive | 265/427 kbps (96 kHz: 646) | 48/96 kHz | 24 bits | -- |
| Opus | 256 kbps | 48 kHz | 16 bits | -- |
| aptX HD | 576 kbps | 44.1/48 kHz | 24 bits | ~150 ms |
| aptX | 352/384 kbps | 44.1/48 kHz | 16 bits | -- |
| aptX Low Latency | 352 kbps | 44.1/48 kHz | 16 bits | ~32 ms |
| AAC | até 256 kbps | 44.1/48 kHz | 16 bits | ~150 ms |
| SBC XQ | ~385/505/552 kbps | 44.1/48 kHz | 16 bits | ~150 ms |
| SBC | até ~345 kbps | 44.1/48 kHz | 16 bits | ~150 ms |
| FastStream | 198/216 kbps | 44.1/48 kHz | 16 bits | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bits | -- |
| SSC | 192 kbps (96 kHz: 584), com ABR desce até 88 (96 kHz: 152) | 44.1/48/96 kHz | 16/24 bits | -- |
| LC3 (LE Audio) 🧪 | 32--124 kbps por canal | 16/24/32/48 kHz | 16 bits | ~140 ms |
| LC3 LL (LE Audio GMAP) 🧪 | 64--96 kbps por canal | 32/48 kHz | 16 bits | ~30 ms |

Os valores de latência são típicos e não foram medidos com o BlueCaster.

### Suporte a codecs por plataforma (envio para fones de ouvido)

| Codec | Windows 10 nativo | Windows 11 nativo | Ubuntu nativo (PipeWire) | **BlueCaster** (Windows 10 / 11) |
|:------|:-------------------:|:-------------------:|:--------------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus (Opus A2DP do Android) | ❌ | ❌ | ✅ PipeWire 1.2+ | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅ (se os fones permitirem) |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅ (só música, quando você escolhe) |
| Opus 05 (Opus próprio do PipeWire) | ❌ | ❌ | ✅ (só para dispositivos PipeWire) | ✅ (modo de desenvolvedor, [detalhes](advanced#opus-05)) |
| SSC (codec da Samsung para Galaxy Buds) | ❌ | ❌ | ❌ | 🧪 (quando você escolhe, [detalhes](advanced#ssc)) |
| LC3 (LE Audio) | ❌ | ✅ com hardware LE Audio | ✅ | 🧪 ([detalhes](usage#le-audio)) |

✅ compatível · 🧪 experimental · ❌ não compatível. "Nativo" é o áudio Bluetooth do próprio sistema operacional, sem o BlueCaster. A coluna do Ubuntu se refere ao Ubuntu 26.04.

{: .note }
**Só precisa do aptX clássico?** O Windows já oferece suporte ao aptX clássico, então você não precisa do BlueCaster para esse codec.

### Observações sobre os codecs {#codec-notes}

| Codec | Observações |
|:--|:--|
| LHDC V5 | Confirmado a 1000 kbps / 192 kHz. Somente com perdas: sem LHDC V2/V3 nem modo sem perdas. O modo Automático dá prioridade máxima a ele |
| aptX Adaptive | 48 kHz, 24 bits (o áudio de 44.1 kHz é enviado a 48 kHz). O modo Alta usa 427 kbps com ABR, e o modo Baixa latência usa 265 kbps. Usa 96 kHz (646 kbps) se você escolher essa opção e os fones forem compatíveis. Confirmado com fones de ouvido reais ([detalhes](usage#aptx-compatibility)) |
| Opus | Opus A2DP do Android, 48 kHz, 256 kbps estéreo. O modo Automático o classifica abaixo do aptX Adaptive |
| SBC XQ | Confirmado com um Sony WH-1000XM4 (552 kbps). Se os fones recusarem o SBC XQ, o BlueCaster usa o SBC |
| FastStream | Só música. O modo Automático nunca o escolhe |
| SSC | Para Galaxy Buds. Confirmado com Galaxy Buds 2 (48 kHz, 24 bits, 192 kbps). O modo Automático nunca o escolhe |

{: .warning }
**Opus, Opus 05 e FastStream** ainda não foram testados com fones de ouvido reais.

## Modos de captura de áudio

| Modo | O que o BlueCaster envia | Caso de uso |
|:-----|:------------|:---------|
| **Dispositivo padrão** | Todo o som do dispositivo de reprodução padrão | Configuração simples: todos os sons vão para os fones |
| **Dispositivo virtual** | Um dispositivo de áudio virtual, como VB-CABLE ou VoiceMeeter | Enviar alguns aplicativos para o Bluetooth e manter o resto nos alto-falantes |
| **Aplicativo** | O som de um aplicativo (Windows 11 / Windows 10 2004+) | Um único aplicativo ou a saída de um equalizador |

Com **Dispositivo padrão**, o som também continua tocando nos alto-falantes do PC. Consulte [Modos de captura](usage#capture-modes).

## Recursos

- **Escolha automática do codec**, com ABR para conexões instáveis (LDAC, LHDC V5, aptX Adaptive, SBC)
- **Reconexão automática** após uma queda de conexão e ao sair da suspensão
- **Janela, área de notificação e linha de comando** ([Uso](usage))
- **Controles dos fones**: volume sincronizado e botões de reproduzir/pausar e de faixa ([Uso](usage#headphone-buttons))
- **Configurações por dispositivo**: cada dispositivo de áudio tem o próprio codec e a própria origem
- **Qualidade da conexão e opção para evitar canais Wi-Fi** ([Uso](usage#link-quality))
- **Atualizações automáticas** que aguardam a desconexão do dispositivo de áudio ([Uso](usage#updates))
- **Diagnóstico** para relatórios de bugs
- **12 idiomas**: inglês, japonês, chinês simplificado / tradicional, coreano, alemão, francês, espanhol, ucraniano, russo, turco e português do Brasil
- **LE Audio** (experimental) ([Uso](usage#le-audio))

## Como funciona

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["Loopback do sistema"]
    s2["Dispositivo virtual"]
    s3["Aplicativo (loopback de processo)"]
    s1 & s2 & s3 --> cap["Captura de loopback WASAPI (PCM)"]
    cap --> enc["Codificador de áudio:<br>LDAC / família aptX / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack: A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → adaptador Bluetooth USB"]
    usb -.-> hp["Fones de ouvido"]
```

O BlueCaster não usa a pilha Bluetooth do Windows: o [BTstack](https://github.com/bluekitchen/btstack) controla o adaptador USB diretamente pelo WinUSB. Fechar a janela não interrompe o áudio ([Arquitetura](architecture)).

## Mais informações

- **[Hardware verificado](hardware)**: adaptadores e fones de ouvido que os usuários já testaram, como o Sony WH-1000XM4, o EarFun Air Pro 4+, o TP-Link UB500 e o Bluetooth integrado de notebooks
- **[Cortes e problemas de conexão](wireless)**: verificações para fazer antes de relatar um problema
- **[Funciona com](works-with)**: aplicativos de terceiros, como os de controle de fones
- **[Opções avançadas e modo de desenvolvedor](advanced)**: ferramentas para usuários avançados, diagnóstico e recursos para desenvolvedores
