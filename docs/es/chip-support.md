---
title: Añadir compatibilidad con chips
layout: default
parent: Inicio
nav_order: 3.5
---

# Añadir compatibilidad con chips

BlueCaster controla directamente el adaptador Bluetooth (WinUSB). Por eso, BlueCaster tiene que hacer lo mismo que el controlador de Windows del fabricante para que el adaptador funcione. En muchos chips, eso significa cargar el firmware en cada inicio.

| Fabricante | Compatibles | Aún sin probar en el hardware | Todavía sin cargador |
|:--|:--|:--|:--|
| Intel, Broadcom, CSR | Todos | | |
| Realtek | Todos los demás | | RTL8922D |
| MediaTek | MT7925, MT7921 | MT7927, MT7922, MT7902, MT7663 | Los demás chips de MediaTek (los más antiguos) |
| Qualcomm | | QCA61x4, QCA9377, WCN6855, WCN785x, AR30xx | QCA6290 |

Los chips "sin probar" tienen cargador, pero nadie lo ha probado todavía en un adaptador real.

Los chips sin cargador todavía no funcionan porque nadie ha escrito uno. Para otro chip de MediaTek, parta del cargador de los MT79xx en `app/src/crates/bt-host/src/mediatek.rs`.

Esta página explica cómo añadir un cargador.

- Necesita un adaptador con ese chip. Los mantenedores no lo tienen.
- Aunque no escriba código, puede ayudar: los pasos 1 y 2 generan el informe que necesita quien vaya a escribirlo.

{: .note }
La [nota para desarrolladores](../chip-bringup-dev) explica el diseño y lo que sigue pendiente.

## Contenido
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Qué necesita {#what-you-need}

- El adaptador, conectado a un PC con Windows 10 / 11
- BlueCaster 2.0.2 o posterior (los pasos siguientes solo necesitan la aplicación)
- Para escribir el cargador: un entorno de compilación como en [Compilación](building), y [USBPcap](https://desowin.org/usbpcap/) con [Wireshark](https://www.wireshark.org/) para grabar lo que hace el propio controlador de Windows

## Paso 1: Ceder el adaptador a BlueCaster {#step-1-give-the-adapter-to-bluecaster}

1. **Configuración > Avanzado > Modo de desarrollador**: activado
2. **Adaptador**: en la tarjeta del adaptador, haga clic en **Reemplazar por el controlador WinUSB** (Windows solicita permiso de administrador). Para un chip que BlueCaster todavía no puede usar, este botón solo está disponible en modo de desarrollador.
3. Si la tarjeta indica **Reconecte o reinicie Windows**, hágalo.

{: .warning }
Mientras el adaptador use WinUSB, el Bluetooth de Windows no puede usar el adaptador. En un portátil cuyo único Bluetooth sea ese chip, los teclados, ratones y auriculares conectados a través de Windows dejan de funcionar. Para recuperarlos, haga clic en **Restaurar el controlador original** en la misma tarjeta.

## Paso 2: Leer lo que dice el chip (sondeo del chip) {#step-2-read-what-the-chip-says-chip-probe}

El sondeo del chip guarda un informe de lo que el chip dice de sí mismo.

1. En la sección **Firmware** de la tarjeta del adaptador, haga clic en **Leer datos del chip**.
2. La pila Bluetooth se detiene un momento mientras se ejecuta el sondeo.
3. El Explorador de archivos abre el informe: `probe-<date>_<time>.json` en `logs\probe\` de la carpeta de configuración (`%APPDATA%\BlueCaster`). Se conservan los 10 informes más recientes.

### Qué lee el sondeo {#what-the-probe-reads}

El sondeo solo lee. No envía ningún HCI Reset ni ningún comando de fabricante.

| Solicitud | Qué indica |
|:--|:--|
| Read Local Version Information | Versión HCI / LMP, el fabricante (ID de empresa), la subversión LMP: a menudo la versión de la ROM o del firmware |
| Read BD_ADDR | La dirección del adaptador (cero o un valor provisional en algunos chips antes de que se ejecute su firmware) |
| Read Local Supported Commands / Features, Read Buffer Size | Lo que ofrece el código en ejecución: una ROM suele ofrecer mucho menos que el firmware |
| Read Local Name | Algunas ROM indican su propio nombre |
| LE Read Local Supported Features, LE Read Buffer Size | Lo mismo para LE |
| Descriptor de dispositivo USB, cadenas de fabricante y de producto | Solicitudes USB estándar por la canalización predeterminada |

El informe también registra:

- la configuración USB que indica Windows (interfaces, endpoints)
- cualquier evento que el chip haya enviado sin que se le pidiera
- cada solicitud sin respuesta. Que un chip no responda a nada hasta que se carga su firmware ya es un dato en sí.

### Desde la línea de comandos {#from-the-command-line}

Use el VID:PID o el ID de instancia del adaptador (los muestra la tarjeta del adaptador):

```bat
"%LOCALAPPDATA%\BlueCaster\bluecaster-core.exe" --cli -u 0e8d:7961 --probe
```

Antes, cierre BlueCaster desde la bandeja. Solo un programa puede usar el adaptador a la vez.

### Enviar un informe {#sending-a-report}

Después de **Leer datos del chip**, la tarjeta del adaptador muestra lo que se leyó y un botón **Informar en GitHub**.

1. Haga clic en **Informar en GitHub**. Se abre un issue nuevo con estos datos ya rellenados: la versión, el adaptador, el resumen, su compilación de Windows y el propio informe.
2. Indique de dónde procede el adaptador. Si va integrado en un portátil, añada el modelo del portátil.

Si el informe es demasiado largo para el issue, el campo **Probe report** queda vacío y el Explorador de archivos muestra el archivo. Arrastre el archivo a ese campo; GitHub no creará el issue sin él.

- Los informes están en `%APPDATA%\BlueCaster\logs\probe`. El más nuevo es el que lleva la fecha más reciente en el nombre.
- Un informe contiene la dirección Bluetooth y el nombre del adaptador. Un informe no contiene nada sobre sus auriculares.
- Un **Paquete de diagnóstico** (pantalla **Diagnóstico**) con las capturas HCI incluidas también lleva los informes de sondeo, en `probe/`.

## Paso 3: Grabar lo que hace el controlador de Windows {#step-3-record-what-windows-driver-does}

Un sondeo muestra el estado del chip, no cómo cambiarlo. El controlador de Windows del fabricante sí sabe hacerlo. Grabe el controlador una vez, y el cargador podrá repetir los mismos pasos.

1. Haga clic en **Restaurar el controlador original** en la tarjeta del adaptador, para que el controlador de Windows vuelva a encargarse del adaptador.
2. Instale USBPcap y Wireshark. Inicie Wireshark como administrador y capture la interfaz USBPcap en la que está el adaptador.
   - `USBPcapCMD.exe` (en la carpeta de USBPcap) muestra los dispositivos de cada concentrador raíz.
   - El adaptador integrado de un portátil está en un concentrador interno, a menudo solo como «Dispositivo compuesto USB» o por su VID:PID.
   - Si no está seguro, capture todas las interfaces USBPcap a la vez.
3. Haga que el controlador cargue el firmware: desconecte el adaptador y vuelva a conectarlo. Si es un adaptador integrado, haga clic en **Deshabilitar dispositivo** y después en **Habilitar dispositivo** en el Administrador de dispositivos. Un firmware que sobrevive a un reinicio en caliente puede cargarse solo después de un apagado completo.
4. Detenga la captura cuando el adaptador aparezca en la configuración de Bluetooth de Windows.
5. Busque el descriptor de dispositivo del adaptador (su VID:PID) entre los primeros paquetes. Filtre por su dirección (`usb.bus_id == <bus> && usb.device_address == <address>`) y guarde la captura.

### Qué buscar {#what-to-look-for}

Por este orden:

- **Transferencias de control** antes de cualquier comando HCI: `bmRequestType` 0x40 / 0xC0 (de fabricante, OUT / IN) con sus `bRequest`, `wValue`, `wIndex`. Suelen leer un ID de chip o reiniciar una parte del chip.
- **Comandos HCI** (solicitudes de clase, `bmRequestType` 0x20) con opcodes de 0xFC00 a 0xFFFF: comandos de fabricante.
  - Una larga serie del mismo opcode con parámetros grandes es el envío del firmware.
  - Las respuestas indican cómo se confirma cada parte.
- **Eventos** que no son Command Complete / Status: eventos de fabricante (código 0xFF, o un código propio del fabricante como 0xE4). Por ejemplo: «firmware iniciado», o la confirmación de cada parte del firmware en lugar de un Command Complete.
- Datos **Bulk OUT** antes del primer HCI Reset: algunos chips reciben el firmware por la canalización ACL.
- **De dónde sale el archivo**: compare los datos enviados con estos archivos:
  - los archivos de la carpeta del controlador (Administrador de dispositivos > detalles del controlador, o `C:\Windows\System32\DriverStore\FileRepository\`)
  - los archivos del chip en [linux-firmware](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/) (`mediatek/`, `qca/`). Estos pueden redistribuirse, y los usuarios de BlueCaster pueden descargarlos.

Anote cualquier espera del controlador entre pasos (consulte las marcas de tiempo de la captura). Un chip que todavía se está reiniciando no responde.

{: .warning }
Trabaje a partir de capturas, informes de sondeo y documentación del fabricante. No copie ni siga de cerca código GPL, como los controladores `btmtk` o `btqca` del kernel de Linux: BlueCaster tiene licencia Apache-2.0 o MIT, y un cargador derivado de ellos no podría incluirse.

## Probarlo sin compilar: scripts de chip {#chip-scripts}

Antes de escribir un cargador, pruebe en el adaptador la secuencia capturada con un **script de chip**. Un script de chip es la secuencia en forma de texto, una solicitud por línea, y se ejecuta en lugar de la pila Bluetooth.

- Alguien sin el adaptador puede escribir un script y enviárselo a quien lo tenga.
- El resultado vuelve como informe, sin una compilación nueva.

### Ejecutar un script {#running-a-script}

1. En modo de desarrollador, abra **Herramientas > Elegir herramientas** y active **Herramientas del chip y adaptadores no compatibles**. Después, abra **Herramientas > Chip**.
2. Elija el adaptador (con WinUSB).
3. Escriba el script o abra un archivo.
4. Haga clic en **Ejecutar**. La respuesta a cada línea aparece debajo.
5. **Mostrar informe** abre `script-<date>_<time>.json` en `logs\probe\`. El informe incluye el script.

Desde la línea de comandos: `bluecaster-core --cli -u <adapter> --script <file>`.

### Líneas del script {#script-lines}

```text
# una solicitud por línea; los números son hexadecimales (0x opcional) salvo wait, timeout= y chunk=
hci 1001                           # un comando HCI: opcode y después los bytes de parámetros
hci fc05 ff
bulk fc09 00 01 02                 # lo mismo por la canalización bulk OUT
usb in vendor device 63 0 0 4      # control IN: tipo, destinatario, solicitud, valor, índice, longitud
usb out vendor device 64 0 0 01    # control OUT: ..., y después los bytes de datos
wait 100                           # milisegundos
expect e4 02 01 timeout=5000       # un evento: su código y sus primeros bytes de parámetros
bootloader off                     # modo bootloader (activado desde el inicio)
upload mediatek/patch.bin fc6f 01 01 chunk=240 ack=event:e4:02,01
upload-bulk patch.bin fc09 01      # lo mismo por la canalización bulk OUT
```

- `hci` y `bulk` esperan el Command Complete o el Command Status del comando (2 s) y lo registran, sea cual sea su estado.
- `upload` envía un archivo de la carpeta de firmware en comandos de ese opcode.
  - Cada comando lleva los bytes de cabecera y hasta `chunk` bytes del archivo (240 de forma predeterminada).
  - `upload` espera cada confirmación: `ack=complete` (predeterminado: un Command Complete o Command Status del opcode con estado 0) o `ack=event:<code>[:<bytes>]`.
  - Un estado de error detiene la carga.
- El script se detiene en la primera línea que falla (sin respuesta, un error, un archivo que falta) e indica cuál.
- Los eventos que no responden a ninguna línea también quedan en el informe.

### Seguridad {#safety}

- **Se ejecutan sin preguntar**: solo las solicitudes que se sabe que solo leen. Son las lecturas HCI estándar (parámetros informativos y de estado, Read Local Name, las lecturas LE), las solicitudes USB estándar de descriptores, `wait`, `expect` y `bootloader`.
- **Se ejecutan solo si usted lo permite**: un script con cualquier otra línea. Haga clic en **Permitir ejecutarlas** debajo de la lista de esas líneas, o use `--allow-writes` en la línea de comandos.
- **No se ejecutan nunca**: los comandos de fabricante que pueden escribir en una memoria que el chip conserva al apagarse, permita lo que permita. Figuran en `denied_opcodes` en `app/src/crates/bt-host/src/chips.rs` (de momento, el BCCMD de CSR).
- El modo bootloader está activado desde el inicio, así que al cerrar el adaptador después no se envía ningún HCI Reset.
- El firmware cargado en la RAM de un chip desaparece al desconectar y volver a conectar el adaptador.

## Paso 4: Escribir el cargador {#step-4-write-the-loader}

De aquí en adelante, las rutas son relativas a la raíz del repositorio. Hay tres crates importantes:

| Crate (paquete) | Carpeta | Qué contiene |
|:--|:--|:--|
| `bt-host` | `app/src/crates/bt-host` | El host Bluetooth: cargadores, el sondeo, la detección de chips |
| `bluecaster-core` (biblioteca) | `app/src/crates/core` | Configuración y adaptadores: qué cargador se ejecuta |
| `bluecaster-core-exe` | `app/src/core` | El ejecutable del servicio (`bluecaster-core.exe`): las solicitudes de la ventana, las notas de los adaptadores |

Los dos últimos llevan «core» en el nombre. `cargo -p` acepta los nombres de paquete de arriba.

Un cargador es una máquina de estados sin E/S propia:

- El cargador recibe los eventos del controlador Bluetooth, los resultados de sus solicitudes USB y su temporizador.
- El cargador devuelve **acciones** que ejecuta la aplicación.
- Así, el cargador se puede probar sin el chip, y los detalles de USB y de hilos quedan fuera de él.

1. Copie `app/src/crates/bt-host/src/bringup/sample.rs` a `app/src/crates/bt-host/src/<vendor>.rs` (por ejemplo `mediatek.rs`). El ejemplo es un cargador completo para un chip inventado, con sus pruebas.
2. Añada `pub mod <vendor>;` a `app/src/crates/bt-host/src/lib.rs`, en orden alfabético con los demás módulos.
3. Mantenga los nombres: el tipo es `Loader` (usado como `<vendor>::Loader`), y `vendor()` devuelve el nombre del fabricante. Deje las pruebas en el archivo, como hace el ejemplo.
4. Sustituya todo lo que el ejemplo marca como "made up" por lo que mostraron los pasos 2 y 3: la comprobación de versión, la solicitud USB, el nombre del archivo, el comando de descarga y cómo se confirma, y cómo se inicia el firmware.
5. Reescriba el comentario del módulo al principio: qué necesita el chip, los pasos en orden y de dónde sale cada dato (su captura del controlador de Windows, documentación del fabricante, informes de sondeo). No cite el código fuente de otros controladores como origen de un paso.

### La interfaz {#the-interface}

Todo está en `app/src/crates/bt-host/src/bringup.rs`.

| Método de `ChipLoader` | Cuándo se llama |
|:--|:--|
| `vendor()` | Para las líneas del registro ("MediaTek") |
| `start()` | Una vez, con el adaptador abierto, antes de la inicialización HCI |
| `on_event(event)` | Para cada evento HCI: código, longitud, parámetros |
| `on_control(result)` | Con el resultado del último `UsbControl`: los bytes leídos, o por qué falló |
| `on_timeout()` | Cuando vence el temporizador del último `Timer` |
| `missing_file_hint(file)` | Para el registro cuando el cargador terminó con `MissingFile`: qué poner y dónde ("x.bin from linux-firmware (mediatek/)") |
| `step()`, `progress()` | Tras cada lote de acciones: el nombre del paso ("download") y cuánto ha avanzado (comandos enviados del total), para la pantalla Adaptador mientras se inicia el adaptador |

Después de `Done`, la aplicación descarta el cargador: una respuesta tardía nunca le llega.

| `Action` | Qué hace |
|:--|:--|
| `Command(bytes)` | Envía un comando HCI (opcode, longitud, parámetros) por la canalización de control; queda en la captura HCI |
| `BulkCommand(bytes)` | Envía un comando, con los mismos bytes que `Command`, por la canalización bulk OUT, donde algunos bootloaders reciben el firmware |
| `UsbControl(request)` | Una transferencia de control por la canalización predeterminada (registros del fabricante); se ejecuta al momento, y `on_control` recibe el resultado antes de la siguiente acción. Queda en la captura HCI como nota |
| `Bootloader(on)` | Para un chip cuyo cargador responde por la canalización bulk IN, o que no debe recibir un HCI Reset (algunos se bloquean con él); consulte los patrones. Un chip con ROM que responde a HCI con normalidad no lo necesita |
| `Timer(ms)` | Inicia o reinicia el único temporizador del cargador |
| `Done(Ok(outcome))` | Terminado: sigue la inicialización HCI. `AlreadyRunning`, `Loaded { firmware, detail }`, `Rom` (`Probed` es propio del sondeo) |
| `Done(Err(error))` | El adaptador no se puede usar: `MissingFile(name)`, `BadFile { file, why }`, `Command { opcode, status }`, `Timeout(step)`, `Rejected(code)`, `BadVersion`, `UnsupportedVariant(v)`, `Unsupported(why)`, `Host(why)` |

Funciones auxiliares, para que el cargador no tenga que analizar bytes a mano:

- `hci_command(opcode, params)` construye un comando.
- `parse_event(event)` devuelve uno de estos:
  - `HciEvent::Complete { opcode, status, ret }` (los parámetros de retorno después del estado)
  - `Status { opcode, status }`
  - `Vendor(params)` (evento 0xFF)
  - `Other { code, params }` (cualquier otro código, incluido uno propio del fabricante, como 0xE4)

**Archivos de firmware**: el cargador recibe un `FileReader` y le pide un archivo por su **nombre, sin carpeta** (`"BT_RAM_CODE_MT7961_1_2_hdr.bin"`). La aplicación lo busca en dos sitios, tal como los organiza linux-firmware:

- la carpeta de firmware (`%APPDATA%\BlueCaster\firmware`)
- la subcarpeta del fabricante dentro de ella (`firmware\mediatek\`). El paso 6 define esa subcarpeta.

### Patrones {#patterns}

El ejemplo muestra cada uno de ellos; quite lo que su chip no necesite.

#### Confirmaciones {#acknowledgments}

- **Un comando, una confirmación**: envíe, inicie el temporizador y, en el estado de espera, acepte solo la confirmación de ese opcode. Es decir, un Command Complete, o un Command Status con estado 0 para un comando cuyo resultado llega después. Todo lo demás se ignora, para que una respuesta tardía no haga avanzar al cargador.
- **Confirmado con un evento de fabricante**: algunos chips responden a cada parte del firmware con su propio evento en lugar de un Command Complete.
  - Espere solo ese evento (su código y los parámetros que lo identifican).
  - En ese estado, ignore un Command Complete o un Command Status con estado 0 de ese comando, pero termine igualmente si cualquiera de los dos trae un estado de error.
  - El ejemplo trata un Command Complete y un Command Status como la misma confirmación. Por eso, para este patrón, su `on_event` necesita un `match` sobre el estado y el evento.
- **Un comando con dos respuestas** (una confirmación y después un evento de fabricante como «firmware iniciado»): use dos estados, el segundo con su propio temporizador. Los estados `Launching` y `Starting` del ejemplo lo hacen. Si el evento lleva un código de resultado, uno incorrecto termina el cargador con `Rejected(code)`.
- **Un estado de error** en un Command Complete o un Command Status termina el cargador con `Command { opcode, status }`.

#### Archivos {#files}

- **Varios archivos** (un parche y después una configuración): cargue y compruebe todos antes de enviar ninguno, y envíelos en orden. Nombre el último en `Loaded { firmware, .. }`; las líneas del registro nombran los demás.
- **Comprobar antes el archivo**: analice y compruebe el archivo entero antes de enviar nada (`BadFile` con el motivo), e indique exactamente qué archivo falta.

#### Temporización y estado {#timing-and-state}

- **Una pausa deliberada** (el controlador espera 100 ms antes del siguiente paso): añada un estado para la pausa y envíe `Timer(100)`. En ese estado, `on_timeout` envía el siguiente paso en lugar de fallar. En las pruebas, `SimRun::timeouts` también cuenta esas pausas.
- **Modo bootloader**: envíe `Bootloader(true)` antes del primer comando, incluso antes de comprobar la versión.
  - Si todo sale bien (`Loaded` y también `AlreadyRunning`), envíe `Bootloader(false)` justo antes de `Done`, para que la inicialización HCI funcione con normalidad.
  - Tras un fallo, deje activado el modo bootloader, ya que el chip sigue en su bootloader.
  - La función `finish()` del ejemplo lo hace.
- **Ya en ejecución**: si la versión o un registro muestran el firmware operativo, termine con `AlreadyRunning` enseguida. El adaptador conserva su firmware hasta que pierde la alimentación, y una segunda descarga puede fallar.
- **Solo su chip**: si el cargador cubre solo algunos chips de un fabricante, compruebe que el adaptador es uno de ellos antes de enviar nada. Use el propio registro de ID de chip, o los ID USB con `ControlRequest::device_descriptor()`. Si no lo es, termine con `Unsupported`.

#### Registro y límites {#logging-and-limits}

- **Registre** con nivel `info` lo que averigüe del chip (ID de chip, versión de la ROM, el archivo elegido). Esas líneas son lo que muestran los informes.
- No escriba nunca en la memoria flash ni en la OTP del chip, y lea archivos solo a través del `FileReader`.

## Paso 5: Probarlo con un controlador simulado {#step-5-test-it-against-a-simulated-controller}

Las pruebas usan `app/src/crates/bt-host/src/bringup/sim.rs`.

1. Escriba un pequeño chip simulado (`impl SimController`). El chip simulado responde a los comandos y a las transferencias de control como lo hizo el real en su captura. Responda a los comandos bulk en `bulk_command`.
2. `sim::run(&mut loader, &mut chip)` ejecuta el cargador exactamente como lo hace la aplicación, temporizador incluido.
3. Compruebe el resultado (`SimRun`). Contiene:
   - el desenlace
   - cada comando enviado, con su canalización (`commands[i].bulk`)
   - cada transferencia de control
   - el modo bootloader al final (`bootloader`)
   - cuántas veces venció el temporizador

`sim::command_complete`, `command_status`, `vendor_event`, `event` (cualquier código), `opcode` y `params` construyen y leen los bytes.

Cubra al menos, como hace el ejemplo:

- la descarga completa, comprobando los comandos enviados (cantidad, orden, tamaños, canalización)
- el modo bootloader al final de cada caso, si el cargador lo usa
- el firmware ya en ejecución
- un archivo que falta y un archivo dañado (sin enviar nada de él)
- un comando rechazado (estado de error), un controlador que no responde (tiempo de espera agotado) y cada espera que pueda agotarse
- una transferencia USB fallida, si el cargador usa alguna

Los bytes copiados de su captura son los mejores datos de prueba. Ejecute las pruebas con:

```bat
cargo test -p bt-host
```

## Paso 6: Integrarlo en la aplicación {#step-6-hook-it-into-the-app}

Estos son todos los archivos que hay que cambiar, tanto para un fabricante ya listado como no compatible (MediaTek, Qualcomm) como para uno nuevo.

- Para un fabricante nuevo, el compilador señala los `match` que necesitan su variante.
- Para todo lo demás, incluidos todos los cambios de un fabricante ya listado, solo sirve esta lista.

### ¿Un chip o todo el fabricante? {#one-chip-or-the-whole-vendor}

Un cargador suele cubrir solo algunos chips de un fabricante (el MT7921, pero no el MT7925). En ese caso, solo esos chips pueden dejar de ser "unsupported":

- Añada sus VID:PID a `LOADER_CHIPS` en `app/src/crates/bt-host/src/chips.rs` y deje el fabricante en `listed_chips_only()`.
- `chips::chip_supported(vendor, vid, pid)` y `chip_support_tag()` responden entonces por adaptador.
- De su respuesta dependen la etiqueta del nombre del adaptador, su nota en la pantalla **Adaptador**, si esa pantalla ofrece WinUSB y la advertencia de «no implementado».

Quite un fabricante de `listed_chips_only()` solo para un cargador que cubra todos sus chips (como el de Intel).

{: .note }
Mantenga los finales de línea de cada archivo: algunos archivos fuente usan CRLF y otros LF. Algunos editores y `sed -i` en Git Bash los reescriben sin avisar, y `cargo fmt` no los restaura. `git diff --stat` lo delata: un archivo que cambió en pocos sitios aparece con todas sus líneas cambiadas. En ese caso, vuelva a convertir el archivo (por ejemplo con el selector de final de línea de la barra de estado de VS Code) antes de hacer el commit.

### Detección {#detection}

En `app/src/crates/bt-host/src/chips.rs`:

1. `ChipVendor`: un fabricante nuevo recibe una variante (con una línea de documentación) y un brazo en `name()`. Para cualquier fabricante, actualice el comentario de documentación del enum (qué fabricantes tienen cargador) y la línea de documentación de la variante ("not supported").
2. Algunos chips: sus VID:PID en `LOADER_CHIPS`, y una prueba en el módulo del cargador de que su propia comprobación de chip (ID de chip, versión) acepta exactamente lo que dicen esas entradas. Todo el fabricante: quítelo de `listed_chips_only()`.
3. `vendor_for_usb()`: los VID USB del fabricante.
   - Un VID que también usan otros fabricantes debe comprobarse como `VID if pid == PID`, nunca entero. Esto incluye los módulos de portátil con el VID del fabricante del módulo (AzureWave 0x13D3, Foxconn 0x0489) y los VID compartidos como pid.codes 0x1209.
   - Cada VID listado aquí también hace que `is_bluetooth_vendor_vid` trate los dispositivos de ese fabricante como adaptadores Bluetooth.
   - Un VID:PID de la tabla Realtek de BTstack o de `OEM_TABLE` (ambas en `resolve_realtek_pid` de este archivo) se toma como Realtek antes de consultar a `vendor_for_usb`. Compruebe que el suyo no está en ninguna de las dos.
4. `company_name()`: el ID de empresa del Bluetooth SIG que devuelve Read Local Version, si aún no está.
5. Pruebas: `app/src/crates/bt-host/tests/chips.rs` (los VID:PID y la etiqueta).

### Abrir el adaptador {#opening-the-adapter}

- Los dispositivos de clase Bluetooth (clase E0/01/01) se abren sin cambios.
- Un chip que en su ROM indica una clase de fabricante (FF) también necesita sus VID:PID en `BUILTIN_VENDOR_CLASS` de `app/src/crates/core/src/adapter.rs`. La línea `usb.interfaces` del informe de sondeo muestra la clase.

### Iniciar el cargador {#starting-the-loader}

Hágalo como Intel (busque `intel_loader`):

6. `app/src/crates/bt-host/src/lib.rs`:
   - Añada un campo de `HostConfig` como `intel_loader`, con su valor predeterminado en `HostConfig::new`, la desestructuración en `BtHost::launch` y la línea de depuración.
   - Añada la rama de `BtHost::launch` que instala el transporte y llama a la función de inicio de la aplicación en lugar de `setup_hci_and_power_on`. Tome la rama solo cuando no se usa H4 (`&& !tcp`, como la de Intel): el controlador del emulador no es un chip real.
   - Se ejecuta un solo cargador por inicio. Si están activados los indicadores de dos fabricantes (los dos adaptadores con WinUSB), gana la primera rama, así que pruebe solo con su adaptador en WinUSB.
7. `app/src/crates/bt-host/src/app.rs`: una función `start_<vendor>_loader` como `start_intel_loader` (con `use crate::<vendor>;`). La función da al cargador `read_firmware_file(&dir, "<vendor>", name)` (el nombre de la subcarpeta como en linux-firmware) y llama a `start_loader`.
8. `app/src/crates/core/src/adapter.rs`, `configure()`:
   - Active el campo cuando un adaptador del fabricante con `chips::chip_supported(a.vendor, a.device.vid, a.device.pid)` tenga WinUSB y no esté en uso (como `config.intel_loader`, con el registro "in use by another program" de Intel para los demás).
   - Añada el campo a la línea de depuración `adapter:` de esa función.
   - La advertencia "firmware loading for this chip is not implemented" que hay debajo ya sigue a `chip_supported`.
9. `app/src/crates/core/src/service.rs`, `host_config()`: añada el campo a la línea de depuración.

### Lo que muestra la ventana {#what-the-window-shows}

10. `app/src/core/src/state.rs`, `vendor_note()`: un brazo con una clave nueva `firmware.vendor_<vendor>`, fuera del brazo `MediaTek | Qualcomm`, y su prueba.
    - Antes de ese brazo, la función devuelve `firmware.vendor_unsupported` para los chips que `chip_supported` rechaza, así que los demás chips del fabricante conservan esa nota.
    - La pantalla **Adaptador** ofrece WinUSB a todos los adaptadores cuya nota no sea `firmware.vendor_unsupported`.
11. `app/lang/*.json` (los 12 idiomas, en la misma línea en cada uno): la clave nueva, como la de Intel ("Intel adapter. …").
    - Si el texto nombra un botón o una carpeta, use las palabras de ese idioma en el mismo archivo (el botón de la carpeta de firmware es `firmware.open_folder`).
    - Todo el fabricante: quite su nombre de `firmware.vendor_unsupported`.
    - Algunos chips: deje ahí el nombre, ya que los demás chips del fabricante siguen mostrando ese texto.
12. `app/src/crates/ui-model/src/links.rs`: la página de firmware del fabricante (en `LINKS`, `firmware_url()` y `vendor_firmware_url()`, como la carpeta de linux-firmware de Intel), para que la pantalla **Adaptador** muestre de dónde obtener los archivos. Añada pruebas en el mismo archivo.
    - La pantalla **Adaptador** muestra la página solo para los adaptadores cuya nota no sea `firmware.vendor_unsupported`, así que los demás chips del fabricante no la reciben.

### Documentación {#docs}

13. La tabla de chips de `docs/setup.md` y `docs/*/setup.md` (todos los idiomas): añada una fila como la de Intel.
    - La fila nombra los chips que cubre, los archivos de firmware y dónde van: la carpeta de firmware (`%APPDATA%\BlueCaster\firmware`) o su subcarpeta `<vendor>`.
    - Nombre los botones de la ventana como los tiene el `app/lang/*.json` de cada idioma: `ui.nav.adapter` para la pantalla Adaptador, `firmware.open_folder` para el botón que abre esa carpeta.
    - Todo el fabricante: quítelo de la fila "Not supported". Algunos chips: deje ahí el fabricante y nombre los chips que siguen sin ser compatibles.
    - Añada el fabricante a la frase al principio de la sección Firmware ("Los adaptadores Intel, MediaTek MT79xx, Qualcomm y Broadcom pueden necesitar sus propios archivos de firmware").
14. [Hardware verificado](hardware) (`docs/hardware.md`) cuando alguien haya usado el adaptador.
15. La introducción de esta página (`docs/chip-support.md`, todos los idiomas), que nombra los fabricantes sin cargador (algunos chips: "the other <vendor> chips").

## Paso 7: Probarlo en el adaptador {#step-7-try-it-on-the-adapter}

1. Compile en la raíz del repositorio: `cargo build --release -p bluecaster-core-exe`.
2. Cierre la aplicación instalada (desde su icono de la bandeja).
3. Ejecute el núcleo desde la línea de comandos con una captura HCI:

   ```bat
   target\release\bluecaster-core.exe --cli -u 0e8d:7961 --scan 5 --hci-capture loader.pklg
   ```

4. Lea el registro: muestra cada paso. `loader.pklg` se abre en Wireshark con cada comando, evento y transferencia de control en orden.
5. Desconecte el adaptador (o apague el equipo) y vuelva a probar. La descarga tiene que funcionar con el chip en frío y no hacer nada cuando el firmware ya está en ejecución.

{: .note }
Con varios adaptadores en WinUSB, BlueCaster prefiere uno Realtek y aplica su configuración de chip, incluso con `-u`. Ponga **Adaptador > Chip Bluetooth** en **No Realtek**, o pruebe solo con su adaptador en WinUSB.

Después, pruebe con la ventana:

- Transmita un rato a unos auriculares.
- Compruebe que tanto **Reiniciar Bluetooth** como desconectar y volver a conectar el adaptador lo recuperan.
- Mientras se inicia el adaptador, la pantalla **Adaptador** muestra el estado del cargador debajo del estado de Bluetooth ("cargando 42%", o un fallo). En el modo de desarrollador, el estado sigue visible cuando el adaptador está listo, con sus nombres de `step()` y el resultado.

## Paso 8: Abrir el pull request {#step-8-open-the-pull-request}

Antes de abrirlo, ejecute estas comprobaciones en la raíz del repositorio (consulte [Compilación](building) para preparar el entorno). `cargo test` también comprueba su cambio de `links.rs` del paso 6 (punto 12).

```bat
cargo fmt --all
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
python tools/check_lang.py
```

`pwsh ./build.ps1 -Test` lo ejecuta todo.

- Clippy también comprueba los nombres: una variante de `State` llamada `PatchState` no pasa `enum_variant_names`; llámela `Patch`.
- `check_lang.py` puede informar de "long hints left" que ya estaban antes de su cambio. A usted solo le corresponde corregir los errores y las claves que faltan.
- Otros lugares mencionan de pasada MediaTek o Qualcomm como no compatibles (las pruebas de la interfaz, comentarios en `view/adapter.rs` y `probe.rs`, la opción «No Realtek»). Déjelos como están.

En el pull request:

- Báselo en la rama `develop-v*` actual.
- Indique qué adaptadores probó (producto, VID:PID, chip), en frío y en caliente, y adjunte un informe de sondeo y la captura HCI de una descarga.
- Indique de dónde proceden los datos del cargador.
