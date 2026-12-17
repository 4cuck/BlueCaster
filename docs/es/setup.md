---
title: Instalación
layout: default
parent: Inicio
nav_order: 1
---

# Instalación
{: .no_toc }

## Contenido
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Requisitos previos {#prerequisites}

- **Windows 10 / 11** (x64 o ARM64)
- **Un adaptador Bluetooth USB para BlueCaster.** Lo mejor es un adaptador aparte. Un adaptador USB integrado también sirve, pero entonces Windows se queda sin Bluetooth propio (consulte el [Paso 2](#winusb)).

BlueCaster asigna el controlador WinUSB desde la propia aplicación, así que no necesita [Zadig](#zadig).

## Instalar BlueCaster {#installing-bluecaster}

Cada [versión](https://github.com/SeiyaFunaokaJP/BlueCaster/releases) se publica en dos formatos con los mismos archivos.

| | Instalador | Portable |
|:--|:--|:--|
| Archivo (x64) | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| Archivo (ARM64) | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| Cómo se inicia | Entrada **BlueCaster** del menú Inicio | Extráigalo en cualquier carpeta y ejecute `bluecaster.exe` |
| Actualizaciones | **Configuración > Actualizaciones > Actualizar ahora** | La aplicación solo avisa |
| Ubicación de los programas | `%LOCALAPPDATA%\BlueCaster\` | Donde lo extraiga |

- El instalador no necesita derechos de administrador y añade un desinstalador.
- La versión portable necesita `bluecaster.exe`, `bluecaster-core.exe` y `bluecaster-driver.exe` en la misma carpeta.
- Ambos formatos guardan la configuración, los perfiles, las claves de enlace y el firmware en `%APPDATA%\BlueCaster`, así que puede cambiar de uno a otro.

{: .warning }
La desinstalación elimina `%APPDATA%\BlueCaster`, salvo que desactive **Eliminar los datos de usuario**.

¿Actualiza desde la v1 o la 2.0.x (A2DP Windows Bridge)? Ejecute el instalador sobre la versión anterior. La configuración y los emparejamientos se conservan ([detalles](upgrading#from-v1)).

## Paso 1: Configuración inicial {#first-run}

Conecte el adaptador Bluetooth USB e inicie BlueCaster. El **Asistente de configuración** le lleva hasta la primera conexión en cuatro pasos.

- El asistente se abre cuando aún no hay ningún dispositivo de audio o ningún adaptador con WinUSB.
- **Configurar más tarde** omite el resto. **Configuración > Avanzado > Ejecutar la configuración inicial** vuelve a abrir el asistente.

### 1. Elegir el adaptador {#1-choose-the-adapter}

- Si falta su adaptador, conéctelo y pulse **Actualizar**.
- Los adaptadores marcados como **No compatible** no se pueden elegir.

### 2. Controlador y firmware {#2-driver-and-firmware}

**Preparar este adaptador** reemplaza el controlador del adaptador por WinUSB ([Paso 2](#winusb)) y descarga el firmware de Realtek que necesite ([Firmware](#firmware)). Windows solicita permiso de administrador.

{: .warning }
Los dispositivos que Windows emparejó a través de este adaptador, como un teclado o un ratón, dejan de funcionar en Windows mientras BlueCaster usa el adaptador. **Preparar este adaptador** los muestra primero, y **Cancelar** los mantiene en funcionamiento. Los dispositivos con su propio receptor USB no se ven afectados.

### 3. Encontrar los dispositivos de audio {#3-find-your-audio-devices}

1. Ponga el dispositivo de audio en modo de emparejamiento. La búsqueda empieza automáticamente.
2. Pulse **Conectar** junto al dispositivo, o escriba su dirección y pulse **Usar**.
3. BlueCaster guarda el dispositivo con el códec en Automático (el mejor que admite el dispositivo) y se conecta.

- **Añadir un dispositivo** desconecta el dispositivo actual y busca otro.
- **Importar emparejamientos de Windows** trae los dispositivos que Windows emparejó a través de este adaptador ([Paso 3](#headphones)).
- **Siguiente** funciona también sin dispositivo. Puede añadir dispositivos más tarde en **Dispositivos de audio**.

#### Cables virtuales {#virtual-cables}

Los dispositivos nuevos usan como origen el **Hi-Fi Cable** si está instalado y, si no, VB-CABLE.

| Cable | Recomendado para | En el asistente |
|:--|:--|:--|
| Hi-Fi Cable | El sonido (añade el menor retardo) | **Descargar** abre la página de VB-Audio |
| VB-CABLE | El micrófono de los auriculares | **Instalar** descarga e instala el paquete de VB-Audio (1,3 MB) |

- Si no aparece la solicitud de permisos de administrador para VB-CABLE, reinicie Windows.
- Cuando BlueCaster encuentra un cable nuevo, los dispositivos con **Dispositivo predeterminado** pasan a usar ese cable.

{: .note }
Ambos cables son donationware de VB-Audio ([vb-cable.com](https://vb-cable.com/)). BlueCaster no incluye VB-CABLE, y las donaciones van a VB-Audio. Las empresas y otras organizaciones necesitan una licencia por instalación ([licencias](https://vb-audio.com/Services/licensing.htm)).

### 4. Configuración general {#4-general-settings}

Elija el tema y las opciones de inicio, notificaciones y actualizaciones, igual que en Configuración. La primera configuración activa **Iniciar con Windows** e **Iniciar en la bandeja**.

## Paso 2: Asignar WinUSB al adaptador {#winusb}

BlueCaster controla el adaptador directamente mediante WinUSB, el controlador USB genérico incluido en Windows. Con un **adaptador dedicado**, el Bluetooth integrado sigue funcionando en Windows.

**Preparar este adaptador**, en el asistente, lo hace por usted. Para hacerlo a mano:

1. Abra la pantalla **Adaptador**.
2. Haga clic en **Reemplazar por el controlador WinUSB** y confirme la solicitud de permisos de administrador.
3. La línea del controlador indica ahora **WinUSB**.

Si la línea del controlador muestra **Reconecte o reinicie Windows**, desconecte el adaptador y vuelva a conectarlo (si es un adaptador integrado, reinicie Windows). Hasta entonces, la conexión falla con `failed to initialize WinUSB (error 50)`.

{: .warning }
Mientras el adaptador tiene WinUSB, el Bluetooth de Windows no puede usarlo. Si cede a BlueCaster un adaptador integrado, **el PC se queda sin Bluetooth de Windows** (ni ratones, ni teclados, ni otros dispositivos de audio) hasta que restaure su controlador.

### Devolver el adaptador a Windows {#giving-the-adapter-back-to-windows}

**Restaurar el controlador original**, en la pantalla **Adaptador**, devuelve el adaptador al Bluetooth de Windows.

- Windows usa un solo adaptador Bluetooth a la vez. Si hay otro adaptador activo, deshabilítelo en el Administrador de dispositivos y vuelva a conectar este.
- Los auriculares que Windows tenía emparejados a través de este adaptador se conectan en Windows sin volver a emparejarlos. BlueCaster pasa la clave nueva a Windows.
- Los dispositivos LE (LE Audio) deben volver a emparejarse en Windows. El modo de desarrollador puede intentar pasar también las claves LE ([Opciones avanzadas](advanced#developer-debug)).

### Al desinstalar {#when-you-uninstall}

| Opción | Qué hace | Predeterminado |
|:--|:--|:--|
| **Restaurar el controlador Bluetooth original** | Restaura cada adaptador al que BlueCaster asignó WinUSB | Activada |
| **Eliminar los datos de usuario** | Elimina la configuración, los códecs, los emparejamientos y el firmware de `%APPDATA%\BlueCaster` | Activada |
| **Quitar VB-CABLE** | Aparece cuando VB-CABLE está instalado | Desactivada, porque otras aplicaciones pueden usarlo |
| **Quitar Hi-Fi Cable** | Aparece cuando el Hi-Fi Cable está instalado | Desactivada, porque otras aplicaciones pueden usarlo |

- Para los adaptadores configurados con Zadig, **Restaurar el controlador Bluetooth original** está desactivada de forma predeterminada. Si la activa, Windows elige su controlador.
- Las actualizaciones y una desinstalación silenciosa (`/S`) conservan WinUSB y los datos de usuario.

### Usar Zadig en su lugar {#zadig}

Un controlador WinUSB instalado con [Zadig](https://zadig.akeo.ie/) funciona igual de bien:

1. En Zadig, elija **Options > List All Devices**.
2. Seleccione su adaptador Bluetooth USB.
3. Seleccione **WinUSB** y haga clic en **Replace Driver**.

### A mano en el Administrador de dispositivos {#device-manager}

Use el Administrador de dispositivos (clic derecho en **Inicio**) si el adaptador no aparece en la lista de BlueCaster o falla un botón de la pantalla **Adaptador**. Ambas tareas requieren permisos de administrador.

**Reemplazar por el controlador WinUSB**

1. Busque el adaptador en **Bluetooth**. **Ver > Dispositivos por conexión** ayuda a distinguirlo del Bluetooth integrado.
2. Haga clic derecho en el adaptador > **Actualizar controlador** > **Buscar controladores en mi equipo** > **Elegir en una lista de controladores disponibles en el equipo**.
3. Si Windows pide un tipo de dispositivo, elija **Dispositivos de bus serie universal**.
4. Desmarque **Mostrar hardware compatible**, elija **Dispositivo WinUsb** como fabricante y como modelo, haga clic en **Siguiente** y confirme.
5. Reinicie BlueCaster o vuelva a abrir la pantalla **Adaptador**.

**Restaurar el controlador original**

1. En **Dispositivos de bus serie universal**, haga clic derecho en el adaptador > **Desinstalar el dispositivo**. Si el controlador vino de Zadig, marque también **Intentar quitar el controlador de este dispositivo**.
2. Desconecte el adaptador y vuelva a conectarlo. Windows instala su propio controlador.
3. Si después el adaptador muestra una marca amarilla (por ejemplo, el código 31), elija **Actualizar controlador** > **Buscar controladores en mi equipo** > **Elegir en una lista de controladores disponibles en el equipo** > **Adaptador Bluetooth genérico**.

## Paso 3: Encontrar los auriculares {#headphones}

Ponga los auriculares en modo de emparejamiento y pulse **Buscar dispositivos** en **Dispositivos de audio**. La búsqueda dura 30 segundos. En el asistente, la búsqueda continúa hasta que se conecta un dispositivo.

### Escribir la dirección a mano {#entering-the-address-by-hand}

Si la búsqueda no encuentra los auriculares, escriba su dirección Bluetooth en **Manual:** y haga clic en **Usar**. Sirve cualquier formato habitual, como `AA:BB:CC:DD:EE:FF` o `AABBCCDDEEFF`.

Para ver la dirección de unos auriculares emparejados con Windows, abra **Configuración > Bluetooth y dispositivos**, haga clic en el dispositivo y después en **Propiedades**.

### Importar emparejamientos de Windows {#importing-pairings-from-windows}

Los auriculares que Windows emparejó a través de este adaptador pueden conservar ese emparejamiento.

- **Importar emparejamientos de Windows**, en el asistente, los muestra. Los dispositivos importados se conectan sin modo de emparejamiento.
- Windows solicita permiso de administrador.
- **Añadir de todos modos** vuelve a emparejar un dispositivo así como dispositivo nuevo.

Los auriculares nuevos empiezan con el códec en **Automático** y el audio del sistema como origen. Consulte [Uso](usage) para todo lo demás.

---

## Firmware (adaptadores Realtek) {#firmware}

Los adaptadores basados en Realtek (como el TP-Link UB500) necesitan el firmware de Realtek. Los adaptadores CSR no necesitan ninguno. Para otros chips, consulte [Adaptadores recomendados](#adapters).

{: .note }
Sin el firmware, un adaptador Realtek se abre igualmente y parece estar bien, pero la conexión o la transmisión fallan. Un adaptador conserva el firmware cargado hasta que pierde la alimentación, así que quitar los archivos no tiene efecto hasta que se reinicie el PC o se vuelva a conectar el adaptador.

### En la aplicación (descarga guiada) {#in-the-app-guided-download}

La pantalla **Adaptador** y el asistente muestran el estado del firmware:

| Estado | Significado |
|:--|:--|
| **Firmware correcto** | Los archivos de firmware están en su sitio |
| **No necesita archivos de Realtek** | El chip está en **No Realtek** |
| **Firmware no encontrado** | Faltan archivos. El estado indica sus nombres |

**Descargar firmware** descarga los archivos de linux-firmware (kernel.org), los comprueba y los guarda en la carpeta de firmware. Los archivos no forman parte de BlueCaster y solo se descargan cuando usted lo pide.

### Descarga manual {#manual-download}

1. **Abrir página de descarga** abre [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt). Descargue los archivos `.bin` de firmware y de configuración de su chip (como `rtl8761bu_fw.bin` y `rtl8761bu_config.bin`).
2. **Abrir carpeta de firmware** abre `%APPDATA%\BlueCaster\firmware`. Coloque allí ambos archivos.

{: .note }
Estos archivos propietarios de Realtek proceden del proyecto linux-firmware. Consulte [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE) para conocer las condiciones de redistribución.

### RTL8761B con el controlador de Windows de Realtek {#rtl8761b-with-realteks-windows-driver}

Si el controlador de Windows de Realtek está instalado, un adaptador RTL8761B (como el TP-Link UB500) no necesita ninguna descarga. BlueCaster usa el firmware del controlador.

Para cargar en su lugar los archivos de la carpeta de firmware, seleccione **Usar firmware personalizado** en el recuadro de firmware del adaptador. **Usar el firmware del controlador** vuelve atrás.

### Otros fabricantes {#other-vendors}

En los adaptadores de otros fabricantes, una etiqueta indica de dónde viene el firmware:

| Etiqueta | Fabricante | Notas |
|:--|:--|:--|
| **Del controlador de MediaTek** | MediaTek | Mantenga instalado el controlador de Windows del fabricante |
| **Del controlador de Qualcomm** | Qualcomm | Mantenga instalado el controlador de Windows del fabricante |
| **Del controlador Wi-Fi** | Marvell | Mantenga el Wi-Fi activado |
| **De la carpeta de firmware** | Intel | Consulte [Detalles de Intel](#intel-details) |
| **Opcional** | Broadcom | Consulte [Detalles de Broadcom](#broadcom-details) |
| **No necesario** | CSR, Barrot, Actions, Realtek RTL8761C | |

Después de la carga, la etiqueta indica **Cargado** o **No cargado**.

### Opción Chip Bluetooth {#bluetooth-chip-setting}

La lista **Chip Bluetooth** de la pantalla **Adaptador** decide si BlueCaster carga firmware de Realtek:

| Opción | Significado |
|:-------|:--------|
| **Automático** (predeterminado) | Elige el chip de los adaptadores Realtek conocidos. Los demás adaptadores no reciben firmware de Realtek |
| **No Realtek** | No carga nunca firmware de Realtek |
| **RTL8761BU**, **RTL8822CU**, ... | Para un adaptador Realtek que Automático no reconoce, como un producto OEM |
| **Custom** | Carga `custom_fw.bin` y `custom_config.bin` de la carpeta de firmware en lugar de los archivos propios del chip. Solo para adaptadores Realtek que reconoce Automático |

{: .warning }
No elija un chip Realtek ni **Custom** para un adaptador que no sea Realtek. Es posible que el adaptador no llegue a iniciarse.

---

## Adaptadores recomendados {#adapters}

Los adaptadores USB Bluetooth 5.0+ funcionan mejor con tasas de bits altas como las de LDAC. [Hardware verificado](hardware) recoge los adaptadores y auriculares que han probado los usuarios.

| Chipset | Productos de ejemplo | Firmware | Notas |
|:--------|:-----------------|:---------|:------|
| Realtek | TP-Link UB500, RTL8761BU | Del controlador de Realtek, o [descárguelo](#firmware) | El más probado |
| Realtek | RTL8852BD (`0BDA:B853`), RTL8852BT, RTL8922A | Del controlador de Windows de Realtek, o el archivo que indica el registro | Aún no se ha probado en hardware real |
| Realtek | Adaptadores RTL8761C (ASUS USB-BT540, USB-BT600, Edimax `7392:F611`) | No necesita | Funcionan sin más |
| Realtek | RTL8922D | – | No compatible ([ayude a añadir uno](chip-support)) |
| CSR | Adaptadores CSR8510 | No necesita | Funcionan sin más |
| Barrot | Adaptadores Bluetooth 5.3 / 5.4 / 6.0 (`33FA:0001`, `33FA:0010`, `33FA:0012`) | No necesita | Por ahora, dos informes de usuarios |
| Barrot | Adaptadores Bluetooth 6.0 (`33FA:0013`, `33FA:0014`) | No necesita | Aún no se ha probado en hardware real |
| Marvell | Microsoft Surface Pro / Surface Book (88W8897) | Del controlador Wi-Fi: mantenga el Wi-Fi activado | Aún no se ha probado en hardware real |
| Actions | Adaptadores ATS2851 (`10D7:B012`) | No necesita | Aún no se ha probado en hardware real |
| Broadcom | ASUS BT400 (BCM20702), otros BCM20702 / BCM20703 / BCM43142 | Parche opcional ([detalles](#broadcom-details)) | Funciona sin el parche |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc` ([detalles](#intel-details)) | La lectura de los archivos desde el controlador de Intel aún no se ha probado en hardware real |
| MediaTek | MT7925, MT7927, MT7922, MT7921, MT7902 (AMD RZ717, RZ738, RZ616, RZ608) | `BT_RAM_CODE_MT*_hdr.bin` del controlador de MediaTek, o de `mediatek/` de linux-firmware | El MT7927 aún no se ha probado en hardware real |
| MediaTek | MT7663 | El archivo de parche del controlador de MediaTek, o el archivo que indica el registro | Aún no se ha probado en hardware real |
| Qualcomm | QCA61x4, QCA9377, WCN6855 (FastConnect 6900), WCN785x (FastConnect 7800) | Del controlador de Qualcomm, o de `qca/` de linux-firmware | Aún no se ha probado en hardware real |
| Qualcomm Atheros | AR3012 y otros AR30xx (portátiles antiguos) | Del controlador de Qualcomm Atheros, o los archivos que indica el registro | Aún no se ha probado en hardware real |
| MediaTek, Qualcomm | MT7935, MT7630, MT7650, QCA6290 | – | No compatibles ([ayude a añadir uno](chip-support)) |

Los archivos de linux-firmware, o los que indica el registro, van en la carpeta de firmware.

### Elegir entre varios adaptadores {#choosing-between-several-adapters}

BlueCaster usa el primer adaptador con WinUSB que encuentra. Para usar otro, pulse **Usar este adaptador** en su tarjeta, en la pantalla **Adaptador**.

### Detalles de Broadcom {#broadcom-details}

- BlueCaster carga el parche del controlador de Windows de Broadcom, si está instalado. Un archivo PatchRAM `.hcd` en la carpeta de firmware tiene prioridad.
- Si falla el parche, BlueCaster le pide que vuelva a conectar el adaptador y después omite el parche.
- El parche del controlador aún no se ha probado en hardware real.

### Detalles de Intel {#intel-details}

- Tras un arranque en frío, el adaptador necesita los archivos `ibt-*.sfi` e `ibt-*.ddc` que indica el registro.
- BlueCaster los lee del controlador de Windows de Intel, si está instalado. Si no, coloque en la carpeta de firmware los archivos de `intel/` de linux-firmware.
- Los 7260 / 3160 / 7265 / 3165 / 3168 no necesitan archivos.
