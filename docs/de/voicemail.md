# Voicemail

[Handbuch](index.md) · [English](../en/voicemail.md)

## Voraussetzungen

Du benötigst: Eine eigene Mailbox; voicemail.access_all für fremde Mailboxen und voicemail.settings für Systemtexte.

Jede Nebenstelle kann eine Mailbox haben. Unbeantwortete, besetzte und
„Nicht stören“-Anrufe landen dort; neue Nachrichten zeigt die Telefonlampe
(MWI), auf Wunsch kommt eine E-Mail mit der Aufnahme.

## Einrichten

**Voicemail → Voicemail-Einstellungen** (eigene Nebenstellen) bzw. als Admin
auf der Seite der Nebenstelle:

- **Voicemail aktiv** einschalten.
- **Voicemail nimmt ab nach** … Sekunden (5–300, etwa 5 s je Klingeln) –
  gilt auch für die Weiterleitung bei Nichtmelden.
- **PIN** (4–10 Ziffern) – nötig für den Abruf von einem fremden Telefon.
- **Sprache der Ansagen**: Deutsch oder Englisch (Standard aus den Einstellungen).
- **Ansage**: *Standard*, *Generieren*, *Aufnehmen*, *Hochladen* oder *Keine*
  (Anrufer hören sofort den Signalton) – siehe unten. Aufnehmen geht auch am
  Telefon: `*97` wählen und die **5** drücken.
- **Per E-Mail senden** – an die E-Mail-Adresse des Benutzers der Nebenstelle,
  optional mit Aufnahme als WAV-Anhang. Bei eingeschalteter Transkription
  enthält die Mail auch den Text der Nachricht (siehe
  [Aufzeichnung & Transkription](aufzeichnung.md)). Design und Text der Mail
  änderst du unter [E-Mail: Design und Texte](e-mail.md).

## Sprechgeschwindigkeit

Stelle **Sprechgeschwindigkeit** in den Einstellungen jeder Voicebox ein.
Der Bereich ist 0,5× bis 2,0×. Der Standard 1,0× behält das bisherige Tempo
der Stimme bei. Kleinere Werte sind langsamer. Die Einstellung gilt für
generierte Begrüßungen, Menütexte, gesprochene Zahlen sowie Anrufer- und
Datumsansagen. Aufnahmen und hochgeladene Audiodateien behalten ihr Tempo.

Als Admin kannst du unter **Einstellungen → Voicemail** ein Tempo je Ansage
und Sprache festlegen. Ein leeres Feld übernimmt das Tempo der Voicebox.
Eine ausdrückliche Vorgabe von 1,0 verwendet normales Tempo, auch wenn die
Voicebox langsamer spricht. **Tempo für Zahlen und Ziffern** gilt für die
Zahlen in den Ansagefolgen.

Mit einem Tag passt du einzelne Stellen eines TTS-Textes an:

```text
Willkommen. <speed:0.7>Bitte halten Sie Ihre Kundennummer bereit.</speed> Vielen Dank.
```

Der markierte Text verwendet 0,7×. Nach dem schließenden Tag gilt wieder das
Tempo der Ansage oder Voicebox. Tag-Werte sind absolute Faktoren von 0.5 bis
2.0. Verwende einen Dezimalpunkt. Tags dürfen nicht verschachtelt oder leer
sein. Fehlerhafte Tags werden beim Speichern oder Generieren abgelehnt.

Der gemeinsame Editor **Generieren** bietet ebenfalls eine Tempoauswahl und
Hörvorschau. Die Vorschau einer Voicebox-Begrüßung verwendet deren Tempo.
Erzeuge nach einer Text- oder Tempoänderung eine neue Vorschau, um sie
anzuhören. Auch beim Speichern wird der geänderte Clip neu erzeugt. Andere
Nutzer eines geteilten Clips behalten ihren bisherigen Clip.

Der Media-Worker erzeugt geänderte Ansagen und die Informationen zu
gespeicherten Nachrichten im Hintergrund. Bis neue Ansagen fertig sind,
können Standardansagen laufen. Die Nachrichtenaufnahme behält ihr Tempo.

## Ansagen und Audio

Überall, wo TalkOps etwas ansagt – Voicemail, Smart Attendant, Warteschlangen –
gibt es dieselbe Auswahl:

- **Generieren:** Text eingeben, Sprache und Stimme wählen (je Sprache zwei:
  Deutsch *Thorsten* / *Kerstin*, Englisch *Linda* / *Joe*), **Generieren**
  klicken und anhören. Die Computerstimme (Piper) läuft lokal im
  Media-Worker; nichts verlässt den Server. Wird der Text geändert und ohne
  erneutes Generieren gespeichert, erzeugt TalkOps ihn beim Speichern.
- **Aufnehmen:** direkt im Browser über das Mikrofon (bis 10 Minuten).
- **Hochladen:** WAV, MP3, OGG oder M4A; der Browser wandelt die Datei in
  16 kHz Mono um.

Der Player zeigt die Wellenform, springt per Klick und spielt mit 1×, 1,5×
oder 2×. Nicht mehr verwendete Audiodateien löscht TalkOps nach einem Tag.

## Am Telefon abhören

| Wahl | Funktion |
|---|---|
| `*97` | eigene Mailbox (vom eigenen Telefon, ohne PIN) |
| `*98` | beliebige Mailbox: Nebenstelle + `#`, PIN + `#` |

Nach 10 falschen PINs für eine Mailbox innerhalb von 5 Minuten lehnt `*98` auch
die richtige PIN dieser Mailbox ab. 5 Minuten warten oder `*97` am eigenen
Telefon nutzen.

Hauptmenü (Standard): **1** Nachrichten abhören, **5** Ansage aufnehmen,
**\*** Ende. Während einer Nachricht: **1** wiederholen, **7** löschen,
**9** speichern, **#** nächste Nachricht. Beim Aufsprechen beendet **#** die
Aufnahme.

Die Übersicht nennt neue und gespeicherte Nachrichten getrennt, zum Beispiel
„Sie haben eine neue Nachricht und drei gespeicherte Nachrichten.“ Ohne neue
Nachrichten nennt sie nur die gespeicherten, zum Beispiel „Sie haben zwei
gespeicherte Nachrichten.“ Für jede Anzahl von 2 bis 99 bereitet der
Media-Worker einen ganzen Satz vor. Solange ein Satz fehlt und bei höheren
Zahlen setzt TalkOps die Ansage aus Einzelansagen zusammen.

Vor jeder Nachricht sagt TalkOps ihre Position sowie Anrufer und Zeitpunkt,
z. B. „Nachricht 1 von 4 von Anna Müller, 0 3 0, 1 2 3, 4 5 6.
Empfangen am Donnerstag, 8. Oktober, um
14 Uhr 32.“ Der Name kommt aus dem Telefonbuch bzw. der Nebenstellenliste,
sonst – falls eingeschaltet – vom Anbieter (CNAM). Die Ansage wird beim
Speichern der Nachricht erzeugt; ist sie (noch) nicht fertig, liest TalkOps
nur die Nummer vor.

### Bedienung anpassen

*Einstellungen → Voicemail* (Admin):

- **Tasten:** jede Funktion beider Menüs auf eine beliebige Taste legen
  (0–9, \*, #; je Menü jede Taste nur einmal). Die Menü-Ansagen nennen die
  gewählten Tasten automatisch.
- **Ansage vor jeder Nachricht:** Name aus Telefonbuch, Rufnummer (Ziffer für
  Ziffer, in Gruppen), Name vom Anbieter, Datum und Uhrzeit – einzeln
  abschaltbar.
- **Stimme:** je Sprache eine der mitgelieferten Stimmen. Welche Sprache eine
  Mailbox spricht, steht an der Mailbox der Nebenstelle.
- **Ansagetexte:** alle Voicemail-Ansagen je Sprache änderbar, *Standard*
  stellt den Originaltext wieder her. Platzhalter: `{listen}` `{greeting}`
  `{exit}` im Hauptmenü, `{repeat}` `{delete}` `{save}` `{next}` im
  Nachrichtenmenü, `{caller}` und `{date}` in der Ansage vor jeder Nachricht.

Geänderte Ansagen erzeugt der Media-Worker im Hintergrund (Sekunden bis wenige
Minuten); bis dahin läuft die bisherige Ansage.

## Im Browser

Unter **Voicemail** stehen alle Nachrichten mit Player, Download, „als gehört
markieren“ und Löschen. Das Abspielen markiert eine Nachricht als gehört und
aktualisiert die Lampe am Telefon. Der Anrufer erscheint wie in der Anrufliste
mit dem Namen aus dem Telefonbuch oder der Nebenstellenliste. Ein Klick auf
den Namen öffnet den Telefonbucheintrag. Haben mehrere Einträge die Nummer,
zeigt eine Schaltfläche alle Einträge.

## E-Mail (SMTP)

**Einstellungen → E-Mail (SMTP)** (Admin): Server, Port, Verschlüsselung
(STARTTLS 587 oder TLS 465), Zugangsdaten und Absender, z. B.
`TalkOps <telefon@example.com>`. Mit **Testmail senden** lässt sich die
Konfiguration prüfen. Das Passwort wird verschlüsselt gespeichert.

## Hinweise

- Ansagen erzeugt der Dienst `media-worker` beim ersten Start (ca. 20 s). Ohne
  ihn funktioniert die Mailbox trotzdem, nur ohne gesprochene Ansagen.
- Nachrichten unter einer Sekunde (aufgelegt während der Ansage) werden
  verworfen; die maximale Länge ist pro Mailbox einstellbar (Standard 3 min).
- Aufnahmen liegen im Volume `voicemail` – bitte in die Datensicherung
  aufnehmen.

## Ergebnis prüfen

Hinterlasse eine Testnachricht und prüfe Begrüßung, Browserwiedergabe und eingerichteten Mailversand.

Bei Fehlern: [Fehlerbehebung](fehlerbehebung.md). Erhalte bisherige Daten und Konfiguration während der Diagnose.
