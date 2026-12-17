---
title: Erweiterte Funktionen und Entwicklermodus
layout: default
parent: Startseite
nav_order: 2.3
---

# Erweiterte Funktionen und Entwicklermodus
{: .no_toc }

Werkzeuge, um Geräte zu testen, die Verbindung abzustimmen und zu prüfen, was BlueCaster sendet. Die meisten Nutzer brauchen sie nie.

- Die meisten dieser Werkzeuge erfordern **Einstellungen > Erweitert > Entwicklermodus**.
- Die übrigen sind Werkzeuge für Fortgeschrittene: die Befehlszeile, HCI-Aufzeichnungen und der Peer-Empfängertest.

## Inhalt
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Entwicklermodus {#developer-mode}

**Einstellungen > Erweitert > Entwicklermodus** gilt ohne Neustart. Der Entwicklermodus fügt hinzu:

- die Seiten [Entwickler](#developer) und **Tools**
- den SBC-**Frame-Aufbau** in den Codec-Einstellungen (siehe [Codec-Optionen](#developer-codec-options))
- mehr Details im Protokoll

Für Folgendes muss zusätzlich ein eigener Schalter eingeschaltet sein:

- der Codec **Opus (PipeWire)**: **Codec Opus (PipeWire)** unter **Entwickler > Stream > Codec-Einstellungen**
- die Markierung **Dienste** bei **Audiogeräte** und ihre Kopplungsschlüssel: **Dienste anzeigen** und **Kopplungsschlüssel anzeigen** unter **Entwickler > Debug** (siehe [Dienste und Kopplungsschlüssel](#shared-pairing))
- **Chip-Infos lesen** unter **Adapter**: **Chip-Tools und nicht unterstützte Adapter** unter **Tools > Tools auswählen** (siehe [Chip](#developer-chip))

## Entwickler {#developer}

Die Seite **Entwickler** dient zum Testen von Geräten und zur Fehlersuche. Manche ihrer Einstellungen funktionieren nur mit bestimmten Geräten. Die Seite hat fünf Registerkarten: **Funktionen**, **Stream**, **Adapter**, **Protokollierung** und **Debug**.

Im Entwicklermodus zeigt das Menü außerdem die Seite **Tools**. Welche Tools sie anbietet, wählen Sie unter **Tools > Tools auswählen**.

### Funktionen {#developer-app-settings}

Unter **Funktionen** sind die Schalter in **Audio**, **Anzeige** und **Updates** gruppiert. Eine ausgeschaltete Funktion ist ausgeblendet und wird nicht verwendet.

| Einstellung | Funktion | Standard |
|:------------|:---------|:---------|
| **Lautstärkemixer verwenden** | Schaltet die Seite **Lautstärkemixer**, die App-Liste im Flyout und die Stummschaltung der Ausgabe ein (siehe [Lautstärkemixer und Stummschaltung der Ausgabe](#volume-mixer)). Nicht empfohlen: Mit VB-CABLE bleibt der PC zuverlässiger stumm | Aus |
| **Alle Audiogeräte in den Quelllisten anzeigen** | **Ausgabequelle** und **Eingangsquelle** unter **Audiogeräte** bieten jedes Gerät an, auch ungeeignete (siehe [Alle Audiogeräte in den Quelllisten](#every-audio-device)) | Aus |
| **Warnung zu virtuellen Audiogeräten ausblenden** | Entfernt die Warnung, dass ein Kabel von VB-Audio fehlt (siehe [Virtuelle Kabel](usage#virtual-cables)) | Aus |
| **Alphaversionen bei der Updatesuche einbeziehen** | Bietet auch Alphaversionen an: Builds zwischen zwei Betas, etwa mit neuer Chip-Unterstützung, die häufiger erscheinen und weniger getestet sind | In Alpha-Builds an |

Außerdem finden Sie hier **Crossfeed** (siehe [Crossfeed](#crossfeed)) und **Akkustand im Infobereichssymbol anzeigen** (siehe [Infobereich und Flyout](usage#tray)).

### Codec-Einstellungen {#developer-codec-settings}

Auf der Registerkarte **Stream** unter **Codec-Einstellungen**:

- **Codec Opus (PipeWire)**: fügt unter **Codecs** die Karte **Opus (PipeWire)** hinzu (siehe [Opus (PipeWire)](#opus-pipewire)).
- Schalter, um herauszufinden, warum ein Gerät stumm bleibt: RTP-Markerbit, AAC-Konfiguration und Encoder-Optionen.
- Die **Max. Mediapaketgröße** jedes gespeicherten Geräts (siehe [Max. Mediapaketgröße](#max-packet)).
- **Bei automatischer Codec-Wahl die Einstellungen jedes Codecs nutzen**: Bei eingeschalteter automatischer Auswahl öffnet sich das **…** einer Codec-Karte, ohne die automatische Auswahl auszuschalten. Der automatisch gewählte Codec verbindet sich dann mit diesen Einstellungen statt mit den automatischen.
- **Abtastrate und Bittiefe an die PC-Ausgabe anpassen**: Eine Abtastrate oder Bittiefe auf Automatisch folgt statt 48 kHz dem Format des Ausgabegeräts in den Soundeinstellungen von Windows.
  - Von den Raten, die das Gerät für den Codec aufführt, nimmt BlueCaster die des PCs, sonst die nächstgelegene derselben Familie (Vielfache von 44,1 oder 48 kHz), sonst die nächsthöhere.
  - Eine 16-Bit-Ausgabe streamt mit 16 Bit.
- **Maximale Bitrate des Geräts ignorieren**: Jeder Codec läuft mit der Bitrate der gewählten Qualität, auch wenn das Gerät ein niedrigeres Maximum aufführt (die Bitrate von LHDC V5, AAC oder Opus 05 oder den SBC-Bitpool).
  - Die Seite **Codecs** bietet dann jede Qualität und jeden Bitpool an.
  - Oberhalb seines Maximums kann ein Gerät aussetzen oder verstummen.
- **Schnelleres ABR mit höheren Bitraten**: Bei aktivem ABR steigt LHDC V5 über 400 kbps, bis 1000 kbps oder bis zum Maximum des Geräts.
  - Über 400 kbps senkt LHDC V5 die Bitrate bei Verbindungsproblemen um jeweils eine Stufe.
  - LDAC erhöht die Qualität jede Sekunde um eine Stufe statt alle 2 bis 6 Sekunden.
  - Bei schwacher Verbindung gibt es dadurch mehr Aussetzer.
- **Limit der Sendewarteschlange** (siehe [Limit der Sendewarteschlange](#send-queue-limit)).
- **Erst beim Senden kodieren**: Solange die Verbindung stockt, wartet das Audio unkodiert statt als bereits kodierte Pakete.
  - Mit eingeschaltetem ABR (SBC, SBC XQ, LDAC, LHDC V5 und aptX Adaptive) wird das Audio dann mit der Bitrate gesendet, auf die ABR inzwischen gesenkt hat, nicht mit der vom Beginn des Stockens.
  - Das Stocken selbst wird dadurch nicht kürzer: Nichts wird gesendet, bis der Funk wieder läuft. Nur das Aufholen danach braucht weniger Daten.
  - Audio, das länger als das Limit der Sendewarteschlange wartet, wird so oder so verworfen. Die Diagnose zählt das wartende Audio zur Wartezeit der Sendewarteschlange.

Unter **Codecs** haben die Einstellungen von AAC, LHDC V5, Opus und Opus (PipeWire) auf dem Tab **Entwickler** das Feld **Encoder-Bitrate (kbit/s)**:

- Der Encoder verwendet diese Bitrate statt der Bitrate der gewählten Qualität. Lassen Sie das Feld leer, um wieder die Bitrate der Qualität zu verwenden.
- LHDC V5 akzeptiert jede Bitrate von 64 bis 1000 kbit/s, nicht nur die Stufen, die Android verwendet. Eine Bitrate zwischen zwei Stufen kann zwei Frames statt einem in jedes Paket bringen. Der Kopfhörer empfängt dann nur halb so viele Pakete.
- Die Grenzen des Geräts und die Größe der Medienpakete gelten weiterhin. Das Protokoll zeigt die verwendete Bitrate. Bei LHDC V5 zeigt es auch die Frames pro Paket.
- Eine eingestellte Bitrate schaltet ABR für LHDC V5 aus.
- Manche Kopfhörer verstummen bei Bitraten, die Android nie verwendet.

Alle diese Schalter sind standardmäßig aus und gelten ab dem nächsten Streamstart. Solange einer eingeschaltet ist, weist ein Banner darauf hin. **Alle ausschalten** setzt sie zurück.

### Hersteller {#developer-vendors}

Auf der Registerkarte **Stream** legen Sie unter **Hersteller** fest, ob BlueCaster die eigenen Protokolle von Ohrhörern verwendet: Huawei für LDAC und niedrige Latenz, OPPO für Hi-Res, vivo für LE Audio, AirPods und viele andere Ohrhörer für Akku, Geräuschkontrolle, Equalizer und Multipoint (siehe [Codecs](usage#codecs)).

- Jeder Hersteller hat **Herstellerprotokoll**:
  - **Automatisch** (Standard): Ohrhörer, die sich als Geräte dieses Herstellers melden, unabhängig vom Namen
  - **Immer**: jedes Gerät
  - **Nie**
- OPPO hat außerdem **Bei jeder Verbindung Hi-Res anfordern (verbindet jedes Mal neu)**.
- vivo hat außerdem **Bei jeder Verbindung auf LE Audio prüfen**.
- Sony: Wenn Sie LDAC wählen, schaltet BlueCaster den Klangqualitätsmodus der Kopfhörer ein. Das wurde noch nicht mit echten Kopfhörern getestet und funktioniert daher nur im Entwicklermodus.
- Nothing (und CMF): Wenn Sie LDAC oder LHDC V5 wählen, stellt BlueCaster die Hi-Res-Codec-Einstellung der Ohrhörer auf diesen Codec um. Das wurde noch nicht mit echten Ohrhörern getestet und funktioniert daher nur im Entwicklermodus.
- Soundcore: Wenn Sie LDAC wählen, schaltet BlueCaster die LDAC-Einstellung der Ohrhörer ein. Das wurde noch nicht mit echten Ohrhörern getestet und funktioniert daher nur im Entwicklermodus.
- EarFun: Wenn Sie LDAC oder einen aptX-Codec wählen, stellt BlueCaster die Codec-Einstellung der Ohrhörer passend um. Für Ohrhörer, die sich nicht als EarFun-Geräte melden, wählen Sie **Immer**. Das wurde noch nicht mit echten Ohrhörern getestet und funktioniert daher nur im Entwicklermodus.
- Technics, Edifier, Audio-Technica, UGREEN und Cambridge Audio: Wenn Sie LDAC wählen, schaltet BlueCaster die LDAC-Einstellung der Kopfhörer ein. Bei Audio-Technica unterstützen das nur einige Modelle. Das wurde noch nicht mit echten Kopfhörern getestet und funktioniert daher nur im Entwicklermodus.
- FiiO-Empfänger (BTR-Serie): Wenn Sie LDAC, aptX, aptX HD oder AAC wählen und der Empfänger diesen Codec nicht anbietet, schaltet BlueCaster den Codec im Empfänger ein. FiiO Control schaltet jeden Codec aus, der dort nicht angehakt ist. BlueCaster schaltet nie einen Codec aus. Erscheint der Codec trotzdem nicht, stellt BlueCaster die vorherige Codec-Liste wieder her. Geändert werden nur Modelle, die BlueCaster kennt. Das wurde noch nicht mit echten Empfängern getestet und funktioniert daher nur im Entwicklermodus.
- SoundPEATS, QCY und Moondrop: Wenn Sie LDAC wählen, schaltet BlueCaster die LDAC-Einstellung der Ohrhörer ein. BlueCaster kann diese Ohrhörer nicht am Hersteller erkennen, daher greift **Automatisch** hier nie. Wählen Sie stattdessen für diesen Hersteller **Immer**. BlueCaster ändert dann nur Ohrhörer, die wie die Geräte dieses Herstellers antworten, und lässt andere Geräte unverändert. Bei SoundPEATS-Ohrhörern ändert BlueCaster nichts, solange Multipoint eingeschaltet ist. Für QCY muss LE Audio oder die Hörgeräte-Funktion eingeschaltet sein, weil BlueCaster QCY-Ohrhörer über Bluetooth LE findet. Das wurde noch nicht mit echten Ohrhörern getestet und funktioniert daher nur im Entwicklermodus.
- SoundPEATS, EarFun, UGREEN, 1MORE und Moondrop: Mit **Automatisch** kann BlueCaster diese Ohrhörer für die Geräuschkontrolle an ihrem Antwortverhalten erkennen. Wenn die Geräuschkontrolle nicht erscheint, wählen Sie beim Hersteller **Immer**, und verbinden Sie die Ohrhörer dann neu.
- Technics: Für Geräuschkontrolle, Akkustand und Equalizer wählen Sie **Immer**. Technics-Ohrhörer melden den Hersteller ihres Chips statt Technics, daher erkennt **Automatisch** sie nicht. BlueCaster steuert nur die Modelle EAH-AZ80 und EAH-AZ100.
- Wenn Sie bei mehreren Herstellern **Immer** wählen, probiert BlueCaster für die Geräuschkontrolle einen Hersteller nach dem anderen aus. Zuerst kommt der Hersteller, den die Ohrhörer selbst melden.
- Änderungen gelten ab dem nächsten Streamstart. Solange eine Einstellung geändert ist, weist ein Banner darauf hin, und **Alle ausschalten** setzt sie zurück.
- Ohne Entwicklermodus werden diese Einstellungen nicht verwendet.

### Adapter {#developer-adapters}

- **Modus „Kombiniert“ beim Meiden von WLAN-Kanälen** (siehe [Kombiniert](#afh-blend)).
- **Firmware aus dem Adaptertreiber für Realtek-Chips außer RTL8761B verwenden**.
- **Auch Geräte anzeigen, die keine Bluetooth-Adapter sind**: für einen Adapter, der in der Liste unter **Adapter** fehlt.
- **MediaTek LE Audio**: Experimente für MediaTek-Adapter.

### Protokollierung {#developer-logging}

- Wie lange Protokolldateien aufbewahrt werden (Standard 7 Tage).
- Die tägliche Größengrenze (Standard 100 MB).
- Eine ausführliche Protokollierung, die eingeschaltet bleibt: ohne Grenze von 24 Stunden oder 1 Stunde und schon ab dem Start des Kerns aktiv.
- Die Zeile zum Zustand des Streams, alle 10 Sekunden.
- **Die ersten Pakete protokollieren**: schreibt Größe, Zeitstempel und erste Bytes jedes Pakets ins Protokoll.
- **Markierung hinzufügen**: schreibt eine nummerierte Zeile ins Protokoll, damit Sie den Zeitpunkt später wiederfinden.

Wird der Entwicklermodus ausgeschaltet, gelten wieder die Standardwerte.

### Peer-Empfängertest {#developer-receiver}

Um dieses Tool zu verwenden, schalten Sie **Peer-Empfängertest** unter **Tools > Tools auswählen** ein. Das Tool streamt an den messenden Empfänger auf einem anderen PC und vergleicht, was gesendet wurde, mit dem, was ankam (siehe [Peer-Empfängertest](#receiver)).

### Chip {#developer-chip}

- Um dieses Tool zu verwenden, schalten Sie **Chip-Tools und nicht unterstützte Adapter** unter **Tools > Tools auswählen** ein.
- Führt auf einem Adapter mit WinUSB ein Chip-Skript aus: Anfragen an den Chip, eingetippt oder aus einer Datei geladen.
- Das Tool ist für alle gedacht, die Unterstützung für einen Chip hinzufügen (siehe [Unterstützung für Chips hinzufügen](chip-support#chip-scripts)).
- Zeilen, die den Chip verändern können, laufen erst, wenn Sie auf **Ausführen erlauben** klicken.
- Bluetooth hält dafür an und startet bei der nächsten Nutzung neu.

Ist derselbe Schalter eingeschaltet, gibt es unter **Adapter** außerdem:

- **Chip-Infos lesen** bei einem Adapter mit WinUSB: speichert die Antworten des Chips auf einige Lesebefehle in `logs\probe\`, für alle, die Unterstützung für den Chip hinzufügen. Bluetooth hält dafür an und startet bei der nächsten Nutzung neu. **Auf GitHub melden** eröffnet anschließend ein Issue, in dem diese Informationen bereits eingetragen sind.
- WinUSB für einen Adapter, den BlueCaster nicht verwenden kann (siehe [Adapter, die BlueCaster nicht verwenden kann](usage#unsupported-adapters)).

### Debug {#developer-debug}

Experimente, alle standardmäßig aus.

- **Dienste anzeigen** (siehe [Dienste und Kopplungsschlüssel](#shared-pairing)).

Unter **Kopplungsschlüssel und Windows**:

- **Kopplungsschlüssel anzeigen** (siehe [Kopplungsschlüssel](#pairing-keys)).
- **Beim Wiederherstellen des Originaltreibers auch die LE-Schlüssel nach Windows kopieren**: schreibt bei **Originaltreiber wiederherstellen** die LE-Schlüssel von BlueCaster (Long Term Key, EDIV, Rand, Schlüssellänge, Identity Resolving Key) nach Windows.
  - Das gilt nur für Geräte, für die Windows über diesen Adapter bereits LE-Schlüssel hat.
  - Die alten Schlüssel von Windows werden in `pairing\replaced_windows_keys.json` gesichert, nur für Ihren Windows-Benutzer lesbar.
- **Mit Windows vergleichen** (Administratorrechte): zählt für einen Adapter die Geräte, deren Verbindungs- und LE-Schlüssel in BlueCaster und Windows übereinstimmen, sich unterscheiden oder nur auf einer Seite vorhanden sind.
  - Angezeigt und protokolliert werden nur Zahlen, nie eine Adresse oder ein Schlüssel. Das Ergebnis können Sie also bedenkenlos weitergeben.
  - Außerdem listet das Ergebnis Namen, Typen und Größen der Werte auf, die Windows für den Adapter und seine LE-Geräte speichert, nie deren Inhalt.

## Codec-Optionen {#developer-codec-options}

### Frame-Aufbau von SBC {#sbc-frame-setup}

**Frame-Aufbau** in den Einstellungen von SBC und SBC XQ erfordert den Entwicklermodus.

- Stellt Blöcke, Subbänder, Bitzuteilung und bei SBC den Kanalmodus ein.
- Automatisch behält 16 Blöcke, 8 Subbänder, Loudness und Joint Stereo.
- Nimmt das Gerät einen Wert nicht an, verwendet BlueCaster dafür beim Verbinden Automatisch.
- Bei einem Sony-Gerät, das ein Nutzer getestet hat, verzerren 12 Blöcke den Ton und können die Verbindung trennen. Die Ausgabe des Encoders lässt sich korrekt dekodieren, und die anderen Blockzahlen spielen einwandfrei.
- Ihre Auswahl bleibt gespeichert, wird aber nicht verwendet, solange der Entwicklermodus aus ist.

### aptX Adaptive: Quellgesteuert {#aptx-adaptive-source-timed}

Der Schalter **Quellgesteuert** befindet sich in den Einstellungen von aptX Adaptive und aptX Adaptive LL. Er benötigt keinen Entwicklermodus.

- Er ist für Kopfhörer gedacht, die mit aptX Adaptive stumm bleiben, etwa die Bose QC Ultra Headphones.
- BlueCaster versieht jedes Paket mit dem Abspielzeitpunkt nach dem Takt des Bluetooth-Adapters.
- Der Adapter muss diesen Takt melden können. Kann er das nicht, startet der Stream nicht, und das Protokoll nennt den Grund.

### Opus (PipeWire) {#opus-pipewire}

- Die Karte **Opus (PipeWire)** ist der Codec Opus 05 von PipeWire, für PipeWire-Senken. Die Karte erscheint nur, wenn **Entwickler > Stream > Codec-Einstellungen > Codec Opus (PipeWire)** eingeschaltet ist.
- Opus 05 verwendet BlueCaster nur, wenn Sie es wählen, egal wo seine Karte steht. Ist dieser Schalter aus, wird Opus 05 nicht verwendet, auch wenn es gewählt ist.

#### Opus 05 im Detail {#opus-05}

Opus 05 ist der eigene A2DP-Opus-Herstellercodec von PipeWire (Vendor ID 0x000005F1, Codec 0x1005; PipeWire `opus_05`). Nur PipeWire implementiert ihn, der Empfänger muss also ein PC sein, auf dem PipeWire als A2DP-Senke läuft.

- BlueCaster sendet nur Stereomusik (kein 5.1 / 7.1, kein Rückkanal).
- 48 kHz, Frames von 10 ms (20 ms, wenn die Senke nur das unterstützt).
- Derselbe libopus-Encoder und dieselben Bitraten wie bei Opus, begrenzt auf das Limit der Senke.
- Die automatische Auswahl nimmt ihn nie. Wählen Sie ihn unter **Codecs** (bei eingeschaltetem Schalter) oder mit `-c opus05`.
- Opus 05 besteht den End-to-End-Test gegen eine virtuelle Senke mit den Fähigkeiten von PipeWire, wurde aber noch nicht mit einem echten PipeWire-Empfänger ausprobiert.

| Ubuntu | PipeWire | Dekodiert |
|:--|:--|:--|
| 24.04 LTS | 1.0.5 | Nur Opus 05 |
| 25.10 | 1.4.7 | Opus 05 und das Opus von Android |
| 26.04 LTS | 1.6.2 | Opus 05 und das Opus von Android |

Als A2DP-Senke dekodiert PipeWire Opus 05 seit 0.3.57 und das Opus von Android (`opus_g`) seit 1.2.0. Keiner der beiden Codecs wurde bisher mit BlueCaster getestet.

### SSC {#ssc}

- Die Karte **SSC** ist der Codec von Samsung für Galaxy Buds. SSC steht für Samsung Scalable Codec; Samsung nennt die 24-Bit-Modi Samsung Seamless Codec.
- SSC verwendet BlueCaster nur, wenn Sie es wählen, egal wo seine Karte steht.
- SSC funktioniert mit Galaxy Buds 2 (siehe [Geprüfte Hardware](hardware#headphones)). Andere Galaxy-Buds-Modelle wurden noch nicht getestet.

| Abtastrate | Bittiefe | Bitrate | Mit ABR |
|:--|:--|:--|:--|
| 44,1 kHz | 16 Bit | 192 kbps | herunter auf 128, dann 88 kbps |
| 48 kHz | 16 oder 24 Bit | 192 kbps | herunter auf 128, dann 88 kbps |
| 96 kHz | 24 Bit | 584 kbps | herunter auf 291, dann 152 kbps |

- Auf **Automatisch** läuft SSC mit 48 kHz. Führen die Ohrhörer den 24-Bit-Modus auf, läuft SSC mit 24 Bit.
- Bei 44,1 und 48 kHz läuft SSC mit 128 kbps, wenn die Ohrhörer 192 kbps nicht aufführen.
- **ABR** senkt die Bitrate, wenn die Verbindung überlastet ist, und erhöht sie wieder, sobald sich die Verbindung erholt. Galaxy-Smartphones machen es genauso.
- In der Befehlszeile wählen Sie SSC mit `-c ssc`. Für 96 kHz fügen Sie `--rate 96000` hinzu.
- 192 kbps ist die höchste Bitrate bei 44,1 und 48 kHz. Höher geht nur der 96-kHz-Modus, und nur mit Ohrhörern, die diesen Modus aufführen.
- Galaxy Buds 2 führen 44,1 und 48 kHz mit 16 Bit und 48 kHz mit 24 Bit auf, aber keinen 96-kHz-Modus. SSC läuft mit diesen Ohrhörern deshalb mit 48 kHz, 24 Bit und 192 kbps.
- BlueCaster steht in keiner Verbindung zu Samsung, und Samsung hat die SSC-Unterstützung von BlueCaster nicht zertifiziert.

### OPPO Hi-Res {#oppo-hi-res-again}

**Erneut nach Hi-Res fragen** in den Einstellungen von LHDC V5 vergisst, was das Gerät aufgeführt hat und dass BlueCaster schon gefragt hat. Die nächste Verbindung fragt dann erneut (siehe [OPPO Hi-Res](usage#oppo-hi-res)).

## Optionen für Audiogeräte {#developer-audio-options}

### Crossfeed {#crossfeed}

Ist **Entwickler > Funktionen > Crossfeed** eingeschaltet, hat jedes Gerät unter **Audiogeräte** die Einstellung **Crossfeed** unter **Equalizer**. Kopfhörer klingen dann mehr nach Lautsprechern: Unterhalb der Frequenz der Voreinstellung hört jedes Ohr auch etwas vom anderen Kanal.

- Die Voreinstellungen stammen von bs2b: **Standard** (700 Hz, 4,5 dB), **Chu Moy** (700 Hz, 6 dB) und **Jan Meier** (650 Hz, 9,5 dB).
- **Sehr stark** (1000 Hz, 2 dB) und **Stark** (700 Hz, 3 dB) mischen mehr vom anderen Kanal bei als jede bs2b-Voreinstellung.
- Im Flyout gibt es einen Schalter **Crossfeed** für das verwendete Gerät. Beim Ausschalten bleibt die Voreinstellung erhalten.
- Crossfeed wirkt nur bei Stereo-Streams. Änderungen werden sofort übernommen, auch während der Wiedergabe.

### Windows-Standardgeräte {#developer-default-devices}

Unter **Audiogeräte** zeigt der Entwicklermodus zwei Schalter, die außerhalb des Entwicklermodus immer eingeschaltet sind:

- **Bei Verbindung als Windows-Standardausgabe festlegen**, mit einem virtuellen Gerät oder einem Soundgerät (siehe [Windows-Standardausgabe während der Verbindung](usage#default-output-while-connected)). Windows hat keine öffentliche API, um das Standardgerät zu ändern. BlueCaster verwendet die undokumentierte Schnittstelle IPolicyConfig, wie andere Tools zum Umschalten von Audiogeräten auch (Windows 10 und 11).
- **Bei Verbindung als Windows-Standardeingabe festlegen** unter **Eingangsquelle**: macht die Aufnahmeseite des Kabels (*CABLE Output*) zum Windows-Standardmikrofon, solange das Gerät verbunden ist.

Der Mikrofonmodus **An** hält das Mikrofon ständig offen. Eine App, die ein Ausgabegerät aufnimmt (etwa die Audioausgabeaufnahme von OBS), kann das Mikrofon dann dort abgreifen. **Auto** kann nicht erkennen, wer einer Soundkarte zuhört. Ohne Entwicklermodus verhält sich ein Gerät auf **An** wie auf **Auto**.

### Alle Audiogeräte in den Quelllisten {#every-audio-device}

Ist **Entwickler > Funktionen > Alle Audiogeräte in den Quelllisten anzeigen** eingeschaltet, bieten die Listen **Ausgabequelle** und **Eingangsquelle** jedes Gerät an:

- Ausgaben ohne Aufnahmeseite (Lautsprecher usw.) erscheinen unter **Mithören**, da sie das Mikrofon nur wiedergeben.
- Das 16-Kanal-Kabel von VB-CABLE erscheint als *CABLE Output · CABLE In 16ch*: die gemeinsame Aufnahmeseite, dann sein eigener Name.
- Das Kabel der Ausgabequelle erscheint ausgegraut, mit *(als Ausgabequelle verwendet)* hinter dem Namen.

### Lautstärkemixer und Stummschaltung der Ausgabe {#volume-mixer}

Ist **Entwickler > Funktionen > Lautstärkemixer verwenden** eingeschaltet, kann BlueCaster die Ausgabe des PCs stummschalten und die Lautstärke jeder App einstellen.

- **Bei Verbindung die Windows-Standardausgabe stummschalten** (auf der Seite **Lautstärkemixer**; standardmäßig aus) schaltet dieses Gerät während des Streamings stumm. Endet das Streaming, wird die Stummschaltung aufgehoben.
  - Die Stummschaltung gilt für jede Aufnahmequelle außer dem Testton.
  - Was BlueCaster aufnimmt, ändert sich dadurch nicht.
- Die Stummschalttaste von Windows schaltet dann stattdessen die Kopfhörer stumm: BlueCaster sendet Stille. Ein erneuter Druck setzt die Wiedergabe fort. Das Gerät bleibt stumm.
- Die Lautstärketasten, die in Windows ebenfalls die Stummschaltung aufheben, lassen das Gerät stumm und die Kopfhörer weiterspielen.
- Bei einem LE-Audio-Gerät hält die Stummschalttaste nur das Gerät stumm.
- Ein Gerät, das Sie selbst stummgeschaltet haben, bleibt stumm.
- Ohne Entwicklermodus wird nie stummgeschaltet, unabhängig von dieser Einstellung.
- Die Seite **Lautstärkemixer** und das Flyout stellen die Lautstärke jeder App ein, mit oder ohne Stummschaltung. Sie funktionieren auch bei stummgeschalteter Ausgabe, wenn der Windows-Mixer den Ton womöglich unterbricht.
- Ist die Windows-Standardausgabe ein virtuelles Gerät, kann die Stummschaltung auch den Stream stumm machen. Schalten Sie die Stummschaltung dann aus.

{: .warning }
Beendet sich BlueCaster unerwartet, bleibt das Gerät stumm. Heben Sie die Stummschaltung dann in Windows auf.

## Max. Mediapaketgröße (pro Gerät) {#max-packet}

Die **Max. Mediapaketgröße** legt die Obergrenze für die Audiodaten in jedem Bluetooth-Paket fest, von 679 bis 1679 Bytes. Audiogeräte, die einen anderen Wert brauchen, können jeweils ihren eigenen erhalten.

- Stellen Sie den Wert unter **Entwickler > Stream > Codec-Einstellungen** ein, ein Feld pro gespeichertem Gerät, oder im CLI-Modus mit `--max-packet <bytes>`.
- Zusätzlich gilt immer die eigene Grenze des Audiogeräts (MTU), und BlueCaster verwendet den kleineren der beiden Werte.
- Änderungen gelten ab der nächsten Verbindung.
- Der Wert bleibt gespeichert, wird aber nicht verwendet, solange der Entwicklermodus aus ist. Dann gilt der Standardwert.

**1005 (Standard) wird empfohlen.**

- 1005 passt in ein Bluetooth-Basisbandpaket (3-DH5).
- Größere Werte sparen nur 1-2 % Overhead, und jedes verlorene Paket kostet dann mehr Audio.
- 679 passt in ein 2-DH5-Paket und ist das Minimum, das LDAC annimmt.

## Limit der Sendewarteschlange {#send-queue-limit}

**Entwickler > Stream > Codec-Einstellungen > Limit der Sendewarteschlange** legt fest, wie lange ein Medienpaket in der Sendewarteschlange warten darf, bevor es verworfen wird: 50 bis 2000 ms (leer = 100 ms).

- Das Limit fügt selbst keine Verzögerung hinzu, und bei guter Verbindung kommt kein Paket auch nur in seine Nähe. Bei guter Verbindung verringert das Limit die Verzögerung nicht (siehe [Latenz](usage#latency)).
- Das Limit zählt nur, wenn der Funk stockt. Dann tauscht ein kürzeres Limit eine Lücke im Ton gegen weniger Verzögerung danach.

## Veraltetes Audio und Neustarts des Streams {#stale-audio}

- Der Adapter verwirft ein Medienpaket, das er nicht innerhalb von 100 ms zustellen konnte. Verworfen wird nur Audio: Steuernachrichten, AVRCP und Anrufe kommen immer an. Ein Adapter ohne diese Funktion behält jedes Paket.
- Die Umgebungsvariable `BLUECASTER_MEDIA_FLUSH_MS` legt ein anderes Limit fest, bis 1279 ms. `0` schaltet das Verwerfen aus, und das Limit der Sendewarteschlange liegt wieder bei 350 ms (100 ms bei LHDC V5 mit niedriger Latenz).
- Gehen innerhalb von 10 s 40% oder mehr des Audios verloren, startet der Stream automatisch neu, sobald die Verbindung 5 s lang verlustfrei war. Das geschieht höchstens einmal alle 30 s. `BLUECASTER_RESYNC_LOSS_PCT` legt eine andere Schwelle fest, `0` schaltet den Neustart aus.
- **Verworfene Pakete** unter **Diagnose > Verbindungsqualität** enthält auch die Pakete, die der Adapter verworfen hat.

## Den Medienstream prüfen (bluecaster_decode) {#verify-stream}

Die meisten Kopfhörer können nicht anzeigen, welcher Codec verwendet wird. Mit einer HCI-Aufzeichnung prüfen Sie, was BlueCaster tatsächlich gesendet hat.

### Aufzeichnung erstellen {#hci-capture}

- **Diagnose > HCI-Aufzeichnung starten** / **HCI-Aufzeichnung beenden** zeichnet ein HCI-Paketprotokoll auf: `hci_<date>_<time>.pklg`, direkt im Einstellungsordner.
- Das Protokoll enthält die Codec-Aushandlung und jedes gesendete Medienpaket.
- Im CLI-Modus zeichnet `--hci-capture <file.pklg>` den gesamten Lauf auf.
- Eine Aufzeichnung ist standardmäßig maskiert. Sie enthält kein Audio, keine Bluetooth-Adressen, Gerätenamen oder Kopplungsschlüssel und keine Tastatur- oder Mauseingaben. Paketgrößen und Zeitverhalten bleiben erhalten.
- **Diagnosepaket speichern** enthält auch maskierte Aufzeichnungen.
- Um das Audio für `bluecaster_decode` zu behalten, schalten Sie vor dem Start der Aufzeichnung **Entwickler > Protokollierung > Audio in HCI-Aufzeichnungen behalten** ein. Im CLI-Modus fügen Sie `--hci-capture-keep audio` hinzu.
- **Adressen, Schlüssel und Eingaben in HCI-Aufzeichnungen behalten** behält auch die Gerätenamen. Eine Aufzeichnung, die mit einem der beiden Schalter erstellt wurde, kommt nicht in das Diagnosepaket.
- Sie können eine Aufzeichnung vor dem Verbinden oder während des Streamings starten.
- Starten Sie die Aufzeichnung während einer Verbindung, schreibt BlueCaster zuerst die gemerkten Pakete des Verbindungsaufbaus (L2CAP-Kanalaufbau und AVDTP-Signalisierung, einschließlich der Codec-Aushandlung). So lässt sich die Datei trotzdem auswerten.
- Die Diagnose zeigt den Dateipfad während der Aufzeichnung und nach dem Beenden.

{: .warning }
Bei LDAC mit 990 kbps wächst eine Aufzeichnung um etwa 0,5 GB pro Stunde. Zeichnen Sie nur so lange auf wie nötig.

### Aufzeichnung prüfen {#check-capture}

Öffnen Sie die Aufzeichnung in Wireshark oder prüfen Sie sie mit dem Entwicklerwerkzeug `bluecaster_decode` (aus dem Quellcode gebaut, siehe [Bauen](building)):

```
bluecaster_decode "%APPDATA%\BlueCaster\hci_20260925_120000.pklg" -o C:\temp\check
```

Das Werkzeug verfolgt die AVDTP-Signalisierung (SET_CONFIGURATION / RECONFIGURE und ob die Kopfhörer sie akzeptiert haben). Es extrahiert die von BlueCaster gesendeten Medienpakete und prüft sie gegen die ausgehandelte Konfiguration:

| Codec | Was geprüft wird | Ausgabe |
|:------|:-----------------|:--------|
| SBC, SBC XQ, FastStream, AAC, aptX, aptX HD, aptX LL, Opus, Opus 05, SSC | Vollständige Dekodierung mit den Referenzdecodern; Frame-Parameter gegen Konfiguration; Frame-Anzahl im Header der Mediennutzdaten | `<prefix>.<n>.<codec>.wav` zum Anhören |
| LDAC | Nur Frame-Header (Sync-Wort, Abtastrate, Kanalmodus, Frame-Länge), Frame-Anzahl, Bitrate. Es gibt keinen Open-Source-LDAC-Decoder | Nur Bericht |
| LHDC V5 | Nur Frame-Header (Frame-Anzahl im Header der Mediennutzdaten, Sequenznummern), Bitrate. Es gibt keinen Open-Source-Decoder | Nur Bericht |
| aptX Adaptive | Nur sein eigener RTP-Header (Zeitstempel als Sample-Zähler, Latenzmodus) und der Header der Codec-Pakete. Es gibt keinen Open-Source-Decoder | Nur Bericht |

- `bluecaster_decode --le-audio` macht dasselbe für eine LE-Audio-Aufzeichnung (LC3 über CIS).
- Für jeden Stream meldet das Werkzeug außerdem Lücken in den RTP-Sequenznummern, wie schnell der RTP-Zeitstempel fortschreitet, die Bitrate und wie viele ACL-Pakete der Bluetooth-Controller als abgeschlossen gemeldet hat.
- Die letzte Zeile lautet `RESULT: OK` oder `RESULT: PROBLEMS FOUND` (Exitcode 0 oder 1).

{: .note }
Dies zeigt, was BlueCaster gesendet hat und dass es für den ausgehandelten Codec gültig ist. Da eine Senke nur den ausgehandelten Codec dekodieren kann, sind korrektes Audio aus den Kopfhörern und ein fehlerfreier Bericht zusammen ein starker Beleg dafür, dass der Codec tatsächlich verwendet wird.

## Funk-Tab und Kombiniert {#radio-and-blend}

### Der Funk-Tab {#radio-tab}

**Diagnose > Funk** zeichnet die Kanalkarte, die der Adapter für die Verbindung meldet (Read AFH Channel Map). So sehen Sie, wo die Verbindung auf Störungen trifft, auch auf einem PC ohne WLAN.

- Rote Kanäle hat das eigene AFH des Adapters ausgelassen.
- Ist der Großteil eines WLAN-Kanals rot, nennt die Registerkarte diesen Kanal.
- Kanäle, die der Adapter auf Anweisung von BlueCaster meidet (Automatisch oder Manuell, siehe [WLAN-Kanäle meiden](usage#avoid-wifi)), sind umrandet.

Im Entwicklermodus fordert **Suchen** bei Windows eine neue WLAN-Suche an und zeichnet jedes 2,4-GHz-Netz über das Band, je stärker, desto höher.

- Ab Windows 11 24H2 gilt die Liste als Standortdaten. Windows fragt womöglich nach Standortzugriff und liefert keine Liste, wenn **Desktop-Apps Zugriff auf Ihren Standort gewähren** ausgeschaltet ist.
- Die Suche ändert AFH nicht: Automatisch meidet weiterhin nur den Kanal des PCs selbst (Gründe siehe [WLAN-Kanäle meiden](usage#avoid-wifi)).

Im Entwicklermodus zeigt die Gerätekarte zusätzlich **Gemeldeter Hersteller**: den Hersteller, den die Kopfhörer melden. Das ist oft der Hersteller ihres Bluetooth-Chips statt der Marke. Das Protokoll hält diesen Hersteller bei jeder Verbindung fest. Wenn Sie ihn uns mitteilen, kann BlueCaster mehr Kopfhörer erkennen.

### Kombiniert {#afh-blend}

Ist **Entwickler > Adapter > Modus „Kombiniert“ beim Meiden von WLAN-Kanälen** eingeschaltet, bietet **WLAN-Kanäle meiden** zusätzlich **Kombiniert** mit **Mild**, **Mittel** oder **Streng**. Kombiniert meidet, was Automatisch meidet, und dazu Bluetooth-Kanäle, bei denen zwei Signale auf Störungen hindeuten:

- WLAN-Netze, die innerhalb von 11 MHz zu hören sind, gezählt ab -90 dBm, voll bei -50 dBm.
- Wie oft der Adapter selbst den Kanal in seinen letzten Kanalkarten ausgelassen hat.

| Einstellung | Kanäle, die immer in Gebrauch bleiben (von 79) |
|:------------|:-----------------------------------------------|
| **Mild** | 56 |
| **Mittel** | 48 |
| **Streng** | 40 |

- Je strenger die Einstellung, desto eher wird ein Kanal gemieden und desto weniger Kanäle bleiben immer in Gebrauch.
- Bei Mild und Mittel reicht ein lautes Netz allein nicht aus, wenn der Adapter den Kanal ohne Probleme weiter nutzt.
- Solange Kombiniert aktiv ist, sucht BlueCaster alle 2 Minuten nach WLAN-Netzen. Die Suche braucht wie **Suchen** den Standortzugriff. Ohne ihn entscheidet allein die Kanalkarte des Adapters.
- Ist dieser Schalter oder der Entwicklermodus aus, läuft Kombiniert als Automatisch.
- In `settings.json` und mit `--afh` heißen die Werte `blend-mild`, `blend-medium` und `blend-strong`.

{: .warning }
Kombiniert wurde noch nicht mit echten Adaptern gemessen und kann die Verbindung schlechter machen als Automatisch. Vergleichen Sie es mit dem [Peer-Empfängertest](#receiver), bevor Sie es beibehalten.

## Peer-Empfängertest (tools/linux_sink) {#receiver}

Die Verbindungsqualität zeigt, was BlueCaster sendet. Um zu sehen, was tatsächlich ankommt, führen Sie `tools/linux_sink/bluecaster_sink.py` auf einem zweiten PC mit Linux aus.

- Der Empfänger steuert den gewöhnlichen Bluetooth-Adapter dieses PCs direkt an (der eingebaute genügt; Bumble über den HCI User Channel).
- Er arbeitet als A2DP-Senke für alle Codecs, einschließlich LDAC.
- Er misst jedes ankommende Medienpaket und stellt die Statistik über das Netzwerk bereit.

### Über die Befehlszeile {#receiver-cli}

1. Kopieren Sie den Ordner `tools/linux_sink` auf den Linux-PC. Der Ordner allein genügt.
2. Führen Sie auf dem Linux-PC aus:

   ```bash
   sh setup.sh      # einmalig: Decoder-Bibliotheken, Python-Umgebung (Ubuntu / Debian, Python 3.11+)
   sudo sh run.sh   # Empfänger starten (root: er übernimmt den Bluetooth-Adapter)
   ```

3. Beenden Sie auf dem Windows-PC BlueCaster (Infobereich > **Beenden**) und führen Sie aus:

   ```bash
   bluecaster-core.exe --cli --remote-sink auto -c ldac --test-tone
   ```

- `--remote-sink auto` findet den Empfänger im lokalen Netzwerk und streamt an dessen Bluetooth-Adapter, sofern `-d` kein anderes Gerät angibt.
- `--remote-sink <host[:port]>` gibt den Empfänger direkt an, statt ihn zu suchen.
- Ohne `--test-tone` sendet der Test das Systemaudio.
- Die Statistik des Empfängers erscheint alle 5 Sekunden und am Ende:
  - Bitrate
  - verlorene und verspätete Pakete (RTP-Sequenznummern)
  - Jitter und Lücken
  - Aussetzer und Sprünge eines simulierten Wiedergabepuffers
  - Stream- / Dekodierfehler
  - der RSSI beim Empfänger, relativ zu dessen Golden Receive Range: 0 = gut, negativ = zu schwach

### Im Fenster {#receiver-window}

Sie müssen vorher nichts beenden: Das Fenster verwendet das laufende BlueCaster.

1. Öffnen Sie **Tools > Tools auswählen** und schalten Sie **Peer-Empfängertest** ein. Öffnen Sie dann **Tools > Peer-Empfängertest**.
2. Lassen Sie **Empfänger** leer, um den Empfänger im lokalen Netzwerk zu finden, oder geben Sie seine Adresse ein. **Verbinden** verbindet sich mit seiner Statistik.
3. Wählen Sie den Codec, seine Einstellungen und die Quelle (**Testton** oder **Systemaudio**). Stellen Sie bei Bedarf die L2CAP-MTU und den Wiedergabepuffer ein, die der Empfänger anbietet.
4. Klicken Sie auf **Start**. Der Test prüft jeden Schritt und zeigt, was dieser PC gesendet hat, neben dem, was der Empfänger gezählt hat.

### Ergebnisse lesen {#receiver-results}

- Beide Seiten zählen die Pakete eines Streams ab seinem ersten Paket, sodass sich gesendete und empfangene Pakete vergleichen lassen: Die Zahlen sollten übereinstimmen.
- Bluetooth überträgt verlorene Funkpakete innerhalb der Controller erneut. Der Adapter verwirft Audio, das er nicht innerhalb von 100 ms zustellen konnte (siehe [Veraltetes Audio und Neustarts des Streams](#stale-audio)).
- Eine schlechte Funkverbindung zeigt sich daher beim Empfänger als Lücken, Jitter und Aussetzer und auf der Sendeseite als verworfene Pakete.
- Keine der beiden Seiten sieht, wie oft die Controller neu übertragen.
- Die aufgegebenen Übertragungen des Adapters zählen nur Pakete, die er aufgegeben hat. Sie bleiben normalerweise bei 0, da BlueCaster keine Pakete aufgibt.

Hinweise:

- Solange das Werkzeug läuft, steht der Adapter des Empfängers dem eigenen Bluetooth-Stack dieses PCs nicht zur Verfügung.
- Die Suche verwendet einen UDP-Broadcast auf Port 51201, daher müssen beide PCs im selben Netzwerksegment sein. Sonst geben Sie die Adresse ein.
- Alle Optionen und das Statistikprotokoll finden Sie in `tools/linux_sink/README.md`.

## Dienste und Kopplungsschlüssel {#shared-pairing}

Ist **Entwickler > Debug > Dienste anzeigen** eingeschaltet, hat ein gespeichertes Gerät unter **Audiogeräte** die Markierung **Dienste**.

- Bei einem LE-Audio-Eintrag listet die Markierung die GATT-Dienste auf, die das Gerät bei seiner letzten Verbindung hatte, ohne Schlüssel.
- Bei einem klassischen Gerät öffnet die Markierung die Kopplungsschlüssel (wenn **Kopplungsschlüssel anzeigen** eingeschaltet ist) und die Liste der Dienste.

### Kopplungsschlüssel {#pairing-keys}

Ist **Entwickler > Debug > Kopplungsschlüssel anzeigen** eingeschaltet, steht **Kopplungsschlüssel** an erster Stelle, eingeklappt, bis Sie darauf klicken. Wie bei den Diensten ist es eine Tabelle mit **Name** und **Wert**:

| Name | Wert |
|:-----|:-----|
| **Link Key** | Der Verbindungsschlüssel, den BlueCaster für das Gerät speichert, und sein Typ |
| **Long Term Key (LTK)** | Der LE-Schlüssel des Geräts, mit seiner Länge (z. B. *Schlüssellänge 16*) |
| **Identity Resolving Key (IRK)** | Der andere LE-Schlüssel des Geräts |

Woher die LE-Schlüssel stammen:

- Die LE-Schlüssel stammen vom Verbindungsschlüssel. BlueCaster fragt das Gerät direkt nach der Kopplung danach, oder bei der nächsten Verbindung, wenn es schon früher gekoppelt wurde (einmal pro Gerät bei jedem Start von Bluetooth).
- Beide Seiten leiten den Long Term Key aus dem Verbindungsschlüssel ab (Cross-Transport Key Derivation), und das Gerät sendet seinen Identity Resolving Key.
- Nur Geräte, die das unterstützen, liefern die LE-Schlüssel, und nur auf einer Verbindung, die BlueCaster führt (meist eine, die BlueCaster selbst aufgebaut hat). LE Audio muss dafür nicht eingeschaltet sein.
- Ein Schlüssel, den BlueCaster nicht hat, zeigt **Nicht verfügbar**, nie einen erfundenen Wert.
- Fehlen die LE-Schlüssel, erklärt eine Zeile unter den Schlüsseln, warum: noch nicht angefragt (BlueCaster fragt nur auf einer Verbindung, die es selbst aufbaut) oder die Antwort des Geräts (kann keine liefern, verweigert, keine Antwort).

Schlüssel kopieren:

- Die Schlüssel stehen in der Bytereihenfolge, in der Bluetooth sie sendet (niederwertigstes Byte zuerst).
- Windows speichert den Typ eines Schlüssels nicht, daher erhält ein aus Windows übernommener Schlüssel Typ 4.
- Die Kopieren-Schaltfläche neben einem Schlüssel kopiert ihn. So können Sie etwa einem anderen System auf demselben PC dieselbe Kopplung mit demselben Adapter geben.

{: .warning }
Wer diese Schlüssel hat, kann sich als das Gerät ausgeben. Geben Sie sie nicht weiter.

### Dienste {#services}

- Unter den Schlüsseln (oder allein, wenn **Kopplungsschlüssel anzeigen** aus ist) listet die Markierung die Dienste auf, die das Gerät anbietet, als Tabelle mit **Name** und **GUID**.
- **Name** ist der Bluetooth-Name, sonst der eigene Name des Geräts, sonst ein bekannter Herstellername wie Qualcomm GAIA oder Google Fast Pair. Gibt es keinen, erscheint **Unbekannter Dienst**.
- BlueCaster fragt die Liste ab, während das Gerät verbunden ist. Sonst zeigt die Markierung die Liste der letzten Verbindung.

## aptX-Adaptive-Encoder {#aptx-adaptive-encoder}

- Der Encoder ist der rein in Rust geschriebene aptX-Adaptive-Encoder von [AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) (MIT).
- Das Originalprojekt beschreibt ihn als Clean-Room-Neuimplementierung, deren Zahlentabellen aus rechtmäßig erworbenen, ausgelieferten Qualcomm-Binärdateien und Funkmitschnitten rekonstruiert wurden. Code, SDK oder Binärdateien von Qualcomm sind nicht enthalten (siehe [Lizenzen](licenses)).
- aptX Adaptive besteht die Unit-Tests, die bitgenaue Testsuite des Originalprojekts und den End-to-End-Test gegen die virtuelle Bluetooth-Senke (`tools/emu`).
- Der End-to-End-Test prüft den RTP-Header, die Paketgrößen und die Frame-Typen. Das Audio wird nicht dekodiert, da es keinen offenen Decoder gibt.
- Laut dem Originalprojekt funktioniert der Encoder unter Linux / PipeWire mit Bose QuietComfort Ultra (1. Generation) und B&W Px7 S2e bei 48 kHz, in Hoch und Niedrige Latenz.

## Hinweise zur Codec-Implementierung {#codec-implementation}

- **aptX HD und aptX Low Latency** folgen den Implementierungen von Android / PipeWire und bestehen Round-Trip-Tests (Kodieren/Dekodieren).
- **LHDC V5**: BlueCaster verwendet eine C-Portierung des LHDC-V5-Encoders, den Google in Android 17 aufgenommen hat (AOSP, Apache-2.0). Die Ausgabe der Portierung ist bitgenau gleich der des Rust-Encoders von AOSP, und die A2DP-Signalisierung folgt `a2dp_vendor_lhdcv5` von Android. Für LHDC V2/V3 und den verlustfreien Modus „LHDC-RAW“ gibt es keinen Open-Source-Encoder.
- **aptX Adaptive**: siehe [aptX-Adaptive-Encoder](#aptx-adaptive-encoder). Niedrige Latenz verwendet bei R2-Senken 270 kbps. 96 kHz erfordert eine R2-Senke, die 96 kHz aufführt. Niedrige Latenz verwendet nie 96 kHz, und Automatisch streamt 48 kHz. In der Befehlszeile wählen Sie aptX Adaptive mit `-c aptxad`.
- **Opus**: der A2DP-Opus-Herstellercodec von Android (Android 13+, Vendor ID 0x000000E0 Google), Frames von 20 ms, libopus 1.6.1. 256 kbps Stereo, wie Android es anfordert (Standard 192, Mobil 128 kbps). Besteht den End-to-End-Test gegen eine virtuelle Senke.
- **SBC XQ** verwendet Dual Channel, Bitpool 43 bei 48 kHz (552 kbps), und braucht eine Senke, deren SBC Dual Channel mit Bitpool 29 oder mehr zulässt.
- **FastStream** besteht den End-to-End-Test gegen eine virtuelle Senke.

## Plattformunterstützung {#platform-support}

| Komponente | Windows 10 (x64 / ARM64) | Windows 11 (x64 / ARM64) | Linux (Ubuntu) |
|:-----------|:----------------:|:----------------:|:--------------:|
| **BlueCaster** (Fenster, Infobereich, CLI) | ✅ (noch nicht auf echter Hardware ausprobiert) | ✅ | ❌ |
| [Aus dem Quellcode bauen](building) (Rust, Visual Studio 2022+) | ✅ | ✅ | ❌ |
| `bluecaster_decode` (Stream-Prüfer) | ✅ | ✅ | ❌ |
| End-to-End-Test `tools/emu/run_test.py` | ✅ | ✅ | ❌ |
| Virtueller Adapter `tools/emu/emu_vhci.py` | ❌ | ❌ | ✅ |
| [Messender Empfänger](#receiver) `tools/linux_sink` | ❌ | ❌ | ✅ |

- Die Linux-Werkzeuge erfordern Python 3.11 oder neuer (geprüft unter Ubuntu 26.04).
- `setup.sh` ist für Ubuntu / Debian gedacht. Unter anderen Distributionen müssen Sie die Pakete von Hand installieren.

## Adapterdetails {#adapter-details}

- **Intel AX211**: Das Laden der Firmware aus dem Bootloader dauert 1,5–1,7 s. `ibt-0180-0041` ist Variante 0x1B, `ibt-1040-0041` Variante 0x19.
- **Intel 7260 / 3160 / 7265 / 3165 / 3168**: BlueCaster wendet den passenden Patch `ibt-hw-*.bseq` aus `intel/` von linux-firmware an, wenn er vorhanden ist.
- **Broadcom**: BlueCaster erkennt auch Adapter, die die Herstellerklasse `FF/01/01` statt Bluetooth `E0/01/01` melden (OEM-Dongles mit BCM20702).
- **Actions ATS2851**: Der Adapter führt Befehle auf, die er nicht unterstützt. BlueCaster blendet sie aus.
- **Dongle „Realtek Bluetooth 6.0“ (0BDA:A760)**: meldet die LMP-Subversion 0x8761.
- **Realtek-Firmware**: Hat linux-firmware keine Konfigurationsdatei für einen Chip, speichert **Firmware herunterladen** eine leere `_config.bin`, und der Chip verwendet seine eigenen Einstellungen. BlueCaster prüft jede Datei gegen ihren erwarteten SHA-256-Hash.
- **LE Audio auf dem MediaTek MT7925** (experimentell) spielte nur in einigen Tests.

## Testgeräte {#test-equipment}

| Was | Aufbau | Codecs | Ergebnis |
|:--|:--|:--|:--|
| Messender Empfänger [`tools/linux_sink`](#receiver) | TP-Link UB500 → Ubuntu 26.04 (Intel AX201) über Funk | SBC, AAC, aptX, aptX HD, aptX LL, LDAC | ✅ Ohne Verluste empfangen |
| Virtuelle Verbindung `tools/emu` (Bumble) | Kein Funk | Jeder Codec und LE Audio | ✅ End-to-End-Test bestanden |

## Alle Optionen {#all-options}

Alle Optionen von `bluecaster-core.exe --cli` (Grundlagen: [CLI-Modus](usage#cli-mode)):

| Option | Beschreibung |
|:-------|:-------------|
| `-d <addr>` | Bluetooth-Adresse der Kopfhörer / des Empfängers (`AA:BB:CC:DD:EE:FF`; Standard: das erste mit Windows gekoppelte Audiogerät) |
| `--device-name <name>` | Der Name des Geräts, zusammen mit `-d`, wie bei einem gespeicherten Gerät |
| `--noise-control <mode>` | Ohrhörer mit Geräuschkontrolle: wechselt in diesen Modus der Geräuschkontrolle (`off`, `anc`, `transparency`, `adaptive`), sobald die Ohrhörer ihn unterstützen |
| `-l` | Die mit Windows gekoppelten Bluetooth-Geräte auflisten und beenden |
| `-u <adapter>` | Der zu verwendende USB-Adapter, wenn mehrere WinUSB haben: Instanz-ID, Gerätepfad oder `VID:PID` (z. B. `0bda:8771`) |
| `-c <codec>` | `ldac`, `aptxhd`, `aptxll`, `aptx`, `aptxad`, `aac`, `sbcxq`, `sbc`, `lhdcv5`, `opus`, `opus05`, `ssc`, `faststream`, `auto` (Standard: `auto`) |
| `-q <mode>` | Qualität: `hq` (Hoch, Standard); LDAC und LHDC V5 auch `sq` (Mittel) und `mq` (Niedrig), LHDC V5 auch `mhq` (Mittel-hoch); aptX Adaptive auch `ll` (Niedrige Latenz). Andere Codecs laufen bei jeder Stufe als `hq` |
| `-a` | ABR (LDAC, LHDC V5 und aptX Adaptive; SBC / SBC XQ: adaptiver Bitpool) |
| `--fallback` | Bieten die Kopfhörer den mit `-c` gewählten Codec nicht an, wie die App auf den besten angebotenen ausweichen, statt mit einem Fehler abzubrechen |
| `-m <mode>` | Aufnahmemodus: `loopback` (Standard), `virtual`, `app` |
| `--audio-device <id>` | Wiedergabegerät für `-m virtual` |
| `--app <exe>` | Ausführbare Datei für `-m app` (z. B. `spotify.exe`) |
| `--headset-mic` | Headset-Mikrofon (siehe [Eingangsquelle](usage#input-source)): spielt das Mikrofon der Kopfhörer in `--mic-output`; ein klassisches Gerät spielt währenddessen in Anrufqualität. Mit `--le-audio` wird die LE-Audio-Konfiguration verwendet, die auch das Mikrofon überträgt |
| `--mic-output <name>` | Das Ausgabegerät, in das das Mikrofon spielt, angegeben über einen Teil seines Namens (z. B. `"CABLE Input"`; Standard: die Windows-Standardausgabe), oder eine `.wav`-Datei, die geschrieben wird |
| `--voice-codec <cvsd\|msbc\|lc3_swb>` | Mit `--headset-mic` bei einem klassischen Gerät: der beste zu verwendende Anrufcodec (der nächstniedrigere, wenn die Kopfhörer ihn nicht unterstützen; Standard: der beste, den beide Seiten unterstützen) |
| `--mic-rate <Hz>` | Mit `--headset-mic --le-audio`: die Abtastrate des Mikrofons (z. B. `16000`; unterstützen die Kopfhörer sie nicht, wird die erste unterstützte Rate verwendet) |
| `--mic-gain <dB>` | Mit `--headset-mic`: die Verstärkung des Mikrofons (-12 bis 24; Standard 0) |
| `--mic-noise-suppression` | Mit `--headset-mic`: unterdrückt Rauschen auf dem Mikrofon |
| `--rate <hz>` | Abtastrate der Aufnahme (Standard: 48 kHz oder, wenn das Gerät kein 48 kHz hat, eine andere Rate, die das Gerät aufführt) |
| `--bits <16\|24>` | Bittiefe (Standard: 24, wo der Codec sie überträgt) |
| `--max-packet <bytes>` | Max. Mediapaketgröße, 679-1679, Standard 1005 (siehe [Max. Mediapaketgröße](#max-packet)) |
| `--sbc-blocks <n>`, `--sbc-subbands <n>`, `--sbc-alloc <method>`, `--sbc-bitpool <n>` | Frame-Aufbau von SBC / SBC XQ: Blöcke 4/8/12/16 (Standard 16), Subbänder 4/8 (Standard 8), Bitzuteilung `loudness` (Standard) oder `snr`, Bitpool (Standard: nach Qualität; über 53 nur mit `--unlisted-options`) |
| `--sbc-mode <mode>` | SBC-Kanalmodus: `joint_stereo` (Standard), `stereo`, `mono` (Dual Channel ist `-c sbcxq`) |
| `--afh <auto\|off\|6,11>` | AFH-Host-Kanalklassifizierung (siehe [Verbindungsqualität und AFH](usage#link-quality)) |
| `--remote-sink <host[:port]\|auto>` | Anzeigen, was der Peer-Empfänger erhält; ohne `-d` an diesen Empfänger streamen (siehe [Peer-Empfängertest](#receiver)) |
| `--scan [seconds]` | Geräte in der Nähe auflisten und beenden (Standard 10 Sekunden) |
| `--probe` | Die Antworten des Adapters auf Lesebefehle in `logs\probe\` speichern und beenden, für Adapter, die BlueCaster noch nicht verwenden kann (siehe [Unterstützung für Chips hinzufügen](chip-support)) |
| `--script <file>`, `--allow-writes` | Ein Chip-Skript auf dem Adapter ausführen, seinen Bericht speichern und beenden; `--allow-writes` erlaubt Zeilen, die den Chip verändern können (siehe [Unterstützung für Chips hinzufügen](chip-support#chip-scripts)) |
| `-h` | Hilfe anzeigen. Sie listet auch die LE-Audio-Optionen auf |
| `--services` | Nach dem Streamstart die Dienste auflisten, die das Gerät per SDP ankündigt |

### LE-Audio-Optionen {#le-audio-cli}

`bluecaster-core.exe --cli -h` listet alle LE-Optionen auf (siehe [LE Audio](usage#le-audio)):

| Option | Beschreibung |
|:-------|:-------------|
| `--le-audio -d <Adresse>` | An ein LE-Audio-Gerät streamen |
| `--le-device <Adresse>` | Ein weiteres Gerät der Gruppe hinzufügen (den zweiten Ohrhörer) |
| `--le-scan` | Die LE-Audio-Geräte in der Nähe auflisten |
| `--le-low-latency` / `--le-preset <Name>` | Die Konfiguration wählen |

### Optionen für Entwicklung und Tests {#cli-dev-options}

Siehe [Bauen](building#emu).

| Option | Beschreibung |
|:-------|:-------------|
| `--hci-tcp <host:port>` | Ein virtueller Controller über TCP statt des WinUSB-Adapters |
| `--test-tone` | 1 kHz links / 1,5 kHz rechts statt des aufgenommenen Audios |
| `--duration <s>` | Nach dieser Anzahl Sekunden beenden |
| `--sessions <n>` | n-mal hintereinander streamen, wie Trennen / Verbinden in der App |
| `--restart` | Mit `--sessions`: Bluetooth dazwischen neu starten |
| `--listen-idle` | Vor der ersten Sitzung Bluetooth starten und warten, bis sich die Kopfhörer von selbst mit dem PC verbinden |
| `--restart-on-link` | Die Sitzung neu starten, sobald ihre Verbindung steht, wie es eine während des Verbindens geänderte Einstellung tut |
| `--wait-off` | Ausschalten der Kopfhörer beendet den Lauf nicht |
| `--eq <Hz>:<dB>[:<Q>[:<type>]],...` | Der Equalizer, eingeschaltet mit diesen Punkten; Typ `peak`, `lowshelf`, `highshelf`, `highpass` oder `lowpass` |
| `--hci-capture <file.pklg>` | HCI-Aufzeichnung des gesamten Laufs |
| `--hci-capture-keep <what>` | Was die Aufzeichnung behält: `audio`, `private` (Adressen, Namen, Schlüssel, Eingaben) oder `all` |

### Ohne --cli {#without-cli}

- Ohne `--cli` läuft `bluecaster-core.exe` als residentes Programm und startet auch das Fenster.
- `--background` startet nur das Symbol im Infobereich. **Mit Windows starten** verwendet diese Option, wenn **Im Infobereich starten** eingeschaltet ist.
- `bluecaster-core.exe --quit` fordert ein laufendes BlueCaster auf, das Streaming zu beenden und sich zu schließen. Das Installationsprogramm nutzt das.
- `bluecaster-core.exe --resync` startet bei einem laufenden BlueCaster den Stream neu, wie **Audioverzögerung zurücksetzen**.

## Einstellungsdateien {#settings-files}

- BlueCaster führt in `profiles.json` einen Eintrag pro Gerät: den Codec des Geräts, die Einstellungen jedes Codecs und die Codec-Reihenfolge des Geräts. In dieser Datei heißt der Eintrag „*Gerät* | *Codec*“. Das Fenster und das Menü im Infobereich zeigen nur den Gerätenamen.
- `settings.json` enthält die App-Einstellungen, etwa **WLAN-Kanäle meiden** als `"afh"`.
- **Mit Windows starten** ist der Wert `BlueCaster` unter `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`. Seine Daten sind `"<folder>\bluecaster-core.exe"`, gefolgt von `--background`, wenn **Im Infobereich starten** eingeschaltet ist. Um die Einstellung von Hand auszuschalten, löschen Sie diesen Wert.
