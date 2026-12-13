---
title: Architektur
layout: default
parent: Startseite
nav_order: 4
---

# Architektur
{: .no_toc }

## Inhalt
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Überblick

BlueCaster bringt hochwertige Bluetooth-Codecs auf Windows, ohne einen Kerneltreiber zu benötigen.

- **Codecs**: LHDC V5, LDAC, aptX Adaptive, aptX HD, aptX Low Latency, aptX, Opus, AAC, SBC XQ und SBC, dazu LC3 über LE Audio (experimentell).
- **Bluetooth-Stack von Windows**: unterstützt für A2DP nur SBC, klassisches aptX und AAC (nur unter Windows 11). BlueCaster ergänzt die übrigen Codecs.
- **Transport**: **BTstack + WinUSB**. Alles läuft im Benutzermodus, daher ist keine Treibersignatur nötig.
- **Sprache**: BlueCaster 2.0 ist in Rust geschrieben.
  - Die C-Bibliotheken, die sich nicht ersetzen lassen (BTstack und die Codec-Encoder), werden aus dem Quellcode kompiliert und über kleine FFI-Crates aufgerufen.
  - Alles andere ist Rust, auch der SBC-Encoder.

## Prozesse

BlueCaster läuft als bis zu drei Programme:

| Programm | Läuft | Aufgabe |
|:---------|:------|:--------|
| `bluecaster-core.exe` | Solange BlueCaster läuft (gestartet vom Fenster, vom Startmenü oder über **Mit Windows starten**) | Bluetooth, Audioaufnahme und Kodierung, Profile und Einstellungen, das Symbol im Infobereich und sein Menü, der IPC-Server. `--cli` führt denselben Kern stattdessen in einer Konsole aus |
| `bluecaster.exe` | Nur solange ein Fenster offen ist (beendet sich 3 Minuten nach dem Schließen des letzten Fensters) | Das Hauptfenster und das Flyout im Infobereich (Rust, GPUI). Hat keinen eigenen Zustand |
| `bluecaster-driver.exe` | Kurz, mit Administratorrechten (UAC), für eine Treiberänderung oder einen Schlüsselimport | Weist einem Adapter WinUSB zu, stellt den vorherigen Treiber des Adapters wieder her oder liest die Link Keys, die das Windows-Bluetooth für einen Adapter gespeichert hat (`windows-keys`). Beendet sich danach |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TB
    ui["bluecaster.exe:<br>Fenster und Flyout<br>im Infobereich<br>(GPUI)"]
    src["Windows-Audio:<br>System-Loopback /<br>virtuelles Gerät / eine App"]
    subgraph core["bluecaster-core.exe"]
        ctl["Menü im Infobereich /<br>IPC-Server / CLI (--cli)"] --> svc["Kerndienst:<br>Verbindungszustandsautomat,<br>Codec-Auswahl, Profile,<br>Neuverbindung"]
        svc --> cap["WASAPI-Aufnahme"]
        cap -- PCM --> enc["Encoder-Pipeline:<br>LDAC / aptX-Familie / LHDC V5 /<br>Opus / AAC / SBC"]
        enc --> bt["BTstack:<br>HCI / L2CAP / AVDTP /<br>A2DP / AVRCP"]
    end
    ui <-->|"Named Pipe pro Benutzer"| ctl
    src --> cap
    bt -->|"WinUSB (nusb)"| usb["USB-Bluetooth-Adapter<br>(WinUSB-Treiber)"]
    usb -. Bluetooth .-> hp["Kopfhörer / Lautsprecher"]
    usb -.-|SetupAPI| drv["bluecaster-driver.exe<br>(mit Administratorrechten):<br>WinUSB zuweisen / wiederherstellen,<br>Link Keys von Windows lesen"]
```

- **Der Kern ist kein Windows-Dienst.**
  - Der Kern ist ein gewöhnlicher Prozess des angemeldeten Benutzers, weil der WASAPI-Loopback den Ton aus der Sitzung dieses Benutzers aufnimmt.
  - Ein Mutex pro Sitzung lässt nur eine Instanz zu. Ein erneuter Start des Kerns öffnet das Fenster.
- **Der Infobereich gehört zum Kern.**
  - Das Rechtsklickmenü des Symbols (Öffnen, die ersten 10 Geräte, Trennen, Beenden) öffnet sich sofort, ohne das Fenster zu starten.
  - Ein Linksklick öffnet das Flyout oder das Hauptfenster, je nach Einstellungen.
- **Das Fenster zeigt nur an.**
  - Das Fenster erhält einen Snapshot des Kernzustands und danach jede Änderung.
  - Wird das Fenster geschlossen oder stürzt es ab, läuft der Ton weiter.
  - Beim Schließen wird das Fenster nur ausgeblendet, daher öffnet es sich über den Infobereich sofort wieder.
- **Die Befehlszeile verwendet denselben Kern.** `bluecaster-core.exe --cli` führt den Kern ohne Infobereich und IPC aus. Der Emulatortest läuft auf diese Weise.

## Transport: BTstack + WinUSB

BlueCaster umgeht den Bluetooth-Stack von Windows vollständig und kommuniziert direkt mit einem USB-Bluetooth-Adapter.

- **WinUSB**: der von Microsoft signierte generische USB-Treiber.
- **BTstack**: ein Bluetooth-Stack mit offenem Quellcode (nicht kommerzielle Lizenz). BTstack implementiert HCI, L2CAP, AVDTP und A2DP im Benutzermodus.

**Vorteile**:
- Keine Kosten für eine Treibersignatur
- Kein Testsignaturmodus erforderlich
- Secure Boot muss nicht deaktiviert werden
- Der gesamte Code läuft im Benutzermodus (einfacheres Debugging)

**Nachteile**:
- Erfordert einen eigenen USB-Bluetooth-Adapter (getrennt vom integrierten Bluetooth von Windows)
- Solange der Adapter WinUSB verwendet, kann das Windows-Bluetooth ihn nicht nutzen
- Der USB-Adapter findet Geräte per Suche (GAP Inquiry), oder der Benutzer gibt die Adresse eines Geräts von Hand ein

**Funktionsweise**:
1. Der Benutzer weist einem USB-Bluetooth-Adapter WinUSB zu, in der App (**Adapter > Durch WinUSB-Treiber ersetzen**, siehe [Treiberzuweisung](#driver-assignment)) oder mit Zadig
2. Das Crate `hci-transport` öffnet den Adapter über WinUSB mit `nusb` und verbindet ihn als HCI-Transport mit BTstack
3. BTstack sendet HCI-Befehle, um den Bluetooth-Controller zu initialisieren
4. Bei Realtek-, Intel- und Broadcom-Adaptern lädt BlueCaster bei Bedarf Firmware hoch
5. BTstack baut eine ACL-Verbindung auf und öffnet L2CAP-Kanäle (PSM 0x0019)
6. Die AVDTP-Signalisierung ermittelt die SEPs der Gegenseite und handelt die Codecs aus
7. Das kodierte Audio wird als AVDTP-Medienpakete über L2CAP gesendet

```mermaid
sequenceDiagram
    participant App as BlueCaster (BTstack)
    participant Ad as USB-Adapter
    participant Sink as Kopfhörer
    App->>Ad: Öffnen über WinUSB,<br>HCI Reset / Init
    opt Realtek, Intel, Broadcom
        App->>Ad: Firmware-Upload
    end
    App->>Sink: ACL-Verbindung
    Note over App,Sink: SSP Just Works bei der ersten Verbindung<br>(Link Key gespeichert)
    App->>Sink: L2CAP-Kanal, PSM 0x0019<br>(AVDTP-Signalisierung)
    App->>Sink: AVDTP DISCOVER / GET_CAPABILITIES
    Sink-->>App: Stream-Endpunkte und Codecs
    App->>Sink: SET_CONFIGURATION<br>(gewählter Codec), OPEN, START
    loop Während des Streamings
        App->>Sink: AVDTP-Medienpakete über L2CAP
    end
```

### Wiederherstellungsschritte für USB

Der USB-Transport übernimmt die Wiederherstellungsschritte, die echte Adapter schon in v1 brauchten. So findet die nächste Sitzung einen Controller im Ruhezustand vor:

- Setzt beim Öffnen des Adapters die Event- und ACL-Pipes zurück
- Wiederholt einen fehlgeschlagenen Event-Lesevorgang
- Versieht HCI-Befehle mit einer Zeitüberschreitung
- Sendet beim Schließen des Adapters HCI Reset, außer an einen Controller, der noch in seinem Bootloader ist

## Crate-Struktur

Der Code ist ein Cargo-Workspace (`Cargo.toml` im Wurzelverzeichnis des Repositorys) in fünf Schichten.

- Jede Schicht hängt nur von den Schichten unter ihr ab.
- **Bibliotheken**: `app/src/crates/`.
- **Programme**: `app/src/core`, `app/src/ui` und `app/src/driver`.
- Das übernommene Crate `aptx-adaptive` ist eine Pfadabhängigkeit von `codec` und gehört nicht zum Workspace.
- Nur die `*-sys`-Crates und `win-sys` dürfen `unsafe`-Code enthalten. Alle anderen Crates haben `#![forbid(unsafe_code)]`.

| Schicht | Crate | Aufgabe |
|:--------|:------|:--------|
| 1. FFI | `btstack-sys` | Baut BTstack mit `cc` (MSVC), handgeschriebene FFI-Deklarationen und sichere Wrapper, `btstack_config.h`. BTstack darf nur auf dem Thread seiner Run Loop aufgerufen werden. Das `!Send`-Token `Stack` stellt das sicher |
| 1. FFI | `ldac-sys`, `openaptx-sys`, `fdkaac-sys`, `lhdcv5-sys`, `opus-sys`, `lc3-sys` | Bauen die C-Encoder und stellen sie bereit. Ein Crate pro Bibliothek, damit die Lizenzen getrennt bleiben |
| 1. FFI | `win-sys` | Win32-APIs ohne Rust-Bibliothek: MMCSS, das Standard-Audiogerät (IPolicyConfig), die WLAN-API (AFH), Energiebenachrichtigungen, der Run-Schlüssel, Medientasten, die DACL der Pipe, Rechteerhöhung, die WinUSB-Treiberzuweisung (SetupAPI) und das Windows-Bluetooth (seine Funkmodule, gekoppelten Geräte und Link Keys) |
| 2. Bausteine | `hci-transport` | HCI über USB („H2“) mit `nusb` und H4 über TCP zu einem virtuellen Controller (`tools/emu`) |
| 2. Bausteine | `aptx-adaptive` | Der aptX-Adaptive-Encoder in Rust (übernommen aus AKS-Logic/aptx-adaptive-linux, MIT) |
| 2. Bausteine | `codec` | Der Trait `Encoder`, der SBC-Encoder (Rust-Portierung des Encoders aus Bluedroid), sichere Wrapper der C-Encoder, Auswertung der Codec Information und die Codec-Wahl |
| 2. Bausteine | `audio-capture` | WASAPI-Aufnahme (Crate `wasapi`): System-Loopback, virtuelles Gerät, eine Anwendung (Prozess-Loopback); Geräte- und App-Listen, Testton, Lautstärke pro App (Lautstärkemixer) |
| 2. Bausteine | `pcm-link` | PCM zwischen zwei Prozessen: ein sperrfreier Ringpuffer im gemeinsamen Speicher und ein Weck-Event |
| 2. Bausteine | `voice-link` | Der Ton des Headset-Mikrofons (Entwicklermodus): Mono-PCM an das gewählte Ausgabegerät (WASAPI), die heruntergemischte Aufnahme für die Gegenrichtung und die Sprachcodecs CVSD / mSBC / LC3-SWB über SCO-Nutzdaten |
| 2. Bausteine | `le-audio` | LE Audio: die Logik ohne BTstack oder Windows (Assigned Numbers, LTV, PDUs von PACS / ASCS, Presets, die Modelle für CSIP / VCP / MCP / CCP) |
| 3. Engine | `session-host` | Führt die sitzungsgebundenen Aufgaben (Gerätelisten, Aufnahme, Wiedergabe) hinter einer Fassade aus, `SessionHost`: entweder im Prozess des Kerns oder im Sitzungsagenten (`--session-agent`) über eine Named Pipe |
| 3. Engine | `bt-host` | Führt BTstack auf einem eigenen Thread aus, gesteuert durch Befehle und typisierte Ereignisse: GAP, A2DP Source, AVRCP, SDP, RFCOMM-Kanäle für das Passthrough (`rfcomm.*`), Link Keys, die SDP-Dienste eines Geräts, AFH, Laden der Firmware und Chip-Loader (`bringup`), die Chip-Abfrage und Chip-Skripte, HCI-Aufzeichnung (`.pklg`), LE Audio (`le/`) |
| 3. Engine | `pipeline` | PCM-Ringpuffer, Formatumwandlung, Downmix, Kodierung, Mediennutzdaten, Taktung, ABR |
| 4. Kern | `bluecaster-core` (Verzeichnis `core`) | Der Zustandsautomat, Neuverbindungen, Energiesparmodus / Fortsetzen, Profile, Einstellungen und die Migration von v1, Lautstärke-Sync, die Stummschaltung der Ausgabe, Updateprüfung, Download der Realtek-Firmware, der Client für den Empfängertest, Statistik, Herstellerprotokolle (`vendor/`) |
| 4. Kern | `ipc` | Die Protokolltypen, die Kern und Fenster gemeinsam nutzen (serde; TypeScript-Typen mit `ts-rs` generiert), und die Rahmung auf der Pipe |
| 4. Kern | `ui-model` | Die Logik des Fensters ohne das Fenster: der Zustand des Kerns aus Sicht des Fensters, Übersetzungen, Formatierung und die Regeln der Seiten. Ein einfaches `cargo test` deckt alles davon ab |
| 4. Kern | `ui-host` | Die Aufgaben des Fensterprozesses ohne Oberfläche: die Verbindung zum Kern, In-App-Updates (Signaturen mit `minisign-verify` geprüft), das Dienst-Add-on, die Einzelinstanz-Prüfung und das Protokoll |
| 5. Programme | `bluecaster-core-exe` (`app/src/core`) | `bluecaster-core.exe`: Kern, Infobereich (`tray-icon` auf einer `tao`-Ereignisschleife), IPC-Server, `--cli` |
| 5. Programme | `bluecaster-ui` (`app/src/ui`) | `bluecaster.exe`: die Seiten, Steuerelemente und das Design, gebaut auf GPUI (`gpui-kit`), sowie das Fenster des Flyouts im Infobereich |
| 5. Programme | `bluecaster-driver` (`app/src/driver`) | `bluecaster-driver.exe`: das Hilfsprogramm mit Administratorrechten |

## Audiopfad und Threads

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    out["Systemaudio-Ausgabe<br>(Loopback / virtuelles Gerät / eine App)"]
    out --> cap["Thread capture:<br>WASAPI, ereignisgesteuert (meist float32, 44,1–96 kHz)"]
    cap -->|"sperrfreier<br>Ringpuffer (PCM)"| enc["Thread encode:<br>Umwandlung, Downmix, Encoder,<br>Mediennutzdaten + RTP-Header, ABR"]
    enc -->|"sperrfreier<br>Ringpuffer (Pakete)"| stack["Thread bt-runloop: BTstack → AVDTP → L2CAP → HCI"]
    stack --> usb["hci-transport → WinUSB → USB-Bluetooth-Adapter → Funk"]
    usb -.-> hp["Kopfhörer / Lautsprecher"]
```

| Thread | Priorität | Aufgabe |
|:-------|:----------|:--------|
| capture | MMCSS "Audio" | Liest WASAPI; füllt stille Abschnitte mit Stille auf |
| encode | MMCSS "Pro Audio" | Wandelt PCM in das Eingangsformat des Encoders um, kodiert ganze Encoder-Blöcke (der Rest wartet auf die nächste Runde) und packt Frames in Mediennutzdaten. Arbeitet in Runden von etwa 10 ms, damit die Pakete gleichmäßig gesendet werden |
| bt-runloop | -- | Die Run Loop von BTstack. Sendet ein wartendes Paket, sobald L2CAP senden kann. Bei jedem neu eingereihten Paket verwirft die Sendewarteschlange (64 Pakete) Pakete, die 100 ms (350 ms, wenn der Adapter keine Pakete verwirft) gewartet haben, die ältesten zuerst. Nur die Pakete des Medienkanals sind verwerfbar (flushable): Der Adapter verwirft eines, das er nicht innerhalb von 100 ms zustellen konnte |
| USB | -- | WinUSB-Übertragungen: drei laufende Lesevorgänge auf jeder IN-Pipe (Events, ACL-Daten), ein Schreiber für Befehle und einer für ACL-Daten (bis zu 8 laufende Übertragungen) |
| core | Normal | Zustandsautomat, IPC (tokio; die Warteschlangen des RFCOMM-Passthrough pro Verbindung), Einstellungen, Statistik (4 Hz), Updateprüfung |

- **Keine Speicherreservierung, keine Sperren**: Sobald ein Stream läuft, reserviert der Audiopfad keinen Speicher und setzt keine Sperren.
- **Statistik**: atomare Zähler, die der Kern viermal pro Sekunde liest.
- **Zugriff auf BTstack**: BTstack ist nicht threadsicher. Andere Threads schicken ihm daher Befehle, die auf dem Thread bt-runloop ausgeführt werden.

## Kern und IPC

Das Fenster kommuniziert mit dem Kern über die Named Pipe des Benutzers `\\.\pipe\bluecaster-<user SID>`. Die DACL der Pipe lässt nur diesen Benutzer zu. Nachrichten sind JSON-Frames mit vorangestellter Länge.

### Verbindungsablauf

1. Das Fenster sendet `hello { protocol, client }`.
   - Ein Kern mit einer anderen Protokollversion antwortet mit `reject`. Das Fenster meldet dann, dass die beiden Programme aus verschiedenen Versionen stammen.
   - Andernfalls antwortet der Kern mit `welcome { protocol, server, features }`. `features` nennt Erweiterungen des Protokolls (`rfcomm`).
2. Der Kern sendet einen `snapshot`: seinen gesamten Zustand (Adapter, Geräte, Stream, Profile, Einstellungen, Update) und eine Revisionsnummer.
3. Danach sendet der Kern `event`s mit den Änderungen. Fehlt dem Fenster eine Revision, fordert das Fenster einen neuen Snapshot an.
4. Jede Aktion ist ein `request { id, method, params }`, beantwortet mit einer `response { id, result | error }`. Die Methodengruppen sind `state.*`, `stream.*`, `device.*`, `profile.*`, `settings.*`, `adapter.*`, `audio.*`, `diag.*`, `receiver.*`, `rfcomm.*` und `app.*`.

### Fehler, Abonnements und andere Clients

- **Andere Programme** verwenden dieselbe Pipe; siehe [Integration (IPC)](integration).
- **Alter Pipe-Name**: Vor 3.0.0 hieß die Pipe `\\.\pipe\a2dpwb-<user SID>`. Der Kern bedient diesen Namen noch mindestens 6 Monate nach 3.0.0.
- **Fehler** sind Codes mit Parametern (zum Beispiel `adapter.driver_missing`), keine Texte. Das Fenster übersetzt sie und zeigt die Lösung direkt neben der Meldung.
- **Häufig aktualisierte Daten** (Verbindungsqualität, Protokoll) werden nur gesendet, solange eine Seite sie abonniert hat.

### Zustandsautomat der Verbindung

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Connecting: Start
    Connecting --> Streaming: Stream gestartet
    Connecting --> Idle: gestoppt
    Connecting --> Error: Fehler bei Init /<br>Verbindung / Codec
    Streaming --> Reconnecting: Verbindung verloren
    Reconnecting --> Streaming: wieder verbunden
    Reconnecting --> Error: Neuverbindung<br>fehlgeschlagen
    Streaming --> Idle: Stopp
    Error --> Connecting: erneut starten
```

| Situation | Versuche |
|:----------|:---------|
| Fehlgeschlagener Verbindungsaufbau | Bis zu 3 |
| Abgebrochene Verbindung | Bis zu 3 |
| Abgebrochene Verbindung nach einem Neustart des Stacks (nach dem Energiesparmodus oder wenn ein Adapter nicht mehr reagierte) | Bis zu 10 |

Wechselt der PC in den Energiesparmodus, stoppt der Kern BTstack, ohne den Verbindungsverlust als Fehler zu zählen. Nach dem Aufwachen verbindet sich der Kern erneut.

## Treiberzuweisung {#driver-assignment}

Windows 8 und neuer enthalten den von Microsoft signierten WinUSB-Treiber (`winusb.inf`). `bluecaster-driver.exe` macht über SetupAPI dasselbe wie im Geräte-Manager „Treiber aktualisieren > Aus einer Liste auswählen > WinUsb Device“:

1. Den Adapter über seine Geräteinstanz-ID öffnen.
2. Einen Wert `DeviceInterfaceGUIDs` in seine `Device Parameters` schreiben, damit WinUSB eine Geräteschnittstelle für ihn registriert.
3. Das Modell „WinUsb Device“ aus `%SystemRoot%\INF\winusb.inf` auswählen und mit `DiInstallDevice` installieren.
   - Der mitgelieferte Treiber ist signiert, daher wird kein Zertifikat installiert.
   - Zadig / libwdi signieren dagegen eine erzeugte INF mit einem selbst signierten Zertifikat.
4. **Wiederherstellen**: das Gerät entfernen (`DiUninstallDevice`) und neu erkennen lassen.
   - Windows wählt dann wieder den am besten bewerteten Treiber (normalerweise `BthUSB` oder den Treiber des Herstellers).
   - Der vorherige Treiber des Adapters wird im Einstellungsordner (`driver\`) gespeichert und nach der Wiederherstellung mit dem Ergebnis verglichen.
   - `restore --records <folder>` stellt alle gespeicherten Adapter in einem einzigen Lauf mit Administratorrechten wieder her. Das Deinstallationsprogramm nutzt das nach einer Rückfrage.

**Rechteerhöhung**:
- Der Kern läuft nie als Administrator.
- Für eine Zuweisung oder Wiederherstellung startet der Kern das Hilfsprogramm mit einer UAC-Abfrage (`ShellExecuteEx` "runas") und liest dessen JSON-Ergebnis.
- Das Auflisten der Adapter und ihrer Treiber benötigt keine Administratorrechte.

```mermaid
sequenceDiagram
    participant Core as bluecaster-core
    participant Drv as bluecaster-driver (mit Administratorrechten)
    participant Win as Windows (SetupAPI)
    Core->>Drv: Start mit UAC-Abfrage
    alt Zuweisen
        Drv->>Win: DeviceInterfaceGUIDs<br>in Device Parameters
        Drv->>Win: winusb.inf<br>(WinUsb Device) installieren
    else Wiederherstellen
        Drv->>Win: Gerät entfernen und neu aufzählen
        Win->>Win: wählt seinen besten Treiber wieder
    end
    Drv-->>Core: Ergebnis (JSON)
```

## Wichtige Module

### Codec-Wahl (`codec::caps`)

`codec::caps` liest, was die Gegenseite anbietet, und entscheidet, mit welchem Codec, welcher Abtastrate und welcher Qualität gestreamt wird.

- **Fähigkeiten der Gegenseite**: wertet die standardisierten Elemente für SBC und AAC sowie die Hersteller-Codecs aus.
  - aptX LL wird unter beiden Vendor IDs erkannt.
  - aptX Adaptive wird für R1- und R2-Senken erkannt und ist nur mit 48 kHz Stereo nutzbar.
- **Codec-Wahl**: Automatisch nimmt den Codec mit der höchsten Klangqualität, den die Gegenseite anbietet.
  - Bietet die Gegenseite einen angeforderten Codec nicht an, tritt der Codec an seine Stelle, den Automatisch wählen würde. Profile weichen immer so aus (seit Issue #86). Die Befehlszeile weicht nur mit `--fallback` aus und meldet sonst einen Fehler.
  - Ein Codec, der auf seiner Karte gewählt wurde, obwohl die Gegenseite ihn nicht anbietet (`codec_forced` des Profils), wird trotzdem angefordert, ohne Ausweichen (`RemoteCaps::forcing`).
  - Ein Codec, dessen Karte mehr anbietet, als die Gegenseite aufführt (`unlisted_options`), wird aus `RemoteCaps::unlisted` konfiguriert.
- **Einstellung für die automatische Auswahl** (`auto_codec`, Codecs > Automatisch den unterstützten Codec mit der höchsten Qualität wählen): Solange die Einstellung eingeschaltet ist, streamt jedes A2DP-Profil wie Automatisch mit dessen Standardeinstellungen.
  - Seit Schema 5 eine Einstellung für alle Geräte.
  - Das Profil des Geräts behält seinen gewählten Codec für den Fall, dass die Einstellung ausgeschaltet wird.
- **Codec-Reihenfolge**: folgt der Reihenfolge, die der Benutzer durch Ziehen der Karten des Geräts festgelegt hat (`codec_order` des Profils; `codec::AutoOrder`, leer für höchste Klangqualität zuerst).
  - Die Reihenfolge gilt für die Wahl von Automatisch und für das Ausweichen eines gewählten Codecs, auch bei automatischer Auswahl.
  - FastStream, Opus 05 und SSC werden nie automatisch gewählt und sind nie Ausweichcodec.
- **Abtastrate der aptX-Familie**: 44,1 oder 48 kHz, aus den Raten, die die Gegenseite meldet. WASAPI rechnet die Aufnahme um.
  - aptX Adaptive verwendet 48 kHz. 96 kHz verwendet es, wenn 96 kHz gewählt ist, die Qualität Hoch ist und die Senke R2 ist und 96 kHz aufführt.
- **Abtastrate auf Automatisch** (auch bei automatischer Auswahl): fordert 48 kHz an. Führt die Senke 48 kHz nicht auf, nimmt die Auswahl jedes Codecs die beste aufgeführte Rate (Issue #86: nicht die höchste aufgeführte Rate und nicht die Mischrate von Windows).
- **Qualität**: Die Qualität des Profils wird den Stufen zugeordnet, die der Codec anbietet (`Quality::for_codec`, Issue #86):

  | Codec | Qualitäten |
  |:------|:----------|
  | LDAC | Hoch / Mittel (`sq`) / Niedrig (`mq`) |
  | LHDC V5 | Hoch / Mittel-hoch (`mhq`) / Mittel (`sq`) / Niedrig (`mq`) |
  | aptX Adaptive | Hoch / Niedrige Latenz |
  | Jeder andere Codec | Hoch (die höchste Bitrate, die das Gerät annimmt) |

  Eine Qualität, die der Codec nicht mehr hat (Standard / Mobil bei aptX Adaptive, die niedrigeren Stufen von AAC), läuft als Hoch.
- **Gespeicherte Fähigkeiten**: Für jeden Codec, den das Gerät angeboten hat, speichert `codec::caps`, was das Gerät aufführt (`KnownCodecs.caps`: Abtastraten, Bittiefen, maximale Bitrate; `RemoteCaps::listed_*`). Die Codec-Einstellungen bieten dann nur diese Werte an. Den Bitpool-Bereich von SBC hat BlueCaster schon vorher gespeichert.

<details markdown="1">
<summary>Umstieg von den 2.0.2-Betas</summary>

Die 2.0.2-Betas hatten eine Codec-Reihenfolge für alle Geräte, `auto_order` in settings.json. Diese Einstellung wird jetzt ignoriert.

</details>

### Bluetooth-Host (`bt-host`)

**Aufgaben**:

- **Stack**
  - BTstack mit dem USB- (oder TCP-)HCI-Transport auf einem eigenen Thread ausführen
  - Stream-Endpunkte registrieren: Hersteller-Codecs (LDAC, aptX HD, aptX, aptX LL, LHDC V5, FastStream, Opus, Opus 05, aptX Adaptive, SSC) sowie SBC (auch von SBC XQ verwendet) und AAC: insgesamt 12 (BTstacks `MAX_NR_AVDTP_STREAM_ENDPOINTS`)
  - SDP-Einträge registrieren: A2DP Source, AVRCP Controller, AVRCP Target und HFP Audio Gateway (nur für den Akkustand und nur, solange diese Einstellung eingeschaltet ist)
- **Verbindungen**
  - SSP-Kopplung verwalten (Just Works, General Bonding; Link Keys werden gespeichert)
  - Eine halboffene Verbindung nach einer Zeitüberschreitung beim Verbinden abbauen, damit erneute Versuche funktionieren
  - Einen fehlgeschlagenen Verbindungsaufbau wiederholen (bis zu 3 Versuche) und die Ursachen unterscheiden: keine Antwort, stumme Verbindung, Gegenseite hat die Verbindung beendet, Authentifizierung
  - Einen Link Key, den das Gerät nicht mehr kennt, verwerfen und erneut koppeln
  - GAP Inquiry für die Gerätesuche
- **Audiosteuerung und Verbindungsqualität**
  - AVRCP Absolute Volume und die Tasten der Kopfhörer
  - AFH-Host-Kanalklassifizierung sowie RSSI- / AFH-Werte für die Anzeige der Verbindungsqualität
- **Laden der Firmware**
  - Realtek und Broadcom über die Chipsatztreiber von BTstack
  - Intel (Legacy- und TLV-Bootloader) in Rust über die gemeinsame Chip-Loader-Schnittstelle (`bringup`)
  - Die Seite Adapter zeigt den Fortschritt an, während der Adapter startet
- **Entwicklermodus**
  - Die Chip-Abfrage: wie ein Adapter auf standardisierte Lesebefehle antwortet, als JSON-Bericht in `logs\probe\`
  - Chip-Skripte: als Text geschriebene Anfragen, die auf einem Adapter mit WinUSB laufen
  - Die SDP-Dienste, die ein verbundenes Gerät aufführt
- **HCI-Aufzeichnung** (`.pklg`), einschließlich des Verbindungsaufbaus, wenn die Aufzeichnung während einer Verbindung beginnt

**Wichtige verwendete BTstack-APIs**:
- `a2dp_source_create_stream_endpoint()` — Codec-Endpunkte registrieren
- `a2dp_source_establish_stream()` — Mit der A2DP-Senke verbinden
- `a2dp_source_set_config_other()` — Herstellerspezifischen Codec konfigurieren
- `a2dp_source_stream_send_media_payload_rtp()` — Kodiertes Audio mit einem RTP-Header senden (LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus)
- `a2dp_source_stream_send_media_packet()` — Rohe Medienpakete ohne RTP-Header senden (aptX, aptX LL, FastStream) oder mit dem eigenen RTP-Header von BlueCaster (aptX Adaptive)

### Audioaufnahme (`audio-capture`)

Nimmt den Ton in Echtzeit über die Windows Audio Session API auf.

- **Quellen**: System-Loopback des Standardausgabegeräts, Loopback eines gewählten (virtuellen) Geräts oder Prozess-Loopback einer Anwendung und ihrer untergeordneten Prozesse (Windows 10 Build 19041 oder neuer)
- **Format**: liefert das Mixformat des Geräts im gemeinsamen Modus (meist float32). Die Pipeline wandelt es für den Encoder um.
- **Modus Anwendung**: wartet, bis die Anwendung läuft, und nimmt sie nach einem Neustart wieder auf
- **Lautstärke pro App** (`mixer`): stellt Lautstärke und Stummschaltung einer App auf der Standardausgabe ein, wie der Lautstärkemixer von Windows.
  - Die Lautstärke einer Sitzung wirkt sich auf die Loopback-Aufnahme aus.
  - Das gilt auch, wenn der Kern diese Ausgabe während eines Streams mit System-Loopback stummschaltet (`bluecaster-core::mute_output`).

### Herstellerprotokolle (`bluecaster-core::vendor`)

Manche Ohrhörer bieten einen Codec oder eine Bitrate erst an, nachdem die App des Herstellers über den RFCOMM-Dienst der Ohrhörer einen Modus eingeschaltet hat. Ein Modul pro Hersteller erledigt das über die Verbindung von BlueCaster und erkennt die Ohrhörer an der Hersteller-ID in ihrem Device-ID-Eintrag. Nach dem Gerätenamen richtet sich das Modul nie, weil der Benutzer ihn ändern kann.

| Hersteller | Läuft, wenn | Was das Modul tut |
|:-------|:----------|:---------------------|
| **Huawei / Honor** | Ein Profil LDAC verlangt und die Ohrhörer LDAC nicht aufführen. Nie bei Automatisch | Schaltet den Modus „Klangqualität zuerst“ der Ohrhörer ein und verbindet sich neu. Erscheint LDAC danach immer noch nicht, schaltet das Modul den Modus bei Ohrhörern, bei denen er vorher aus war, wieder aus |
| **OPPO** | LHDC V5 streamt (gewählt oder durch Automatisch) | Fordert einmal Hi-Res an und verbindet sich einmal neu, um zu lesen, was die Ohrhörer danach aufführen. Das Ergebnis wird bei den Codecs des Geräts (`device_codecs.json`) gespeichert, bis `device.forget_codecs` es löscht |

Unter Entwickler > Stream > Hersteller legen Sie fest, wann jedes Modul läuft (Automatisch, Immer, Nie). Dort finden Sie auch die eigenen Optionen des Herstellers.

### Kopplungen (`link_keys`, `win-sys::bt_keys`)

- **Link Keys** werden in `link_keys.txt` gespeichert.
- **Aus Windows übernehmen**: Beim Hinzufügen von Geräten kann der Kern die Schlüssel übernehmen, die das Windows-Bluetooth für den Adapter gespeichert hat, den BlueCaster jetzt verwendet.
  - `bluecaster-driver.exe windows-keys` liest sie (eine UAC-Abfrage).
  - Schlüssel, die BlueCaster schon hat, bleiben erhalten.
  - Übernommene Audiogeräte werden unter ihrem Namen in Windows gespeichert.
- **Der Entwicklermodus** zeigt den Link Key eines Geräts und die SDP-Dienste, die das Gerät aufführt.

#### Verschlüsselung der Schlüsseldateien

- Die Schlüsseldateien in `pairing\` (Link Keys, LE-Bonds, koordinierte Sets, von Windows übernommene LE-Schlüssel, ersetzte Schlüssel von Windows) sind mit DPAPI für den Windows-Benutzer verschlüsselt (`win-sys::dpapi`).
- Andere Benutzer können sie nicht lesen, und auf einen anderen PC kopiert sind sie ebenfalls unlesbar.
- Klartextdateien früherer Versionen werden gelesen und verschlüsselt neu geschrieben.
- Eine Datei, die sich nicht entschlüsseln lässt, bleibt als `<name>.undecryptable` erhalten, und ihre Geräte werden neu gekoppelt.
- Den LE-TLV von BTstack verwaltet BlueCaster selbst (der `TlvStore` von `btstack-sys`, mit dem Inhalt, den `btstack_tlv_windows` geschrieben hat).
- `keys_for_windows.json`, das der Helfer mit Administratorrechten beim Wiederherstellen liest, bleibt Klartext, weil der Helfer als anderer Administrator laufen kann. Die Datei wird gelöscht, sobald der Helfer beendet ist.

### Audio-Encoder

| Encoder | Bibliothek | Bitrate | Merkmale |
|---------|------------|---------|----------|
| LHDC V5 | lhdcv5-enc (C-Portierung des AOSP-Encoders) | 400/500/900/1000 kbps (Niedrig/Mittel/Mittel-hoch/Hoch), höchstens das von der Senke aufgeführte Maximum, ABR 160–400 kbps | 16/24 Bit, 5-ms-Frames, 2 Byte Header der Mediennutzdaten, RTP-Header; niedrige Latenz, wo die Senke sie aufführt (kodiert alle 10 ms statt alle 20; bei ausgeschaltetem ABR kommt der Warteschlangenschutz unten hinzu) |
| LDAC | libldac (AOSP) | 330/660/990 kbps | Modi Hoch/Mittel/Niedrig (HQ/SQ/MQ), ABR |
| aptX Adaptive | aptx-adaptive (reiner Rust-Encoder von AKS-Logic/aptx-adaptive-linux, MIT) | 427 kbps Hoch, 265 kbps Niedrige Latenz (R2-Senken: 270); ABR stuft auf 364/318 herunter (R2: 270/204) | 48 kHz Stereo (96 kHz in Hoch, wenn gewählt, an eine R2-Senke, die es aufführt: 646/340/255 kbps), 24 Bit; ein Codec-Paket pro Medienpaket hinter dem eigenen RTP-Header von BlueCaster; ABR in Hoch; Automatisch nimmt es nach LHDC V5 und LDAC |
| Opus | libopus 1.6.1 | 256 kbps (Stereo; Mono die Hälfte) | A2DP Opus von Android: 48 kHz, 20-ms-Frames (10 ms, falls die Senke nur diese hat), Constrained VBR, begrenzt auf die Mediennutzdaten, ein Frame pro Paket, 1 Byte Header der Mediennutzdaten, RTP-Header |
| SSC | ssc-enc (Open-Source-SSC-Encoder auf Basis von CELT aus libopus 1.1) | 192 kbps (96 kHz: 584); ABR stuft auf 128/88 herunter (96 kHz: 291/152); höchstens 128 an eine Senke ohne das Flag für unbegrenzte Bitrate | Samsung Scalable / Seamless Codec: 44,1/48 kHz 16 Bit, 48 kHz 24 Bit, 96 kHz 24 Bit, Stereo; Frames mit 864 Samples und einem 4-Byte-Header, der die Bitrate angibt; ein Frame pro Paket (zwei bei 291 und 152 kbps), kein Header der Mediennutzdaten, RTP-Header, dessen Zeitstempel Pakete zählt |
| aptX HD | libopenaptx | 576 kbps | 24-Bit-Eingang, feste Rate, RTP-Header |
| aptX | libopenaptx | 352/384 kbps (44,1/48 kHz) | 16 Bit Stereo, kein RTP-Header |
| aptX LL | libopenaptx | 352 kbps | ca. 32 ms Latenz, kein RTP-Header, Pakete ≤ ca. 7,5 ms |
| AAC | fdk-aac | bis 256 kbps (höchstens die von der Senke aufgeführte Bitrate) | AAC-LC, LATM-Transport |
| SBC XQ | derselbe SBC-Encoder | ca. 385/505/552 kbps | Dual Channel, Bitpool 47 / 43 bei 44,1 / 48 kHz (Hoch); nur wenn das SBC der Senke Dual Channel und einen Bitpool von mindestens 29 erlaubt (der Bitpool wird dann wie bei PipeWire auf das Maximum der Senke begrenzt); teilt sich mit SBC den Stream-Endpunkt, den Header der Mediennutzdaten und den RTP-Header |
| SBC | Rust-Portierung des Bluedroid-Encoders | bis ca. 345 kbps | Verpflichtende A2DP-Grundlage; bitgenau zum C-Encoder (über alle Konfigurationen getestet) |
| FastStream | derselbe SBC-Encoder | 198/216 kbps (44,1/48 kHz) | CSR-Hersteller-Codec, nur Musikrichtung (kein Sprachrückkanal): SBC Joint Stereo Bitpool 29, Frames auf 72 Byte aufgefüllt, 3 pro Paket, kein Header der Mediennutzdaten und kein RTP-Header (wie bei PipeWire); wird von Automatisch nie gewählt |

#### LHDC-V5-Warteschlangenschutz

Gilt, wenn niedrige Latenz eingeschaltet und ABR ausgeschaltet ist.

- **Herunterstufen**: Solange die Sendewarteschlange im Mittel über eine Sekunde 12 oder mehr Pakete enthält, senkt der Encoder die Bitrate um eine Stufe (1000, 900, dann 500 kbps), mit mindestens 2 s Abstand.
- **Hochstufen**: Nach einer ruhigen Minute erhöht der Encoder die Bitrate wieder um eine Stufe.
- **Zurückhalten**: Hält eine Erhöhung keine 30 s, verdoppelt sich die Wartezeit, bis zu 10 Minuten.

#### LHDC-V5-ABR

- **Stufen**: die Stufen von Android, 160 bis 400 kbps (256 bis 400 bei 96 und 192 kHz).
- **Absenken**: wie bei Android. Alle 4 gesendeten Pakete fällt die Bitrate auf die niedrigste Stufe, wenn die Sendewarteschlange im Mittel über 0 liegt.
- **Streambeginn**: In den ersten 3 s eines Streams fällt die Bitrate nur, wenn die Warteschlange im Mittel 4 oder mehr Pakete enthält.
- **Anheben**: eine eigene Regel von BlueCaster. Android wartet 3000 Pakete pro Stufe (etwa eine Minute). BlueCaster steigt pro 5 s mit leerer Warteschlange um eine Stufe.
- **Erneuter Versuch**: Eine Stufe, bei der sich die Warteschlange gestaut hat, wird nach derselben Wartezeit wie bei SBC erneut versucht: 10 s, verdoppelt bei jedem weiteren Stau dort, bis zu 2 Minuten.

#### Erweitertes ABR

Entwicklermodus, `abr_extended`.

- **LHDC V5**:
  - Erhält weitere Stufen über 400 kbps mit den Raten des Encoders (480 / 500, 900, 1000 kbps), begrenzt durch das Maximum der Senke und die MTU.
  - ABR beginnt weiterhin bei 400 kbps.
  - Über 400 kbps senkt eine Warteschlange, die im Mittel über eine Sekunde 12 oder mehr Pakete enthält, die Bitrate um eine Stufe, und die nächste Absenkung wartet 1 s.
  - Über 400 kbps duldet ein Anheben bis zu 3 wartende Pakete.
  - Kürzere Spitzen sind bei diesen Raten normal und gelten nicht als Stau.
  - Bei 400 kbps und darunter gilt weiterhin das Absenken auf die niedrigste Stufe wie bei Android.
- **LDAC**: behält das ABR von libldac und ergänzt ein eigenes Anheben.
  - Eine Stufe höher auf der Leiter (MQ, 396, 492 kbps, SQ, HQ) für jede Sekunde, in der die Warteschlange leer bleibt.
  - Merkt sich Staus auf dieselbe Weise wie SBC.

#### Encoder-Schnittstelle

- Alle Encoder implementieren den Trait `codec::Encoder`. Ein Encoder gibt das PCM-Format und die Anzahl der Frames an, die ein Aufruf verbraucht, und liefert Codec-Frames zurück.
- libopenaptx erwartet Gruppen von 4 Stereo-Samples als gepacktes 24-Bit-Little-Endian-PCM.
  - Die aptX-Wrapper wandeln die 16-Bit- oder 32-Bit-Samples in dieses Format um.
  - Ein Mono-Eingang wird auf beide Kanäle kopiert.

## Codec Information Elements der Hersteller-Codecs

Nicht standardisierte Codecs werden in AVDTP als Vendor Specific registriert:

| Codec | Vendor ID | Codec ID |
|-------|-----------|----------|
| LHDC V5 | Savitech (0x0000053A) | 0x4C35 |
| LDAC | Sony (0x0000012D) | 0x00AA |
| aptX Adaptive | Qualcomm (0x000000D7) | 0x00AD |
| Opus | Google (0x000000E0) | 0x0001 |
| aptX HD | Qualcomm (0x000000D7) | 0x0024 |
| aptX | APT (0x0000004F) | 0x0001 |
| aptX Low Latency | CSR (0x0000000A) oder Qualcomm (0x000000D7) | 0x0002 |
| FastStream | CSR (0x0000000A) | 0x0001 |
| Opus 05 | The Linux Foundation (0x000005F1, PipeWire) | 0x1005 |
| SSC | Samsung (0x00000075) | 0x0103 |

AAC und SBC verwenden die in der A2DP-Spezifikation definierten Standard-Codec-IDs.

### Größe und Aufbau der Elemente

Größen der Codec Information Elements (einschließlich der 6 Byte für Vendor ID / Codec ID):

- **aptX**: 7 Byte (Byte 6 = Abtastrate / Kanalmodus)
- **aptX HD**: 11 Byte (Byte 6 wie bei aptX, dazu 4 reservierte Byte); Stereo ist erforderlich
- **aptX LL**: 8 Byte, oder 17 Byte, wenn die Senke das erweiterte Flag („new caps“) setzt.
  - BlueCaster registriert einen aptX-LL-Endpunkt und konfiguriert den Stream mit der Vendor ID, die die Senke verwendet hat.
- **LHDC V5**: 11 Byte (Android `a2dp_vendor_lhdcv5_constants.h`). Nur Stereo.
  - Byte 6: Abtastraten (0x20 44,1k, 0x10 48k, 0x04 96k, 0x01 192k)
  - Byte 7: Bittiefe (0x04 16 Bit, 0x02 24 Bit) und die minimale/maximale Bitrate der Senke
  - Byte 8: Codec-Unterversion (0x01 = V5 ver.1) und 0x10 = 5-ms-Frames
  - Byte 9-10: optionale Funktionen (Low Latency, Lossless, JAS, AR, META)
  - BlueCaster fordert Low Latency an (Byte 9, 0x40), wenn in den LHDC-V5-Einstellungen Niedrige Latenz eingeschaltet ist und die Senke sie aufführt. Die anderen Funktionen bietet BlueCaster nicht an.
  - Die Bitratengrenzen der Senke werden in der Konfiguration zurückgegeben und auf den Encoder angewendet, wie bei Android.
  - Medienpakete tragen einen 2 Byte langen Nutzdaten-Header: Frame-Anzahl << 2 (Latenz-Bits 0) und eine Sequenznummer.
- **FastStream**: 8 Byte (PipeWire `a2dp_faststream_t`).
  - Byte 6: Richtung (0x01 Sink = Musik, 0x02 Source = Sprache)
  - Byte 7: im unteren Nibble die Raten der Senke (0x2 44,1k, 0x1 48k), im oberen Nibble die Rate der Quelle (0x2 16k)
  - BlueCaster bietet und konfiguriert nur die Musikrichtung.
- **Opus**: 7 Byte (Android `a2dp_vendor_opus_constants.h`).
  - Byte 6: Bits 2..0 Kanalmodus (0x01 Mono, 0x02 Stereo, 0x04 Dual Mono), Bits 4..3 Frame-Dauer (0x08 10 ms, 0x10 20 ms), Bit 7 48 kHz
  - BlueCaster bietet Mono und Stereo, 10 und 20 ms an und konfiguriert 20 ms Stereo (Mono nur bei einem Mono-Eingang an eine Senke, die Mono unterstützt).
  - Medienpakete tragen ein Opus-Paket hinter einem 1 Byte langen Nutzdaten-Header (Frame-Anzahl 1 in den unteren 4 Bits).
- **aptX Adaptive**: 40 Byte.
  - Das Capability-Ereignis von BTstack kürzt die Codec Information der Senke auf 30 Byte. Diese enthalten trotzdem alles, was BlueCaster verwendet.
  - SET_CONFIGURATION: 48 kHz mit Source-Typ 2 (Host-Encoder: Die Senke steuert das Timing der Wiedergabe selbst), Stereo.
  - Eine R1-Senke erhält ihre eigenen Bytes für die Ziellatenz zurück, wobei LL0 auf mindestens 80 ms angehoben und eine HQ-Latenz von 0 durch 200 ms ersetzt wird.
  - Eine R2-Senke erhält den eigenen R2-Block der Quelle.

### RTP-Header

**RTP oder kein RTP**:

| RTP-Header | Codecs |
|:-----------|:-------|
| 12 Byte langer RTP-Header | LDAC, aptX HD, AAC, SBC, SBC XQ, LHDC V5, Opus |
| **Ohne** RTP-Header (wie bei Android und PipeWire), sodass die gesamte L2CAP-MTU für aptX-Frames zur Verfügung steht | aptX, aptX LL, FastStream |
| Eigener 12 Byte langer RTP-Header von BlueCaster (BTstack fügt keinen hinzu) | aptX Adaptive |

**aptX Adaptive** sendet ein Codec-Paket pro Medienpaket hinter dem eigenen RTP-Header von BlueCaster:

- Payload-Typ 96
- Sequenznummer +1 pro Paket
- Zeitstempel = Samples pro Kanal im Paket (keine Uhr)
- SSRC = Latenzmodus der Senke (0x000000A3 HQ, 0x000000A1 LL)
- Die Nutzdaten werden in 16-Bit-Wörtern byteweise vertauscht.
- HQ-Pakete sind 656 Byte (12 ms), LL-Pakete 348 Byte (10 ms) groß.
- Automatisch stuft aptX Adaptive über klassischem aptX, Opus und AAC und unter LHDC V5 und LDAC ein (die Reihenfolge aus Issue #86).

## Einstellungen und Dateien {#settings-and-files}

Alles liegt im Einstellungsordner `%APPDATA%\BlueCaster` oder in dem Ordner, den die Umgebungsvariable `BLUECASTER_CONFIG_DIR` angibt.

| Pfad | Inhalt |
|:-----|:-------|
| `settings.json` | App-Einstellungen, mit einer `schema_version`; unbekannte Schlüssel bleiben erhalten |
| `ui-state.json` | Fensterzustand, der zwischen Starts erhalten bleibt: das mit **Später** aufgeschobene Update, die Wahl bei **Nur unterstützte Codecs anzeigen** und ein ausgeblendeter Hinweis |
| `profiles.json` | Profile |
| `devices\devices.txt` | Bekannte Geräte |
| `devices\le_audio_devices.txt` | LE Audio: die LE-Audio-Einträge der Geräteliste |
| `devices\le_audio_sets.txt` | LE Audio: die koordinierten Sets der gespeicherten Geräte (nur die Adressen der Mitglieder; beide Ohrhörer eines Paars sind ein Gerät) |
| `devices\device_codecs.json` | Was jedes klassische Gerät bei seiner letzten Verbindung angeboten hat (und ob OPPO-Ohrhörer nach Hi-Res gefragt wurden) |
| `pairing\link_keys.txt` | Link Keys: Mit v1 oder 2.0.x gekoppelte Kopfhörer verbinden sich ohne erneute Kopplung wieder |
| `pairing\le_audio_bonds.tlv`, `pairing\le_audio_csip.txt` | LE Audio: LE-Bonds (mit den dauerhaften CCC-Werten des GATT-Servers) und koordinierte Sets |
| `pairing\windows_le_keys.txt`, `pairing\replaced_windows_keys.json` | Von Windows übernommene LE-Schlüssel, bis ein Stack sie aufnimmt; die Schlüssel von Windows, die **Originaltreiber wiederherstellen** ersetzt hat |
| `adapters\adapter_caps.json` | Was der Stack über jeden Adapter erfahren hat (Unterstützung für LE Audio, Adresse, HCI-Version, sein Name in Windows) |
| `adapters\driver\<instance id>.json` | Der vorherige Treiber jedes Adapters, dem WinUSB zugewiesen wurde |
| `firmware\` | Firmware-Dateien (`*.bin`, `*.hcd`, `ibt-*`; die von Intel auch in `firmware\intel\`, wie in linux-firmware). Dateien, die frühere Versionen direkt im Einstellungsordner abgelegt haben, werden hierher verschoben |
| `logs\<YYYY-MM-DD>\core.log`, `ui.log`, `driver.log` | Die Protokolle des Kerns, des Fensters und des Treiberhelfers, ein Ordner pro Tag (UTC); nicht maskiert |
| `hci_<date>_<time>.pklg` | HCI-Mitschnitte, die Sie selbst starten (Diagnose). Sie enthalten die Kopplungsschlüssel und kommen deshalb nicht in Diagnosepakete |
| `logs\hci\*.pklg` | HCI-Mitschnitte: die des Flugschreibers, die beim Fehlschlagen eines Streams oder beim Abbruch einer Verbindung geschrieben werden (die neuesten 10) |
| `logs\probe\` | Berichte der Chip-Abfrage und der Chip-Skripte (die neuesten 10) |
| `logs\crash\` | Absturzberichte: ein Minidump (`*.dmp`) und eine Textdatei pro Absturz (die neuesten 5 pro Programm) |
| `logs\bundles\*.zip` | Diagnosepakete (die neuesten 3) |
| `backup\v1\` | Eine Kopie der Einstellungen von v1, einmalig beim ersten Start von v2 angelegt |
| `backup\v2\` | Eine Kopie der Einstellungen und Kopplungen von 2.0.x, einmalig beim ersten Start von 3.0.0 angelegt |
| `backup\profiles-before-codecs.json` | `profiles.json` im Zustand, bevor die Seite Codecs mehrere Profile eines Geräts zu einem zusammengeführt hat (einmalig geschrieben) |

### Weitere Ordner

- **Programmordner**: `%LOCALAPPDATA%\BlueCaster\`. Enthält die drei Programme, das Deinstallationsprogramm und `licenses\` (`licenses\README.txt`, `licenses\bluecaster\LICENSE...`, `licenses\third-party\...`).
- **Cache für Firmware-Downloads**: `%TEMP%\bluecaster-cache`.

### Umstieg von früheren Versionen

- Dateien aus v1 und 2.0.x behalten ihr Format.
- 2.0.x verwendete `%APPDATA%\A2DPWB`. 3.0.0 benennt diesen Ordner beim ersten Start um und sortiert die Dateien in die oben genannten Ordner.

## Build-System

- **Cargo** baut die Programme, CMake ist dafür nicht nötig.
  - Jedes `-sys`-Crate kompiliert in `build.rs` seine C-Bibliothek aus dem Git-Submodul in `extern/` mit MSVC.
  - Nur das Entwicklerwerkzeug `tools/a2dp_decode` wird mit CMake gebaut.
- **Das Fenster** ist wie der Rest in Rust geschrieben. Cargo allein baut daher `bluecaster.exe`.
- **TypeScript-Typen** für Werkzeuge von Drittanbietern: `cargo test -p ipc export_bindings` generiert TypeScript-Typen des IPC-Protokolls aus den Rust-Typen nach `app/src/crates/ipc/bindings`.
- **Sprachdateien** (`app/lang/*.json`): Das Fenster und das Menü des Kerns im Infobereich verwenden sie beide.
- **Release**: `installer/build-release.ps1` erstellt das Installationsprogramm (Inno Setup, `installer/BlueCaster.iss`), das portable ZIP und das Updater-Manifest. Siehe [Bauen](building).

## Wichtige Hinweise

- **Adapter-Kompatibilität**: Realtek (am besten getestet), CSR, Intel, Broadcom, MediaTek und weitere ([Geprüfte Hardware](hardware)).
  - Realtek-Adapter und Intel-Adapter im Bootloader-Modus benötigen beim Start einen Firmware-Upload.
  - Die Firmware mancher Adapter begrenzt die erreichbare Bitrate.
  - USB-Adapter mit Bluetooth 5.0+ funktionieren mit LDAC im Allgemeinen gut.
- **Kopplung**: BlueCaster verwendet SSP Just Works mit General Bonding. Link Keys werden in einer lokalen Datei gespeichert oder für den Adapter aus dem Windows-Bluetooth übernommen.
- **Zweiter Adapter empfohlen**: Lassen Sie das integrierte Bluetooth bei Windows und verwenden Sie einen eigenen USB-Adapter für BlueCaster.
- **Priorität der automatischen Codec-Auswahl** (nach Klangqualität, Issue #86): LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
  - FastStream, Opus 05 und SSC werden nur verwendet, wenn sie ausdrücklich gewählt sind.
  - Bietet das Gerät einen gewählten Codec nicht mehr an, weicht BlueCaster auf den ersten angebotenen Codec in der Reihenfolge des Geräts aus.
  - Ein Codec, der auf seiner Karte gewählt wurde, obwohl das Gerät ihn nicht anbietet, wird trotzdem angefordert (`codec_forced`, kein Ausweichen).
