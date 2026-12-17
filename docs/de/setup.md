---
title: Einrichtung
layout: default
parent: Startseite
nav_order: 1
---

# Einrichtung
{: .no_toc }

## Inhalt
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Voraussetzungen

- **Windows 10 / 11** (x64 oder ARM64)
- **Ein USB-Bluetooth-Adapter für BlueCaster.** Am besten ein separater Dongle. Ein eingebauter USB-Adapter funktioniert auch, dann hat Windows aber kein eigenes Bluetooth mehr (siehe [Schritt 2](#winusb)).

BlueCaster weist dem Adapter den WinUSB-Treiber selbst zu, Sie brauchen also kein [Zadig](#zadig).

## BlueCaster installieren

Jedes [Release](https://github.com/SeiyaFunaokaJP/BlueCaster/releases) gibt es in zwei Varianten mit denselben Dateien.

| | Installationsprogramm | Portabel |
|:--|:--|:--|
| Datei (x64) | `BlueCaster-<version>-win64-setup.exe` | `BlueCaster-<version>-win64-portable.zip` |
| Datei (ARM64) | `BlueCaster-<version>-arm64-setup.exe` | `BlueCaster-<version>-arm64-portable.zip` |
| Starten | Startmenüeintrag **BlueCaster** | An beliebiger Stelle entpacken und `bluecaster.exe` starten |
| Updates | **Einstellungen > Updates > Jetzt aktualisieren** | Die App weist nur auf Updates hin |
| Speicherort der Programme | `%LOCALAPPDATA%\BlueCaster\` | Dort, wo Sie entpacken |

- Das Installationsprogramm braucht keine Administratorrechte und legt ein Deinstallationsprogramm an.
- Die portable Variante braucht `bluecaster.exe`, `bluecaster-core.exe` und `bluecaster-driver.exe` im selben Ordner.
- Beide Varianten speichern Einstellungen, Profile, Link Keys und Firmware in `%APPDATA%\BlueCaster`. Sie können also zwischen ihnen wechseln.

{: .warning }
Bei der Deinstallation wird `%APPDATA%\BlueCaster` gelöscht, es sei denn, Sie schalten **Benutzerdaten löschen** aus.

Umstieg von v1 oder 2.0.x (A2DP Windows Bridge)? Führen Sie das Installationsprogramm über der alten Version aus. Ihre Einstellungen und Kopplungen werden übernommen ([Details](upgrading#from-v1)).

## Schritt 1: Einrichtung beim ersten Start {#first-run}

Stecken Sie den USB-Bluetooth-Adapter ein und starten Sie BlueCaster. Der **Einrichtungsassistent** führt Sie in vier Schritten zur ersten Verbindung.

- Der Assistent öffnet sich, wenn es noch kein Audiogerät gibt oder keinen Adapter mit WinUSB.
- **Später einrichten** überspringt die restlichen Schritte. **Einstellungen > Erweitert > Einrichtung ausführen** öffnet den Assistenten erneut.

### 1. Adapter auswählen

- Fehlt Ihr Adapter, stecken Sie ihn ein und klicken Sie auf **Aktualisieren**.
- Adapter mit der Markierung **Nicht unterstützt** lassen sich nicht auswählen.

### 2. Treiber und Firmware

**Diesen Adapter einrichten** ersetzt den Treiber des Adapters durch WinUSB ([Schritt 2](#winusb)) und lädt die Realtek-Firmware herunter, die der Adapter braucht ([Firmware](#firmware)). Windows fragt nach Administratorrechten.

{: .warning }
Geräte, die Windows über diesen Adapter gekoppelt hat, etwa eine Tastatur oder Maus, funktionieren in Windows nicht mehr, solange BlueCaster den Adapter verwendet. **Diesen Adapter einrichten** nennt diese Geräte zuerst, und mit **Abbrechen** bleiben sie funktionsfähig. Geräte mit eigenem USB-Empfänger sind nicht betroffen.

### 3. Audiogeräte finden

1. Versetzen Sie das Audiogerät in den Kopplungsmodus. Die Suche startet automatisch.
2. Klicken Sie neben dem Gerät auf **Verbinden**, oder geben Sie seine Adresse ein und klicken Sie auf **Verwenden**.
3. BlueCaster speichert das Gerät mit dem Codec auf Automatisch (dem besten, den das Gerät unterstützt) und verbindet sich.

- **Gerät hinzufügen** trennt das aktuelle Gerät und sucht nach einem weiteren.
- **Kopplungen aus Windows übernehmen** übernimmt Geräte, die Windows über diesen Adapter gekoppelt hat ([Schritt 3](#headphones)).
- **Weiter** funktioniert auch ohne Gerät. Geräte können Sie später unter **Audiogeräte** hinzufügen.

#### Virtuelle Kabel

Neue Geräte verwenden das **Hi-Fi Cable** als Quelle, wenn es installiert ist, sonst VB-CABLE.

| Kabel | Empfohlen für | In der Einrichtung |
|:--|:--|:--|
| Hi-Fi Cable | Ton (geringste Verzögerung) | **Herunterladen** öffnet die Seite von VB-Audio |
| VB-CABLE | Das Mikrofon des Kopfhörers | **Installieren** lädt das Paket von VB-Audio herunter (1,3 MB) und installiert es |

- Erscheint die Abfrage nach Administratorrechten für VB-CABLE nicht, starten Sie Windows neu.
- Findet BlueCaster ein neues Kabel, wechseln Geräte mit **Standardgerät** zu diesem Kabel.

{: .note }
Beide Kabel sind Donationware von VB-Audio ([vb-cable.com](https://vb-cable.com/)). BlueCaster enthält VB-CABLE nicht, und Spenden gehen an VB-Audio. Unternehmen und andere Organisationen benötigen eine Lizenz pro Installation ([Lizenzierung](https://vb-audio.com/Services/licensing.htm)).

### 4. Allgemeine Einstellungen

Wählen Sie Design, Start-, Benachrichtigungs- und Update-Optionen, wie unter Einstellungen. Die erste Einrichtung schaltet **Mit Windows starten** und **Im Infobereich starten** ein.

## Schritt 2: WinUSB dem Adapter zuweisen {#winusb}

BlueCaster steuert den Adapter über WinUSB, den in Windows enthaltenen generischen USB-Treiber, direkt an. Mit einem **eigenen Adapter** funktioniert Ihr integriertes Bluetooth in Windows weiter.

**Diesen Adapter einrichten** im Assistenten erledigt das für Sie. Von Hand gehen Sie so vor:

1. Öffnen Sie die Seite **Adapter**.
2. Klicken Sie auf **Durch WinUSB-Treiber ersetzen** und bestätigen Sie die Abfrage nach Administratorrechten.
3. In der Treiberzeile steht jetzt **WinUSB**.

Steht in der Treiberzeile **Neu einstecken oder Windows neu starten**, ziehen Sie den Adapter ab und stecken Sie ihn wieder ein (bei einem eingebauten Adapter starten Sie Windows neu). Bis dahin schlägt das Verbinden mit `failed to initialize WinUSB (error 50)` fehl.

{: .warning }
Solange der Adapter WinUSB hat, kann das Windows-Bluetooth ihn nicht verwenden. Überlassen Sie BlueCaster einen eingebauten Adapter, hat der PC **überhaupt kein Windows-Bluetooth mehr** (keine Mäuse, Tastaturen oder anderen Audiogeräte), bis Sie den Treiber wiederherstellen.

### Den Adapter an Windows zurückgeben

**Originaltreiber wiederherstellen** auf der Seite **Adapter** gibt den Adapter an das Windows-Bluetooth zurück.

- Windows verwendet immer nur einen Bluetooth-Adapter gleichzeitig. Ist ein anderer Adapter aktiv, deaktivieren Sie ihn im Geräte-Manager und stecken Sie diesen Adapter ab und wieder ein.
- Kopfhörer, die Windows über diesen Adapter gekoppelt hatte, verbinden sich in Windows ohne erneutes Koppeln. BlueCaster übergibt den neuen Schlüssel an Windows.
- LE-Geräte (LE Audio) müssen Sie in Windows erneut koppeln. Im Entwicklermodus können Sie versuchen, auch LE-Schlüssel zu übergeben ([Erweiterte Funktionen](advanced#developer-debug)).

### Bei der Deinstallation

| Option | Wirkung | Standard |
|:--|:--|:--|
| **Den ursprünglichen Bluetooth-Treiber wiederherstellen** | Stellt jeden Adapter wieder her, den BlueCaster auf WinUSB umgestellt hat | Ein |
| **Benutzerdaten löschen** | Löscht Einstellungen, Codecs, Kopplungen und Firmware in `%APPDATA%\BlueCaster` | Ein |
| **VB-CABLE entfernen** | Erscheint, wenn VB-CABLE installiert ist | Aus, da andere Apps es nutzen können |
| **Hi-Fi Cable entfernen** | Erscheint, wenn das Hi-Fi Cable installiert ist | Aus, da andere Apps es nutzen können |

- Für Adapter, die mit Zadig eingerichtet wurden, ist **Den ursprünglichen Bluetooth-Treiber wiederherstellen** standardmäßig ausgeschaltet. Schalten Sie die Option ein, wählt Windows den Treiber für diese Adapter.
- Updates und eine stille Deinstallation (`/S`) behalten WinUSB und Ihre Benutzerdaten.

### Stattdessen Zadig verwenden {#zadig}

Ein WinUSB-Treiber von [Zadig](https://zadig.akeo.ie/) funktioniert genauso gut:

1. Wählen Sie in Zadig **Options > List All Devices**.
2. Wählen Sie Ihren USB-Bluetooth-Adapter aus.
3. Wählen Sie **WinUSB** und klicken Sie auf **Replace Driver**.

### Von Hand im Geräte-Manager {#device-manager}

Verwenden Sie den Geräte-Manager (Rechtsklick auf **Start**), wenn der Adapter in der Liste von BlueCaster fehlt oder eine Schaltfläche auf der Seite **Adapter** fehlschlägt. Für beide Aufgaben brauchen Sie Administratorrechte.

**Durch WinUSB-Treiber ersetzen**

1. Suchen Sie den Adapter unter **Bluetooth**. Mit **Ansicht > Geräte nach Verbindung** können Sie ihn leichter vom eingebauten Bluetooth unterscheiden.
2. Rechtsklick auf den Adapter > **Treiber aktualisieren** > **Auf meinem Computer nach Treibern suchen** > **Aus einer Liste verfügbarer Treiber auf meinem Computer auswählen**.
3. Fragt Windows nach einem Gerätetyp, wählen Sie **USB-Geräte**.
4. Deaktivieren Sie **Kompatible Hardware anzeigen**, wählen Sie als Hersteller und als Modell **WinUsb-Gerät**, klicken Sie auf **Weiter** und bestätigen Sie.
5. Starten Sie BlueCaster neu oder öffnen Sie die Seite **Adapter** erneut.

**Den ursprünglichen Treiber wiederherstellen**

1. Rechtsklick auf den Adapter unter **USB-Geräte** > **Gerät deinstallieren**. Stammt der Treiber von Zadig, aktivieren Sie zusätzlich **Versuchen, den Treiber für dieses Gerät zu entfernen**.
2. Ziehen Sie den Adapter ab und stecken Sie ihn wieder ein. Windows installiert seinen eigenen Treiber.
3. Zeigt der Adapter danach ein gelbes Warnzeichen (zum Beispiel Code 31), wählen Sie **Treiber aktualisieren** > **Auf meinem Computer nach Treibern suchen** > **Aus einer Liste verfügbarer Treiber auf meinem Computer auswählen** > **Generischer Bluetooth-Adapter**.

## Schritt 3: Kopfhörer finden {#headphones}

Versetzen Sie die Kopfhörer in den Kopplungsmodus und klicken Sie unter **Audiogeräte** auf **Geräte suchen**. Die Suche läuft 30 Sekunden lang. Im Assistenten läuft die Suche, bis ein Gerät verbunden ist.

### Die Adresse von Hand eingeben

Findet die Suche die Kopfhörer nicht, geben Sie ihre Bluetooth-Adresse unter **Manuell:** ein und klicken Sie auf **Verwenden**. Jedes übliche Format funktioniert, etwa `AA:BB:CC:DD:EE:FF` oder `AABBCCDDEEFF`.

Die Adresse von Kopfhörern, die mit Windows gekoppelt sind, finden Sie unter **Einstellungen > Bluetooth und Geräte**: Klicken Sie auf das Gerät und dann auf **Eigenschaften**.

### Kopplungen aus Windows übernehmen

Kopfhörer, die Windows über diesen Adapter gekoppelt hat, können diese Kopplung behalten.

- **Kopplungen aus Windows übernehmen** im Assistenten listet sie auf. Übernommene Geräte verbinden sich ohne Kopplungsmodus.
- Windows fragt nach Administratorrechten.
- **Trotzdem hinzufügen** koppelt ein solches Gerät erneut als neues Gerät.

Neue Kopfhörer starten mit dem Codec auf **Automatisch** und dem Systemton als Quelle. Alles Weitere finden Sie unter [Verwendung](usage).

---

## Firmware (Realtek-Adapter) {#firmware}

Adapter mit Realtek-Chip (etwa der TP-Link UB500) brauchen die Firmware von Realtek. CSR-Adapter brauchen keine. Zu anderen Chips siehe [Empfohlene Adapter](#adapters).

{: .note }
Ohne Firmware lässt sich ein Realtek-Adapter trotzdem öffnen und wirkt in Ordnung, aber Verbinden oder Streamen schlägt fehl. Ein Adapter behält geladene Firmware, bis er keinen Strom mehr hat. Das Entfernen der Dateien wirkt daher erst nach einem Neustart oder erneuten Einstecken.

### In der App (geführter Download)

Die Seite **Adapter** und der Assistent zeigen den Firmwarestatus an:

| Status | Bedeutung |
|:--|:--|
| **Firmware OK** | Die Firmwaredateien sind vorhanden |
| **Keine Realtek-Dateien nötig** | Der Chip steht auf **Nicht Realtek** |
| **Firmware nicht gefunden** | Dateien fehlen. Der Status nennt ihre Namen |

**Firmware herunterladen** lädt die Dateien von linux-firmware (kernel.org), prüft sie und speichert sie im Firmware-Ordner. Die Dateien sind nicht Teil von BlueCaster und werden nur heruntergeladen, wenn Sie es veranlassen.

### Manueller Download

1. **Downloadseite öffnen** öffnet [linux-firmware/rtl_bt](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/rtl_bt). Laden Sie die Firmware- und Config-`.bin`-Dateien für Ihren Chip herunter (etwa `rtl8761bu_fw.bin` und `rtl8761bu_config.bin`).
2. **Firmware-Ordner öffnen** öffnet `%APPDATA%\BlueCaster\firmware`. Legen Sie beide Dateien dort ab.

{: .note }
Diese proprietären Realtek-Dateien stammen aus dem Projekt linux-firmware. Die Bedingungen für die Weitergabe finden Sie in [WHENCE](https://git.kernel.org/pub/scm/linux/kernel/git/firmware/linux-firmware.git/tree/WHENCE).

### RTL8761B mit dem Windows-Treiber von Realtek

Ist der Windows-Treiber von Realtek installiert, braucht ein RTL8761B-Adapter (etwa der TP-Link UB500) keinen Download. BlueCaster verwendet die Firmware des Treibers.

Um stattdessen die Dateien im Firmware-Ordner zu laden, wählen Sie im Firmware-Bereich des Adapters **Eigene Firmware verwenden**. Mit **Firmware des Treibers verwenden** wechseln Sie zurück.

### Andere Hersteller

Bei anderen Herstellern zeigt ein Etikett, woher die Firmware kommt:

| Etikett | Hersteller | Hinweise |
|:--|:--|:--|
| **Aus dem Treiber von MediaTek** | MediaTek | Den Windows-Treiber des Herstellers installiert lassen |
| **Aus dem Treiber von Qualcomm** | Qualcomm | Den Windows-Treiber des Herstellers installiert lassen |
| **Aus dem WLAN-Treiber** | Marvell | WLAN eingeschaltet lassen |
| **Aus dem Firmware-Ordner** | Intel | Siehe [Details zu Intel](#intel-details) |
| **Optional** | Broadcom | Siehe [Details zu Broadcom](#broadcom-details) |
| **Nicht nötig** | CSR, Barrot, Actions, Realtek RTL8761C | |

Nach dem Laden steht auf dem Etikett **Geladen** oder **Nicht geladen**.

### Einstellung Bluetooth-Chip

Die Liste **Bluetooth-Chip** auf der Seite **Adapter** legt fest, ob BlueCaster Realtek-Firmware hochlädt:

| Auswahl | Bedeutung |
|:--------|:----------|
| **Automatisch** (Standard) | Wählt den Chip für bekannte Realtek-Adapter. Andere Adapter erhalten keine Realtek-Firmware |
| **Nicht Realtek** | Lädt nie Realtek-Firmware hoch |
| **RTL8761BU**, **RTL8822CU**, ... | Für einen Realtek-Adapter, den Automatisch nicht erkennt, etwa ein OEM-Produkt |
| **Custom** | Überträgt `custom_fw.bin` und `custom_config.bin` aus dem Firmware-Ordner statt der chipeigenen Dateien. Nur für Realtek-Adapter, die von Automatisch erkannt werden |

{: .warning }
Wählen Sie für einen Adapter ohne Realtek-Chip weder einen Realtek-Chip noch **Custom**. Der Adapter startet dann möglicherweise nicht.

---

## Empfohlene Adapter {#adapters}

USB-Bluetooth-Adapter ab Bluetooth 5.0 eignen sich am besten für hohe Bitraten wie bei LDAC. [Geprüfte Hardware](hardware) listet die Adapter und Kopfhörer, die Nutzer ausprobiert haben.

| Chipsatz | Beispielprodukte | Firmware | Hinweise |
|:---------|:-----------------|:---------|:---------|
| Realtek | TP-Link UB500, RTL8761BU | Aus dem Treiber von Realtek, oder [herunterladen](#firmware) | Am besten getestet |
| Realtek | RTL8852BD (`0BDA:B853`), RTL8852BT, RTL8922A | Aus dem Windows-Treiber von Realtek, oder die im Protokoll genannte Datei | Noch nicht auf der Hardware getestet |
| Realtek | RTL8761C-Dongles (ASUS USB-BT540, USB-BT600, Edimax `7392:F611`) | Keine nötig | Funktioniert sofort |
| Realtek | RTL8922D | – | Nicht unterstützt ([beim Hinzufügen helfen](chip-support)) |
| CSR | CSR8510-Dongles | Keine nötig | Funktioniert sofort |
| Barrot | Dongles mit Bluetooth 5.3 / 5.4 / 6.0 (`33FA:0001`, `33FA:0010`, `33FA:0012`) | Keine nötig | Bisher zwei Nutzerberichte |
| Barrot | Dongles mit Bluetooth 6.0 (`33FA:0013`, `33FA:0014`) | Keine nötig | Noch nicht auf der Hardware getestet |
| Marvell | Microsoft Surface Pro / Surface Book (88W8897) | Aus dem WLAN-Treiber: WLAN eingeschaltet lassen | Noch nicht auf der Hardware getestet |
| Actions | ATS2851-Dongles (`10D7:B012`) | Keine nötig | Noch nicht auf der Hardware getestet |
| Broadcom | ASUS BT400 (BCM20702), andere BCM20702 / BCM20703 / BCM43142 | Optionaler Patch ([Details](#broadcom-details)) | Funktioniert ohne den Patch |
| Intel | 7260 / 3160 / 7265 / 3165 / 3168 / 8260 / 8265 / 9260 / AX200 / AX201 / AX210 / AX211 | `ibt-*.sfi` + `ibt-*.ddc` ([Details](#intel-details)) | Das Auslesen der Dateien aus dem Intel-Treiber ist noch nicht auf der Hardware getestet |
| MediaTek | MT7925, MT7927, MT7922, MT7921, MT7902 (AMD RZ717, RZ738, RZ616, RZ608) | `BT_RAM_CODE_MT*_hdr.bin` aus dem Treiber von MediaTek, oder aus linux-firmware `mediatek/` | Der MT7927 ist noch nicht auf der Hardware getestet |
| MediaTek | MT7663 | Patch-Datei aus dem Treiber von MediaTek, oder die im Protokoll genannte Datei | Noch nicht auf der Hardware getestet |
| Qualcomm | QCA61x4, QCA9377, WCN6855 (FastConnect 6900), WCN785x (FastConnect 7800) | Aus dem Treiber von Qualcomm, oder aus linux-firmware `qca/` | Noch nicht auf der Hardware getestet |
| Qualcomm Atheros | AR3012 und andere AR30xx (ältere Laptops) | Aus dem Treiber von Qualcomm Atheros, oder die im Protokoll genannten Dateien | Noch nicht auf der Hardware getestet |
| MediaTek, Qualcomm | MT7935, MT7630, MT7650, QCA6290 | – | Nicht unterstützt ([beim Hinzufügen helfen](chip-support)) |

Dateien aus linux-firmware oder aus dem Protokoll gehören in den Firmware-Ordner.

### Zwischen mehreren Adaptern wählen

BlueCaster verwendet den ersten Adapter mit WinUSB, den es findet. Um einen anderen zu verwenden, klicken Sie auf der Seite **Adapter** auf seiner Karte auf **Diesen Adapter verwenden**.

### Details zu Broadcom {#broadcom-details}

- Ist der Windows-Treiber von Broadcom installiert, lädt BlueCaster den Patch aus diesem Treiber hoch. Eine PatchRAM-Datei `.hcd` im Firmware-Ordner hat Vorrang.
- Schlägt der Patch fehl, fordert BlueCaster Sie auf, den Adapter neu einzustecken, und lässt den Patch danach weg.
- Der Treiber-Patch ist noch nicht auf der Hardware getestet.

### Details zu Intel {#intel-details}

- Nach einem Kaltstart braucht der Adapter die Dateien `ibt-*.sfi` und `ibt-*.ddc`, die das Protokoll nennt.
- BlueCaster liest sie aus dem Windows-Treiber von Intel, wenn er installiert ist. Andernfalls legen Sie die Dateien aus linux-firmware `intel/` in den Firmware-Ordner.
- 7260 / 3160 / 7265 / 3165 / 3168 brauchen keine Dateien.
