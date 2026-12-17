---
title: Opciones avanzadas y modo de desarrollador
layout: default
parent: Inicio
nav_order: 2.3
---

# Opciones avanzadas y modo de desarrollador
{: .no_toc }

Herramientas para probar dispositivos, ajustar el enlace y comprobar lo que envía BlueCaster. La mayoría de los usuarios nunca las necesita.

- La mayoría de estas herramientas necesitan **Configuración > Avanzado > Modo de desarrollador**.
- Las demás son herramientas para expertos: la línea de comandos, las capturas HCI y la prueba con receptor par.

## Contenido
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Modo de desarrollador {#developer-mode}

**Configuración > Avanzado > Modo de desarrollador** se aplica sin reiniciar. El modo de desarrollador añade:

- las pantallas [Desarrollador](#developer) y **Herramientas**
- la **Estructura de las tramas** de SBC en los ajustes del códec (consulte [Opciones de códec](#developer-codec-options))
- más detalles en el registro

Estos elementos necesitan además su propio interruptor:

- el códec **Opus (PipeWire)**: **Códec Opus (PipeWire)** en **Desarrollador > Transmisión > Ajustes de códec**
- la etiqueta **Servicios** de **Dispositivos de audio** y sus claves de emparejamiento: **Mostrar servicios** y **Mostrar claves de emparejamiento** en **Desarrollador > Depuración** (consulte [Servicios y claves de emparejamiento](#shared-pairing))
- **Leer datos del chip** en **Adaptador**: **Herramientas del chip y adaptadores no compatibles** en **Herramientas > Elegir herramientas** (consulte [Chip](#developer-chip))

## Desarrollador {#developer}

La pantalla **Desarrollador** sirve para probar dispositivos y resolver problemas. Algunos de sus ajustes solo funcionan con ciertos dispositivos. La pantalla tiene cinco pestañas: **Funciones**, **Transmisión**, **Adaptador**, **Registro** y **Depuración**.

En el modo de desarrollador, el menú muestra además la pantalla **Herramientas**. Las herramientas que ofrece se eligen en **Herramientas > Elegir herramientas**.

### Funciones {#developer-app-settings}

La pestaña **Funciones** agrupa sus interruptores en **Audio**, **Visualización** y **Actualizaciones**. Una función desactivada queda oculta y no se usa.

| Ajuste | Qué hace | Predeterminado |
|:-------|:---------|:---------------|
| **Usar el mezclador de volumen** | Activa la pantalla **Mezclador de volumen**, la lista de aplicaciones del panel desplegable y el silencio de la salida (consulte [Mezclador de volumen y silencio de la salida](#volume-mixer)). No se recomienda: VB-CABLE es una forma mejor de mantener el PC en silencio | Desactivado |
| **Mostrar todos los dispositivos de audio en las listas de fuentes** | **Origen de salida** y **Origen de entrada**, en **Dispositivos de audio**, ofrecen todos los dispositivos, incluso los que no son adecuados (consulte [Todos los dispositivos de audio en las listas de fuentes](#every-audio-device)) | Desactivado |
| **Ocultar el aviso de dispositivos de audio virtuales** | Quita el aviso de que falta un cable de VB-Audio (consulte [Cables virtuales](usage#virtual-cables)) | Desactivado |
| **Incluir versiones alfa al buscar actualizaciones** | Ofrece también versiones alfa: compilaciones entre dos betas, por ejemplo con compatibilidad con chips nuevos, que salen más a menudo y se prueban menos | Activado en las versiones alfa |

La pestaña también incluye **Crossfeed** (consulte [Crossfeed](#crossfeed)) y **Mostrar el nivel de batería en el icono de la bandeja** (consulte [Bandeja y panel desplegable](usage#tray)).

### Ajustes de códec {#developer-codec-settings}

En la pestaña **Transmisión**, en **Ajustes de códec**:

- **Códec Opus (PipeWire)**: añade la tarjeta **Opus (PipeWire)** a **Códecs** (consulte [Opus (PipeWire)](#opus-pipewire)).
- Interruptores para averiguar por qué un dispositivo no suena: bit marcador RTP, configuración de AAC y opciones del codificador.
- El **Tamaño máx. de paquete multimedia** de cada dispositivo guardado (consulte [Tamaño máximo del paquete multimedia](#max-packet)).
- **Usar los ajustes de cada códec al elegir el códec automáticamente**: con la selección automática activada, el **…** de una tarjeta de códec se abre sin desactivarla. El códec que elige la selección automática se conecta entonces con esos ajustes en lugar de los predeterminados.
- **Igualar la frecuencia y la profundidad de bits a la salida del PC**: una frecuencia de muestreo o profundidad de bits en Automático sigue el formato del dispositivo de salida en la configuración de sonido de Windows, en lugar de usar 48 kHz.
  - De las frecuencias que el dispositivo anuncia para el códec, BlueCaster toma la del PC; si no está, la más cercana de la misma familia (múltiplos de 44,1 o 48 kHz), y si no, la más cercana por encima.
  - Una salida de 16 bits transmite a 16 bits.
- **Ignorar la tasa de bits máxima del dispositivo**: todos los códecs funcionan a la tasa de bits de la calidad elegida aunque el dispositivo anuncie un máximo inferior (la tasa de bits de LHDC V5, AAC u Opus 05, o el bitpool de SBC).
  - La pantalla **Códecs** ofrece entonces todas las calidades y bitpools.
  - Por encima de su máximo, un dispositivo puede cortarse o quedarse en silencio.
- **ABR más rápido y con tasas de bits más altas**: con ABR activado, LHDC V5 sube por encima de 400 kbps, hasta 1000 kbps o el máximo del dispositivo.
  - Por encima de 400 kbps, LHDC V5 baja de nivel en nivel cuando la conexión tiene problemas.
  - LDAC sube la calidad un nivel por segundo en lugar de cada 2 a 6 segundos.
  - Con una conexión débil, habrá más cortes.
- **Límite de la cola de envío** (consulte [Límite de la cola de envío](#send-queue-limit)).
- **Codificar al enviar**: mientras el enlace está atascado, el audio espera sin codificar en lugar de como paquetes ya codificados.
  - Con ABR activado (SBC, SBC XQ, LDAC, LHDC V5 y aptX Adaptive), ese audio se envía después a la tasa de bits a la que ABR haya bajado entretanto, no a la que estaba en uso cuando empezó el atasco.
  - El atasco en sí no se acorta: no se envía nada hasta que la radio se recupera. Solo la recuperación posterior necesita menos datos.
  - En ambos casos, el audio que espera más que el límite de la cola de envío se descarta. Diagnóstico cuenta el audio en espera como tiempo de espera en la cola de envío.

En **Códecs**, la configuración de AAC, LHDC V5, Opus y Opus (PipeWire) incluye **Tasa de bits del codificador (kbit/s)** en la pestaña **Desarrollador**:

- El codificador usa esta tasa de bits en lugar de la de la calidad elegida. Deje el campo vacío para volver a usar la tasa de bits de la calidad.
- LHDC V5 acepta cualquier tasa de bits de 64 a 1000 kbit/s, no solo los pasos que usa Android. Una tasa de bits entre dos pasos puede meter dos tramas en cada paquete en lugar de una, así que los auriculares reciben la mitad de paquetes.
- Los límites del dispositivo y el tamaño del paquete multimedia se siguen aplicando. El registro muestra la tasa de bits en uso. Para LHDC V5, también muestra las tramas por paquete.
- Al fijar una tasa de bits, se desactiva el ABR de LHDC V5.
- Algunos auriculares se quedan en silencio con tasas de bits que Android nunca usa.

Todos estos ajustes están desactivados de forma predeterminada y se aplican al iniciarse la siguiente transmisión. Mientras alguno está activado, un aviso lo indica. **Desactivar todo** los restablece.

### Fabricantes {#developer-vendors}

En la pestaña **Transmisión**, **Fabricantes** define si BlueCaster usa los protocolos propios de los auriculares: Huawei para LDAC y baja latencia, OPPO para Hi-Res, vivo para LE Audio, y AirPods y muchos otros auriculares para la batería, el control de ruido, el ecualizador y la conexión multipunto (consulte [Códecs](usage#codecs)).

- Cada fabricante tiene **Protocolo del fabricante**:
  - **Automático** (el valor predeterminado): auriculares que indican ese fabricante, sea cual sea su nombre
  - **Siempre**: cualquier dispositivo
  - **Nunca**
- OPPO tiene además **Pedir Hi-Res en cada conexión (se reconecta cada vez)**.
- vivo tiene además **Comprobar LE Audio en cada conexión**.
- Sony: al elegir LDAC, BlueCaster activa el modo de calidad de sonido de los auriculares. Todavía no se ha probado con auriculares reales, así que solo funciona en el modo de desarrollador.
- Nothing (y CMF): al elegir LDAC o LHDC V5, BlueCaster selecciona ese códec en el ajuste de alta resolución de los auriculares. Todavía no se ha probado con auriculares reales, así que solo funciona en el modo de desarrollador.
- Soundcore: al elegir LDAC, BlueCaster activa el ajuste LDAC de los auriculares. Todavía no se ha probado con auriculares reales, así que solo funciona en el modo de desarrollador.
- EarFun: al elegir LDAC o un códec aptX, BlueCaster adapta el ajuste de códec de los auriculares. Si los auriculares no indican EarFun como fabricante, elija **Siempre**. Todavía no se ha probado con auriculares reales, así que solo funciona en el modo de desarrollador.
- Technics, Edifier, Audio-Technica, UGREEN y Cambridge Audio: al elegir LDAC, BlueCaster activa el ajuste LDAC de los auriculares. De Audio-Technica, solo algunos modelos lo admiten. Todavía no se ha probado con auriculares reales, así que solo funciona en el modo de desarrollador.
- Receptores FiiO (serie BTR): al elegir LDAC, aptX, aptX HD o AAC, si el receptor no ofrece ese códec, BlueCaster lo activa en el receptor. FiiO Control desactiva todos los códecs que no estén marcados. BlueCaster nunca desactiva un códec. Si el códec sigue sin aparecer, BlueCaster restaura la lista de códecs anterior. Solo se modifican los modelos que BlueCaster conoce. Todavía no se ha probado con receptores reales, así que solo funciona en el modo de desarrollador.
- SoundPEATS, QCY y Moondrop: al elegir LDAC, BlueCaster activa el ajuste LDAC de los auriculares. BlueCaster no puede reconocer estos auriculares por su fabricante, así que **Automático** nunca lo aplica. En su lugar, elija **Siempre** para ese fabricante. Así, BlueCaster solo modifica los auriculares que responden como los de ese fabricante y no toca los demás dispositivos. En los auriculares SoundPEATS no se cambia nada mientras la conexión multipunto está activada. Para QCY, LE Audio o los audífonos deben estar activados, porque BlueCaster encuentra los auriculares QCY mediante Bluetooth LE. Todavía no se ha probado con auriculares reales, así que solo funciona en el modo de desarrollador.
- SoundPEATS, EarFun, UGREEN, 1MORE y Moondrop: con **Automático**, BlueCaster puede reconocer estos auriculares por su forma de responder para el control de ruido. Si el control de ruido no aparece, elija **Siempre** para el fabricante y vuelva a conectar los auriculares.
- Technics: para el control de ruido, el nivel de batería y el ecualizador, elija **Siempre**. Los auriculares Technics informan del fabricante de su chip en lugar de Technics, por lo que **Automático** no los reconoce. BlueCaster solo controla los modelos EAH-AZ80 y EAH-AZ100.
- Si elige **Siempre** para varios fabricantes, BlueCaster los prueba uno tras otro para el control de ruido, empezando por el fabricante que indican los propios auriculares.
- Los cambios se aplican al iniciarse la siguiente transmisión. Mientras haya algún ajuste cambiado, un aviso lo indica, y **Desactivar todo** los restablece.
- Estos ajustes no se usan mientras el modo de desarrollador está desactivado.

### Adaptador {#developer-adapters}

- **Modo combinado para evitar canales Wi-Fi** (consulte [Combinado](#afh-blend)).
- **Cargar el firmware desde el controlador del adaptador en chips Realtek que no sean RTL8761B**.
- **Mostrar dispositivos que no sean adaptadores Bluetooth**: para un adaptador que no aparece en la lista de **Adaptador**.
- **MediaTek LE Audio**: experimentos para adaptadores MediaTek.

### Registro {#developer-logging}

- Cuánto tiempo se conservan los archivos de registro (7 días de forma predeterminada).
- El límite de tamaño diario (100 MB de forma predeterminada).
- Un registro detallado permanente: sin el límite de 24 horas o 1 hora, y activo desde que se inicia el núcleo.
- La línea de estado de la transmisión, cada 10 segundos.
- **Registrar los primeros paquetes**: escribe en el registro el tamaño, la marca de tiempo y los primeros bytes de cada paquete.
- **Añadir marcador**: escribe una línea numerada en el registro para que pueda encontrar ese momento más tarde.

Al desactivar el modo de desarrollador se restablecen los valores predeterminados.

### Prueba con receptor par {#developer-receiver}

Para usar esta herramienta, active **Prueba con receptor par** en **Herramientas > Elegir herramientas**. La herramienta transmite al receptor de medición de otro PC y compara lo que se envió con lo que llegó (consulte [Prueba con receptor par](#receiver)).

### Chip {#developer-chip}

- Para usar esta herramienta, active **Herramientas del chip y adaptadores no compatibles** en **Herramientas > Elegir herramientas**.
- Ejecuta un script de chip en un adaptador con WinUSB: solicitudes al chip, escritas o cargadas desde un archivo.
- La herramienta es para quien quiera añadir compatibilidad con un chip (consulte [Añadir compatibilidad con chips](chip-support#chip-scripts)).
- Las líneas que pueden cambiar el chip solo se ejecutan después de hacer clic en **Permitir ejecutarlas**.
- Para ello, Bluetooth se detiene y se vuelve a iniciar la próxima vez que se necesite.

Con el mismo interruptor activado, **Adaptador** ofrece también:

- **Leer datos del chip**, en un adaptador con WinUSB: guarda en `logs\probe\` las respuestas del chip a unos comandos de lectura, para quien quiera añadirle compatibilidad. Para ello, Bluetooth se detiene y se vuelve a iniciar la próxima vez que se necesite. Después, **Informar en GitHub** abre una incidencia con esos datos ya rellenados.
- WinUSB para un adaptador que BlueCaster no puede usar (consulte [Adaptadores que BlueCaster no puede usar](usage#unsupported-adapters)).

### Depuración {#developer-debug}

Experimentos, todos desactivados de forma predeterminada.

- **Mostrar servicios** (consulte [Servicios y claves de emparejamiento](#shared-pairing)).

En **Claves de emparejamiento y Windows**:

- **Mostrar claves de emparejamiento** (consulte [Claves de emparejamiento](#pairing-keys)).
- **Copiar también las claves LE a Windows al restaurar el controlador original**: al hacer clic en **Restaurar el controlador original**, escribe en Windows las claves LE de BlueCaster (Long Term Key, EDIV, Rand, tamaño de clave, Identity Resolving Key).
  - Solo para los dispositivos de los que Windows ya guarda claves LE en ese adaptador.
  - Las claves antiguas de Windows se guardan en `pairing\replaced_windows_keys.json`, que solo puede leer su usuario de Windows.
- **Comparar con Windows** (requiere permiso de administrador): cuenta, para un adaptador, los dispositivos cuyas claves de enlace y claves LE coinciden en BlueCaster y Windows, son distintas o solo existen en uno de los dos.
  - El resultado solo muestra y registra números, nunca una dirección ni una clave, así que se puede compartir sin riesgo.
  - El resultado también enumera los nombres, tipos y tamaños de los valores que Windows guarda para el adaptador y sus dispositivos LE, nunca su contenido.

## Opciones de códec {#developer-codec-options}

### Estructura de las tramas de SBC {#sbc-frame-setup}

**Estructura de las tramas**, en los ajustes de SBC y SBC XQ, necesita el modo de desarrollador.

- Define los bloques, las subbandas, la asignación de bits y, para SBC, el modo de canal.
- Automático mantiene 16 bloques, 8 subbandas, Loudness y Joint stereo.
- Si el dispositivo no acepta un valor, BlueCaster usa Automático para ese valor al conectar.
- En un dispositivo Sony que probó un usuario, 12 bloques distorsionan el sonido y pueden provocar una desconexión. La salida del codificador se decodifica correctamente, y los demás números de bloques suenan bien.
- Sus elecciones quedan guardadas, pero no se usan mientras el modo de desarrollador está desactivado.

### aptX Adaptive: Temporizado por la fuente {#aptx-adaptive-source-timed}

El interruptor **Temporizado por la fuente** está en los ajustes de aptX Adaptive y aptX Adaptive LL. No requiere el modo de desarrollador.

- Sirve para auriculares que no suenan con aptX Adaptive, como los Bose QC Ultra Headphones.
- BlueCaster indica en cada paquete cuándo reproducirlo, según el reloj del adaptador Bluetooth.
- El adaptador debe poder informar de ese reloj. Si no puede, la transmisión no se inicia y el registro indica el motivo.

### Opus (PipeWire) {#opus-pipewire}

- La tarjeta **Opus (PipeWire)** es el códec Opus 05 de PipeWire, para receptores PipeWire. La tarjeta solo aparece con **Desarrollador > Transmisión > Ajustes de códec > Códec Opus (PipeWire)** activado.
- BlueCaster solo usa Opus 05 si lo elige, esté donde esté su tarjeta. Con ese interruptor desactivado, Opus 05 no se usa aunque esté elegido.

#### Detalles de Opus 05 {#opus-05}

Opus 05 es el códec de fabricante Opus A2DP propio de PipeWire (ID de fabricante 0x000005F1, códec 0x1005; `opus_05` de PipeWire). Solo PipeWire lo implementa, así que el receptor tiene que ser un PC con PipeWire como receptor A2DP.

- BlueCaster solo envía música estéreo (sin 5.1 / 7.1 ni canal de retorno).
- 48 kHz, tramas de 10 ms (20 ms si el receptor solo admite esas).
- El mismo codificador libopus y las mismas tasas de bits que Opus, limitadas al máximo del receptor.
- La selección automática nunca lo elige. Elíjalo en **Códecs** (con el interruptor activado) o con `-c opus05`.
- Opus 05 supera la prueba de extremo a extremo con un receptor virtual que ofrece las capacidades de PipeWire, pero no se ha probado con un receptor PipeWire real.

| Ubuntu | PipeWire | Decodifica |
|:--|:--|:--|
| 24.04 LTS | 1.0.5 | Solo Opus 05 |
| 25.10 | 1.4.7 | Opus 05 y el Opus de Android |
| 26.04 LTS | 1.6.2 | Opus 05 y el Opus de Android |

Como receptor A2DP, PipeWire decodifica Opus 05 desde la 0.3.57 y el Opus de Android (`opus_g`) desde la 1.2.0. Ninguno de los dos códecs se ha probado aún con BlueCaster.

### SSC {#ssc}

- La tarjeta **SSC** es el códec de Samsung para los Galaxy Buds. SSC significa Samsung Scalable Codec; Samsung llama Samsung Seamless Codec a los modos de 24 bits.
- BlueCaster solo usa SSC si lo elige, esté donde esté su tarjeta.
- SSC funciona con los Galaxy Buds 2 (consulte [Hardware verificado](hardware#headphones)). Los demás modelos de Galaxy Buds aún no se han probado.

| Frecuencia de muestreo | Profundidad de bits | Tasa de bits | Con ABR |
|:--|:--|:--|:--|
| 44,1 kHz | 16 bits | 192 kbps | baja a 128 y luego a 88 kbps |
| 48 kHz | 16 o 24 bits | 192 kbps | baja a 128 y luego a 88 kbps |
| 96 kHz | 24 bits | 584 kbps | baja a 291 y luego a 152 kbps |

- En **Automático**, SSC funciona a 48 kHz, y a 24 bits si los auriculares anuncian ese modo.
- A 44,1 y 48 kHz, SSC funciona a 128 kbps si los auriculares no anuncian 192 kbps.
- **ABR** baja la tasa de bits cuando el enlace está congestionado y la vuelve a subir cuando el enlace se recupera. Los teléfonos Galaxy hacen lo mismo.
- En la línea de comandos, use `-c ssc`. Añada `--rate 96000` para 96 kHz.
- 192 kbps es la tasa de bits más alta a 44,1 y 48 kHz. Solo el modo de 96 kHz la supera, y solo con auriculares que anuncian ese modo.
- Los Galaxy Buds 2 anuncian 44,1 y 48 kHz a 16 bits y 48 kHz a 24 bits, pero ningún modo de 96 kHz. Por eso, con estos auriculares SSC funciona a 48 kHz, 24 bits y 192 kbps.
- BlueCaster no está afiliado a Samsung, y Samsung no ha certificado la compatibilidad de BlueCaster con SSC.

### OPPO Hi-Res {#oppo-hi-res-again}

**Volver a pedir Hi-Res**, en los ajustes de LHDC V5, olvida lo que anunció el dispositivo y que BlueCaster ya se lo pidió. La siguiente conexión vuelve a pedirlo (consulte [OPPO Hi-Res](usage#oppo-hi-res)).

## Opciones de los dispositivos de audio {#developer-audio-options}

### Crossfeed {#crossfeed}

Con **Desarrollador > Funciones > Crossfeed** activado, cada dispositivo de **Dispositivos de audio** tiene el ajuste **Crossfeed** debajo de **Ecualizador**. Con esto, los auriculares suenan más como altavoces: por debajo de la frecuencia del ajuste preestablecido, cada oído oye también un poco del otro canal.

- Los ajustes preestablecidos son los de bs2b: **Predeterminado** (700 Hz, 4,5 dB), **Chu Moy** (700 Hz, 6 dB) y **Jan Meier** (650 Hz, 9,5 dB).
- **Muy fuerte** (1000 Hz, 2 dB) y **Fuerte** (700 Hz, 3 dB) mezclan más del otro canal que cualquier ajuste preestablecido de bs2b.
- El panel desplegable tiene un interruptor **Crossfeed** para el dispositivo en uso. Al desactivarlo, se conserva el ajuste preestablecido.
- Crossfeed solo funciona en transmisiones estéreo. Los cambios se aplican al instante, incluso durante la reproducción.

### Dispositivos predeterminados de Windows {#developer-default-devices}

En **Dispositivos de audio**, el modo de desarrollador muestra dos interruptores que, sin el modo de desarrollador, están siempre activados:

- **Usar como salida predeterminada de Windows mientras hay conexión**, con un dispositivo virtual o un dispositivo de sonido (consulte [Salida predeterminada de Windows mientras hay conexión](usage#default-output-while-connected)). Windows no tiene una API pública para cambiar el dispositivo predeterminado. BlueCaster usa la interfaz no documentada IPolicyConfig, igual que otras herramientas para cambiar de dispositivo de audio (Windows 10 y 11).
- **Usar como entrada predeterminada de Windows mientras hay conexión**, en **Origen de entrada**: convierte el lado de grabación del cable (*CABLE Output*) en el micrófono predeterminado de Windows mientras el dispositivo está conectado.

El modo **Activado** del micrófono mantiene el micrófono abierto. Así, una aplicación que graba un dispositivo de salida (por ejemplo, la captura de salida de audio de OBS) puede tomar el micrófono de ahí. **Auto** no puede saber quién escucha una tarjeta de sonido. Sin el modo de desarrollador, un dispositivo en **Activado** funciona como en **Auto**.

### Todos los dispositivos de audio en las listas de fuentes {#every-audio-device}

Con **Desarrollador > Funciones > Mostrar todos los dispositivos de audio en las listas de fuentes** activado, las listas **Origen de salida** y **Origen de entrada** ofrecen todos los dispositivos:

- Las salidas sin lado de grabación (altavoces, etc.) aparecen en **Monitorización**, ya que solo reproducen el micrófono.
- El cable de 16 canales de VB-CABLE aparece como *CABLE Output · CABLE In 16ch*: primero el lado de grabación que comparte y después su propio nombre.
- El cable del origen de salida aparece atenuado, con *(en uso como origen de salida)* tras su nombre.

### Mezclador de volumen y silencio de la salida {#volume-mixer}

Con **Desarrollador > Funciones > Usar el mezclador de volumen** activado, BlueCaster puede silenciar la salida del PC y ajustar el volumen de cada aplicación.

- **Silenciar la salida predeterminada de Windows mientras hay conexión** (en la pantalla **Mezclador de volumen**; desactivado de forma predeterminada) silencia ese dispositivo durante la transmisión y le quita el silencio al terminar.
  - El silencio se aplica con todos los orígenes de captura salvo el tono de prueba.
  - El silencio no afecta a lo que captura BlueCaster.
- La tecla de silencio de Windows silencia entonces los auriculares: BlueCaster envía silencio. Vuelva a pulsar la tecla para reanudar. El dispositivo sigue silenciado.
- Las teclas de volumen, que en Windows también quitan el silencio, mantienen el dispositivo silenciado y los auriculares sonando.
- Con un dispositivo LE Audio, la tecla de silencio solo mantiene silenciado el dispositivo.
- Un dispositivo que silenció usted sigue silenciado.
- Con el modo de desarrollador desactivado, nunca se silencia, diga lo que diga este ajuste.
- La pantalla **Mezclador de volumen** y el panel desplegable ajustan el volumen de cada aplicación, con o sin el silencio. Siguen funcionando con la salida silenciada, cuando el mezclador de Windows puede cortar el sonido.
- Si la salida predeterminada de Windows es un dispositivo virtual, silenciarla también puede dejar sin sonido la transmisión. En ese caso, desactive el silencio.

{: .warning }
Si BlueCaster se cierra de forma inesperada, el dispositivo queda silenciado. Quite el silencio en Windows.

## Tamaño máximo del paquete multimedia (por dispositivo) {#max-packet}

**Tamaño máx. de paquete multimedia** fija el límite de datos de audio de cada paquete Bluetooth, de 679 a 1679 bytes. Los dispositivos de audio que necesitan otro valor pueden tener cada uno el suyo.

- Se ajusta en **Desarrollador > Transmisión > Ajustes de códec**, con un campo por dispositivo guardado, o con `--max-packet <bytes>` en el modo CLI.
- El límite propio del dispositivo de audio (MTU) también se aplica siempre, y BlueCaster usa el menor de los dos.
- Los cambios se aplican a partir de la siguiente conexión.
- El valor queda guardado, pero no se usa mientras el modo de desarrollador está desactivado. En ese caso se aplica el valor predeterminado.

**Se recomienda 1005 (predeterminado).**

- 1005 cabe en un paquete de banda base Bluetooth (3-DH5).
- Los valores mayores solo ahorran un 1-2 % de sobrecarga, y cada paquete perdido se lleva entonces más audio.
- 679 cabe en un paquete 2-DH5 y es el mínimo que acepta LDAC.

## Límite de la cola de envío {#send-queue-limit}

**Desarrollador > Transmisión > Ajustes de códec > Límite de la cola de envío** define cuánto tiempo puede esperar un paquete multimedia en la cola de envío antes de descartarse: de 50 a 2000 ms (vacío = 100 ms).

- El límite no añade retardo por sí mismo, y con un buen enlace ningún paquete se acerca a él. Tampoco reduce el retardo con un buen enlace (consulte [Latencia](usage#latency)).
- El límite solo importa cuando la radio se detiene. Entonces, un límite más corto cambia un corte en el sonido por menos retardo después.

## Audio obsoleto y reinicios del flujo {#stale-audio}

- El adaptador descarta un paquete multimedia que no pudo entregar en 100 ms. Solo se descarta el audio: los mensajes de control, AVRCP y las llamadas siempre llegan. Un adaptador sin esta función conserva todos los paquetes.
- La variable de entorno `BLUECASTER_MEDIA_FLUSH_MS` define otro límite, de hasta 1279 ms. `0` desactiva el descarte, y el límite de la cola de envío vuelve a 350 ms (100 ms con baja latencia de LHDC V5).
- Si se pierde el 40% o más del audio en 10 s, el flujo se reinicia automáticamente en cuanto el enlace lleva 5 s sin pérdidas. Esto ocurre como máximo una vez cada 30 s. `BLUECASTER_RESYNC_LOSS_PCT` define otro umbral, y `0` desactiva el reinicio.
- **Paquetes descartados** en **Diagnóstico > Calidad del enlace** incluye los paquetes que descartó el adaptador.

## Verificar el flujo multimedia (bluecaster_decode) {#verify-stream}

La mayoría de los auriculares no pueden mostrar qué códec está en uso. Una captura HCI le permite comprobar lo que BlueCaster envió realmente.

### Grabar una captura {#hci-capture}

- **Diagnóstico > Iniciar captura HCI** / **Detener captura HCI** graba un registro de paquetes HCI: `hci_<date>_<time>.pklg`, en la raíz de la carpeta de configuración.
- El registro contiene la negociación del códec y todos los paquetes multimedia enviados.
- En el modo CLI, `--hci-capture <file.pklg>` graba toda la ejecución.
- De forma predeterminada, la captura está enmascarada. No contiene audio, direcciones Bluetooth, nombres de dispositivos, claves de emparejamiento ni entradas de teclado y ratón. Se conservan el tamaño de los paquetes y los tiempos.
- **Guardar paquete de diagnóstico** incluye las capturas enmascaradas.
- Para conservar el audio para `bluecaster_decode`, active **Desarrollador > Registro > Conservar el audio en las capturas HCI** antes de iniciar la captura. En el modo CLI, añada `--hci-capture-keep audio`.
- **Conservar direcciones, claves y entradas en las capturas HCI** conserva también los nombres de dispositivos. Una captura grabada con cualquiera de los dos interruptores activado no se incluye en el paquete de diagnóstico.
- Puede iniciar una captura antes de conectar o durante la transmisión.
- Si la inicia durante una conexión, BlueCaster escribe primero los paquetes de establecimiento de la conexión que tiene guardados (establecimiento del canal L2CAP y señalización AVDTP, incluida la negociación del códec). Así, el archivo se puede analizar igualmente.
- Diagnóstico muestra la ruta del archivo mientras graba y después de detener la captura.

{: .warning }
Con LDAC a 990 kbps, una captura crece unos 0,5 GB por hora. Capture solo el tiempo que necesite.

### Comprobar una captura {#check-capture}

Abra la captura en Wireshark o compruébela con la herramienta para desarrolladores `bluecaster_decode` (se compila desde el código fuente; consulte [Compilación](building)):

```
bluecaster_decode "%APPDATA%\BlueCaster\hci_20260925_120000.pklg" -o C:\temp\check
```

La herramienta sigue la señalización AVDTP (SET_CONFIGURATION / RECONFIGURE y si los auriculares la aceptaron). Extrae los paquetes multimedia que envió BlueCaster y los compara con la configuración negociada:

| Códec | Qué se comprueba | Salida |
|:------|:-----------------|:-------|
| SBC, SBC XQ, FastStream, AAC, aptX, aptX HD, aptX LL, Opus, Opus 05, SSC | Decodificación completa con los decodificadores de referencia; parámetros de trama frente a la configuración; número de tramas en el encabezado de la carga útil multimedia | `<prefix>.<n>.<codec>.wav` para escuchar |
| LDAC | Solo los encabezados de trama (palabra de sincronización, frecuencia de muestreo, modo de canal, longitud de trama), número de tramas, tasa de bits. No existe ningún decodificador LDAC de código abierto | Solo informe |
| LHDC V5 | Solo los encabezados de trama (número de tramas en el encabezado de la carga útil multimedia, números de secuencia), tasa de bits. No existe ningún decodificador de código abierto | Solo informe |
| aptX Adaptive | Solo su propio encabezado RTP (marca de tiempo por número de muestras, modo de latencia) y el encabezado de paquete del códec. No existe ningún decodificador de código abierto | Solo informe |

- `bluecaster_decode --le-audio` hace lo mismo con una captura de LE Audio (LC3 sobre CIS).
- Para cada flujo, la herramienta también informa de los saltos en la secuencia RTP, de la velocidad a la que avanza la marca de tiempo RTP, de la tasa de bits y de cuántos paquetes ACL indicó el controlador Bluetooth como completados.
- La última línea es `RESULT: OK` o `RESULT: PROBLEMS FOUND` (código de salida 0 o 1).

{: .note }
Esto muestra lo que envió BlueCaster y que es válido para el códec negociado. Como un receptor solo puede decodificar el códec negociado, si los auriculares suenan bien y el informe no tiene errores, es una prueba sólida de que el códec se está usando de verdad.

## Pestaña Radio y modo Combinado {#radio-and-blend}

### La pestaña Radio {#radio-tab}

**Diagnóstico > Radio** dibuja el mapa de canales que el adaptador indica para el enlace (Read AFH Channel Map). Así puede ver dónde encuentra interferencias el enlace, incluso en un PC sin Wi-Fi.

- Los canales en rojo son los que el AFH del propio adaptador ha dejado fuera.
- Cuando la mayor parte de un canal Wi-Fi está en rojo, la pestaña indica ese canal.
- Los canales que BlueCaster pidió al adaptador que evitara (con Automático o Manual; consulte [Evitar canales Wi-Fi](usage#avoid-wifi)) aparecen con un contorno.

En el modo de desarrollador, **Escanear** pide a Windows un nuevo escaneo Wi-Fi y dibuja cada red de 2,4 GHz sobre la banda, más alta cuanto más fuerte es.

- En Windows 11 24H2 y versiones posteriores, la lista cuenta como datos de ubicación. Windows puede pedir acceso a la ubicación y, si **Permitir que las aplicaciones de escritorio accedan a la ubicación** está desactivado, Windows no devuelve ninguna lista.
- El escaneo no cambia AFH: Automático sigue evitando solo el canal del propio PC (el motivo se explica en [Evitar canales Wi-Fi](usage#avoid-wifi)).

En el modo de desarrollador, la tarjeta del dispositivo también muestra **Fabricante indicado**: el fabricante que indican los auriculares. Suele ser el fabricante de su chip Bluetooth y no la marca. El registro lo anota en cada conexión. Si nos lo comunica, BlueCaster podrá reconocer más auriculares.

### Combinado {#afh-blend}

Con **Desarrollador > Adaptador > Modo combinado para evitar canales Wi-Fi** activado, **Evitar canales Wi-Fi** ofrece además **Combinado**, con **Suave**, **Medio** o **Estricto**. Combinado evita lo mismo que Automático y, además, los canales Bluetooth en los que dos señales indican interferencias:

- Las redes Wi-Fi que se detectan a menos de 11 MHz. Cuentan a partir de -90 dBm, y por completo a -50 dBm.
- La frecuencia con la que el propio adaptador ha dejado fuera el canal en sus mapas de canales recientes.

| Ajuste | Canales que siempre quedan en uso (de 79) |
|:-------|:------------------------------------------|
| **Suave** | 56 |
| **Medio** | 48 |
| **Estricto** | 40 |

- Cuanto más estricto es el ajuste, antes se evita un canal y menos canales quedan siempre en uso.
- Con Suave o Medio, una red fuerte no basta por sí sola si el adaptador sigue usando el canal sin problemas.
- Mientras Combinado está activo, BlueCaster busca redes Wi-Fi cada 2 minutos. La búsqueda requiere acceso a la ubicación, igual que **Escanear**. Sin ese acceso, decide solo el mapa del adaptador.
- Con ese interruptor o el modo de desarrollador desactivados, Combinado funciona como Automático.
- En `settings.json` y con `--afh`, los valores son `blend-mild`, `blend-medium` y `blend-strong`.

{: .warning }
Combinado aún no se ha medido con adaptadores reales y puede empeorar el enlace respecto a Automático. Compárelo con la [prueba con receptor par](#receiver) antes de quedarse con él.

## Prueba con receptor par (tools/linux_sink) {#receiver}

La vista de calidad del enlace muestra lo que envía BlueCaster. Para ver lo que llega realmente, ejecute `tools/linux_sink/bluecaster_sink.py` en un segundo PC con Linux.

- El receptor controla directamente el adaptador Bluetooth normal de ese PC (sirve el integrado; usa Bumble sobre el canal de usuario HCI).
- Funciona como receptor A2DP para todos los códecs, LDAC incluido.
- Mide cada paquete multimedia que llega y ofrece las estadísticas por la red.

### Desde la línea de comandos {#receiver-cli}

1. Copie la carpeta `tools/linux_sink` al PC con Linux. Basta con esa carpeta.
2. En el PC con Linux, ejecute:

   ```bash
   sh setup.sh      # una vez: bibliotecas de decodificación, entorno de Python (Ubuntu / Debian, Python 3.11+)
   sudo sh run.sh   # iniciar el receptor (root: toma el control del adaptador Bluetooth)
   ```

3. En el PC con Windows, cierre BlueCaster (bandeja > **Salir**) y ejecute:

   ```bash
   bluecaster-core.exe --cli --remote-sink auto -c ldac --test-tone
   ```

- `--remote-sink auto` busca el receptor en la red local y transmite a su adaptador Bluetooth, salvo que `-d` indique otro dispositivo.
- `--remote-sink <host[:port]>` indica el receptor en lugar de buscarlo.
- Sin `--test-tone`, la prueba envía el audio del sistema.
- Las estadísticas del receptor se muestran cada 5 segundos y al final:
  - tasa de bits
  - paquetes perdidos y tardíos (números de secuencia RTP)
  - jitter y huecos
  - cortes y saltos de un búfer de reproducción simulado
  - errores de flujo / decodificación
  - el RSSI en el receptor, respecto a su rango de recepción óptimo: 0 = bien, negativo = demasiado débil

### Desde la ventana {#receiver-window}

No hace falta cerrar nada antes: la ventana usa el BlueCaster que ya está en ejecución.

1. Abra **Herramientas > Elegir herramientas** y active **Prueba con receptor par**. Después, abra **Herramientas > Prueba con receptor par**.
2. Deje **Receptor** vacío para buscar el receptor en la red local, o escriba su dirección. **Conectar** se conecta a sus estadísticas.
3. Elija el códec, sus ajustes y la fuente (**Tono de prueba** o **Audio del sistema**). Si hace falta, ajuste la MTU de L2CAP y el búfer de reproducción que ofrece el receptor.
4. Haga clic en **Iniciar**. La prueba comprueba cada paso y muestra lo que envió este PC junto a lo que contó el receptor.

### Interpretar los resultados {#receiver-results}

- Ambos lados cuentan los paquetes de un flujo desde su primer paquete, así que se pueden comparar los paquetes enviados y los recibidos: los recuentos deberían coincidir.
- Bluetooth retransmite dentro de los controladores los paquetes de radio perdidos. El adaptador descarta el audio que no pudo entregar en 100 ms (consulte [Audio obsoleto y reinicios del flujo](#stale-audio)).
- Por eso, un enlace de radio deficiente se manifiesta como huecos, jitter y cortes en el receptor, y como paquetes descartados en el lado emisor.
- Ninguno de los dos lados ve con qué frecuencia retransmiten los controladores.
- Los contactos fallidos del adaptador solo cuentan los paquetes que abandonó. Normalmente se quedan en 0, porque BlueCaster no abandona paquetes.

Notas:

- Mientras la herramienta se ejecuta, la pila Bluetooth de ese PC no puede usar el adaptador del receptor.
- La búsqueda usa una difusión UDP en el puerto 51201, así que ambos PC deben estar en el mismo segmento de red. Si no, escriba la dirección.
- Consulte `tools/linux_sink/README.md` para ver todas las opciones y el protocolo de estadísticas.

## Servicios y claves de emparejamiento {#shared-pairing}

Con **Desarrollador > Depuración > Mostrar servicios** activado, un dispositivo guardado tiene una etiqueta **Servicios** en **Dispositivos de audio**.

- En una entrada LE Audio, la etiqueta muestra los servicios GATT que tenía el dispositivo en su última conexión, sin claves.
- En un dispositivo clásico, la etiqueta abre las claves de emparejamiento (con **Mostrar claves de emparejamiento** activado) y la lista de servicios.

### Claves de emparejamiento {#pairing-keys}

Con **Desarrollador > Depuración > Mostrar claves de emparejamiento** activado, la sección **Claves de emparejamiento** aparece primero, plegada hasta que haga clic en ella. Es una tabla de **Nombre** / **Valor** como la de los servicios:

| Nombre | Valor |
|:-------|:------|
| **Link Key** | La clave de enlace que BlueCaster guarda para el dispositivo, y su tipo |
| **Long Term Key (LTK)** | La clave LE del dispositivo, con su tamaño (p. ej. *Tamaño de clave 16*) |
| **Identity Resolving Key (IRK)** | La otra clave LE del dispositivo |

De dónde vienen las claves LE:

- Las claves LE se obtienen a partir de la clave de enlace. BlueCaster se las pide al dispositivo justo después de emparejarlo, o en la siguiente conexión si se emparejó antes (una vez por dispositivo cada vez que se inicia Bluetooth).
- Ambos lados derivan la Long Term Key de la clave de enlace (derivación de claves entre transportes), y el dispositivo envía su Identity Resolving Key.
- Solo los dispositivos compatibles proporcionan las claves LE, y solo en una conexión que dirige BlueCaster (normalmente una que abrió él). No hace falta que LE Audio esté activado.
- Una clave que BlueCaster no tiene aparece como **No disponible**, nunca con un valor inventado.
- Si faltan las claves LE, una línea debajo de las claves explica el motivo: aún no se han pedido (BlueCaster solo las pide en una conexión que abre él) o la respuesta del dispositivo (no puede proporcionarlas, las rechazó, no respondió).

Copiar claves:

- Las claves se muestran en el orden de bytes en que las envía Bluetooth (primero el byte menos significativo).
- Windows no guarda el tipo de las claves, así que una clave importada de Windows recibe el tipo 4.
- El botón de copiar junto a una clave la copia. Por ejemplo, así puede dar a otro sistema del mismo PC el mismo emparejamiento con el mismo adaptador.

{: .warning }
Cualquiera que tenga estas claves puede hacerse pasar por el dispositivo. No las comparta.

### Servicios {#services}

- Debajo de las claves (o sin ellas, con **Mostrar claves de emparejamiento** desactivado), la etiqueta muestra los servicios que ofrece el dispositivo, en una tabla de **Nombre** / **GUID**.
- **Nombre** es el nombre Bluetooth o, si no lo hay, el del propio dispositivo o, si no, el nombre conocido de un fabricante, como Qualcomm GAIA o Google Fast Pair. Si no hay ninguno, aparece **Servicio desconocido**.
- BlueCaster consulta la lista mientras el dispositivo está conectado. Si no lo está, la etiqueta muestra la lista de su última conexión.

## Codificador aptX Adaptive {#aptx-adaptive-encoder}

- El codificador es el codificador aptX Adaptive escrito íntegramente en Rust de [AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) (MIT).
- El proyecto original lo describe como una reimplementación en sala limpia cuyas tablas numéricas se reconstruyeron a partir de binarios de Qualcomm distribuidos y obtenidos legalmente, y de capturas por aire. No incluye código, SDK ni binarios de Qualcomm (consulte [Licencias](licenses)).
- aptX Adaptive supera las pruebas unitarias, el conjunto de pruebas bit a bit del proyecto original y la prueba de extremo a extremo con el receptor Bluetooth virtual (`tools/emu`).
- La prueba de extremo a extremo comprueba el encabezado RTP, el tamaño de los paquetes y los tipos de trama. El audio no se decodifica, porque no existe ningún decodificador abierto.
- Según el proyecto original, funciona en Linux / PipeWire con Bose QuietComfort Ultra (1.ª generación) y B&W Px7 S2e a 48 kHz, en Alta y en Baja latencia.

## Notas sobre la implementación de los códecs {#codec-implementation}

- **aptX HD y aptX Low Latency** siguen las implementaciones de Android / PipeWire y superan las pruebas de ida y vuelta de codificación/decodificación.
- **LHDC V5**: BlueCaster usa un port en C del codificador LHDC V5 que Google añadió a Android 17 (AOSP, Apache-2.0). El port produce exactamente los mismos bits que el codificador en Rust de AOSP, y la señalización A2DP sigue `a2dp_vendor_lhdcv5` de Android. LHDC V2/V3 y el modo sin pérdida «LHDC-RAW» no tienen codificador de código abierto.
- **aptX Adaptive**: consulte [Codificador aptX Adaptive](#aptx-adaptive-encoder). Baja latencia usa 270 kbps con receptores R2. 96 kHz necesita un receptor R2 que anuncie 96 kHz. Baja latencia nunca usa 96 kHz, y Automático transmite a 48 kHz. En la línea de comandos, elija aptX Adaptive con `-c aptxad`.
- **Opus**: el códec de fabricante Opus A2DP de Android (Android 13+, ID de fabricante 0x000000E0 Google), tramas de 20 ms, libopus 1.6.1. 256 kbps estéreo, tal como lo solicita Android (Estándar 192, Móvil 128 kbps). Supera la prueba de extremo a extremo con un receptor virtual.
- **SBC XQ** usa canal dual, bitpool 43 a 48 kHz (552 kbps), y necesita un receptor cuyo SBC permita el canal dual con un bitpool de 29 o más.
- **FastStream** supera la prueba de extremo a extremo con un receptor virtual.

## Compatibilidad de plataformas {#platform-support}

| Componente | Windows 10 (x64 / ARM64) | Windows 11 (x64 / ARM64) | Linux (Ubuntu) |
|:----------|:----------------:|:----------------:|:--------------:|
| **BlueCaster** (ventana, bandeja, CLI) | ✅ (aún no probado en hardware real) | ✅ | ❌ |
| [Compilación desde el código fuente](building) (Rust, Visual Studio 2022+) | ✅ | ✅ | ❌ |
| `bluecaster_decode` (comprobador del flujo) | ✅ | ✅ | ❌ |
| Prueba de extremo a extremo `tools/emu/run_test.py` | ✅ | ✅ | ❌ |
| Adaptador virtual `tools/emu/emu_vhci.py` | ❌ | ❌ | ✅ |
| [Receptor de medición](#receiver) `tools/linux_sink` | ❌ | ❌ | ✅ |

- Las herramientas de Linux necesitan Python 3.11 o posterior (verificado en Ubuntu 26.04).
- `setup.sh` está pensado para Ubuntu / Debian. En otras distribuciones, instale los paquetes a mano.

## Detalles de los adaptadores {#adapter-details}

- **Intel AX211**: cargar el firmware desde el bootloader tarda 1,5–1,7 s. `ibt-0180-0041` es la variante 0x1B, e `ibt-1040-0041`, la variante 0x19.
- **Intel 7260 / 3160 / 7265 / 3165 / 3168**: BlueCaster aplica el parche `ibt-hw-*.bseq` correspondiente de linux-firmware `intel/` si está presente.
- **Broadcom**: BlueCaster también detecta los adaptadores que indican la clase de fabricante `FF/01/01` en lugar de la clase Bluetooth `E0/01/01` (adaptadores OEM BCM20702).
- **Actions ATS2851**: el adaptador anuncia comandos que no admite. BlueCaster los oculta.
- **Llave «Realtek Bluetooth 6.0» (0BDA:A760)**: indica la subversión LMP 0x8761.
- **Firmware de Realtek**: si linux-firmware no tiene archivo config para un chip, **Descargar firmware** guarda un `_config.bin` vacío, y el chip usa su propia configuración. BlueCaster comprueba cada archivo con su hash SHA-256 esperado.
- **LE Audio en el MediaTek MT7925** (experimental) solo reprodujo audio en algunas pruebas.

## Equipo de prueba {#test-equipment}

| Qué | Configuración | Códecs | Resultado |
|:--|:--|:--|:--|
| Receptor de medición [`tools/linux_sink`](#receiver) | TP-Link UB500 → Ubuntu 26.04 (Intel AX201) por el aire | SBC, AAC, aptX, aptX HD, aptX LL, LDAC | ✅ Recibido sin pérdidas |
| Enlace virtual `tools/emu` (Bumble) | Sin radio | Todos los códecs, y LE Audio | ✅ Supera la prueba de extremo a extremo |

## Todas las opciones {#all-options}

Todas las opciones de `bluecaster-core.exe --cli` (uso básico: [Modo CLI](usage#cli-mode)):

| Opción | Descripción |
|:-------|:------------|
| `-d <addr>` | Dirección Bluetooth de los auriculares / del receptor (`AA:BB:CC:DD:EE:FF`; predeterminado: el primer dispositivo de audio emparejado con Windows) |
| `--device-name <name>` | El nombre del dispositivo, con `-d`, como en un dispositivo guardado |
| `--noise-control <mode>` | Auriculares con control de ruido: cambia a este modo de control de ruido (`off`, `anc`, `transparency`, `adaptive`) en cuanto los auriculares lo admitan |
| `-l` | Mostrar los dispositivos Bluetooth emparejados con Windows y salir |
| `-u <adapter>` | El adaptador USB que se usa cuando varios tienen WinUSB: ID de instancia, ruta de dispositivo o `VID:PID` (p. ej. `0bda:8771`) |
| `-c <codec>` | `ldac`, `aptxhd`, `aptxll`, `aptx`, `aptxad`, `aac`, `sbcxq`, `sbc`, `lhdcv5`, `opus`, `opus05`, `ssc`, `faststream`, `auto` (predeterminado: `auto`) |
| `-q <mode>` | Calidad: `hq` (Alta, predeterminado); LDAC y LHDC V5 también `sq` (Media) y `mq` (Baja); LHDC V5 también `mhq` (Media-alta); aptX Adaptive también `ll` (Baja latencia). Los demás códecs funcionan como `hq` con cualquier nivel |
| `-a` | ABR (LDAC, LHDC V5 y aptX Adaptive; SBC / SBC XQ: bitpool adaptativo) |
| `--fallback` | Si los auriculares no ofrecen el códec de `-c`, pasar al mejor que ofrezcan, como hace la aplicación, en lugar de detenerse con un error |
| `-m <mode>` | Modo de captura: `loopback` (predeterminado), `virtual`, `app` |
| `--audio-device <id>` | Dispositivo de reproducción para `-m virtual` |
| `--app <exe>` | Ejecutable para `-m app` (p. ej. `spotify.exe`) |
| `--headset-mic` | Micrófono de los auriculares (consulte [Origen de entrada](usage#input-source)): reproduce el micrófono de los auriculares en `--mic-output`; mientras tanto, un dispositivo clásico suena con calidad de llamada. Con `--le-audio`, usa la configuración de LE Audio que también transporta el micrófono |
| `--mic-output <name>` | El dispositivo de salida en el que se reproduce el micrófono, indicado por parte de su nombre (p. ej. `"CABLE Input"`; predeterminado: la salida predeterminada de Windows), o un archivo `.wav` en el que escribir |
| `--voice-codec <cvsd\|msbc\|lc3_swb>` | Con `--headset-mic` y un dispositivo clásico: el mejor códec de llamada que se usará (el siguiente inferior si los auriculares no lo admiten; predeterminado: el mejor que admiten ambos lados) |
| `--mic-rate <Hz>` | Con `--headset-mic --le-audio`: la frecuencia de muestreo del micrófono (p. ej. `16000`; si los auriculares no la admiten, se usa la primera que admitan) |
| `--mic-gain <dB>` | Con `--headset-mic`: la ganancia del micrófono (de -12 a 24; predeterminado 0) |
| `--mic-noise-suppression` | Con `--headset-mic`: suprime el ruido del micrófono |
| `--rate <hz>` | Frecuencia de muestreo de captura (predeterminado: 48 kHz, u otra frecuencia que anuncie el dispositivo si no tiene 48 kHz) |
| `--bits <16\|24>` | Profundidad de bits (predeterminado: 24 si el códec la transporta) |
| `--max-packet <bytes>` | Tamaño máximo del paquete multimedia, 679-1679, predeterminado 1005 (consulte [Tamaño máximo del paquete multimedia](#max-packet)) |
| `--sbc-blocks <n>`, `--sbc-subbands <n>`, `--sbc-alloc <method>`, `--sbc-bitpool <n>` | Estructura de las tramas de SBC / SBC XQ: bloques 4/8/12/16 (predeterminado 16), subbandas 4/8 (predeterminado 8), asignación `loudness` (predeterminado) o `snr`, bitpool (predeterminado: según la calidad; por encima de 53 requiere `--unlisted-options`) |
| `--sbc-mode <mode>` | Modo de canal de SBC: `joint_stereo` (predeterminado), `stereo`, `mono` (el canal dual es `-c sbcxq`) |
| `--afh <auto\|off\|6,11>` | Clasificación de canales AFH del host (consulte [Calidad del enlace y AFH](usage#link-quality)) |
| `--remote-sink <host[:port]\|auto>` | Mostrar lo que recibe el receptor par; sin `-d`, transmitir a ese receptor (consulte [Prueba con receptor par](#receiver)) |
| `--scan [seconds]` | Mostrar los dispositivos cercanos y salir (predeterminado: 10 segundos) |
| `--probe` | Guardar en `logs\probe\` las respuestas del adaptador a comandos de lectura y salir, para adaptadores que BlueCaster aún no puede usar (consulte [Añadir compatibilidad con chips](chip-support)) |
| `--script <file>`, `--allow-writes` | Ejecutar un script de chip en el adaptador, guardar su informe y salir; `--allow-writes` permite ejecutar las líneas que pueden cambiar el chip (consulte [Añadir compatibilidad con chips](chip-support#chip-scripts)) |
| `-h` | Mostrar la ayuda. También muestra las opciones de LE Audio |
| `--services` | Mostrar los servicios que el dispositivo anuncia por SDP una vez iniciada la transmisión |

### Opciones de LE Audio {#le-audio-cli}

`bluecaster-core.exe --cli -h` muestra todas las opciones de LE (consulte [LE Audio](usage#le-audio)):

| Opción | Descripción |
|:-------|:------------|
| `--le-audio -d <dirección>` | Transmitir a un dispositivo LE Audio |
| `--le-device <dirección>` | Añadir otro dispositivo del grupo (el segundo auricular) |
| `--le-scan` | Mostrar los dispositivos LE Audio cercanos |
| `--le-low-latency` / `--le-preset <nombre>` | Elegir la configuración |

### Opciones para desarrollo y pruebas {#cli-dev-options}

Consulte [Compilación](building#emu).

| Opción | Descripción |
|:-------|:------------|
| `--hci-tcp <host:port>` | Un controlador virtual por TCP en lugar del adaptador WinUSB |
| `--test-tone` | 1 kHz a la izquierda / 1,5 kHz a la derecha en lugar del audio capturado |
| `--duration <s>` | Detenerse tras ese número de segundos |
| `--sessions <n>` | Transmitir n veces seguidas, como Desconectar / Conectar en la aplicación |
| `--restart` | Con `--sessions`: reiniciar Bluetooth entre sesiones |
| `--listen-idle` | Antes de la primera sesión, iniciar Bluetooth y esperar a que los auriculares se conecten por sí solos al PC |
| `--restart-on-link` | Reiniciar la sesión en cuanto su enlace está activo, como ocurre al cambiar un ajuste durante la conexión |
| `--wait-off` | Apagar los auriculares no termina la ejecución |
| `--eq <Hz>:<dB>[:<Q>[:<type>]],...` | El ecualizador activado con estos puntos; tipo `peak`, `lowshelf`, `highshelf`, `highpass` o `lowpass` |
| `--hci-capture <file.pklg>` | Captura HCI de toda la ejecución |
| `--hci-capture-keep <what>` | Lo que conserva la captura: `audio`, `private` (direcciones, nombres, claves, entradas) o `all` |

### Ejecutar sin --cli {#without-cli}

- Sin `--cli`, `bluecaster-core.exe` se ejecuta como programa residente y también inicia la ventana.
- `--background` inicia solo el icono de la bandeja. **Iniciar con Windows** lo usa cuando **Iniciar en la bandeja** está activado.
- `bluecaster-core.exe --quit` pide a un BlueCaster en ejecución que detenga la transmisión y se cierre. Lo usa el instalador.
- `bluecaster-core.exe --resync` reinicia el flujo de un BlueCaster en ejecución, igual que **Restablecer el retraso del audio**.

## Archivos de configuración {#settings-files}

- BlueCaster guarda una entrada por dispositivo en `profiles.json`: el códec del dispositivo, los ajustes de cada códec y su orden de códecs. En ese archivo, la entrada se llama «*dispositivo* | *códec*». La ventana y el menú de la bandeja muestran solo el nombre del dispositivo.
- `settings.json` contiene los ajustes de la aplicación, por ejemplo **Evitar canales Wi-Fi** como `"afh"`.
- **Iniciar con Windows** es el valor `BlueCaster` en `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`. Sus datos son `"<folder>\bluecaster-core.exe"`, seguidos de `--background` si **Iniciar en la bandeja** está activado. Para desactivar el ajuste manualmente, elimine ese valor.
