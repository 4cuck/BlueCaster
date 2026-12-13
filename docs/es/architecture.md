---
title: Arquitectura
layout: default
parent: Inicio
nav_order: 4
---

# Arquitectura
{: .no_toc }

## Contenido
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Descripción general {#overview}

BlueCaster lleva los códecs Bluetooth de alta calidad a Windows sin un controlador de kernel.

- **Códecs**: LHDC V5, LDAC, aptX Adaptive, aptX HD, aptX Low Latency, aptX, Opus, AAC, SBC XQ y SBC, y LC3 sobre LE Audio (experimental).
- **La pila Bluetooth propia de Windows**: solo admite SBC, aptX clásico y AAC (solo en Windows 11) para A2DP. BlueCaster añade los demás.
- **Transporte**: **BTstack + WinUSB**. Todo se ejecuta en modo de usuario, así que no hace falta firmar controladores.
- **Lenguaje**: BlueCaster 2.0 está escrito en Rust.
  - Las bibliotecas en C que no se pueden sustituir (BTstack y los codificadores de los códecs) se compilan desde el código fuente y se llaman a través de pequeños crates FFI.
  - Todo lo demás es Rust, incluido el codificador SBC.

## Procesos {#processes}

BlueCaster se ejecuta como hasta tres programas:

| Programa | Se ejecuta | Función |
|:--------|:-----|:-----|
| `bluecaster-core.exe` | Mientras BlueCaster está en ejecución (lo inician la ventana, el menú Inicio o **Iniciar con Windows**) | Bluetooth, captura y codificación del audio, perfiles y configuración, el icono de la bandeja y su menú, el servidor IPC. `--cli` ejecuta el mismo núcleo desde una consola |
| `bluecaster.exe` | Solo mientras hay una ventana abierta (se cierra 3 minutos después de cerrar la última) | La ventana principal y el panel desplegable de la bandeja (Rust, GPUI). No guarda ningún estado propio |
| `bluecaster-driver.exe` | Brevemente, con derechos de administrador (UAC), para un cambio de controlador o una importación de claves | Asigna WinUSB a un adaptador, restaura el controlador anterior del adaptador o lee las claves de enlace que el Bluetooth de Windows guarda para un adaptador (`windows-keys`), y se cierra |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TB
    ui["bluecaster.exe:<br>ventana y panel desplegable<br>de la bandeja<br>(GPUI)"]
    src["Audio de Windows:<br>loopback del sistema /<br>dispositivo virtual /<br>una aplicación"]
    subgraph core["bluecaster-core.exe"]
        ctl["Menú de la bandeja /<br>servidor IPC / CLI (--cli)"] --> svc["Servicio del núcleo:<br>máquina de estados de la conexión,<br>selección de códec, perfiles,<br>reconexión"]
        svc --> cap["Captura WASAPI"]
        cap -- PCM --> enc["Canal de codificación:<br>LDAC / familia aptX / LHDC V5 /<br>Opus / AAC / SBC"]
        enc --> bt["BTstack:<br>HCI / L2CAP / AVDTP /<br>A2DP / AVRCP"]
    end
    ui <-->|"canalización con nombre<br>por usuario"| ctl
    src --> cap
    bt -->|"WinUSB (nusb)"| usb["Adaptador Bluetooth USB<br>(controlador WinUSB)"]
    usb -. Bluetooth .-> hp["Auriculares / altavoces"]
    usb -.-|SetupAPI| drv["bluecaster-driver.exe (elevado):<br>asignar / restaurar WinUSB,<br>leer las claves de enlace de Windows"]
```

- **El núcleo no es un servicio de Windows.**
  - El núcleo es un proceso normal del usuario que ha iniciado sesión, porque el loopback de WASAPI captura el audio de la sesión de ese usuario.
  - Un mutex por sesión permite una sola instancia. Si se vuelve a iniciar el núcleo, se abre la ventana.
- **La bandeja pertenece al núcleo.**
  - El menú contextual del icono de la bandeja (abrir, los 10 primeros dispositivos, desconectar, salir) se abre al instante, sin iniciar la ventana.
  - Un clic izquierdo abre el panel desplegable o la ventana principal, según la Configuración.
- **La ventana solo muestra el estado.**
  - La ventana recibe una instantánea del estado del núcleo y después cada cambio.
  - Cerrar la ventana, o que la ventana se bloquee, no detiene el audio.
  - Cerrar la ventana solo la oculta, así que volver a abrirla desde la bandeja es instantáneo.
- **La línea de comandos usa el mismo núcleo.** `bluecaster-core.exe --cli` ejecuta el núcleo sin bandeja ni IPC. La prueba con el emulador usa este modo.

## Transporte: BTstack + WinUSB {#transport-btstack--winusb}

BlueCaster prescinde por completo de la pila Bluetooth de Windows y se comunica directamente con un adaptador Bluetooth USB.

- **WinUSB**: el controlador USB genérico firmado por Microsoft.
- **BTstack**: una pila Bluetooth de código disponible (licencia no comercial). BTstack implementa HCI, L2CAP, AVDTP y A2DP en modo de usuario.

**Ventajas**:
- Sin coste de firma de controladores
- No requiere el modo de firma de prueba
- No hay que desactivar el Arranque seguro
- Todo el código se ejecuta en modo de usuario (depuración más sencilla)

**Inconvenientes**:
- Requiere un adaptador Bluetooth USB dedicado (aparte del Bluetooth integrado de Windows)
- Mientras el adaptador usa WinUSB, el Bluetooth propio de Windows no puede usarlo
- El adaptador USB encuentra los dispositivos con una búsqueda (GAP inquiry), o el usuario escribe a mano la dirección de un dispositivo

**Cómo funciona**:
1. El usuario asigna WinUSB a un adaptador Bluetooth USB, desde la aplicación (**Adaptador > Reemplazar por el controlador WinUSB**, consulte [Asignación del controlador](#driver-assignment)) o con Zadig
2. El crate `hci-transport` abre el adaptador a través de WinUSB con `nusb` y lo conecta a BTstack como su transporte HCI
3. BTstack envía comandos HCI para inicializar el controlador Bluetooth
4. En los adaptadores Realtek, Intel y Broadcom, BlueCaster carga el firmware si es necesario
5. BTstack establece una conexión ACL y abre canales L2CAP (PSM 0x0019)
6. La señalización AVDTP descubre los SEP remotos y negocia los códecs
7. El audio codificado se envía como paquetes multimedia AVDTP sobre L2CAP

```mermaid
sequenceDiagram
    participant App as BlueCaster (BTstack)
    participant Ad as Adaptador USB
    participant Sink as Auriculares
    App->>Ad: Apertura mediante WinUSB,<br>reinicio / inicialización HCI
    opt Realtek, Intel, Broadcom
        App->>Ad: Carga del firmware
    end
    App->>Sink: Conexión ACL
    Note over App,Sink: SSP Just Works en la primera conexión<br>(se guarda la clave de enlace)
    App->>Sink: Canal L2CAP, PSM 0x0019<br>(señalización AVDTP)
    App->>Sink: AVDTP DISCOVER / GET_CAPABILITIES
    Sink-->>App: Extremos de transmisión y códecs
    App->>Sink: SET_CONFIGURATION<br>(códec seleccionado), OPEN, START
    loop Durante la transmisión
        App->>Sink: Paquetes multimedia<br>AVDTP sobre L2CAP
    end
```

### Pasos de recuperación de USB {#usb-recovery-steps}

El transporte USB conserva los pasos de recuperación que necesitaron los adaptadores reales en la v1, de modo que la siguiente sesión encuentra un controlador inactivo:

- Restablece las canalizaciones de eventos y ACL al abrir el adaptador
- Reintenta una lectura de eventos fallida
- Aplica un tiempo de espera a los comandos HCI
- Envía HCI Reset al cerrar el adaptador, salvo a un controlador que sigue en su bootloader

## Estructura de crates {#crate-structure}

El código es un único workspace de Cargo (`Cargo.toml` en la raíz del repositorio) en cinco capas.

- Cada capa depende solo de las capas inferiores.
- **Bibliotecas**: `app/src/crates/`.
- **Programas**: `app/src/core`, `app/src/ui` y `app/src/driver`.
- El crate `aptx-adaptive`, incluido en el repositorio, es una dependencia por ruta de `codec` y queda fuera del workspace.
- Solo los crates `*-sys` y `win-sys` pueden contener código `unsafe`. Todos los demás crates tienen `#![forbid(unsafe_code)]`.

| Capa | Crate | Función |
|:------|:------|:-----|
| 1. FFI | `btstack-sys` | Compila BTstack con `cc` (MSVC), declaraciones FFI escritas a mano y envoltorios seguros, `btstack_config.h`. BTstack solo puede llamarse en el hilo de su bucle de ejecución, algo que garantiza el token `!Send` `Stack` |
| 1. FFI | `ldac-sys`, `openaptx-sys`, `fdkaac-sys`, `lhdcv5-sys`, `opus-sys`, `lc3-sys` | Compilan los codificadores en C y los exponen; un crate por biblioteca, para que cada licencia quede separada |
| 1. FFI | `win-sys` | API de Win32 sin biblioteca de Rust: MMCSS, el dispositivo de audio predeterminado (IPolicyConfig), la API WLAN (AFH), las notificaciones de energía, la clave Run, las teclas multimedia, la DACL de la canalización, la elevación, la asignación del controlador WinUSB (SetupAPI) y el Bluetooth propio de Windows (sus radios, dispositivos emparejados y claves de enlace) |
| 2. Componentes | `hci-transport` | HCI sobre USB («H2») con `nusb`, y H4 sobre TCP hacia un controlador virtual (`tools/emu`) |
| 2. Componentes | `aptx-adaptive` | El codificador aptX Adaptive en Rust (incluido en el repositorio desde AKS-Logic/aptx-adaptive-linux, MIT) |
| 2. Componentes | `codec` | El trait `Encoder`, el codificador SBC (port en Rust del de Bluedroid), envoltorios seguros de los codificadores en C, el análisis de Codec Information y la elección del códec |
| 2. Componentes | `audio-capture` | Captura WASAPI (crate `wasapi`): loopback del sistema, dispositivo virtual, una aplicación (loopback de proceso); listas de dispositivos y aplicaciones, tono de prueba, volumen por aplicación (Mezclador de volumen) |
| 2. Componentes | `pcm-link` | PCM entre dos procesos: un búfer circular sin bloqueos en memoria compartida y un evento de activación |
| 2. Componentes | `voice-link` | El audio del micrófono del auricular (modo de desarrollador): PCM mono reproducido en el dispositivo de salida elegido (WASAPI), la captura mezclada a mono para el sentido de subida y los códecs de voz CVSD / mSBC / LC3-SWB sobre cargas SCO |
| 2. Componentes | `le-audio` | LE Audio: la lógica sin BTstack ni Windows (números asignados, LTV, PDU de PACS / ASCS, preajustes, los modelos CSIP / VCP / MCP / CCP) |
| 3. Motor | `session-host` | Ejecuta el trabajo ligado a la sesión (listas de dispositivos, captura, reproducción) tras una sola fachada, `SessionHost`, ya sea en el proceso del núcleo o en el agente de sesión (`--session-agent`) a través de una canalización con nombre |
| 3. Motor | `bt-host` | Ejecuta BTstack en su propio hilo, controlado mediante comandos y eventos tipados: GAP, A2DP Source, AVRCP, SDP, canales RFCOMM para el paso directo (`rfcomm.*`), claves de enlace, los servicios SDP de un dispositivo, AFH, carga de firmware y cargadores de chips (`bringup`), la lectura de datos del chip y los scripts de chip, captura HCI (`.pklg`), LE Audio (`le/`) |
| 3. Motor | `pipeline` | Búferes circulares de PCM, conversión de formato, mezcla descendente, codificación, cargas útiles multimedia, ritmo de envío, ABR |
| 4. Núcleo | `bluecaster-core` (directorio `core`) | La máquina de estados, las reconexiones, suspensión / reanudación, los perfiles, la configuración y la migración desde la v1, la sincronización de volumen, el silencio de la salida, la búsqueda de actualizaciones, la descarga del firmware de Realtek, el cliente de la prueba con receptor, las estadísticas, los protocolos de fabricante (`vendor/`) |
| 4. Núcleo | `ipc` | Los tipos del protocolo compartidos por el núcleo y la ventana (serde; tipos de TypeScript generados con `ts-rs`) y el entramado de la canalización |
| 4. Núcleo | `ui-model` | La lógica de la ventana sin la ventana: el estado del núcleo tal como lo ve la ventana, las traducciones, el formato y las reglas de las pantallas; un simple `cargo test` lo cubre todo |
| 4. Núcleo | `ui-host` | El trabajo del proceso de la ventana que no es interfaz: la conexión con el núcleo, las actualizaciones desde la aplicación (firmas comprobadas con `minisign-verify`), el complemento de servicio, el control de instancia única y el registro |
| 5. Programas | `bluecaster-core-exe` (`app/src/core`) | `bluecaster-core.exe`: núcleo, bandeja (`tray-icon` sobre un bucle de eventos `tao`), servidor IPC, `--cli` |
| 5. Programas | `bluecaster-ui` (`app/src/ui`) | `bluecaster.exe`: las pantallas, los controles y el tema, creados sobre GPUI (`gpui-kit`), y la ventana del panel desplegable de la bandeja |
| 5. Programas | `bluecaster-driver` (`app/src/driver`) | `bluecaster-driver.exe`: el auxiliar elevado |

## Ruta del audio e hilos {#audio-path-and-threads}

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    out["Salida de audio del sistema<br>(loopback / dispositivo virtual / una aplicación)"]
    out --> cap["hilo capture:<br>WASAPI, controlado por eventos<br>(normalmente float32, 44.1–96 kHz)"]
    cap -->|"búfer circular<br>sin bloqueos (PCM)"| enc["hilo encode:<br>conversión, mezcla descendente, codificador,<br>carga útil multimedia + encabezado RTP, ABR"]
    enc -->|"búfer circular sin<br>bloqueos (paquetes)"| stack["hilo bt-runloop: BTstack → AVDTP → L2CAP → HCI"]
    stack --> usb["hci-transport → WinUSB → adaptador Bluetooth USB → radio"]
    usb -.-> hp["Auriculares / altavoces"]
```

| Hilo | Prioridad | Trabajo |
|:-------|:---------|:-----|
| capture | MMCSS "Audio" | Lee WASAPI; rellena con silencio los tramos sin sonido |
| encode | MMCSS "Pro Audio" | Convierte el PCM al formato de entrada del codificador, codifica bloques completos del codificador (el resto espera a la siguiente ronda) y empaqueta las tramas en cargas útiles multimedia, en rondas de unos 10 ms para que los paquetes salgan de forma regular |
| bt-runloop | -- | El bucle de ejecución de BTstack; envía un paquete en cola cada vez que L2CAP puede enviar. Cada vez que se pone un paquete en cola, la cola de envío (64 paquetes) descarta los paquetes que llevan 100 ms (350 ms si el adaptador no descarta paquetes) esperando, empezando por el más antiguo. Solo los paquetes del canal multimedia son descartables (flushable): el adaptador descarta el que no pudo entregar en 100 ms |
| USB | -- | Transferencias WinUSB: tres lecturas en curso en cada canalización IN (eventos, datos ACL), un escritor para los comandos y otro para los datos ACL (hasta 8 transferencias en curso) |
| core | Normal | Máquina de estados, IPC (tokio; las colas del paso directo RFCOMM, por conexión), configuración, estadísticas (4 Hz), búsqueda de actualizaciones |

- **Sin asignaciones ni bloqueos**: una vez que la transmisión está en marcha, la ruta del audio no asigna memoria ni toma ningún bloqueo.
- **Estadísticas**: contadores atómicos que el núcleo lee cuatro veces por segundo.
- **Acceso a BTstack**: BTstack no es seguro entre hilos, así que los demás hilos le envían comandos que se ejecutan en el hilo bt-runloop.

## Núcleo e IPC {#core-and-ipc}

La ventana se comunica con el núcleo a través de la canalización con nombre del usuario `\\.\pipe\bluecaster-<user SID>`. La DACL de la canalización solo admite a ese usuario. Los mensajes son tramas JSON precedidas de su longitud.

### Secuencia de conexión {#connection-sequence}

1. La ventana envía `hello { protocol, client }`.
   - Un núcleo con otra versión de protocolo responde `reject`. La ventana indica entonces que los dos programas son de versiones distintas.
   - Si no, el núcleo responde `welcome { protocol, server, features }`. `features` nombra las ampliaciones del protocolo (`rfcomm`).
2. El núcleo envía un `snapshot`: todo su estado (adaptador, dispositivos, transmisión, perfiles, configuración, actualización) y un número de revisión.
3. A partir de ahí, el núcleo envía `event`s con los cambios. Si a la ventana le falta una revisión, la ventana pide una instantánea nueva.
4. Cada acción es una `request { id, method, params }`, que recibe una `response { id, result | error }`. Los grupos de métodos son `state.*`, `stream.*`, `device.*`, `profile.*`, `settings.*`, `adapter.*`, `audio.*`, `diag.*`, `receiver.*`, `rfcomm.*` y `app.*`.

### Errores, suscripciones y otros clientes {#errors-subscriptions-and-other-clients}

- **Otros programas** usan la misma canalización; consulte [Integración (IPC)](integration).
- **Nombre antiguo de la canalización**: las versiones anteriores a la 3.0.0 llamaban a la canalización `\\.\pipe\a2dpwb-<user SID>`. El núcleo también atiende ese nombre durante al menos 6 meses después de la 3.0.0.
- **Los errores** son códigos con parámetros (por ejemplo `adapter.driver_missing`), no textos. La ventana los traduce y muestra la solución junto al mensaje.
- **Los datos de alta frecuencia** (calidad del enlace, el registro) solo se envían mientras una pantalla está suscrita a ellos.

### Máquina de estados de la conexión {#connection-state-machine}

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting: Iniciar
    Connecting --> Streaming: transmisión iniciada
    Connecting --> Idle: detenido
    Connecting --> Error: fallo de inicialización /<br>conexión / códec
    Streaming --> Reconnecting: conexión perdida
    Reconnecting --> Streaming: reconectado
    Reconnecting --> Error: fallo de reconexión
    Streaming --> Idle: Detener
    Error --> Connecting: Iniciar de nuevo
```

| Situación | Intentos |
|:----------|:---------|
| Conexión fallida | Hasta 3 |
| Enlace perdido | Hasta 3 |
| Enlace perdido tras reiniciar la pila (después de la suspensión, o después de que un adaptador dejara de funcionar) | Hasta 10 |

Cuando el PC entra en suspensión, el núcleo detiene BTstack sin contar el enlace perdido como un fallo. El núcleo vuelve a conectar cuando el PC se reanuda.

## Asignación del controlador {#driver-assignment}

Windows 8 y posteriores incluyen el controlador WinUSB firmado por Microsoft (`winusb.inf`). `bluecaster-driver.exe` hace lo mismo que «Actualizar controlador > Elegir en una lista > WinUsb Device» del Administrador de dispositivos, mediante SetupAPI:

1. Abre el adaptador por su ID de instancia de dispositivo.
2. Escribe un valor `DeviceInterfaceGUIDs` en sus `Device Parameters`, para que WinUSB registre una interfaz de dispositivo para él.
3. Selecciona el modelo «WinUsb Device» de `%SystemRoot%\INF\winusb.inf` y lo instala con `DiInstallDevice`.
   - El controlador incluido en Windows está firmado, así que no se instala ningún certificado.
   - Zadig / libwdi, en cambio, firman un INF generado con un certificado propio.
4. **Restaurar**: quita el dispositivo (`DiUninstallDevice`) y lo vuelve a enumerar.
   - Windows elige entonces de nuevo su controlador mejor clasificado (normalmente `BthUSB` o el del fabricante).
   - El controlador que tenía antes el adaptador se registra en la carpeta de configuración (`driver\`) y se compara con el resultado tras la restauración.
   - `restore --records <folder>` restaura todos los adaptadores registrados en una sola ejecución elevada. El desinstalador lo usa después de preguntar al usuario.

**Elevación**:
- El núcleo nunca se ejecuta como administrador.
- Para una asignación o una restauración, el núcleo inicia el auxiliar con una solicitud de UAC (`ShellExecuteEx` "runas") y lee el resultado JSON del auxiliar.
- Enumerar los adaptadores y sus controladores no requiere elevación.

```mermaid
sequenceDiagram
    participant Core as bluecaster-core
    participant Drv as bluecaster-driver (elevado)
    participant Win as Windows (SetupAPI)
    Core->>Drv: inicio con un aviso de UAC
    alt Asignar
        Drv->>Win: DeviceInterfaceGUIDs<br>en Device Parameters
        Drv->>Win: instalar winusb.inf<br>(WinUsb Device)
    else Restaurar
        Drv->>Win: quitar el dispositivo<br>y volver a enumerarlo
        Win->>Win: vuelve a elegir su<br>mejor controlador
    end
    Drv-->>Core: resultado (JSON)
```

## Módulos clave {#key-modules}

### Elección del códec (`codec::caps`) {#codec-choice-codeccaps}

`codec::caps` lee lo que ofrece el dispositivo remoto y decide qué códec, frecuencia de muestreo y calidad se transmiten.

- **Capacidades del remoto**: analiza los elementos estándar de SBC y AAC y los códecs de fabricante.
  - aptX LL se reconoce con ambos Vendor ID.
  - aptX Adaptive se reconoce en receptores R1 y R2, y solo es utilizable con 48 kHz estéreo.
- **Elección del códec**: Automático toma el códec de mayor calidad de sonido que ofrece el remoto.
  - Si el remoto no ofrece un códec solicitado, se sustituye por el códec que tomaría Automático. Los perfiles siempre recurren a esta alternativa (desde el issue #86). La línea de comandos solo lo hace con `--fallback`; si no, indica un error.
  - Un códec elegido en su tarjeta aunque el remoto no lo ofrezca (el `codec_forced` del perfil) se pide igualmente, sin alternativa (`RemoteCaps::forcing`).
  - Un códec cuya tarjeta ofrece más de lo que anuncia el remoto (`unlisted_options`) se configura a partir de `RemoteCaps::unlisted`.
- **Ajuste de selección automática** (`auto_codec`, Códecs > Seleccionar automáticamente el códec compatible de mayor calidad): mientras el ajuste está activado, cada perfil A2DP transmite como Automático, con los ajustes predeterminados de Automático.
  - Un único ajuste para todos los dispositivos desde el esquema 5.
  - El perfil del dispositivo conserva su códec elegido para cuando el ajuste esté desactivado.
- **Orden de códecs**: sigue el orden que el usuario fijó arrastrando las tarjetas del dispositivo (el `codec_order` del perfil; `codec::AutoOrder`, vacío para mayor calidad de sonido primero).
  - El orden se aplica a la elección de Automático y a la alternativa de un códec elegido, también con la selección automática.
  - FastStream, Opus 05 y SSC nunca son la elección de Automático ni una alternativa.
- **Frecuencia de muestreo de la familia aptX**: 44.1 o 48 kHz, entre las que anuncia el remoto. WASAPI remuestrea la captura.
  - aptX Adaptive usa 48 kHz. Usa 96 kHz cuando se eligen 96 kHz, la calidad es Alta y el receptor es R2 y anuncia 96 kHz.
- **Frecuencia de muestreo en Automático** (también con la selección automática): pide 48 kHz. Si el receptor no anuncia 48 kHz, el selector de cada códec toma la mejor frecuencia que anuncia el receptor (issue #86: no la frecuencia más alta que anuncia ni la frecuencia de mezcla de Windows).
- **Calidad**: la calidad del perfil se asigna a los niveles que ofrece el códec (`Quality::for_codec`, issue #86):

  | Códec | Calidades |
  |:------|:----------|
  | LDAC | Alta / Media (`sq`) / Baja (`mq`) |
  | LHDC V5 | Alta / Media-alta (`mhq`) / Media (`sq`) / Baja (`mq`) |
  | aptX Adaptive | Alta / Baja latencia |
  | Todos los demás códecs | Alta (la tasa de bits más alta que acepta el dispositivo) |

  Una calidad que el códec ya no tiene (Estándar / Móvil de aptX Adaptive, los niveles inferiores de AAC) funciona como Alta.
- **Capacidades registradas**: para cada códec que ofreció el dispositivo, `codec::caps` registra lo que anuncia el dispositivo (`KnownCodecs.caps`: frecuencias de muestreo, profundidades de bits, tasa de bits máxima; `RemoteCaps::listed_*`). Los ajustes del códec solo ofrecen entonces esos valores. El rango de bitpool de SBC ya se registraba.

<details markdown="1">
<summary>Actualizar desde las betas de 2.0.2</summary>

Las betas de 2.0.2 tenían un solo orden de códecs para todos los dispositivos, el `auto_order` de settings.json. Ese ajuste ahora se ignora.

</details>

### Host Bluetooth (`bt-host`) {#bluetooth-host-bt-host}

**Responsabilidades**:

- **Pila**
  - Ejecutar BTstack con el transporte HCI USB (o TCP) en su propio hilo
  - Registrar los extremos de transmisión: códecs de fabricante (LDAC, aptX HD, aptX, aptX LL, LHDC V5, FastStream, Opus, Opus 05, aptX Adaptive, SSC) además de SBC (que también usa SBC XQ) y AAC: 12 en total (`MAX_NR_AVDTP_STREAM_ENDPOINTS` de BTstack)
  - Registrar los registros SDP: A2DP Source, AVRCP Controller, AVRCP Target y HFP Audio Gateway (solo para el nivel de batería, mientras ese ajuste está activado)
- **Conexiones**
  - Gestionar el emparejamiento SSP (Just Works, General Bonding; claves de enlace persistentes)
  - Cerrar una conexión semiabierta tras un tiempo de espera de conexión, para que los reintentos funcionen
  - Reintentar una conexión fallida (hasta 3 intentos) y distinguir las causas: sin respuesta, enlace sin datos, el remoto cerró el enlace, autenticación
  - Descartar una clave de enlace que el dispositivo ya no reconoce y volver a emparejar
  - GAP inquiry para la búsqueda de dispositivos
- **Control del audio y calidad del enlace**
  - Volumen absoluto AVRCP y los botones de los auriculares
  - Clasificación de canales AFH del host y lecturas de RSSI / AFH para la vista de calidad del enlace
- **Carga de firmware**
  - Realtek y Broadcom mediante los controladores de chipset de BTstack
  - Intel (bootloaders heredado y TLV) en Rust sobre la interfaz común de cargadores de chips (`bringup`)
  - La pantalla Adaptador muestra el progreso de la carga mientras se inicia el adaptador
- **Modo de desarrollador**
  - La lectura de datos del chip: lo que un adaptador responde a comandos de lectura estándar, como informe JSON en `logs\probe\`
  - Los scripts de chip: solicitudes escritas como texto, ejecutadas en un adaptador con WinUSB
  - Los servicios SDP que anuncia un dispositivo conectado
- **Captura HCI** (`.pklg`), incluido el establecimiento de la conexión cuando la captura empieza con la conexión ya en curso

**API clave de BTstack utilizadas**:
- `a2dp_source_create_stream_endpoint()` — Registrar los extremos de códec
- `a2dp_source_establish_stream()` — Conectar con el receptor A2DP
- `a2dp_source_set_config_other()` — Configurar un códec específico del fabricante
- `a2dp_source_stream_send_media_payload_rtp()` — Enviar audio codificado con encabezado RTP (LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus)
- `a2dp_source_stream_send_media_packet()` — Enviar paquetes multimedia sin procesar, sin encabezado RTP (aptX, aptX LL, FastStream), o con el encabezado RTP propio de BlueCaster (aptX Adaptive)

### Captura de audio (`audio-capture`) {#audio-capture-audio-capture}

Captura el audio en tiempo real mediante Windows Audio Session API.

- **Orígenes**: loopback del sistema del dispositivo de salida predeterminado, loopback de un dispositivo (virtual) elegido, o loopback de proceso de una aplicación y sus procesos secundarios (Windows 10 compilación 19041 o posterior)
- **Formato**: entrega el formato de mezcla del modo compartido del dispositivo (normalmente float32). El pipeline lo convierte para el codificador.
- **Modo Aplicación**: espera a que se inicie la aplicación y vuelve a capturarla tras un reinicio
- **Volumen de la aplicación** (`mixer`): ajusta el volumen y el silencio de una aplicación en la salida predeterminada, como hace el mezclador de volumen de Windows.
  - El volumen de una sesión se aplica a la captura loopback.
  - Esto se mantiene incluso mientras el núcleo silencia esa salida durante una transmisión con Loopback del sistema (`bluecaster-core::mute_output`).

### Protocolos de fabricante (`bluecaster-core::vendor`) {#vendor-protocols-bluecaster-corevendor}

Algunos auriculares solo ofrecen un códec o una tasa de bits después de que la app del fabricante active un modo a través del servicio RFCOMM propio de los auriculares. Un módulo por fabricante hace lo mismo a través del enlace de BlueCaster y reconoce los auriculares por el ID del fabricante de su registro Device ID. Si los auriculares no tienen ese registro, el módulo los reconoce por un servicio que solo ofrecen los auriculares de ese fabricante. Nunca se guía por el nombre del dispositivo, porque el usuario puede cambiarlo.

| Fabricante | Se ejecuta cuando | Qué hace el módulo |
|:-------|:----------|:---------------------|
| **Huawei / Honor** | Un perfil pide LDAC y los auriculares no lo anuncian. Nunca con Automático | Activa el modo «prioridad a la calidad de sonido» de los auriculares y vuelve a conectar. Si LDAC sigue sin aparecer, el módulo vuelve a desactivar el modo en los auriculares que lo tenían desactivado |
| **OPPO** | LHDC V5 transmite (elegido o por Automático) | Pide Hi-Res a los auriculares una vez y se reconecta una vez para leer lo que anuncian entonces. El resultado se registra con los códecs del dispositivo (`device_codecs.json`) hasta que `device.forget_codecs` lo borra |

Desarrollador > Transmisión > Fabricantes fija cuándo se ejecuta cada módulo (Automático, Siempre, Nunca) y ofrece las opciones propias del fabricante.

### Emparejamientos (`link_keys`, `win-sys::bt_keys`) {#pairings-link_keys-win-sysbt_keys}

- **Las claves de enlace** se guardan en `link_keys.txt`.
- **Importar de Windows**: al añadir dispositivos, el núcleo puede importar las claves que el Bluetooth de Windows guardó para el adaptador que BlueCaster usa ahora.
  - `bluecaster-driver.exe windows-keys` las lee (una solicitud de UAC).
  - Las claves que BlueCaster ya tiene se conservan.
  - Los dispositivos de audio importados se guardan con sus nombres de Windows.
- **El modo de desarrollador** muestra la clave de enlace de un dispositivo y los servicios SDP que anuncia el dispositivo.

#### Cifrado de los archivos de claves {#key-file-encryption}

- Los archivos de claves de `pairing\` (claves de enlace, vínculos LE, conjuntos coordinados, claves LE tomadas de Windows, claves de Windows reemplazadas) se cifran con DPAPI para el usuario de Windows (`win-sys::dpapi`).
- Otros usuarios no pueden leerlos, ni tampoco otro PC al que se copien.
- Los archivos en texto plano de versiones anteriores se leen y se reescriben cifrados.
- Un archivo que no se puede descifrar se conserva como `<nombre>.undecryptable`, y sus dispositivos se emparejan de nuevo.
- BlueCaster guarda por su cuenta el TLV LE de BTstack (el `TlvStore` de `btstack-sys`, con el contenido que escribía `btstack_tlv_windows`).
- `keys_for_windows.json`, que el auxiliar elevado lee durante una restauración, sigue en texto plano, porque el auxiliar puede ejecutarse como otro administrador. El archivo se borra cuando el auxiliar termina.

### Codificadores de audio {#audio-encoders}

| Codificador | Biblioteca | Tasa de bits | Características |
|---------|---------|---------|----------|
| LHDC V5 | lhdcv5-enc (port en C del codificador de AOSP) | 400/500/900/1000 kbps (Baja/Media/Media-alta/Alta), como máximo el máximo que anuncia el receptor, ABR 160–400 kbps | 16/24 bits, tramas de 5 ms, encabezado de carga útil multimedia de 2 bytes, encabezado RTP; baja latencia si el receptor la anuncia (codifica cada 10 ms en lugar de cada 20; con ABR desactivado, añade el control de la cola descrito abajo) |
| LDAC | libldac (AOSP) | 330/660/990 kbps | Modos Alta/Media/Baja (HQ/SQ/MQ), ABR |
| aptX Adaptive | aptx-adaptive (codificador en Rust puro de AKS-Logic/aptx-adaptive-linux, MIT) | 427 kbps en Alta, 265 kbps en Baja latencia (receptores R2: 270); ABR baja a 364/318 (R2: 270/204) | 48 kHz estéreo (96 kHz en Alta cuando se eligen, a un receptor R2 que los anuncia: 646/340/255 kbps), 24 bits; un paquete del códec por paquete multimedia tras el encabezado RTP propio de BlueCaster; ABR en Alta; Automático lo toma después de LHDC V5 y LDAC |
| Opus | libopus 1.6.1 | 256 kbps (estéreo; mono la mitad) | Opus A2DP de Android: 48 kHz, tramas de 20 ms (10 ms si el receptor solo admite eso), VBR restringida limitada a la carga útil multimedia, una trama por paquete, encabezado de carga útil multimedia de 1 byte, encabezado RTP |
| SSC | ssc-enc (codificador SSC de código abierto, basado en CELT de libopus 1.1) | 192 kbps (96 kHz: 584); ABR baja a 128/88 (96 kHz: 291/152); como máximo 128 con un receptor sin el indicador de tasa ilimitada | Samsung Scalable / Seamless Codec: 44.1/48 kHz a 16 bits, 48 kHz a 24 bits, 96 kHz a 24 bits, estéreo; tramas de 864 muestras con un encabezado de 4 bytes que indica la tasa de bits; una trama por paquete (dos a 291 y 152 kbps), sin encabezado de carga útil multimedia, encabezado RTP cuya marca de tiempo cuenta paquetes |
| aptX HD | libopenaptx | 576 kbps | Entrada de 24 bits, tasa fija, encabezado RTP |
| aptX | libopenaptx | 352/384 kbps (44.1/48 kHz) | Estéreo de 16 bits, sin encabezado RTP |
| aptX LL | libopenaptx | 352 kbps | Latencia de ~32 ms, sin encabezado RTP, paquetes ≤ ~7.5 ms |
| AAC | fdk-aac | hasta 256 kbps (como máximo la tasa de bits que anuncia el receptor) | AAC-LC, transporte LATM |
| SBC XQ | el mismo codificador SBC | ~385/505/552 kbps | Canal dual, bitpool 47 / 43 a 44.1 / 48 kHz (Alta); solo cuando el SBC del receptor admite canal dual y un bitpool de al menos 29 (el bitpool se limita entonces al máximo del receptor, como PipeWire); comparte con SBC el extremo de transmisión, el encabezado de carga útil multimedia y el encabezado RTP |
| SBC | Port en Rust del codificador de Bluedroid | hasta ~345 kbps | Base obligatoria de A2DP; idéntico bit a bit al codificador en C (probado en todas las configuraciones) |
| FastStream | el mismo codificador SBC | 198/216 kbps (44.1/48 kHz) | Códec de fabricante de CSR, solo en la dirección de música (sin canal de retorno de voz): SBC joint stereo con bitpool 29, tramas rellenadas hasta 72 bytes, 3 por paquete, sin encabezado de carga útil multimedia ni encabezado RTP (como PipeWire); Automático nunca lo elige |

#### Control de la cola de LHDC V5 {#lhdc-v5-queue-guard}

Se aplica cuando la baja latencia está activada y ABR está desactivado.

- **Bajada**: mientras la cola de envío tiene de media 12 paquetes o más durante un segundo, el codificador baja un nivel (1000, 900 y después 500 kbps), con al menos 2 s entre cambios.
- **Subida**: tras un minuto sin problemas, el codificador vuelve a subir un nivel.
- **Espera creciente**: si una subida no se mantiene 30 s, la espera se duplica, hasta un máximo de 10 minutos.

#### ABR de LHDC V5 {#lhdc-v5-abr}

- **Niveles**: los niveles de Android, de 160 a 400 kbps (de 256 a 400 a 96 y 192 kHz).
- **Bajada**: igual que en Android. Cada 4 paquetes enviados, si la media de la cola de envío es mayor que 0, la tasa de bits baja al nivel más bajo.
- **Inicio de la transmisión**: en los 3 primeros segundos de una transmisión, la tasa de bits solo baja cuando la cola tiene de media 4 paquetes o más.
- **Subida**: propia de BlueCaster. Android espera 3000 paquetes por nivel (aproximadamente un minuto). BlueCaster sube un nivel por cada 5 s con la cola vacía.
- **Reintento**: un nivel en el que la cola se atascó se vuelve a probar tras la misma espera que en SBC: 10 s, que se duplican con cada nuevo atasco en ese nivel, hasta 2 minutos.

#### ABR ampliado {#extended-abr}

Modo de desarrollador, `abr_extended`.

- **LHDC V5**:
  - Recibe más niveles por encima de 400 kbps con las tasas del codificador (480 / 500, 900, 1000 kbps), limitados por el máximo del receptor y la MTU.
  - ABR sigue empezando en 400 kbps.
  - Por encima de 400 kbps, una cola con una media de 12 paquetes o más durante un segundo baja un nivel, y la siguiente bajada espera 1 s.
  - Por encima de 400 kbps, una subida tolera hasta 3 paquetes en cola.
  - A estas tasas, las ráfagas más cortas son normales y no cuentan como atasco.
  - A 400 kbps o menos, se sigue aplicando la bajada de Android al nivel más bajo.
- **LDAC**: conserva el ABR de libldac y añade su propia subida.
  - Un escalón hacia arriba (MQ, 396, 492 kbps, SQ, HQ) por cada segundo que la cola se mantiene vacía.
  - Recuerda los atascos igual que SBC.

#### Interfaz de los codificadores {#encoder-interface}

- Todos los codificadores implementan el trait `codec::Encoder`. Un codificador indica el formato PCM y cuántas tramas consume una llamada, y devuelve tramas del códec.
- libopenaptx espera grupos de 4 muestras estéreo como PCM de 24 bits empaquetado little-endian.
  - Los envoltorios de aptX convierten las muestras de 16 o 32 bits a ese formato.
  - La entrada mono se duplica en ambos canales.

## Elementos de información de códecs de fabricante {#vendor-codec-information-elements}

Los códecs no estándar se registran como Vendor Specific en AVDTP:

| Códec | Vendor ID | Codec ID |
|-------|-----------|----------|
| LHDC V5 | Savitech (0x0000053A) | 0x4C35 |
| LDAC | Sony (0x0000012D) | 0x00AA |
| aptX Adaptive | Qualcomm (0x000000D7) | 0x00AD |
| Opus | Google (0x000000E0) | 0x0001 |
| aptX HD | Qualcomm (0x000000D7) | 0x0024 |
| aptX | APT (0x0000004F) | 0x0001 |
| aptX Low Latency | CSR (0x0000000A) o Qualcomm (0x000000D7) | 0x0002 |
| FastStream | CSR (0x0000000A) | 0x0001 |
| Opus 05 | The Linux Foundation (0x000005F1, PipeWire) | 0x1005 |
| SSC | Samsung (0x00000075) | 0x0103 |

AAC y SBC usan los Codec ID estándar de A2DP definidos en la especificación de A2DP.

### Tamaños y estructura de los elementos {#element-sizes-and-layout}

Tamaños de los elementos de información de códec (incluidos los 6 bytes de Vendor ID/Codec ID):

- **aptX**: 7 bytes (byte 6 = frecuencia de muestreo / modo de canal)
- **aptX HD**: 11 bytes (byte 6 como en aptX, más 4 bytes reservados); se requiere estéreo
- **aptX LL**: 8 bytes, o 17 bytes cuando el receptor activa el indicador extendido («new caps»).
  - BlueCaster registra un único extremo aptX LL y configura el flujo con el Vendor ID que usó el receptor.
- **LHDC V5**: 11 bytes (`a2dp_vendor_lhdcv5_constants.h` de Android). Solo estéreo.
  - Byte 6: frecuencias de muestreo (0x20 44.1k, 0x10 48k, 0x04 96k, 0x01 192k)
  - Byte 7: profundidad de bits (0x04 16 bits, 0x02 24 bits) y los límites mínimo/máximo de tasa de bits del receptor
  - Byte 8: subversión del códec (0x01 = V5 ver.1) y 0x10 = tramas de 5 ms
  - Bytes 9-10: funciones opcionales (baja latencia, sin pérdida, JAS, AR, META)
  - BlueCaster pide baja latencia (byte 9, 0x40) cuando la baja latencia está activada en los ajustes de LHDC V5 y el receptor la anuncia. BlueCaster no ofrece ninguna de las demás funciones.
  - Los límites de tasa de bits del receptor se devuelven en la configuración y se aplican al codificador, como hace Android.
  - Los paquetes multimedia llevan un encabezado de carga útil de 2 bytes: número de tramas << 2 (bits de latencia 0) y un número de secuencia.
- **FastStream**: 8 bytes (`a2dp_faststream_t` de PipeWire).
  - Byte 6: dirección (0x01 sink = música, 0x02 source = voz)
  - Byte 7: en el nibble bajo, las frecuencias del receptor (0x2 44.1k, 0x1 48k); en el nibble alto, la frecuencia de la fuente (0x2 16k)
  - BlueCaster ofrece y configura solo la dirección de música.
- **Opus**: 7 bytes (`a2dp_vendor_opus_constants.h` de Android).
  - Byte 6: bits 2..0 modo de canal (0x01 mono, 0x02 estéreo, 0x04 mono dual), bits 4..3 duración de trama (0x08 10 ms, 0x10 20 ms), bit 7 48 kHz
  - BlueCaster ofrece mono y estéreo, 10 y 20 ms, y configura estéreo a 20 ms (mono solo para una entrada mono hacia un receptor que lo admita).
  - Los paquetes multimedia llevan un paquete Opus tras un encabezado de carga útil de 1 byte (número de tramas 1 en los 4 bits bajos).
- **aptX Adaptive**: 40 bytes.
  - El evento de capacidades de BTstack recorta la información del códec del receptor a 30 bytes, que siguen conteniendo todo lo que usa BlueCaster.
  - SET_CONFIGURATION: 48 kHz con tipo de fuente 2 (codificador en el host: el receptor temporiza la reproducción por sí mismo), estéreo.
  - Un receptor R1 recibe de vuelta sus propios bytes de latencia objetivo, con LL0 elevada a al menos 80 ms y una latencia HQ de cero sustituida por 200 ms.
  - Un receptor R2 recibe el bloque R2 propio de la fuente.

### Encabezado RTP {#rtp-header}

**Con o sin RTP**:

| Encabezado RTP | Códecs |
|:-----------|:-------|
| Encabezado RTP de 12 bytes | LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus |
| **Sin** encabezado RTP (como hacen Android y PipeWire), de modo que toda la MTU de L2CAP queda disponible para las tramas aptX | aptX, aptX LL, FastStream |
| El encabezado RTP de 12 bytes propio de BlueCaster (BTstack no añade ninguno) | aptX Adaptive |

**aptX Adaptive** envía un paquete del códec por paquete multimedia tras el encabezado RTP propio de BlueCaster:

- Tipo de carga útil 96
- Número de secuencia +1 por paquete
- Marca de tiempo = las muestras por canal del paquete (no un reloj)
- SSRC = el modo de latencia del receptor (0x000000A3 HQ, 0x000000A1 LL)
- La carga útil lleva los bytes intercambiados en palabras de 16 bits.
- Los paquetes HQ tienen 656 bytes (12 ms) y los LL, 348 bytes (10 ms).
- Automático coloca aptX Adaptive por encima de aptX clásico, Opus y AAC y por debajo de LHDC V5 y LDAC (el orden del issue #86).

## Configuración y archivos {#settings-and-files}

Todo se guarda en la carpeta de configuración, `%APPDATA%\BlueCaster`, o en la carpeta indicada por la variable de entorno `BLUECASTER_CONFIG_DIR`.

| Ruta | Contenido |
|:-----|:---------|
| `settings.json` | Configuración de la aplicación, con un `schema_version`; las claves desconocidas se conservan |
| `ui-state.json` | Estado de la ventana que se conserva entre inicios: la actualización aplazada con **Más tarde**, la opción **Mostrar solo los códecs compatibles** y un aviso descartado |
| `profiles.json` | Perfiles |
| `devices\devices.txt` | Dispositivos conocidos |
| `devices\le_audio_devices.txt` | LE Audio: las entradas LE Audio de la lista de dispositivos |
| `devices\le_audio_sets.txt` | LE Audio: los conjuntos coordinados de los dispositivos guardados (solo las direcciones de sus miembros; los dos auriculares de un par son un solo dispositivo) |
| `devices\device_codecs.json` | Lo que ofreció cada dispositivo clásico en su última conexión (y si se pidió Hi-Res a unos auriculares OPPO) |
| `pairing\link_keys.txt` | Claves de enlace: los auriculares emparejados con la v1 o la 2.0.x se reconectan sin volver a emparejar |
| `pairing\le_audio_bonds.tlv`, `pairing\le_audio_csip.txt` | LE Audio: los vínculos LE (con los valores CCC persistentes del servidor GATT) y los conjuntos coordinados |
| `pairing\windows_le_keys.txt`, `pairing\replaced_windows_keys.json` | Claves LE tomadas de Windows hasta que una pila las añade; las claves de Windows que reemplazó **Restaurar el controlador original** |
| `adapters\adapter_caps.json` | Lo que la pila averiguó de cada adaptador (compatibilidad con LE Audio, dirección, versión HCI, el nombre que le da Windows) |
| `adapters\driver\<instance id>.json` | El controlador anterior de cada adaptador al que se asignó WinUSB |
| `firmware\` | Archivos de firmware (`*.bin`, `*.hcd`, `ibt-*`; los de Intel también en `firmware\intel\`, como los organiza linux-firmware); los archivos que versiones anteriores dejaban sueltos en la carpeta de configuración se mueven aquí |
| `logs\<YYYY-MM-DD>\core.log`, `ui.log`, `driver.log` | Los registros del núcleo, de la ventana y del auxiliar del controlador, una carpeta por día (UTC); sin enmascarar |
| `hci_<date>_<time>.pklg` | Capturas HCI que inicia usted mismo (Diagnóstico). Conservan las claves de emparejamiento, por eso los paquetes de diagnóstico no las incluyen |
| `logs\hci\*.pklg` | Capturas HCI: las del registrador de vuelo, escritas cuando falla una transmisión o se pierde una conexión (las 10 más recientes) |
| `logs\probe\` | Informes de la lectura de datos del chip y de los scripts de chip (los 10 más recientes) |
| `logs\crash\` | Informes de bloqueo: un minivolcado (`*.dmp`) y un archivo de texto por bloqueo (los 5 más recientes por programa) |
| `logs\bundles\*.zip` | Paquetes de diagnóstico (los 3 más recientes) |
| `backup\v1\` | Una copia de la configuración de la v1, creada una sola vez en el primer inicio de la v2 |
| `backup\v2\` | Una copia de la configuración y los emparejamientos de la 2.0.x, creada una sola vez en el primer inicio de la 3.0.0 |
| `backup\profiles-before-codecs.json` | `profiles.json` tal como estaba antes de que la pantalla Códecs integrara varios perfiles de un dispositivo en uno (se escribe una vez) |

### Otras carpetas {#other-folders}

- **Carpeta del programa**: `%LOCALAPPDATA%\BlueCaster\`. Contiene los tres programas, el desinstalador y `licenses\` (`licenses\README.txt`, `licenses\bluecaster\LICENSE...`, `licenses\third-party\...`).
- **Caché de descarga del firmware**: `%TEMP%\bluecaster-cache`.

### Actualizar desde versiones anteriores {#upgrading-from-earlier-versions}

- Los archivos de la v1 y la 2.0.x conservan sus formatos.
- La 2.0.x usaba `%APPDATA%\A2DPWB`. En su primer inicio, la 3.0.0 cambia el nombre de esa carpeta y ordena los archivos en las carpetas anteriores.

## Sistema de compilación {#build-system}

- **Cargo** compila los programas; no necesitan CMake.
  - Cada crate `-sys` compila su biblioteca en C desde el submódulo git de `extern/` con MSVC en `build.rs`.
  - Solo la herramienta para desarrolladores `tools/a2dp_decode` se compila con CMake.
- **La ventana** está escrita en Rust, como el resto, así que basta con Cargo para compilar `bluecaster.exe`.
- **Tipos de TypeScript** para herramientas de terceros: `cargo test -p ipc export_bindings` genera los tipos de TypeScript del protocolo IPC a partir de los tipos de Rust en `app/src/crates/ipc/bindings`.
- **Archivos de idioma** (`app/lang/*.json`): los usan tanto la ventana como el menú de la bandeja del núcleo.
- **Versión publicada**: `installer/build-release.ps1` genera el instalador (Inno Setup, `installer/BlueCaster.iss`), el zip portable y el manifiesto del actualizador. Consulte [Compilación](building).

## Consideraciones importantes {#important-considerations}

- **Compatibilidad de adaptadores**: Realtek (los más probados), CSR, Intel, Broadcom, MediaTek y otros ([Hardware verificado](hardware)).
  - Los adaptadores Realtek, y los Intel en modo bootloader, necesitan cargar el firmware al iniciar.
  - El firmware de algunos adaptadores limita la tasa de bits alcanzable.
  - Por lo general, los adaptadores USB Bluetooth 5.0+ funcionan bien con LDAC.
- **Emparejamiento**: BlueCaster usa SSP Just Works con General Bonding. Las claves de enlace se guardan en un archivo local o se importan del Bluetooth de Windows para el adaptador.
- **Se recomienda un segundo adaptador**: mantenga el Bluetooth integrado para Windows y use un adaptador USB dedicado para BlueCaster.
- **Prioridad de la selección automática de códec** (por calidad de sonido, issue #86): LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
  - FastStream, Opus 05 y SSC solo se usan si se eligen.
  - Un códec elegido que el dispositivo ya no ofrece se sustituye por el primer códec del orden del dispositivo que el dispositivo ofrezca.
  - Un códec elegido en su tarjeta aunque el dispositivo no lo ofrezca se pide igualmente (`codec_forced`, sin alternativa).
