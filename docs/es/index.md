---
title: Inicio
layout: default
nav_order: 17
has_children: true
has_toc: false
---

# BlueCaster

Transmisor de audio Bluetooth avanzado para Windows, compatible con todos los códecs.
{: .fs-6 .fw-300 }

BlueCaster transmite códecs Hi-Fi como **LDAC@96 kHz**, **LHDC V5@192 kHz** y **aptX Adaptive** a sus auriculares. Windows no admite ninguno de estos códecs por sí solo.

- **Funciona con el Bluetooth que ya tiene.** Puede usar un adaptador USB económico o el Bluetooth integrado de Intel, Realtek o MediaTek de muchos portátiles. Un clic devuelve el adaptador a Windows.
- **Un micrófono de auriculares que no estorba.** El micrófono solo se activa mientras una aplicación graba, así que el resto del tiempo la música suena con toda su calidad. Incluye supresión de ruido.
- **Sin herramientas adicionales.** BlueCaster configura el adaptador desde la propia aplicación.

![Pantalla Códecs de BlueCaster: transmisión LDAC 990 kbps / 96 kHz a unos Sony WH-1000XM4, con su tarjeta sobre la configuración rápida de Windows](../images/app_sample.png)

[Primeros pasos](setup){: .btn .btn-primary .fs-5 .mb-4 .mb-md-0 .mr-2 }
[GitHub](https://github.com/SeiyaFunaokaJP/BlueCaster){: .btn .fs-5 .mb-4 .mb-md-0 }

---

## Códecs compatibles

| Códec | Tasa de bits | Frecuencia de muestreo | Profundidad de bits | Latencia |
|:------|:--------|:------------|:----------|:--------|
| LHDC V5 | 400/500/900/1000 kbps, ABR 160--400 kbps | 44.1/48/96/192 kHz | 16/24 bits | -- |
| LDAC | 330/660/990 kbps | 44.1--96 kHz | 16/24/32 bits | ~200 ms |
| aptX Adaptive | 265/427 kbps (96 kHz: 646) | 48/96 kHz | 24 bits | -- |
| Opus | 256 kbps | 48 kHz | 16 bits | -- |
| aptX HD | 576 kbps | 44.1/48 kHz | 24 bits | ~150 ms |
| aptX | 352/384 kbps | 44.1/48 kHz | 16 bits | -- |
| aptX Low Latency | 352 kbps | 44.1/48 kHz | 16 bits | ~32 ms |
| AAC | hasta 256 kbps | 44.1/48 kHz | 16 bits | ~150 ms |
| SBC XQ | ~385/505/552 kbps | 44.1/48 kHz | 16 bits | ~150 ms |
| SBC | hasta ~345 kbps | 44.1/48 kHz | 16 bits | ~150 ms |
| FastStream | 198/216 kbps | 44.1/48 kHz | 16 bits | -- |
| Opus 05 | 256 kbps | 48 kHz | 16 bits | -- |
| SSC | 192 kbps (96 kHz: 584), con ABR baja hasta 88 (96 kHz: 152) | 44.1/48/96 kHz | 16/24 bits | -- |
| LC3 (LE Audio) 🧪 | 32--124 kbps por canal | 16/24/32/48 kHz | 16 bits | ~140 ms |
| LC3 LL (LE Audio GMAP) 🧪 | 64--96 kbps por canal | 32/48 kHz | 16 bits | ~30 ms |

Los valores de latencia son cifras típicas, no medidas con BlueCaster.

### Compatibilidad de códecs por plataforma (envío a los auriculares)

| Códec | Windows 10 integrado | Windows 11 integrado | Ubuntu integrado (PipeWire) | **BlueCaster** (Windows 10 / 11) |
|:------|:-------------------:|:-------------------:|:--------------------------:|:----------------------------:|
| LHDC V5 | ❌ | ❌ | ❌ | ✅ |
| LDAC | ❌ | ❌ | ✅ | ✅ |
| aptX Adaptive | ❌ | ❌ | ❌ | ✅ |
| Opus (Opus A2DP de Android) | ❌ | ❌ | ✅ PipeWire 1.2+ | ✅ |
| aptX HD | ❌ | ❌ | ✅ | ✅ |
| aptX | ✅ | ✅ | ✅ | ✅ |
| aptX Low Latency | ❌ | ❌ | ✅ | ✅ |
| AAC | ❌ | ✅ | ❌ | ✅ |
| SBC XQ | ❌ | ❌ | ✅ | ✅ (si los auriculares lo admiten) |
| SBC | ✅ | ✅ | ✅ | ✅ |
| FastStream | ❌ | ❌ | ✅ | ✅ (solo música, si lo elige) |
| Opus 05 (Opus propio de PipeWire) | ❌ | ❌ | ✅ (solo hacia dispositivos PipeWire) | ✅ (modo de desarrollador, [detalles](advanced#opus-05)) |
| SSC (códec de Samsung para los Galaxy Buds) | ❌ | ❌ | ❌ | 🧪 (si lo elige, [detalles](advanced#ssc)) |
| LC3 (LE Audio) | ❌ | ✅ con hardware LE Audio | ✅ | 🧪 ([detalles](usage#le-audio)) |

✅ compatible · 🧪 experimental · ❌ no compatible. «Integrado» es el audio Bluetooth propio del sistema operativo, sin BlueCaster. La columna de Ubuntu corresponde a Ubuntu 26.04.

{: .note }
**¿Solo necesita aptX clásico?** Windows ya admite aptX clásico, así que no necesita BlueCaster para ese códec.

### Notas sobre los códecs {#codec-notes}

| Códec | Notas |
|:--|:--|
| LHDC V5 | Confirmado a 1000 kbps / 192 kHz. Solo con pérdida: sin LHDC V2/V3 ni modo sin pérdida. Automático lo coloca en primer lugar |
| aptX Adaptive | 48 kHz, 24 bits (el audio de 44.1 kHz se envía a 48 kHz). El modo Alta usa 427 kbps con ABR, y el modo Baja latencia, 265 kbps. 96 kHz (646 kbps) si lo elige y los auriculares lo admiten. Confirmado con auriculares reales ([detalles](usage#aptx-compatibility)) |
| Opus | Opus A2DP de Android, 48 kHz, 256 kbps estéreo. Automático lo coloca detrás de aptX Adaptive |
| SBC XQ | Confirmado con unos Sony WH-1000XM4 (552 kbps). Si los auriculares lo rechazan, BlueCaster usa SBC |
| FastStream | Solo música. Automático nunca lo elige |
| SSC | Para los Galaxy Buds. Confirmado con unos Galaxy Buds 2 (48 kHz, 24 bits, 192 kbps). Automático nunca lo elige |

{: .warning }
**Opus, Opus 05 y FastStream** aún no se han probado con auriculares reales.

## Modos de captura de audio

| Modo | Qué envía BlueCaster | Caso de uso |
|:-----|:------------|:---------|
| **Dispositivo predeterminado** | Todo el sonido del dispositivo de reproducción predeterminado | Configuración sencilla: todos los sonidos van a los auriculares |
| **Dispositivo virtual** | Un dispositivo de audio virtual como VB-CABLE o VoiceMeeter | Enviar algunas aplicaciones a Bluetooth y dejar el resto en los altavoces |
| **Aplicación** | El sonido de una aplicación (Windows 11 / Windows 10 2004+) | Una aplicación, o la salida de una aplicación de ecualizador |

Con **Dispositivo predeterminado**, el sonido también se sigue oyendo por los altavoces del PC. Consulte [Modos de captura](usage#capture-modes).

## Funciones

- **Elección automática del códec**, con ABR para conexiones inestables (LDAC, LHDC V5, aptX Adaptive, SBC)
- **Reconexión automática** si se pierde el enlace y al salir de la suspensión
- **Ventana, bandeja y línea de comandos** ([Uso](usage))
- **Controles de los auriculares**: volumen sincronizado y botones de reproducir/pausar y de pista ([Uso](usage#headphone-buttons))
- **Ajustes por dispositivo**: cada dispositivo de audio tiene su propio códec y su propio origen
- **Calidad del enlace y opción para evitar canales Wi-Fi** ([Uso](usage#link-quality))
- **Actualizaciones automáticas** que esperan a que se desconecte el dispositivo de audio ([Uso](usage#updates))
- **Diagnóstico** para informes de errores
- **12 idiomas**: inglés, japonés, chino simplificado / tradicional, coreano, alemán, francés, español, ucraniano, ruso, turco y portugués de Brasil
- **LE Audio** (experimental) ([Uso](usage#le-audio))

## Cómo funciona

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    s1["Loopback del sistema"]
    s2["Dispositivo virtual"]
    s3["Aplicación (loopback de proceso)"]
    s1 & s2 & s3 --> cap["Captura de loopback WASAPI (PCM)"]
    cap --> enc["Codificador de audio:<br>LDAC / familia aptX / LHDC V5 / Opus / AAC / SBC"]
    enc --> bt["BTstack: A2DP Source → AVDTP → L2CAP → HCI"]
    bt --> usb["WinUSB → adaptador Bluetooth USB"]
    usb -.-> hp["Auriculares"]
```

BlueCaster prescinde de la pila Bluetooth de Windows: [BTstack](https://github.com/bluekitchen/btstack) controla el adaptador USB directamente a través de WinUSB. Cerrar la ventana no detiene el audio ([Arquitectura](architecture)).

## Más información

- **[Hardware verificado](hardware)**: adaptadores y auriculares que han probado los usuarios, como los Sony WH-1000XM4, EarFun Air Pro 4+, TP-Link UB500 y el Bluetooth integrado de los portátiles
- **[Cortes y problemas de conexión](wireless)**: comprobaciones que conviene hacer antes de informar de un problema
- **[Funciona con](works-with)**: aplicaciones de terceros, como las de control de auriculares
- **[Opciones avanzadas y modo de desarrollador](advanced)**: herramientas para expertos, diagnóstico y funciones para desarrolladores
