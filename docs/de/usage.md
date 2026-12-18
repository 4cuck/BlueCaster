---
title: Verwendung
layout: default
parent: Startseite
nav_order: 2
---

# Verwendung
{: .no_toc }

## Inhalt
{: .no_toc .text-delta }

1. TOC
{:toc}

---

## Das Fenster

Das Fenster zeigt Ihre Geräte, und Sie wählen dort deren Codecs und Einstellungen. Starten Sie **BlueCaster** über das Startmenü oder mit `bluecaster.exe`.

- Das Menü links führt zu den Seiten: Start, Codecs, Audiogeräte, Adapter, Diagnose, Einstellungen und Info. In einem schmalen Fenster zeigt das Menü nur Symbole.
- Der Entwicklermodus fügt weitere Seiten hinzu (siehe [Erweiterte Funktionen und Entwicklermodus](advanced)).

{: .note }
Wenn Sie das Fenster schließen, endet das Streaming nicht. Das Fenster ist nur eine Ansicht von `bluecaster-core.exe`, das im Hintergrund weiterläuft (siehe [Infobereich und Flyout](#tray)).

### Start {#home}

Start zeigt für jedes gespeicherte Audiogerät eine Karte mit Zustand und Akkustand. Die Karte des verbundenen Geräts bietet zusätzlich alles, was Sie beim Hören brauchen.

- **Verbinden** / **Trennen**: Es kann immer nur ein Gerät verbunden sein. **Verbinden** bei einem anderen Gerät wechselt zu diesem Gerät.
- **Lautstärke**: die Lautstärke der Kopfhörer (siehe [Lautstärke](#volume)). Ein Klick auf den Lautsprecher schaltet stumm oder hebt die Stummschaltung auf.
- **Codec**: der verwendete Codec und seine Bitrate, als Liste.
  - Mit der Liste wechseln Sie schnell, etwa zwischen einem Codec für Spiele und einem für Musik. Das Gerät verbindet sich mit dem neuen Codec neu.
  - Wenn Sie einen Codec wählen, wird die automatische Auswahl ausgeschaltet. Unter Codecs schalten Sie sie wieder ein.
  - Wird ein anderer als der gewählte Codec verwendet, nennt die Codec-Zeile kurz den Grund, z. B. **aptX Adaptive (Opus nicht unterstützt)**. Danach bleibt ein Warnzeichen. Fahren Sie mit der Maus darüber, um den Grund zu sehen.
- **Verbindungsqualität**: ein kleines Diagramm, während das Gerät streamt.
- **Ohrhörer-Einstellungen** (experimentell; nur im Entwicklermodus, bis die Funktion mit echten Ohrhörern getestet ist): Die Einstellungen Ihres Modells erscheinen einige Sekunden nach Beginn des Streamings.
  - Der Akku jedes Ohrhörers und des Etuis.
  - Schaltflächen unter dem Kopfhörersymbol (auch in der Seitenleiste und im Flyout des Infobereichs):
    - **Geräuschkontrolle**: Jeder Klick wechselt zum nächsten Modus, den Ihr Modell unterstützt (**Aus**, **Geräuschunterdrückung**, **Transparenz**, **Adaptiv**), wie die Taste an den Ohrhörern.
    - **Multipoint-Verbindung** (gleichzeitig mit zwei Geräten verbinden): Ein Klick schaltet die Einstellung ein oder aus. Manche Ohrhörer starten neu, wenn sich diese Einstellung ändert. Der Stream wird danach automatisch wieder verbunden. Denselben Schalter finden Sie auf der Seite Audiogeräte unter **Weitere Einstellungen**.
  - Den eigenen Equalizer der Ohrhörer finden Sie im Dialog [Equalizer](#equalizer).
  - Unterstützte Hersteller: Apple (AirPods, Beats), Sony, Samsung, Google (Pixel Buds), Bose, Sennheiser, Nothing, Soundcore, Jabra, 1MORE, Edifier, Audio-Technica, UGREEN, EarFun, SoundPEATS, Moondrop, realme, TOZO, JBL, Bowers & Wilkins, Huawei, Technics, Baseus, Haylou, QCY, Shokz, vivo, Xiaomi (Redmi, POCO) sowie neuere Modelle von OnePlus und OPPO. Welche Angaben erscheinen, hängt davon ab, was das jeweilige Modell meldet.
  - Ohrhörer von SoundPEATS, EarFun, UGREEN, 1MORE, Moondrop, Technics, Shokz, Baseus und Haylou kann BlueCaster an ihrem Antwortverhalten erkennen. Wenn die Geräuschkontrolle nicht erscheint, stellen Sie den Hersteller unter [Hersteller](advanced#developer-vendors) auf **Immer**, und verbinden Sie die Ohrhörer dann neu.
  - BlueCaster findet QCY-Ohrhörer über Bluetooth LE. Dafür muss LE Audio oder die Hörgeräte-Funktion eingeschaltet sein.
  - Steuert eine andere App auf diesem PC die Ohrhörer über BlueCaster, zeigen diese Einstellungen die Werte, die in dieser App eingestellt sind. Ändern Sie die Werte in dieser App. Sobald diese App geschlossen wird, übernimmt BlueCaster wieder.
- **Fehler** zeigen ihre Ursache und, falls vorhanden, eine Schaltfläche, die das Problem behebt (**Durch WinUSB-Treiber ersetzen**, **Bluetooth neu starten**, **Erneut versuchen**, ...).
- **Hinweise** über den Karten, bis Sie sie schließen: In Windows ist ein anderer Bluetooth-Adapter aktiv, oder OPPO-Ohrhörer haben Hi-Res eingeschaltet (siehe [OPPO Hi-Res](#oppo-hi-res)).

Die Seitenleiste zeigt dieselben Informationen auf jeder Seite für jedes Gerät, das Flyout im Infobereich für das verbundene Gerät.

### Codecs {#codecs}

Unter Codecs legen Sie fest, welchen Codec jedes Gerät verwendet und mit welchen Einstellungen. Die Standardwerte liefern den besten Klang: Die meisten Geräte brauchen nur **Automatisch**.

#### Codec-Karten {#codec-cards}

- Jedes gespeicherte Audiogerät hat einen eigenen Abschnitt mit Codec-Karten, die mit der höchsten Klangqualität zuerst, sofern Sie sie nicht selbst anordnen.
- Jede Karte hat drei Balken: Klangqualität, niedrige Latenz und Stabilität.
- **Nur unterstützte Codecs anzeigen** (standardmäßig eingeschaltet) blendet die Codecs aus, die ein Gerät bei seiner letzten Verbindung nicht angeboten hat. Schalten Sie den Schalter aus, um auch die Karten mit der Markierung **Nicht unterstützt** zu sehen.
- Ein Gerät, das noch nie verbunden war (etwa eines aus Windows übernommenes), zeigt nur **SBC**, das jedes Bluetooth-Audiogerät hat, und einen eventuell dafür gewählten Codec.
- Ohrhörer von Huawei und Honor behalten ihre Karte **LDAC** mit der Markierung **Unbestätigt**, bis sie LDAC aufführen. Diese Ohrhörer führen LDAC womöglich erst auf, wenn Sie es gewählt haben.
- Der Niedriglatenzmodus von aptX Adaptive hat eine eigene Karte, **aptX Adaptive LL**. Die automatische Auswahl nimmt sie nie.
- Ein LE-Audio-Gerät hat zwei Karten, **LC3** und **LC3 LL** (siehe [LE Audio](#le-audio)).

#### Automatische Auswahl {#auto-select}

**Automatisch den unterstützten Codec mit der höchsten Qualität wählen** oben auf der Seite ist standardmäßig eingeschaltet und gilt für alle Geräte.

- Jedes Gerät verwendet den Codec mit der höchsten Qualität, den es unterstützt, in dieser Reihenfolge: LHDC V5 > LDAC > aptX Adaptive > Opus > aptX HD > aptX > aptX LL > AAC > SBC XQ > SBC.
- Die automatische Auswahl verwendet die Standardeinstellungen: hohe Qualität, 24 Bit, wo der Codec das unterstützt, und 48 kHz (oder eine andere Rate, die das Gerät aufführt, zuerst 44,1 kHz).
- Hervorgehoben ist der verwendete Codec bzw. der, den die automatische Auswahl nehmen wird.
- Ein Klick auf eine Karte fragt, ob die automatische Auswahl ausgeschaltet werden soll. Die Karten lassen sich trotzdem ziehen (siehe [Codec-Reihenfolge](#codec-order)).
- Solange die automatische Auswahl eingeschaltet ist, bleibt der für jedes Gerät gewählte Codec für später gespeichert.

#### Codec wählen {#choosing-a-codec}

Bei ausgeschalteter automatischer Auswahl wählen Sie mit einem Klick auf eine Karte den Codec dieses Geräts.

- Die Wahl wird sofort gespeichert, und ein streamendes Gerät verbindet sich mit dem neuen Codec neu. Die nächste Wahl wartet, bis das Gerät wieder verbunden ist.
- Sie können auch eine Karte wählen, die das Gerät nicht unterstützt. Lehnt das Gerät den Codec ab, endet die Verbindung mit einer Fehlermeldung. Wählen Sie eine andere Karte, oder schalten Sie die automatische Auswahl ein.
- Beendet der Codec eine Verbindung, nennen Start, die Seitenleiste und der Infobereich die Ursache in wenigen Worten, z. B. *LDAC nicht unterstützt*.
- Bietet das Gerät einen gewählten Codec später nicht mehr an (etwa weil Ohrhörer auf einen anderen Codec umgestellt wurden), verwendet BlueCaster die erste Karte in der Reihenfolge des Geräts, die das Gerät unterstützt (siehe [Ausdrücklich gewählter Codec wird nicht angeboten](#codec-fallback)).

#### Codec-Reihenfolge {#codec-order}

- Ziehen Sie die Karten eines Geräts, um seine Codecs in Ihre eigene Reihenfolge zu bringen. Bei ausgeschalteter automatischer Auswahl geht es auch mit Alt und einer Pfeiltaste auf einer Karte.
- BlueCaster verwendet die erste unterstützte Karte für die automatische Auswahl, für ein Gerät ohne gewählten Codec und anstelle eines gewählten Codecs, den das Gerät nicht unterstützt.
- FastStream verwendet BlueCaster nur, wenn Sie es wählen, egal wo seine Karte steht.
- **Codec-Reihenfolge zurücksetzen** stellt die Standardreihenfolge wieder her.

#### Einstellungen je Codec {#codec-settings}

**...** auf einer Karte öffnet die Einstellungen dieses Codecs. Die automatische Auswahl verwendet sie nie.

- Änderungen gelten sofort. Beim verwendeten Codec verbindet sich das Gerät neu, außer bei einer Änderung des **Bitpools**.
- Jeder Codec behält seine eigenen Einstellungen, ebenso aptX Adaptive und aptX Adaptive LL.
- Angeboten wird nur, was der Codec unterstützt und das Gerät aufgeführt hat. Schalten Sie **Nur Optionen anzeigen, die *Gerät* unterstützt** aus, um alles zu sehen, gekennzeichnet mit *(nicht unterstützt)*. Das Gerät kann diese zusätzlichen Optionen ablehnen. Schalten Sie den Schalter wieder ein, kehrt alles, was das Gerät nicht aufgeführt hat, zu Automatisch zurück.
  - Bei ausgeschaltetem Schalter reicht der Bitpool von SBC und SBC XQ bis 250 statt 53. So lässt sich testen, wie das Gerät mit hohen Bitraten umgeht. Passt ein SBC-Frame nicht in ein Medienpaket, senkt BlueCaster den Bitpool, bis er passt. Bei einem Bitpool über 53 kann sich das Gerät neu verbinden.

| Einstellung | Codecs | Auswahl |
|:------------|:-------|:--------|
| **Qualität** | LDAC | **Hoch** / **Mittel** / **Niedrig** (990 / 660 / 330 kbps) |
| | LHDC V5 | **Hoch** / **Mittel-hoch** / **Mittel** / **Niedrig** (1000 / 900 / 500 / 400 kbps). Ausgegraut, solange ABR eingeschaltet ist: ABR bleibt bei 400 kbps oder darunter |
| | aptX Adaptive | **Hoch**. **aptX Adaptive LL** hat 265 kbps, 48 kHz, kein ABR (siehe [aptX Adaptive](#aptx-adaptive)) |
| | AAC, Opus, SBC, SBC XQ | Nur **Hoch**: die höchste Bitrate, die das Gerät annimmt. ABR oder VBR verändern sie trotzdem |
| | aptX, aptX HD, aptX LL, FastStream | Vom Codec festgelegt |
| **ABR** | LDAC, LHDC V5, aptX Adaptive, SBC, SBC XQ | Senkt die Bitrate bei schwacher Verbindung (siehe [ABR](#abr)). AAC hat stattdessen **VBR** |
| **Niedrige Latenz** | LHDC V5, bei Geräten, die sie aufführen | Siehe unten |
| **Abtastrate** | Alle | Nur die Raten, die das Gerät aufführt. Automatisch: 48 kHz, sonst eine andere aufgeführte Rate (zuerst 44,1 kHz). Automatisch wählt nie 96 kHz: Das bringt mehr Latenz ohne hörbaren Gewinn (Windows mischt mit 48 kHz) |
| **Bittiefe** | LDAC, LHDC V5 | 16 oder 24 Bit, soweit das Gerät sie aufführt. Automatisch: 24 Bit |
| | aptX HD, aptX Adaptive | 24 Bit |
| | Die übrigen | 16 Bit |
| **Bitpool** | SBC, SBC XQ | Ein Regler mit zwei Griffen: Der maximale ist der verwendete Bitpool, der minimale die Grenze, bis zu der ABR heruntergehen darf. **Automatisch** setzt beide zurück. SBC XQ reicht bis 47 bei 44,1 kHz und 43 bei 48 kHz |

Die Bitraten von AAC und LHDC V5 bleiben innerhalb des Maximums, das das Gerät aufführt.

**Niedrige Latenz** bei LHDC V5:

- Der Ton kommt früher bei den Kopfhörern an.
- Ist ABR ausgeschaltet, sinkt die Bitrate, solange die Verbindung nicht mithält (1000, 900, dann 500 kbps). Nach einer Minute ohne Probleme steigt sie wieder.

Der Entwicklermodus fügt weitere Codec-Optionen hinzu, etwa den Frame-Aufbau von SBC (siehe [Codec-Optionen](advanced#developer-codec-options)).

#### OPPO Hi-Res {#oppo-hi-res}

OPPO-Ohrhörer können LHDC V5 mit höherer Bitrate streamen, sobald Hi-Res eingeschaltet ist.

- Streamt LHDC V5 an OPPO-Ohrhörer, die eine Spitzenbitrate aufführen, bittet BlueCaster sie einmal, Hi-Res einzuschalten. Das gilt nicht mit der Qualität **Niedrig** oder mit ABR.
- Die Ohrhörer verbinden sich dafür einmal neu, und Start zeigt an, wenn Hi-Res ihre Bitrate erhöht hat.
- Hat Hi-Res die Bitrate nicht erhöht, schaltet BlueCaster Hi-Res wieder aus.

#### Anrufcodecs {#call-codecs}

Solange das Mikrofon eines klassischen Geräts geöffnet ist, zeigen die Karten statt der Musikcodecs die Anrufcodecs: LC3 (32 kHz), mSBC (16 kHz) und CVSD (8 kHz).

- Bei automatischer Auswahl wählt die Anrufverbindung den besten Codec, den beide Seiten unterstützen.
- Bei ausgeschalteter automatischer Auswahl wählen Sie mit einem Klick auf eine Karte den Anrufcodec. Unterstützen die Kopfhörer ihn nicht, verwendet BlueCaster den nächstniedrigeren.
- Schließt sich das Mikrofon, kehren die Musikkarten zurück.

Solange das Mikrofon eines LE-Audio-Geräts geöffnet ist, erscheint eine Karte **Mikrofon** (LC3, mono). Bei ausgeschalteter automatischer Auswahl stellt ihr **...** die Abtastrate des Mikrofons ein. Eine Änderung der Rate verbindet das Gerät neu.

### Audiogeräte {#audio-devices}

Audiogeräte listet die Kopfhörer und Lautsprecher auf, an die BlueCaster streamen kann, jeweils mit eigenen Einstellungen.

#### Gerät hinzufügen {#adding-a-device}

1. Versetzen Sie die Kopfhörer in den Kopplungsmodus.
2. Klicken Sie unter **Audiogerät hinzufügen** auf **Geräte suchen**. BlueCaster sucht 30 Sekunden lang nach Geräten in der Nähe.
3. Klicken Sie neben dem Gerät auf **Hinzufügen**. BlueCaster speichert das Gerät und verbindet es.

- Findet die Suche ein Gerät nicht, geben Sie seine Adresse unter **Manuell:** ein und klicken Sie auf **Hinzufügen**.
- Kopfhörer sehen den Adapter unter dem Namen Ihres Computers mit BlueCaster dahinter, z. B. *Taro-PC (BlueCaster)*.
- Hat Windows das Gerät bereits gekoppelt, fragt BlueCaster zuerst nach. Eine Kopplung über diesen Adapter lässt sich übernehmen (siehe [Kopplungen aus Windows übernehmen](#import-pairings)).

{: .warning }
Beim Entfernen eines Geräts werden auch seine Einstellungen und seine Kopplung gelöscht. Das Gerät muss dann neu gekoppelt werden, bevor es sich verbinden kann.

#### Geräteeinstellungen {#device-settings}

| Einstellung | Funktion |
|:------------|:---------|
| **Ausgabequelle** | Der Ton, den BlueCaster an das Gerät sendet (siehe [Ausgabequelle](#output-source)) |
| **Equalizer** | Ein parametrischer EQ für dieses Gerät (siehe [Equalizer](#equalizer)) |
| **Eingangsquelle** | Das Mikrofon der Kopfhörer (siehe [Eingangsquelle](#input-source)) |

#### Ausgabequelle {#output-source}

- Wählen Sie **Windows-Standard** (der Standard für ein neues Gerät), ein Ausgabegerät unter **Soundgeräte**, ein virtuelles Gerät oder eine Anwendung (siehe [Aufnahmemodi](#capture-modes)).
- Neben der Liste steht das Format, in dem Windows das aufgenommene Gerät mischt. Das Format wird bernsteinfarben, wenn die Kopfhörer ein anderes Format streamen. Das Streaming funktioniert trotzdem, mit Umrechnung.

#### Eingangsquelle {#input-source}

**Eingangsquelle** schickt das Mikrofon der Kopfhörer an Windows, für Anrufe und Sprachchat.

- BlueCaster spielt das Mikrofon in ein virtuelles Audiokabel wie VB-CABLE.
- Die Liste nennt jedes Kabel nach der Seite, von der Apps aufnehmen (*CABLE Output* bei VB-CABLE). Wählen Sie diese in Ihren Apps als Mikrofon.
- Solange das Gerät verbunden ist, ist dieses Kabel das Windows-Standardmikrofon. Wird das Gerät getrennt, kehrt der vorherige Standard zurück.

| Modus | Funktion |
|:------|:---------|
| **Aus** | Das Mikrofon ist aus |
| **Auto** | Öffnet das Mikrofon nur, solange eine App davon aufnimmt. Die Wiedergabe behält so die übrige Zeit ihre volle Qualität |

**Aus** und die Mikrofon-Schaltfläche auf Start und im Flyout sind dieselbe Einstellung. Die Schaltfläche stellt den vorherigen Modus wieder her.

#### Solange das Mikrofon offen ist {#microphone-open}

- Ein klassisches Gerät spielt über seine Anrufverbindung: mono in Anrufqualität (CVSD, mSBC oder LC3). Schließt sich das Mikrofon, kehrt das Gerät ohne neue Verbindung zu seinem Codec zurück.
- Ein LE-Audio-Gerät spielt weiter LC3. Die Wiedergabe läuft dann mit der Abtastrate des Mikrofons, meist 32 kHz. Beim Öffnen und Schließen des Mikrofons setzt der Ton kurz aus.
- Manche Kopfhörer lehnen das Mikrofon womöglich ab oder zeigen einen Anruf an, obwohl keiner läuft.

In der Seitenleiste, auf Start und im Flyout zeigt eine Zeile **Mikro:** unter dem Codec Codec und Rate des Mikrofons (*Mikro: mSBC 16 kHz*). Ein roter Punkt kennzeichnet ein offenes Mikrofon.

Die Mikrofon-Schaltfläche neben der Zeile:

| Schaltfläche | Bedeutung |
|:-------------|:----------|
| Durchgestrichen | Das Mikrofon ist aus |
| Gestrichelt | Auto wartet auf eine App |
| Warnzeichen | Das Mikrofon ließ sich nicht öffnen. Fahren Sie mit der Maus über die Schaltfläche, um den Grund zu sehen |

#### Mikrofon anpassen {#microphone-adjustments}

**Mikrofon anpassen** ganz unten bearbeitet das Mikrofon, bevor Apps es erhalten. Änderungen gelten sofort.

| Regler | Funktion |
|:-------|:---------|
| **Mikrofonanpassung verwenden** | Schaltet alle Anpassungen ein oder aus |
| **Verstärkung** | -12 bis +24 dB. Ein Limiter verhindert, dass ein verstärktes Mikrofon übersteuert |
| **Rauschunterdrückung** | Entfernt gleichmäßige Hintergrundgeräusche wie einen Lüfter oder Brummen. Verzögert das Mikrofon um etwa 20 ms |
| **Noise Gate** | Schaltet das Mikrofon stumm, solange es unter dem gewählten Pegel bleibt |
| **Kompressor** | Gleicht die Lautstärke Ihrer Stimme aus: Leises wird lauter, Lautes leiser. Je höher der Wert, desto stärker der Ausgleich |

Der **Mikrofon**-Test unter **Diagnose** nimmt das Mikrofon so auf, wie Apps es hören.

#### Kabel für das Mikrofon {#microphone-cables}

Ist ein Kabel installiert, spielt das Mikrofon eines neuen Geräts hinein: zuerst VB-CABLE, sonst das Hi-Fi Cable, außer das Hi-Fi Cable ist die **Ausgabequelle** des Geräts. Ein klassisches Gerät startet auf **Auto**. Ein LE-Audio-Gerät startet auf **Aus**, weil **Auto** bei LE Audio das Mikrofon offen hält.

| Installierte Kabel | Ton kommt von | Mikrofon spielt in |
|:-------------------|:--------------|:-------------------|
| Beide | Dem Hi-Fi Cable | VB-CABLE |
| Eines | Dem Ton eines Monitors oder Fernsehers, falls vorhanden, sonst der Windows-Standardausgabe | Dieses Kabel |
| Keines, mit dem Ton eines Monitors oder Fernsehers und einer Soundkarte | Dem Monitor oder Fernseher | Die Soundkarte, auf **Aus** gestellt |

- *CABLE Input* und *CABLE Output* sind die beiden Enden eines Kabels. Für eine virtuelle Ausgabequelle und das Mikrofon brauchen Sie also zwei Kabel: das Hi-Fi Cable für den Ton und VB-CABLE für das Mikrofon (siehe [Virtuelle Kabel](#virtual-cables)).
- Installieren Sie später ein Kabel, richtet BlueCaster die Geräte neu ein, die es automatisch eingerichtet hat. Eine selbst gewählte Ausgabequelle oder ein selbst gewähltes Mikrofon bleibt unverändert.
- Die Liste **Eingangsquelle** lässt das Kabel weg, das BlueCaster aufnimmt, und die Liste **Ausgabequelle** das Kabel, in das das Mikrofon spielt.

Warnungen unter **Eingangsquelle**:

- Wiedergabe- und Aufnahmeseite des Hi-Fi Cable laufen in den Soundeinstellungen von Windows mit unterschiedlichen Abtastraten. Hören Apps nichts, stellen Sie beide auf dieselbe Rate.
- Das Kabel des Mikrofons ist die Windows-Standardausgabe. Apps würden dann die Wiedergabe gemischt mit dem Mikrofon hören.

#### Equalizer {#equalizer}

**Equalizer** formt den Ton, der an ein Gerät geht, mit bis zu 16 Punkten. Der Equalizer ist standardmäßig aus. Ein neuer Equalizer startet mit zehn flachen Punkten auf den üblichen Frequenzen eines 10-Band-Equalizers.

| Aktion | So geht's |
|:-------|:----------|
| Punkt hinzufügen | Doppelklicken Sie in das Diagramm, oder klicken Sie auf **Punkt hinzufügen** |
| Punkt verschieben | Ziehen Sie ihn: links/rechts ändert die Frequenz, oben/unten die Verstärkung (±12 dB) |
| Breite (Q) ändern | Drehen Sie das Mausrad über dem Punkt |
| Typ ändern oder Punkt löschen | Rechtsklicken Sie auf den Punkt: **Peak**, **Low-Shelf**, **High-Shelf**, **Low-Cut**, **High-Cut** |
| Genaue Werte eingeben | Klicken Sie auf einen Punkt, und verwenden Sie die Felder unter dem Diagramm |
| Tastatur verwenden | Wechseln Sie mit Tab zu einem Punkt. Die Pfeiltasten verschieben ihn (mit Umschalt in größeren Schritten), Bild auf / Bild ab ändern Q, Entf löscht ihn |
| Punkte in einer Datei speichern | **Exportieren**: im Format von Equalizer APO, das auch AutoEq und viele andere EQ-Apps verwenden |
| Punkte aus einer Datei laden | **Importieren**: ersetzt die Punkte durch die Filter eines parametrischen EQ aus Equalizer APO oder AutoEq (.txt), höchstens 16. Die Vorverstärkung legt BlueCaster selbst fest |

- Änderungen gelten während des Streamings, ohne neue Verbindung.
- Damit Anhebungen nicht übersteuern, senkt BlueCaster den Pegel um die größte Anhebung der Kurve. Wenn Sie ein Band anheben, wird daher der Rest leiser, nicht dieses Band lauter.

Der **Kopfhörer-Equalizer** unten im Dialog steuert den eigenen Equalizer der Ohrhörer, mit denselben Voreinstellungen und Bändern wie in der App des Herstellers. Er erscheint, während unterstützte Ohrhörer streamen (die Hersteller stehen unter [Start](#home)).

- Die Einstellung wird in den Ohrhörern gespeichert. Sie gilt daher auch, wenn Sie am Smartphone hören.
- Wählen Sie **Benutzerdefiniert**, um für jedes Band einen Schieberegler anzuzeigen.
- Der Equalizer von BlueCaster und der Kopfhörer-Equalizer addieren sich. Für die Feinabstimmung am PC stellen Sie den Kopfhörer-Equalizer auf eine neutrale Voreinstellung.

#### Alle Audiogeräte {#all-audio-devices}

**Alle Audiogeräte** über der Liste enthält die Schalter, die für jedes Gerät gelten:

- **Windows-Lautstärke-Sync** (siehe [Lautstärke](#volume))
- **Wiedergabe über die Tasten des Audiogeräts steuern** (siehe [Kopfhörertasten](#headphone-buttons))
- **Automatisch wieder verbinden** (siehe [Zeitüberschreitungen beim Verbinden](#connection-timeouts))
- **Beim Start mit dem zuletzt verwendeten Gerät verbinden** (siehe [Erneut verbinden](#reconnecting))

### Diagnose

Diagnose zeigt, wie gut die Verbindung läuft, und sammelt, was ein Fehlerbericht braucht.

#### Registerkarten und Werkzeuge {#diagnostics-tabs}

| Registerkarte oder Werkzeug | Was sie zeigt |
|:----------------------------|:--------------|
| **Verbindungsqualität** | Während des Streamings: Bitrate, verworfene Pakete, Sendewarteschlange, gemeldete Verzögerung, Funkzeit, Signal und AFH-Kanäle (siehe [Verbindungsqualität und AFH](#link-quality)). Bei offenem Headset-Mikrofon auch die Anrufverbindung und eine Karte **Mikrofon** |
| **Funk** | Welche der 79 Bluetooth-Kanäle die Verbindung nutzt, dazu die WLAN-Kanäle und Tipps für eine störungsfreiere Verbindung (siehe [Der Funk-Tab](advanced#radio-tab)) |
| **Codec-Details** | Im Entwicklermodus, während des Streamings: Mediennutzdaten und Codec-Frames sowie das, was das Gerät aufführt, neben dem, was verwendet wird |
| **Mikrofon** | Testet das Headset-Mikrofon eines klassischen Geräts: **Aufnehmen** nimmt bis zu 10 Sekunden auf, **Abspielen** spielt die Aufnahme auf den Kopfhörern ab. Für LE Audio noch nicht verfügbar |
| **Verbindungsablauf** | Die elf Phasen des letzten Verbindungsversuchs, jeweils als OK, Warnung oder Fehler markiert. **Ablauf kopieren** kopiert den Ablauf |
| **Protokoll** | Das Live-Protokoll, gefiltert nach Stufe, nach Text oder auf den aktuellen Versuch. **Protokollordner öffnen** öffnet die Protokolldateien, die nicht maskiert sind |
| **HCI-Aufzeichnung starten** | Zeichnet den Bluetooth-Verkehr auf (siehe [Den Medienstream prüfen](advanced#verify-stream)) |
| **Diagnose kopieren** | Eine Zusammenfassung für einen Fehlerbericht: Version, Betriebssystem, Adapter, Audiogerät, Ablauf, Warnungen und das aktuelle Protokoll |

**Bluetooth-Adressen maskieren** (standardmäßig eingeschaltet) ersetzt Adressen und Gerätenamen durch `<addr-1>`, `<device-1>` usw. Die Maskierung blendet außerdem USB-Seriennummern, Dateipfade und Ihr Windows-Konto aus. Absturzberichte und kopierte Fehlertexte werden genauso maskiert.

#### Problem melden {#report-a-problem}

1. Wählen Sie unter **Ausführliche Protokollierung** **Detailliert (debug)** oder **Alles (trace, 1 Stunde)**.
2. Stellen Sie das Problem nach.
3. Klicken Sie unter **Diagnosepaket** auf **Speichern…**, und wählen Sie, ob HCI-Mitschnitte enthalten sein sollen. BlueCaster speichert eine einzelne `.zip`-Datei mit den Protokollen, Absturzberichten, Systeminformationen, Einstellungen (nie die Verbindungsschlüssel) und dem HCI-Flugschreiber.
4. Klicken Sie auf **Auf GitHub melden**, um einen neuen Fehlerbericht zu öffnen, in dem die Diagnoseinformationen bereits eingetragen sind. Ziehen Sie das Paket hinein.

- Debug bleibt 24 Stunden eingeschaltet, auch über Neustarts hinweg, und schaltet sich dann automatisch aus.
- Pakete werden in `logs\bundles\` des Einstellungsordners gespeichert. Die neuesten 3 bleiben erhalten.

{: .note }
Lassen Sie HCI-Mitschnitte aus, sofern Sie nicht darum gebeten wurden. HCI-Mitschnitte behalten Bluetooth-Adressen und Gerätenamen, aber nicht die Kopplungsschlüssel.

#### Ständige Aufzeichnung {#always-recorded}

BlueCaster zeichnet außerdem ständig einige Daten auf, damit sich auch ein Problem, das nur einmal aufgetreten ist, noch untersuchen lässt:

- **HCI-Flugschreiber**: die letzten Minuten des Bluetooth-Verkehrs, ohne Kopplungsschlüssel. Sie werden in `logs\hci\` gespeichert, sobald ein Stream fehlschlägt oder eine Verbindung abbricht. Die neuesten 10 Dateien bleiben erhalten.
- **Absturzberichte**: ein Minidump und eine Textdatei in `logs\crash\`. Die neuesten 5 pro Programm bleiben erhalten.
- **Protokolle**: Das Protokoll eines normalen Tages bleibt deutlich unter 1 MB, und 7 Tage werden aufbewahrt. Mit ausführlicher Protokollierung enthält die Datei eines Tages höchstens 100 MB an Debug-Zeilen.

### Adapter

Adapter zeigt Ihre USB-Bluetooth-Adapter und richtet deren Treiber und Firmware ein.

#### Adapterliste {#adapter-list}

- Jeder Adapter zeigt Chip, Adresse, USB-ID, Bluetooth-Version, **Treiber** und **Firmware**. Die Liste aktualisiert sich, wenn Sie einen Adapter ein- oder ausstecken.
- **Treiber** ist **Originaltreiber** (der von Windows oder vom Hersteller installierte) oder **WinUSB** (der, den BlueCaster verwendet).
- Die meisten Adapter zeigen Adresse und Bluetooth-Version, sobald das Bluetooth von Windows oder BlueCaster sie verwendet hat. Realtek-Adapter zeigen ihre Adresse von Anfang an.

#### Treiber und Firmware {#adapter-driver-firmware}

- **Durch WinUSB-Treiber ersetzen** / **Originaltreiber wiederherstellen** (siehe [Einrichtung](setup#winusb)). Windows fragt jedes Mal nach Administratorrechten.
- Beim Wiederherstellen erhält Windows außerdem die neueren Kopplungen von BlueCaster für die Geräte, die Windows über diesen Adapter gekoppelt hatte. Diese Geräte verbinden sich in Windows dann ohne erneutes Koppeln.
- **Bluetooth-Chip** bietet **Firmware herunterladen**, **Downloadseite öffnen** und **Firmware-Ordner öffnen** (siehe [Firmware](setup#firmware)). Adapter anderer Hersteller zeigen, woher ihre Firmware kommt, etwa **Aus dem Treiber von MediaTek** oder **Nicht nötig**.
- Ein Realtek-Adapter, dessen Firmware aus dem Windows-Treiber von Realtek kommt, zeigt **Eigene Firmware verwenden**. Mit **Firmware des Treibers verwenden** wechseln Sie zurück.
- Kommt die Firmware aus dem Windows-Treiber des Herstellers, zeigt das Feld **Firmware** den Dateinamen und die Treiberversion.

{: .note }
**Einschränkung:** Beim Wiederherstellen werden keine LE-Schlüssel nach Windows kopiert. Ein Gerät, das Windows über LE nutzt (LE Audio), muss in Windows neu gekoppelt werden. Im Entwicklermodus lässt sich das Kopieren der LE-Schlüssel ausprobieren (siehe [Debug](advanced#developer-debug)).

#### Adapter, die BlueCaster nicht verwenden kann {#unsupported-adapters}

Ein Adapter, den BlueCaster nicht verwenden kann (einige Modelle von MediaTek und Qualcomm), behält seinen Treiber. Seine Schaltflächen für WinUSB und Firmware sind deaktiviert. Ist **Chip-Tools und nicht unterstützte Adapter** unter **Tools > Tools auswählen** eingeschaltet, können Sie ihm trotzdem WinUSB zuweisen und die Angaben des Chips für einen Bericht auslesen (siehe [Chip](advanced#developer-chip)).

#### Bluetooth und WLAN {#adapter-bluetooth-wifi}

- **WLAN-Kanäle meiden**, auf der Registerkarte **Funk**: Automatisch, Aus oder Manuell (siehe [WLAN-Kanäle meiden](#avoid-wifi)).
- Darunter zeigt die Registerkarte **Funk** dieselbe Kanalkarte wie **Diagnose > Funk** (siehe [Der Funk-Tab](advanced#radio-tab)).
- **Bluetooth-Stack**: der Zustand von Bluetooth und **Bluetooth neu starten**.

#### Zwei Adapter {#two-adapters}

- Sobald zwei Adapter WinUSB haben, zeigt jede Karte **Diesen Adapter verwenden**. Bluetooth startet dann auf diesem Adapter neu, und ein laufender Stream verbindet sich erneut.
- **Automatisch wählen** kehrt zum ersten gefundenen Adapter zurück.
- Der verwendete Adapter ist mit **In Verwendung** markiert. Ein gewählter Adapter, der noch nicht verwendet wird, etwa weil ein anderes Programm ihn belegt, ist mit **Gewählt** markiert.

### Einstellungen

| Registerkarte | Einstellungen |
|:----------|:--------------|
| Allgemein | Darstellung: Sprache, Design (System / Hell / Dunkel)<br>Start: **Mit Windows starten** und **Im Infobereich starten** (siehe [Mit Windows starten](#autostart)), **In den Infobereich minimieren** und **Kleines Fenster öffnen über** (siehe [Infobereich und Flyout](#tray))<br>Benachrichtigungen: **Benachrichtigen, wenn ein Gerät verbunden wird** (standardmäßig an); **Bei niedrigem Akkustand benachrichtigen**: **Unter 20%** (Standard), **Unter 10%**, **Unter 5%** oder **Nie**, einmal pro Verbindung |
| Tastenkombinationen | Tastenkombinationen für **Verbinden oder trennen**, **Zum nächsten Gerät wechseln**, **Mikrofon-Stummschaltung ein/aus** und **Audioverzögerung zurücksetzen** (siehe [Wachsende Verzögerung](#growing-delay)). Unter **Geräuschkontrolle** gibt es für Ohrhörer mit Geräuschkontrolle eine Tastenkombination für jeden Modus sowie **Nächster Modus** und **Aus**. Drücken Sie die Tastenkombination eines Modus einmal, um den Modus einzuschalten, und erneut, um die Geräuschkontrolle auszuschalten. **Nächster Modus** wechselt zum nächsten Modus, den die Ohrhörer unterstützen. Diese Tastenkombinationen erscheinen im Entwicklermodus oder wenn die verbundenen Ohrhörer Geräuschkontrolle bieten. Wählen Sie zum Festlegen die Schaltfläche aus, und drücken Sie die Tasten: Strg, Alt, Umschalt oder Win zusammen mit einem Buchstaben, einer Ziffer, F1 bis F24, Leertaste, einer Pfeiltaste, Einfg, Entf, Pos1, Ende, Bild auf, Bild ab oder einer Taste des Ziffernblocks außer der Eingabetaste. Die Ziffern und die Kommataste des Ziffernblocks funktionieren nur, wenn die Num-Taste aktiviert ist. Die Tastenkombinationen funktionieren in jeder App, auch in Spielen. Verwendet eine andere App eine Tastenkombination bereits, steht ein Hinweis in der Zeile dieser Tastenkombination. |
| Updates | **Nach Updates suchen**, **Beim Start nach Updates suchen**, **Vorabversionen bei der Updatesuche einbeziehen**, **Jetzt aktualisieren** (siehe [Updates](#updates)) |
| Erweitert | **Entwicklermodus** (siehe [Erweiterte Funktionen und Entwicklermodus](advanced#developer-mode)), **Einstellungsordner öffnen**, **Einrichtung ausführen**, **Sichern**, **Wiederherstellen**, **Alle Einstellungen zurücksetzen** |

**BlueCaster beenden** steht auf jeder Registerkarte ganz unten. **Info** zeigt die Version, die Lizenzen und den Dialog der virtuellen Audiokabel.

### Einrichtung beim ersten Start

Der **Einrichtungsassistent** öffnet sich beim ersten Start, bis Sie ihn einmal abschließen oder überspringen. **Einstellungen > Erweitert > Einrichtung ausführen** öffnet ihn erneut. Siehe [Einrichtung](setup#first-run).

1. Wählen Sie Adapter, Treiber und Firmware. Geräte, die Windows über den Adapter gekoppelt hat, werden zuerst genannt, da sie danach mit Windows nicht mehr funktionieren.
2. Suchen Sie Ihre Audiogeräte. **Verbinden** speichert ein Gerät mit den besten Einstellungen dafür und verbindet es. **Kopplungen aus Windows übernehmen** übernimmt Geräte, die Windows gekoppelt hat (siehe [Kopplungen aus Windows übernehmen](#import-pairings)). **Weiter** funktioniert auch ohne Gerät.
3. Legen Sie die **Allgemeinen Einstellungen** fest: Design, **Mit Windows starten** und **Im Infobereich starten** (bei einer ersten Einrichtung beide an), Benachrichtigungen und **Beim Start nach Updates suchen**.

## Infobereich und Flyout {#tray}

BlueCaster läuft im Infobereich weiter, mit oder ohne Fenster.

- **Linksklick** auf das Symbol im Infobereich öffnet das Flyout: das Gerät und seinen Zustand, **Verbinden** / **Trennen**, die Lautstärke, die Geräteauswahl, den Codec, die Verbindungsqualität und **BlueCaster öffnen**. Mit Esc oder einem Klick an eine andere Stelle blenden Sie das Flyout aus.
- **Rechtsklick** öffnet das Menü: **BlueCaster öffnen**, die ersten 10 Geräte (ein Klick verbindet das Gerät), beim Streamen an Ohrhörer mit Geräuschkontrolle die Modi der **Geräuschkontrolle**, **Trennen** und **Beenden**.
- Im Entwicklermodus zeigt **Entwickler > Funktionen > Akkustand im Infobereichssymbol anzeigen** den Akkustand des Geräts, an das gestreamt wird, als Zahl im Symbol. Meldet ein Gerät keinen Akkustand, bleibt das BlueCaster-Symbol.

### Wo sich das Flyout öffnet {#flyout-position}

**Einstellungen > Allgemein > Kleines Fenster öffnen über**:

| Auswahl | Das Symbol im Infobereich öffnet | Das Flyout |
|:--------|:---------------------------------|:-----------|
| **Infobereich-Symbol** (Standard) | Das Flyout | Öffnet sich am Symbol im Infobereich |
| **Schnelleinstellungen (Lautstärketaste)** (Windows 11) | Das Hauptfenster | Öffnet sich zusammen mit den Schnelleinstellungen, über deren Bereichen, und schließt sich mit ihnen |
| **Gar nicht** | Das Hauptfenster | Öffnet sich nicht |

### Minimieren und Schließen {#tray-minimize}

- Ist **Einstellungen > Allgemein > In den Infobereich minimieren** eingeschaltet (Standard), blendet das Minimieren oder Schließen das Fenster nur in den Infobereich aus. Das Streaming läuft weiter.
- Ist die Einstellung aus, wird das Fenster in die Taskleiste minimiert, und Schließen beendet BlueCaster.
- **Beenden** im Menü des Infobereichs oder **Einstellungen > BlueCaster beenden** stoppt das Streaming, gibt den Adapter frei und beendet BlueCaster vollständig.

## Mit Windows starten {#autostart}

**Einstellungen > Allgemein > Mit Windows starten** startet BlueCaster bei der Anmeldung.

- Ist **Im Infobereich starten** eingeschaltet, erscheint nur das Symbol im Infobereich.
- Ist **Im Infobereich starten** aus (Standard), öffnet sich das Hauptfenster.

## Einstellungsordner {#settings-folder}

BlueCaster speichert seine Einstellungen, gespeicherten Geräte, Kopplungen und Protokolle in `%AppData%\BlueCaster` (**Einstellungen > Erweitert > Einstellungsordner öffnen**). So verwenden Sie einen anderen Ordner, etwa einen, den mehrere Windows-Installationen auf demselben PC gemeinsam nutzen:

1. Beenden Sie BlueCaster (**Einstellungen > BlueCaster beenden**).
2. Um Ihre aktuellen Einstellungen zu behalten, kopieren Sie den gesamten Inhalt von `%AppData%\BlueCaster` in den neuen Ordner.
3. Öffnen Sie über das Startmenü **Umgebungsvariablen für dieses Konto bearbeiten**. Fügen Sie eine Variable namens `BLUECASTER_CONFIG_DIR` hinzu, und geben Sie als Wert den Ordner ein, zum Beispiel `D:\BlueCaster`.
4. Melden Sie sich ab und wieder an, und starten Sie BlueCaster.

- Geben Sie in jeder Installation den Pfad so ein, wie diese Installation ihn sieht: Laufwerksbuchstaben können sich unterscheiden.
- Installationen mit demselben Bluetooth-Adapter teilen auch die Kopplungen.

{: .warning }
Führen Sie BlueCaster nicht gleichzeitig in zwei Installationen mit demselben Ordner aus.

## Sichern, Wiederherstellen und Zurücksetzen {#backup}

**Einstellungen > Erweitert > Sicherung** speichert Ihre Einstellungen, Profile, gespeicherten Geräte und Firmwaredateien in einer ZIP-Datei.

- **Sichern** fragt, wo die Datei gespeichert werden soll. Schalten Sie **Kopplungen einschließen** ein, um auch die Kopplungen Ihrer Kopfhörer zu sichern. Die Kopplungsschlüssel bleiben verschlüsselt, daher kann nur dasselbe Windows-Konto sie wiederherstellen.
- **Wiederherstellen** öffnet eine Sicherung und zeigt, wann sie erstellt wurde. Die Wiederherstellung ersetzt Ihre aktuellen Einstellungen und gespeicherten Geräte und, falls die Sicherung sie enthält, die Kopplungen. Kopplungen, die nicht in der Sicherung sind, bleiben erhalten. Eine Sicherung einer neueren BlueCaster-Version lässt sich nicht wiederherstellen.
- **Alle Einstellungen zurücksetzen** entfernt Ihre Einstellungen, Profile, gespeicherten Geräte und Kopplungen. Kopfhörer müssen danach erneut gekoppelt werden. Firmwaredateien, Protokolle und der Treiber des Adapters bleiben erhalten. **Zuerst sichern** speichert vor dem Zurücksetzen eine Sicherung.

Während der Wiederherstellung oder des Zurücksetzens wird die Wiedergabe beendet, und BlueCaster startet automatisch neu. Protokolle sind nicht Teil einer Sicherung.

## CLI-Modus {#cli-mode}

`bluecaster-core.exe --cli` streamt aus einer Konsole und nutzt denselben Kern wie das Fenster.

- Beenden Sie BlueCaster vorher (Infobereich > **Beenden**), denn nur ein Programm kann den Adapter gleichzeitig verwenden.
- Die CLI liest die Einstellungen der gespeicherten Geräte nicht. Sie übergeben alles als Optionen.
- Alle Optionen, auch die für Tests, finden Sie unter [Alle Optionen](advanced#all-options).

### Grundlagen

```bash
# Besten Codec automatisch wählen
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF
```

Strg+C beendet das Streaming. Die CLI gibt Zustand, Codec und Bitrate aus und am Ende die gesendeten und verworfenen Pakete.

### Codec-Auswahl

```bash
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ldac      # LDAC
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptxhd    # aptX HD
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptxll    # aptX Low Latency
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptx      # aptX
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aac       # AAC
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c sbc       # SBC
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c lhdcv5    # LHDC V5
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c opus      # Opus (48 kHz, 256 kbps)
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c opus05    # Opus 05 von PipeWire (zu PipeWire-Senken)
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ssc       # SSC, der Codec von Samsung für Galaxy Buds
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptxad    # aptX Adaptive (48 kHz; --rate 96000 für 96 kHz)
```

`-c auto` (Standard) verwendet die Reihenfolge der automatischen Auswahl. Bieten die Kopfhörer den angeforderten Codec nicht an, bricht die CLI mit einem Fehler ab. Fügen Sie `--fallback` hinzu, um wie die App stattdessen den besten angebotenen Codec zu verwenden.

### Qualität

```bash
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ldac -q hq   # Hoch, 990 kbps (Standard)
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ldac -q sq   # Mittel, 660 kbps
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c ldac -q mq   # Niedrig, 330 kbps

# LHDC V5: hq 1000 / mhq 900 / sq 500 / mq 400 kbps
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c lhdcv5 -q sq   # Mittel, 500 kbps

# aptX Adaptive: hq 427 / ll 265 kbps
bluecaster-core.exe --cli -d AA:BB:CC:DD:EE:FF -c aptxad -q ll   # Niedrige Latenz
```

Die übrigen Codecs haben keine Qualitätseinstellung. Hat ein Codec die gewählte Stufe nicht, läuft er als `hq`.

### ABR (adaptive Bitrate) {#abr}

ABR senkt die Bitrate, wenn die Bluetooth-Verbindung instabil ist, und erhöht sie wieder, wenn sich die Bedingungen bessern. Im Fenster finden Sie ABR in den Einstellungen eines Codecs. Im CLI-Modus fügen Sie `-a` hinzu.

| Codec | Was ABR tut |
|:------|:------------|
| LDAC | Wechselt zwischen seinen Qualitätsstufen |
| LHDC V5 | Bleibt zwischen 160 und 400 kbps. Fällt auf die unterste Stufe, sobald die Verbindung Probleme hat, und steigt dann alle 5 s um eine Stufe wieder an |
| aptX Adaptive | Wechselt innerhalb von Hoch zwischen seinen Stufen (siehe [aptX Adaptive](#aptx-adaptive)) |
| SBC, SBC XQ | Senkt den Bitpool um 2 und erhöht ihn jede Sekunde um 1 |

Bei SBC, SBC XQ, LHDC V5 und aptX Adaptive pendelt sich ein Gerät, das eine Stufe tiefer zurechtkommt, dort ein. Eine Stufe, von der ABR zurückweichen musste, versucht ABR nach 10 s erneut, danach jeweils nach doppelt so langer Zeit, bis zu 2 Minuten.

### Gerätesuche

Versetzen Sie die Kopfhörer vorher in den Kopplungsmodus.

```bash
# Geräte in der Nähe, gefunden mit dem USB-Adapter (10 Sekunden; --scan 20 für länger)
bluecaster-core.exe --cli --scan
```

## Aufnahmemodi {#capture-modes}

Der Aufnahmemodus entscheidet, welcher Ton bei den Kopfhörern ankommt. Sie wählen ihn unter **Audiogeräte** als **Ausgabequelle**:

| Modus | Was aufgenommen wird |
|:------|:---------------------|
| Windows-Standard | Was das Windows-Standardausgabegerät wiedergibt: alle Apps gemischt |
| Virtuelles Gerät | Was Apps auf dem ausgewählten Gerät wiedergeben (z. B. VB-CABLE) |
| Ein Soundgerät | Was ein Ausgabegerät wiedergibt (Lautsprecher, ein USB-Headset, ein Fernseher, ...) |
| Anwendung | Nur was eine App wiedergibt. Erfordert Windows 11 oder Windows 10 Version 2004 (Build 19041) oder höher |

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    apps["Apps"] --> out["Ausgabegerät<br>(Lautsprecher, HDMI-Fernseher, ...)"]
    apps --> virt["Virtuelles Gerät<br>(VB-CABLE, ...)"]
    out --> there["Spielt auch dort"]
    out -.->|"Windows-Standard /<br>ein Soundgerät"| bc["BlueCaster"]
    virt -.->|"Virtuelles Gerät"| bc
    apps -.->|"Anwendung:<br>nur eine App"| bc
    bc --> hp["Bluetooth-Kopfhörer"]
```

{: .note }
Die Aufnahme von **Windows-Standard** kopiert den Ton, der Ton wird also auch auf dem Standardausgabegerät wiedergegeben. Um ihn nur auf den Bluetooth-Kopfhörern zu hören, verwenden Sie ein virtuelles Gerät wie VB-CABLE.

### Windows-Standardausgabe während der Verbindung {#default-output-while-connected}

Mit einem virtuellen Gerät oder einem Soundgerät macht BlueCaster das ausgewählte Gerät während des Streamings zur Windows-Standardausgabe. So geben Apps darauf wieder, ohne dass Sie Windows-Einstellungen ändern müssen.

- Endet das Streaming, stellt BlueCaster das vorherige Standardgerät wieder her.
- Das Standardkommunikationsgerät (von Telefonie-Apps verwendet) ändert BlueCaster nicht.
- Manche Apps spielen weiter auf dem vorherigen Gerät, bis sie neu gestartet werden.
- Wird BlueCaster unerwartet beendet, stellen Sie das Standardgerät in den Soundeinstellungen von Windows zurück.

### Virtuelle Kabel {#virtual-cables}

Für den Ton wird das **Hi-Fi Cable** von VB-Audio empfohlen, da es die geringste Verzögerung hinzufügt. Auf [der Seite von VB-Audio](https://vb-audio.com/Cable/) heißt es *HiFi-Cable & ASIO-Bridge*. Für das Mikrofon der Kopfhörer wird **VB-CABLE** empfohlen.

- Solange eines der Kabel fehlt, zeigen **Audiogeräte** und die Einrichtung eine Warnung. **Mehr erfahren** in der Warnung listet beide Kabel auf.
- **Installieren** bei VB-CABLE lädt das VB-CABLE-Paket von VB-Audio herunter (1,3 MB) und installiert es unverändert. Erscheint das Kabel nicht, starten Sie Windows neu.
- **Herunterladen** beim Hi-Fi Cable öffnet die Seite von VB-Audio. Das Hi-Fi Cable wird zusammen mit ASIO Bridge installiert.
- Ein installiertes Kabel hat **Deinstallieren**. Ist das Kabel danach noch aufgeführt, starten Sie Windows neu.

{: .note }
Beide Kabel sind Donationware von VB-Audio ([vb-cable.com](https://vb-cable.com/)), und Spenden gehen an VB-Audio. In einem Unternehmen oder einer anderen Organisation verlangt VB-Audio eine Lizenz pro Installation ([Lizenzierung](https://vb-audio.com/Services/licensing.htm)).

### Soundgeräte {#sound-devices}

Ein freier Ausgang, etwa der HDMI-Ton eines Monitors, kann ein virtuelles Kabel ersetzen.

- BlueCaster nimmt auf, was das gewählte Gerät wiedergibt, und macht das Gerät während des Streamings zur Windows-Standardausgabe.
- Fehlt das Gerät beim Verbinden (ausgesteckt oder deaktiviert), sendet BlueCaster stattdessen **Windows-Standard**, und der Verbindungsstatus weist darauf hin.

{: .note }
Steht die Abtastrate auf Automatisch, fordert BlueCaster bei Windows 48 kHz an (oder eine andere Rate, die die Kopfhörer aufführen), und Windows rechnet um. Das **Standardformat** in den Soundeinstellungen von Windows müssen Sie nicht ändern. Für LDAC mit 96 kHz wählen Sie 96 kHz in den Einstellungen des Codecs.

### Exklusiver Modus {#exclusive-mode}

Eine Anwendung, die im exklusiven Modus wiedergibt („WASAPI Exclusive“), umgeht den Windows-Mixer. BlueCaster kann diesen Ton dann nicht vom Gerät aufnehmen.

- Bei einem virtuellen Kabel nimmt BlueCaster stattdessen die Aufnahmeseite des Kabels auf (*CABLE Output*) und wechselt zurück, sobald die Anwendung das Kabel freigibt.
- Die meisten Soundgeräte haben keine Aufnahmeseite. Solange die Anwendung das Gerät belegt, kommt bei den Kopfhörern kein Ton an, und Start weist darauf hin.

Um das zu vermeiden, stellen Sie die Anwendung auf den freigegebenen Modus um, oder:

1. Öffnen Sie **Systemsteuerung > Sound**.
2. Wählen Sie auf der Registerkarte **Wiedergabe** das Gerät aus und klicken Sie auf **Eigenschaften**.
3. Deaktivieren Sie auf der Registerkarte **Erweitert** die Option **Anwendungen haben alleinige Kontrolle über dieses Gerät**.

### Modus Anwendung {#application-mode}

Der Modus Anwendung sendet den Ton einer einzelnen App, etwa eines Musikplayers, eines Browsers oder einer Effekt-App.

1. Öffnen Sie unter **Audiogeräte** die Liste **Ausgabequelle**. Unter Anwendung zeigt die Liste die Apps, die gerade Ton wiedergeben.
2. Fehlt Ihre App, starten Sie darin die Wiedergabe und klicken Sie auf **Aktualisieren**.
3. Wählen Sie die App.

- Untergeordnete Prozesse der App sind eingeschlossen, daher funktionieren auch Browser.
- Die App muss nicht laufen. BlueCaster beginnt zu senden, sobald die App startet, und nimmt die App nach einem Neustart wieder auf.
- Die App spielt auch weiterhin auf ihrem eigenen Ausgabegerät. Um sie nur auf den Kopfhörern zu hören, schalten Sie dieses Ausgabegerät stumm. Das ändert nichts an dem, was BlueCaster aufnimmt.
- Der Regler der App im Lautstärkemixer von Windows ändert den Pegel, der an die Kopfhörer gesendet wird. Gesamtlautstärke und Lautstärketasten tun das nicht (mit **Windows-Lautstärke-Sync** ändern sie stattdessen die Lautstärke der Kopfhörer).
- Unter Windows 10 vor Version 2004 zeigt das Verbinden einen Fehler, der Sie bittet, eine andere Ausgabequelle zu wählen.

{: .warning }
Schalten Sie die App nicht im Lautstärkemixer von Windows stumm, sonst erhalten auch die Kopfhörer nur Stille.

### Lautstärke {#volume}

Während des Streamings stellt der Regler **Lautstärke** auf Start und im Flyout die Lautstärke direkt an den Kopfhörern ein. Der Ton behält so seine volle Auflösung.

- Der Regler braucht AVRCP Absolute Volume an den Kopfhörern. Sonst ist er deaktiviert.
- Bei Lautstärke 0 sendet BlueCaster Stille, denn viele Kopfhörer spielen bei ihrer niedrigsten Lautstärke noch leise.
- Der Regler folgt den Lautstärketasten und der Touch-Bedienung der Kopfhörer.
- Die Lautstärke jedes Geräts wird gespeichert und beim Verbinden wiederhergestellt.

#### Windows-Lautstärke-Sync {#windows-volume-sync}

**Windows-Lautstärke-Sync** (unter **Audiogeräte**; standardmäßig eingeschaltet) koppelt während des Streamings eine Windows-Lautstärke an die Lautstärke der Kopfhörer:

| Ausgabequelle | Synchronisierte Lautstärke |
|:--------------|:---------------------------|
| **Windows-Standard**, eine Anwendung | Die des Standardausgabegeräts |
| Ein virtuelles Gerät, ein Soundgerät | Die des ausgewählten Geräts |

- Die Tasten der Kopfhörer, der Regler **Lautstärke** und die synchronisierte Windows-Lautstärke ändern sich gemeinsam.
- Der Ton wird nur einmal abgesenkt, an den Kopfhörern.
- Verändert die synchronisierte Lautstärke auch den aufgenommenen Ton, wirkt sie doppelt. Schalten Sie die Synchronisierung dann aus (siehe [Systemweite Effekt-Apps](#effects-apps)).
- Die Stummschaltung wird nicht synchronisiert: Ein stummgeschaltetes Ausgabegerät hält den PC still, schaltet aber die Kopfhörer nicht stumm.
- Damit die neue Lautstärke auf dem Bildschirm erscheint, wenn Sie sie an den Kopfhörern ändern, aktivieren Sie **Windows-Lautstärkeanzeige einblenden, wenn die Lautstärke am Audiogerät geändert wird**. BlueCaster sendet Windows dann die passende Lautstärketaste (lauter oder leiser). Die Anzeige erscheint nur, wenn das synchronisierte Gerät das Standardausgabegerät von Windows ist. Andere Programme, die auf die Lautstärketasten reagieren, empfangen diese Tasten ebenfalls.

### Kopfhörertasten {#headphone-buttons}

Die Tasten der Kopfhörer für Wiedergabe/Pause, nächsten und vorherigen Titel und Stopp steuern während des Streamings die Wiedergabe auf dem PC. BlueCaster gibt sie als Medientasten an Windows weiter, und diese gehen an die App, die in der Mediensteuerung von Windows angezeigt wird.

- Wiedergabe und Pause wirken beide als Windows-Taste Wiedergabe/Pause.
- Vor- und Zurückspulen haben keine Medientaste in Windows und werden ignoriert.
- Um die Tasten auszuschalten, etwa wenn ein anderes Programm ebenfalls auf die Medientasten reagiert, verwenden Sie **Audiogeräte > Wiedergabe über die Tasten des Audiogeräts steuern**.
- Die Tasten brauchen AVRCP, was fast alle Kopfhörer haben.

### Systemweite Effekt-Apps {#effects-apps}

Eine systemweite Effekt-App (ein Equalizer, ein Klangverbesserer, eine App für virtuellen Surround-Sound, ...) installiert meist ein eigenes virtuelles Ausgabegerät. Die Ausgabequelle entscheidet, ob die Kopfhörer die Effekte erhalten:

| Einstellung | Was bei den Kopfhörern ankommt |
|:------------|:-------------------------------|
| Virtuelles Gerät: das eigene virtuelle Gerät der Effekt-App | Der Ton **vor** den Effekten |
| Anwendung: die Effekt-App | Der Ton **nach** den Effekten (empfohlen) |
| Virtuelles Gerät: das Ausgabegerät der Effekt-App (z. B. VB-CABLE als deren Ausgabe) | Der Ton nach den Effekten (für Windows-Versionen ohne Modus Anwendung) |

- Im Modus Anwendung dient das Ausgabegerät der Effekt-App nur als Ziel. Damit der PC still bleibt, wählen Sie eine Ausgabe, die niemand hört (z. B. den HDMI-Ton eines Monitors), oder schalten Sie dieses Gerät stumm. Das Gerät muss aktiviert und angeschlossen sein.
- Ist das virtuelle Gerät der Effekt-App die Windows-Standardausgabe, senkt seine Lautstärke auch das ab, was die Effekt-App empfängt. Schalten Sie **Windows-Lautstärke-Sync** aus, und verwenden Sie stattdessen die Lautstärke der Kopfhörer.

#### Warum BlueCaster kein eigenes virtuelles Ausgabegerät hat {#no-virtual-device}

Damit Bluetooth-Kopfhörer als Ausgabegerät in Windows erscheinen, wäre ein Audiotreiber im Kernelmodus nötig. Ein Fehler in einem solchen Treiber kann Windows zum Absturz bringen. Außerdem lädt Windows nur Treiber, die Microsoft signiert hat, und dafür sind ein Firmenkonto und ein teures Zertifikat nötig. Der Modus Anwendung oder ein kostenloses virtuelles Gerät wie VB-CABLE erfüllt denselben Zweck.

## Codec-Vergleich

| Codec | Am besten für | Nachteil |
|:------|:--------------|:---------|
| LHDC V5 | Höchste Bitrate und Abtastrate (bis 1000 kbps, 192 kHz) | Wenige Geräte; benötigt eine stabile Verbindung |
| LDAC (HQ) | Höchste Audioqualität bei vielen Sony- und Android-orientierten Geräten | Höhere Latenz, benötigt eine stabile Verbindung |
| LDAC (ABR) | Qualität + Stabilität | Bitrate schwankt mit der Verbindung |
| aptX Adaptive | Hohe Qualität mit einem Modus mit geringer Latenz, bei Geräten auf Qualcomm-Basis | Bitrate schwankt mit der Verbindung |
| Opus | Effizient, gute Qualität bei 256 kbps | Wenige Senken (A2DP-Opus von Android, PipeWire) |
| aptX HD | Hohe Qualität, breitere Geräteunterstützung | Fest 576 kbps |
| aptX | Breiteste Unterstützung unter aptX-Geräten | 16 Bit, 352/384 kbps |
| aptX LL | Spiele, Video (geringe Latenz) | Geringere Audioqualität (16 Bit) |
| AAC | Apple-Geräte, gute Effizienz | Mittlere Qualität |
| SBC XQ | Deutlich besser als SBC bei jedem Gerät, dessen SBC es zulässt | Benötigt Dual Channel und Bitpool ≥ 29; ~385-552 kbps |
| SBC | Maximale Kompatibilität | Niedrigste Audioqualität |

## aptX-Familie und aptX Adaptive {#aptx-compatibility}

BlueCaster kodiert drei aptX-Codecs mit [libopenaptx](https://github.com/pali/libopenaptx). Für aptX Adaptive verwendet BlueCaster den Encoder von [AKS-Logic/aptx-adaptive-linux](https://github.com/AKS-Logic/aptx-adaptive-linux) (siehe [aptX-Adaptive-Encoder](advanced#aptx-adaptive-encoder)).

{: .warning }
**aptX HD und aptX Low Latency** bestehen Round-Trip-Tests (Kodieren/Dekodieren), wurden aber noch nicht mit echten Kopfhörern geprüft.

{: .note }
**Nur klassisches aptX nötig?** Windows 10 unterstützt klassisches aptX bereits in seinem integrierten Bluetooth-Stack. Dafür brauchen Sie BlueCaster also nicht.

| Codec | Vendor ID / Codec ID | RTP-Header | Status |
|:------|:---------------------|:-----------|:-------|
| aptX Adaptive | 0x000000D7 / 0x00AD | Ja | Unterstützt (265-427 kbps, 48 / 96 kHz, 24 Bit) |
| aptX HD | 0x000000D7 / 0x0024 | Ja | Unterstützt (576 kbps, 24-Bit-Eingang) |
| aptX | 0x0000004F / 0x0001 | Nein | Unterstützt (352/384 kbps bei 44,1/48 kHz) |
| aptX Low Latency | 0x0000000A oder 0x000000D7 / 0x0002 | Nein | Unterstützt (352 kbps) |

### aptX Adaptive {#aptx-adaptive}

{: .note }
aptX Adaptive ist mit echten Kopfhörern bei 48 kHz und 96 kHz bestätigt ([#86](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/86)). [Rückmeldungen willkommen](https://github.com/SeiyaFunaokaJP/BlueCaster/issues/11).

- **Format**: 48 kHz Stereo, 24 Bit. Automatisch streamt 48 kHz.
- **96 kHz**: nur in Hoch, wenn Sie es in den Einstellungen des Codecs wählen (CLI `--rate 96000`). Die Einstellungen bieten 96 kHz nur bei Kopfhörern an, die es aufführen (aptX Adaptive R2).
- **Kopfhörer**: R1-Senken (z. B. B&W Px7 S2e) und R2-Senken.
- **Kein Ton**: Wenn die Kopfhörer verbunden sind, aber stumm bleiben, schalten Sie in den Einstellungen des Codecs **Quellgesteuert** ein (siehe [Quellgesteuert](advanced#aptx-adaptive-source-timed)).

| Qualität (**...** / `-q`) | R1-Senken | R2-Senken | Pakete |
|:-------------------------|:----------|:----------|:-------|
| Hoch (`hq`) | 427 kbps | 427 kbps | 12 ms, 656 Byte |
| Niedrige Latenz (`ll`) | 265 kbps | 270 kbps | 10 ms, 348 Byte |

**ABR** senkt die Bitrate um eine Stufe (Standard, dann Mobil: R1 364 / 318 kbps, R2 270 / 204 kbps), solange 3 oder mehr Pakete auf das Senden warten, und erhöht sie wieder nach ~3 s ohne Rückstau. Niedrige Latenz hat kein ABR.

### Es gibt keinen „Fallback“ von aptX Adaptive auf aptX

Kopfhörer führen jeden Codec getrennt auf, daher kann aptX Adaptive innerhalb des Codecs nicht auf klassisches aptX zurückfallen.

- **Die Kopfhörer führen zusätzlich klassisches aptX auf**: Die automatische Auswahl nimmt aptX Adaptive, das höher steht. Klassisches aptX wird verwendet, wenn Sie es wählen.
- **Die Kopfhörer führen nur aptX Adaptive auf**: Wählen Sie aptX, weicht BlueCaster auf den besten angebotenen Codec aus, meist aptX Adaptive selbst.

### Ausdrücklich gewählter Codec wird nicht angeboten {#codec-fallback}

| Wo | Verhalten |
|:---|:----------|
| App (**Codecs**, Automatisch aus) | Verbindet mit dem ersten Codec in der Reihenfolge des Geräts, den die Kopfhörer anbieten. Das Codec-Abzeichen zeigt kurz, welcher Codec stattdessen verwendet wird und warum |
| CLI (`-c <codec>`) | Bricht mit einem Fehler ab („Das Gerät unterstützt ... nicht“). Fügen Sie `--fallback` hinzu, um wie die App auszuweichen, oder verwenden Sie `-c auto` |

- Beispiel: Ist Opus gewählt und bieten die Kopfhörer aptX Adaptive, aptX, AAC und SBC an, verwendet BlueCaster aptX Adaptive, nicht aptX.
- Haben Sie eine Karte gewählt, als die Kopfhörer den Codec nicht anboten, fordert BlueCaster ihn trotzdem an, ohne Ausweichen. Lehnen die Kopfhörer ihn ab, endet die Verbindung mit einem Fehler.

```mermaid
---
config:
  flowchart:
    wrappingWidth: 480
    rankSpacing: 30
---
flowchart TD
    q{"Bieten die Kopfhörer<br>den gewählten Codec an?"}
    q -->|"Ja"| use["Verbindet damit"]
    q -->|"Nein"| how{"Wie gewählt?"}
    how -->|"App: Karte gewählt,<br>als er angeboten wurde"| fb["Erster angebotener Codec<br>in der Reihenfolge des Geräts,<br>wie Automatisch; das<br>Codec-Abzeichen sagt, warum"]
    how -->|"App: Karte gewählt,<br>als er nicht<br>angeboten wurde"| force["Trotzdem angefordert;<br>Fehler, wenn abgelehnt"]
    how -->|"CLI: -c"| cli["Fehler<br>(--fallback: wie die App)"]
```

### Codec fehlt, während die Kopfhörer mit einem anderen Gerät verbunden sind {#sep-in-use}

Ein Codec kann fehlen, weil die Kopfhörer zusätzlich mit einem Smartphone oder einem anderen PC verbunden sind. Ein Codec, der dort streamt, ist erst nutzbar, wenn dieser Stream endet. Manche Kopfhörer bieten hochauflösende Codecs außerdem nur an, solange ein einziges Gerät verbunden ist. Die Fehlermeldung besagt dann, dass Endpunkte von einem anderen Gerät belegt sind.

1. Trennen Sie die Kopfhörer vom Smartphone / PC, oder schalten Sie die Doppelverbindung in der App der Kopfhörer aus.
2. Verbinden Sie erneut.

- Ein PC, dessen eingebautes Bluetooth noch mit den Kopfhörern gekoppelt ist, zählt ebenfalls als anderes Gerät.
- Sony-Kopfhörer wie der WH-1000XM4 bieten kein LDAC an, solange **Gleichzeitig mit 2 Geräten verbinden** eingeschaltet ist. Schalten Sie es in der App Sony Sound Connect aus. Einige Modelle, etwa der WH-1000XM6, unterstützen LDAC zusammen mit Multipoint.
- Kopfhörer mancher Hersteller bieten einen Codec erst an, wenn Sie ihn in der App des Herstellers einschalten, oder nur, solange sie mit einem einzigen Gerät verbunden sind. Bei Kopfhörern von Sony, Soundcore, Nothing, EarFun, Xiaomi, Technics, Audio-Technica, Edifier, Cambridge Audio, UGREEN, Baseus, realme und FiiO zeigt **Start** über den Gerätekarten, welche App Sie prüfen sollten.
- Die App der Kopfhörer braucht eine eigene Verbindung, vom Smartphone oder vom eingebauten Bluetooth dieses PCs. Solange diese Verbindung besteht, dauern Codec-Wechsel womöglich länger oder schlagen fehl. [EncoDeck](works-with) verwendet stattdessen die Verbindung von BlueCaster.

### Abtastrate

- aptX, aptX HD und aptX LL unterstützen nur 44,1 kHz und 48 kHz.
- BlueCaster wählt eine Rate, die die Kopfhörer aufführen, und Windows rechnet die Aufnahme um. Für aptX müssen Sie die Soundeinstellungen von Windows nicht ändern.

### Prüfen, was Ihre Kopfhörer anbieten

Verbinden Sie sich mit den Kopfhörern, öffnen Sie **Diagnose** und geben Sie `remote` in den Protokollfilter ein:

```
capability discovery complete (LDAC=false aptX HD=false aptX LL=false aptX=true aptX Adaptive=true SBC=true SBC XQ=true AAC=true LHDC V5=false Opus=false Opus 05=false SSC=false FastStream=false)
```

- `aptX=true`: Klassisches aptX ist verfügbar, auch wenn zusätzlich `aptX Adaptive=true` gilt.
- `aptX Adaptive=true [not usable]`: Die Kopfhörer bieten aptX Adaptive ohne 48 kHz Stereo an, das BlueCaster braucht.
- `remote vendor codec ... - unsupported`: ein Hersteller-Codec, den BlueCaster nicht implementiert.

{: .note }
Die Protokolldateien im Einstellungsordner sind nicht maskiert. Prüfen Sie sie, bevor Sie eine an einen Bericht anhängen.

## Verbindungsqualität und AFH {#link-quality}

**Diagnose > Verbindungsqualität** zeigt, was BlueCaster während des Streamings sendet. Start und das Flyout fassen das als Gut, Mittel oder Schwach zusammen, oder als PC ausgelastet, wenn die Verbindung in Ordnung ist, der PC aber Audio verworfen hat.

| Wert | Bedeutung |
|:-----|:----------|
| Vor dem Senden verworfene Pakete | Die Funkverbindung kam nicht nach |
| Bei der Aufnahme verworfenes Audio | Der PC kam nicht nach |
| **Signal zum Idealwert** | Der RSSI relativ zum Idealbereich des Controllers: 0 = gut, negativ = zu schwach |
| AFH | Auf wie vielen der 79 Bluetooth-Kanäle die Verbindung springt |

**Diagnose kopieren** zählt außerdem Lücken, in denen Windows Audio ausgelassen hat, bevor BlueCaster es erhielt. Ein dort gezählter Aussetzer liegt nicht an der Verbindung.

### WLAN-Kanäle meiden {#avoid-wifi}

Bluetooth meidet belegte Kanäle automatisch (AFH), erfährt von WLAN aber nur über Fehler. BlueCaster teilt dem Adapter deshalb zusätzlich mit, welche Kanäle er meiden soll. Das stellen Sie unter **Adapter > Funk > WLAN-Kanäle meiden** ein oder im CLI-Modus mit `--afh`:

| Einstellung | Gemiedene Kanäle |
|:------------|:-----------------|
| Automatisch (Standard) | Nur der 2,4-GHz-WLAN-Kanal, über den dieser PC verbunden ist, alle 30 Sekunden neu geprüft. Nichts bei 5 GHz oder per Kabel |
| Aus | Nichts: Das eigene AFH des Adapters entscheidet |
| Manuell, z. B. `6,11` | Diese WLAN-Kanäle (1 bis 14) |

- Netze, die der PC nur empfängt, überlässt Automatisch dem eigenen AFH des Adapters. Den Kanal eines Nachbarn zu meiden, nimmt dem Frequenzsprungverfahren 22 MHz weg und kann die Verbindung verschlechtern. Um einen solchen Kanal trotzdem zu meiden, verwenden Sie Manuell.
- Mindestens 20 Bluetooth-Kanäle bleiben immer in Gebrauch.
- Ob das Meiden von Kanälen hilft, hängt von Ihrer Umgebung ab. Messen Sie es mit dem [Peer-Empfängertest](advanced#receiver).

## Latenz {#latency}

Was Sie hören, hinkt dem PC um die Summe mehrerer Verzögerungen hinterher. Der größte Teil entsteht im Audiogerät.

| Wo | Verzögerung |
|:---|:------------|
| PC: Audio-Engine | Periode von 10 ms |
| PC: Encoder | Durchläufe von 10 ms |
| PC: Codec-Frames | Die Frames von AAC sind 21 ms, LDAC-Pakete etwa 5 ms |
| PC: Sendewarteschlange | Bleibt bei guter Verbindung fast leer |
| Audiogerät | Puffert den Stream, um Funklücken zu überbrücken, bei den Bitraten von LDAC und LHDC V5 mehr. Bei einem Smartphone ist das genauso |

### Gemeldete Verzögerung und Lippensynchronität {#lip-sync}

- **Diagnose > Verbindungsqualität** zeigt die Verzögerung, die ein Gerät meldet, als **Gerätelatenz (gemeldet)**. Ein Gerät ohne Delay Reporting zeigt einen Strich.
- Android und das integrierte Bluetooth von Windows verzögern das Video um diesen Betrag. Mit BlueCaster geben Apps den Ton an ein Kabel oder ein anderes Ausgabegerät aus, das die Verzögerung der Kopfhörer nicht kennt. Ein Videoplayer zeigt das Bild daher vor dem Ton.
- Stellen Sie im Videoplayer die Audioverzögerung oder den Audio-Offset auf die gemeldete Verzögerung ein, oder probieren Sie Werte, bis die Lippensynchronität stimmt.
- Bei Spielen hilft das nicht. Eine niedrigere Bitrate lässt manche Geräte weniger puffern: LDAC Mittel oder Niedrig, aptX Adaptive LL, aptX LL.

### Wachsende Verzögerung {#growing-delay}

Manche Kopfhörer behalten nach einer schwachen Verbindung eine zusätzliche Verzögerung, bis sie sich neu verbinden.

- BlueCaster verwirft Audio, das die Kopfhörer nicht innerhalb von 100 ms erreicht hat. Verspätetes Audio verursacht so einen kurzen Aussetzer statt einer anhaltenden Verzögerung.
- Geht bei einer schwachen Verbindung viel Audio verloren, startet BlueCaster den Stream automatisch neu, sobald sich die Verbindung erholt hat. Der Ton setzt kurz aus, danach spielen die Kopfhörer mit ihrer normalen Verzögerung weiter.
- Die Verzögerung kann auch bei guter Verbindung zum PC wachsen, etwa wenn ein Ohrhörer weit vom anderen entfernt ist. Um diese Verzögerung zu beseitigen, drücken Sie die Tastenkombination, die unter **Einstellungen > Tastenkombinationen > Audioverzögerung zurücksetzen** eingestellt ist.

### Limit der Sendewarteschlange {#send-queue-limit}

Im Entwicklermodus lässt sich einstellen, wie lange ein Paket warten darf, bevor es verworfen wird (siehe [Limit der Sendewarteschlange](advanced#send-queue-limit)).

## Kopplungen aus Windows übernehmen {#import-pairings}

**Kopplungen aus Windows übernehmen** im Geräteschritt der Einrichtung übernimmt die Kopplungen, die Windows für einen Adapter gespeichert hatte, bevor er auf WinUSB umgestellt wurde. Kopfhörer, die über diesen Adapter mit Windows gekoppelt wurden, verbinden sich dann ohne erneutes Koppeln mit BlueCaster.

- Die Schaltfläche erscheint, wenn Windows über den Adapter ein Gerät gekoppelt hat, das BlueCaster nicht gespeichert hat. Die Liste zeigt diese Geräte, alle angehakt.
- Windows fragt nach Administratorrechten, da nur das System diese Schlüssel lesen darf.
- Übernommene Kopfhörer werden unter den Namen aus Windows gespeichert und lassen sich sofort verbinden. Ihre LE-Schlüssel werden für LE Audio mit übernommen.
- Ein Gerät, für das BlueCaster bereits einen Schlüssel hat, behält seinen eigenen.
- Geräte, die Windows gekoppelt hat, sind meist nicht im Kopplungsmodus, daher zeigt die Suche sie nicht. Die Übernahme funktioniert ohne Kopplungsmodus.
- Kopplungen, die Windows mit einem anderen Adapter erstellt hat, etwa dem eingebauten Bluetooth des PCs, funktionieren nicht, da eine Kopplung zum Adapter gehört.

Die Kopplungsschlüssel und die Dienste eines Geräts finden Sie unter seiner Markierung **Dienste** (siehe [Dienste und Kopplungsschlüssel](advanced#shared-pairing)).

## LE Audio (experimentell) {#le-audio}

BlueCaster kann auch an LE-Audio-Kopfhörer und -Ohrhörer streamen (LC3), mit Headset-Lautstärke, Medientasten, beiden Ohrhörern eines Paars und einem Modus mit niedriger Latenz für Gaming-Headsets.

{: .warning }
LE Audio ist **experimentell**. Getestet wurde es an einem Adapter (MediaTek MT7925), mit bekannten Problemen, und mit einem Bluetooth-Emulator. Verwenden Sie zum normalen Hören klassisches Bluetooth-Audio.

Voraussetzungen:

- Ein USB-Bluetooth-Adapter mit **Bluetooth 5.2 oder neuer, der isochrone Kanäle (ISO) unterstützt**, mit WinUSB. Ein Adapter ohne ISO zeigt „adapter does not support LE Audio (no ISO buffers)“.
- Kopfhörer oder Ohrhörer mit LE Audio. Bei manchen muss LE Audio zuerst in der eigenen App eingeschaltet werden.
- vivo-Ohrhörer: BlueCaster schaltet einmal den Spielmodus ein, um nach LE Audio zu suchen. Erscheint kein LE Audio, stellt BlueCaster die vorherige Einstellung des Spielmodus wieder her.

So verwenden Sie es:

1. Suchen Sie unter **Audiogeräte** nach Geräten. LE-Audio-Geräte tragen die Markierung **LE Audio**, ein Ohrhörerpaar die Markierung **LE-Audio-Set**: Wählen Sie einen der beiden Ohrhörer. Kopfhörer, die auch klassisches Audio unterstützen, erscheinen nur einmal.
2. Wählen Sie unter **Codecs** **LC3** (Standard) oder **LC3 LL**: kürzere Frames, für Gaming-Headsets. Aufnehmen lassen sich nur Soundgeräte und virtuelle Geräte.
3. **Eingangsquelle** schickt auch das Mikrofon der Ohrhörer an den PC.
4. Unter **Audiogeräte** vertauscht **Links und rechts tauschen** die Kanäle. Bei Ohrhörern legt **Ein Ohrhörer in Gebrauch** fest, was ein einzelner Ohrhörer spielt, solange der andere im Etui ist: beide Kanäle gemischt (Standard), den linken oder rechten Kanal oder seine eigene Seite.

Bei Kopfhörern, die auch klassisches Audio unterstützen, legt die Kopfzeile des Geräts unter **Codecs** fest, wie sie sich verbinden:

- **Beide** (Standard): Die erste Karte bestimmt, ob sich das Gerät zuerst über klassisches Bluetooth oder über LE Audio verbindet. Schlägt das fehl, versucht BlueCaster die andere Verbindungsart.
- **Klassisch** oder **LE Audio**: Das Gerät verbindet sich nur auf diese Weise. Codecs zeigt dann nur die Karten dieser Verbindungsart.

Mit einem Adapter ohne LE-Audio-Unterstützung verbinden sich alle Geräte über klassisches Bluetooth. Sobald BlueCaster das erkannt hat, verbinden sich die Geräte sofort über klassisches Bluetooth, ohne zuerst LE Audio zu versuchen.

Für die Befehlszeile siehe [LE-Audio-Optionen](advanced#le-audio-cli).

## Updates {#updates}

BlueCaster prüft GitHub Releases höchstens einmal am Tag auf neue Versionen (**Einstellungen > Updates > Beim Start nach Updates suchen**). **Vorabversionen bei der Updatesuche einbeziehen** bietet auch Betaversionen an.

- Eine neue Version zeigt einen Dialog mit den Neuerungen, **Jetzt aktualisieren** und **Später**. Mit **Später** bleibt das Update bis zur nächsten Version in den Einstellungen verfügbar.
- **Jetzt aktualisieren** lädt das signierte Update herunter. Ist ein Audiogerät verbunden, wartet BlueCaster, bis das Gerät getrennt ist. Dann installiert BlueCaster die neue Version und startet automatisch neu.
- Eine portable Kopie bietet stattdessen **Download-Seite öffnen**.

## Fehlerbehebung

Bei Ton, der aussetzt oder stottert, einer fehlschlagenden Verbindung oder einer niedrigeren Bitrate als erwartet lesen Sie **[Aussetzer und Verbindungsprobleme](wireless)**.

### Das Fenster meldet, dass der Kern nicht läuft

| Meldung | Lösung |
|:--|:--|
| „BlueCaster konnte nicht starten“ | Der Kern fehlt oder konnte nicht gestartet werden. Installieren Sie BlueCaster erneut, oder entpacken Sie das portable ZIP erneut |
| „Versionskonflikt“ | Fenster und Kern stammen aus verschiedenen Versionen. Installieren Sie das neueste Release |

### Zuweisen oder Wiederherstellen des Treibers schlägt fehl

- „Die Administratorabfrage wurde abgelehnt“: Klicken Sie erneut auf die Schaltfläche und erlauben Sie die Abfrage.
- „Die Änderung des Treibers ist fehlgeschlagen“: Details finden Sie unter **Diagnose > Protokoll**.
- „Der Adapter ist nicht zu seinem vorherigen Treiber zurückgekehrt“: Wurde der Adapter mit Zadig eingerichtet, wählt Windows womöglich wieder den Treiber von Zadig.
  1. Deinstallieren Sie den Adapter im Geräte-Manager, mit „Versuchen, den Treiber für dieses Gerät zu entfernen“.
  2. Ziehen Sie den Adapter ab und stecken Sie ihn wieder ein.
- „Der Treiber ist wiederhergestellt, aber Windows kann nur einen Bluetooth-Adapter gleichzeitig verwenden“: Ein anderer Bluetooth-Adapter ist in Windows in Gebrauch. Um stattdessen diesen zu nutzen:
  1. Deaktivieren Sie den anderen Adapter im Geräte-Manager.
  2. Ziehen Sie diesen ab und stecken Sie ihn wieder ein.
- Ein Gerät verbindet sich in Windows nicht, nachdem der Adapter wieder seinen Treiber hat: Entfernen Sie das Gerät in den Einstellungen von Windows und koppeln Sie es erneut.

### Der Bluetooth-Adapter reagiert nicht {#adapter-no-answer}

Antwortet der Adapter auch nach einem zweiten Versuch nicht, zeigt BlueCaster „Der Bluetooth-Adapter reagiert nicht“ an.

1. Ziehen Sie den Adapter ab und stecken Sie ihn wieder ein.
2. Versuchen Sie es erneut, oder klicken Sie auf **Bluetooth neu starten**. BlueCaster müssen Sie nicht neu starten.

### Windows kann den Bluetooth-Adapter nicht lesen {#adapter-hung}

Beendet sich BlueCaster unerwartet, während der Adapter beschäftigt ist, kann sein Chip hängen bleiben. Der Geräte-Manager zeigt dann „Unbekanntes USB-Gerät (Fehler beim Anfordern einer Gerätebeschreibung)“, und BlueCaster zeigt „Windows kann den Bluetooth-Adapter nicht lesen“ an. Der Chip erholt sich erst, wenn er stromlos wird:

- Ein USB-Adapter: abziehen und wieder einstecken.
- Ein eingebauter Adapter: Halten Sie die **Umschalttaste** gedrückt, während Sie **Herunterfahren** wählen, und schalten Sie den PC dann wieder ein. Ein Neustart lässt den Chip unter Strom.

### Kopplungsprobleme nach einem Update

Haben Sie die Kopfhörer mit einer älteren BlueCaster-Version gekoppelt und verbinden sie sich nicht mehr:

1. Entfernen Sie die BlueCaster-Kopplung an den Kopfhörern (siehe die Anleitung der Kopfhörer).
2. Koppeln Sie erneut.

### Zeitüberschreitungen beim Verbinden {#connection-timeouts}

- Läuft ein Verbindungsversuch in eine Zeitüberschreitung, können Sie es einfach erneut versuchen, ohne BlueCaster neu zu starten.
- Achten Sie darauf, dass die Kopfhörer eingeschaltet, in Reichweite und nicht mit einem anderen Gerät verbunden sind.

#### Automatische Wiederholungen {#connection-retries}

BlueCaster versucht eine fehlgeschlagene Verbindung bis zu 3-mal erneut. Erkennen die Kopfhörer die Kopplung nicht mehr, koppelt BlueCaster neu. Die Fehlermeldung sagt dann, was passiert ist:

| Meldung | Bedeutung |
|:--|:--|
| Das Gerät hat nicht geantwortet | Ausgeschaltet, außer Reichweite oder nicht verbindungsbereit (bei einem neuen Gerät: Kopplungsmodus) |
| Die Verbindung brach sofort ab | Funkbedingungen: erneut versuchen oder Adapter / Gerät umstellen |
| Das Gerät hat die Verbindung beendet | Das Gerät nimmt derzeit keine Verbindung an: schaltet sich aus, lädt oder ist mit einem anderen Gerät verbunden |
| Authentifizierung fehlgeschlagen, auch nach erneutem Koppeln | Gerät in den Kopplungsmodus versetzen oder seinen Eintrag in der Kopplungsliste entfernen und erneut versuchen |

#### Die erste Verbindung {#first-connection}

Die erste Verbindung erfordert den Kopplungsmodus. Schlägt sie trotzdem fehl, sind die Kopfhörer womöglich noch mit einem Smartphone oder einem anderen PC verbunden, vielleicht über LE Audio:

1. Trennen Sie die Kopfhörer dort.
2. Schalten Sie LE Audio in der App der Kopfhörer aus, falls es diese Option gibt.
3. Versetzen Sie die Kopfhörer in den Kopplungsmodus und verbinden Sie erneut.

Im Protokoll bedeutet `signaling connection failed (0x66)`, dass die Kopfhörer den Schlüssel einer früheren Kopplung behalten haben, etwa mit dem Windows-Bluetooth. `(0x67)` bedeutet, dass sie mit einem anderen Gerät beschäftigt sind.

#### Erneut verbinden {#reconnecting}

- BlueCaster stellt eine abgebrochene Verbindung automatisch wieder her (bis zu 10 Versuche), auch nach dem Aufwachen des PCs aus dem Energiesparmodus.
- BlueCaster stellt die Verbindung zu den Kopfhörern bei der Anmeldung an Windows wieder her, wenn sie beim Herunterfahren oder Neustart noch verbunden waren. Nach **Trennen** oder **Beenden** geschieht das nicht.
- Damit BlueCaster bei jedem Start die zuletzt verwendeten Kopfhörer verbindet, auch nach **Trennen** oder **Beenden**, schalten Sie **Audiogeräte > Beim Start mit dem zuletzt verwendeten Gerät verbinden** ein.
- Gespeicherte Kopfhörer, die Sie einschalten, während nichts wiedergegeben wird, werden automatisch verbunden. LE-Audio-Kopfhörer werden ebenfalls verbunden, sobald sie eine Verbindung mit dem PC anfordern. Kopfhörer, die gerade mit einem Smartphone verwendet werden, bleiben beim Smartphone.
- Schalten Sie **Audiogeräte > Automatisch wieder verbinden** aus, wenn Sie die Kopfhörer zwischen PC und Smartphone wechseln, indem Sie sie aus- und wieder einschalten. BlueCaster gibt dann nach einer abgebrochenen Verbindung den Adapter frei. Mit **Verbinden** auf Start verbinden Sie sie wieder.
