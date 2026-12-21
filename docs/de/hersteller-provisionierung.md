# Herstellereinstellungen und Gerätekopien

[Handbuch](index.md) · [English](../en/manufacturer-provisioning.md)

## Voraussetzungen

Du benötigst: phones.manage sowie die Anleitung des genauen Gerätemodells und seiner Firmware.

Wähle beim Hinzufügen das genaue Modell. Die Quellbibliothek enthält den
vollständigen festgeschriebenen FusionPBX-Provisionierungsbaum. Für Spectralink
und Grandstream Wave fehlen dort nutzbare Vorlagen. Sie bleiben als gesperrte
Einträge sichtbar.

## Herstellereinstellungen bearbeiten

Öffne ein Telefon und den Bereich **Modelleinstellungen**. Die Felder sind nach
Funktion gegliedert: Sprache und Zeit, Netzwerk, SIP, Anrufe, Audio, Display,
Tasten, Kontakte, Provisionierung, Wartung und Sicherheit. Die Suche erfasst
Parameternamen, Kommentare und Quelldateien. Öffne eine Kategorie und bei Bedarf
**Weitere Felder anzeigen**. **Nur Geräteüberschreibungen** filtert gesetzte Werte.

Jedes Feld zeigt seinen Quellparameter und seine Quelldatei. Kommentare erklären
verfügbare Optionen. Eine leere Eingabe setzt einen ausdrücklich leeren Wert.
**Vorlagenvorgabe verwenden** entfernt die Überschreibung. Ein gespeichertes
Geheimnis bleibt erhalten, wenn das Feld unverändert bleibt. Der Zurücksetzen-
Button entfernt es. Listen erwarten JSON-Textwerte, zum Beispiel `["112", "110"]`.

SIP-Zugangsdaten und Geräteidentität verwaltet TalkOps über die zugehörigen
Bedienelemente. Diese Felder sind im Herstellerformular schreibgeschützt.
Die Quellvorlage ersetzt kein vollständiges Firmwarehandbuch. Prüfe zulässige
Werte und zusätzliche Firmwarefunktionen im Gerätehandbuch. Quellumwandlung
und Prüfung am Gerät werden getrennt angezeigt.

Gemeinsame Sprache, IANA-Zeitzone und NTP-Server stehen unter
**Provisionierungstransport**. Jedes Telefon kann diese Werte überschreiben.
Herstellerfelder bieten die gerätespezifischen Formate und haben Vorrang.
Manche Telefone benötigen ein Sprachpaket. Nutze Herstellerfeld und Handbuch,
wenn das Profil keine Zuordnung aus dem gemeinsamen Format anbietet.

Die Kontenzahl folgt den Vorlagengrenzen. Fehlt eine Quellgrenze, beginnt das
Profil mit einem Konto. Trage die für dein Gerät dokumentierte Zahl ein.
Entferne höhere Kontozuordnungen, bevor du diese Zahl verringerst.

## Dateien bereitstellen

Native Profile zeigen ihr Provisionierungsverzeichnis und alle Dateien.
Verwende gemäß Gerätehandbuch die Verzeichnisadresse oder die Hauptdatei.
Die Dateien benötigen die Provisionierungszugangsdaten. Konfigurationsansicht
und QR-Export benötigen Telefonverwaltungsrechte und erzeugen Audit-Einträge.

Apps erhalten bei leerer Geräte-ID eine neue Kennung. Weise vor dem Export ein
SIP-Konto zu. Cloud Softphone benötigt zusätzlich seinen Cloud-Code. QR-Codes
enthalten Zugangsdaten und müssen geheim bleiben.

Profile ohne Fernsteuerungsadapter verwenden geplante Downloads oder das
Gerätemenü. Ihre Oberfläche bietet keinen entfernten Resync oder Neustart an.
TalkOps liefert HTTP(S). Für zwingendes TFTP ist ein separater Dienst nötig.
Die Swissvoice-Vorlagen enthalten keine Telefonbuchdatei. Die URL-Felder
bleiben zunächst leer und können auf ein kompatibles externes Telefonbuch
verweisen. Firmwaredateien werden nicht mitgeliefert.

### Provisionierungsdateien bearbeiten oder hinzufügen

Die Telefonseite hat die Reiter **Telefone**, **Allgemein**,
**Cisco Enterprise** und **Debug / Erweitert**. Unter
**Debug / Erweitert → Provisionierungsdateien** siehst, ersetzt oder ergänzt
du Dateien:

1. Wähle ein Telefon. Die Tabelle zeigt die Dateien, die das Telefon erhält.
2. **Erzeugte anzeigen** zeigt eine erzeugte Datei.
3. **Bearbeiten** startet eine gespeicherte Kopie der Datei. Speichere sie.
   Das Telefon erhält dann die gespeicherte statt der erzeugten Datei.
4. **Neue Datei** fügt eine Datei hinzu. TFTP-Dateien gelten für
   Cisco-Enterprise-Telefone, für ein Telefon oder für alle. HTTP-Dateien
   verwenden den Pfad unter `/provisioning/` und gelten für alle Telefone.
5. **Entfernen** verwendet wieder die erzeugte Datei.

Eine gespeicherte Kopie ändert sich nicht, wenn du das Telefon in TalkOps
änderst. TalkOps speichert die Dateien verschlüsselt. Jede Datei darf 1 MiB
groß sein.

## Telefon kopieren

1. Wähle **Einstellungen von einem Telefon übernehmen**.
2. Wähle die Quelle und prüfe die Kopie. Das Modell bleibt festgelegt.
3. Trage neuen Namen und MAC-Adresse ein. Apps können eine neue ID erzeugen.
4. Wähle bei Bedarf neue Nebenstellenzuordnungen.
5. Lege das Telefon an.

Die Kopie erhält eigene SIP-Zugangsdaten. Ausgeschlossen bleiben Quellpasswörter,
geheime Parameter, Laufzeitdaten, Quellkontobeschriftungen und gerätespezifische
Werte. Tasten ohne Konto bleiben inaktiv. Spätere Quelländerungen übertragen
sich nicht. Es wird kein Resync ausgelöst. Lade eine veraltete Vorschau neu.

Quellrevision und Lizenz stehen in der Quellbibliothek. Native Vorlagenkopien
behalten die Dateiliste ihres Modells. Die Aktivierung prüft Dateistruktur,
Zugangsdatenzuordnung sowie leere, einzelne und vollständig belegte Konten.

Weitere Angaben: [Provisionierungsprofile](provisionierung.md).

## Ergebnis prüfen

Prüfe abgerufene Dateien und Geräteverhalten; eine gerenderte Vorlage allein genügt nicht.

Bei Fehlern: [Fehlerbehebung](fehlerbehebung.md). Erhalte bisherige Daten und Konfiguration während der Diagnose.

## Cisco-7800-Telefone mit MPP

Wähle **7811 MPP / 3PCC**, **7821 MPP / 3PCC**, **7841 MPP / 3PCC** oder
**7861 MPP / 3PCC**. Die Profile verwenden das Cisco-MPP-XML-Format auf Basis
der Dokumentation für MPP 11.3(1). Alle Profile sind **am Gerät ungetestet**.
Die stabilen Modell-IDs enden auf `-mpp`.

| Modell | Unabhängige SIP-Konten | Konten-Leitungszuordnung |
| --- | --- | --- |
| 7811 | 1 | Keine programmierbare Leitungstaste |
| 7821 | 2 | Tasten 1 bis 2 |
| 7841 | 4 | Tasten 1 bis 4 |
| 7861 | 16 | Tasten 1 bis 16 |

Ein SIP-Konto ist eine Registrierung mit eigenen Zugangsdaten. Eine
Leitungstaste kann dieses Konto darstellen. Mehrere Gespräche auf einem Konto
ergeben keine zusätzlichen Registrierungen. TalkOps ordnet Konten den Tasten
mit derselben Nummer zu. Nicht zugewiesene Slots werden deaktiviert und ihre
Zugangsdaten geleert. Eigene Tastenfunktionen, BLF und Kontakte sind nicht verfügbar.

### Firmware zuerst prüfen

MPP- und Enterprise-/CUCM-Firmware nutzen unterschiedliche Formate.
Eine PID mit `3PCC` bezeichnet das MPP-Produkt. Prüfe zusätzlich den installierten
Load. Eine Enterprise-PID allein beweist nicht die installierte Firmware.
Wähle bei Enterprise-Firmware kein MPP-Profil.

Für Enterprise-Firmware gibt es die unten beschriebenen separaten experimentellen
Profile. Verwende keine MPP-XML-Datei für ein Enterprise-Telefon. Bestehende
Cisco-8800-Profile belegen keine Kompatibilität mit der Enterprise-7800-Reihe.

### MPP-Telefon einrichten

Voraussetzungen: entsperrtes MPP-Telefon, Administratorzugang, DHCP, DNS und
Zugriff auf TalkOps-Provisionierung sowie SIP. Bei HTTPS muss das Telefon dem
Serverzertifikat vertrauen. TalkOps deaktiviert diese Prüfung nicht.
Ein manuell gewählter HTTP-Endpunkt ist nur in einem vertrauenswürdigen Netz geeignet.

1. Lege das Telefon mit dem genauen MPP-Modell und der MAC-Adresse an.
2. Weise Nebenstellen den gewünschten Kontennummern zu.
3. Öffne die Konfigurationsdateien des Telefons in TalkOps.
4. Kopiere die vollständige URL der Hauptdatei ohne eingebettete Zugangsdaten.
5. Öffne die Telefonwebseite als Administrator im erweiterten Modus.
6. Öffne **Voice > Provisioning**.
7. Trage eine Regel mit den von TalkOps angezeigten Provisionierungszugangsdaten ein:

   ```text
   [--uid PROVISIONING_USER --pwd PROVISIONING_PASSWORD] https://pbx.example/provisioning/devices/805ec0010203/CP-7861-3PCC805ec0010203.cfg
   ```

8. Ersetze Host, Zugangsdaten, Modellnummer und MAC durch die tatsächlichen Werte.
9. Speichere die Änderungen und starte am Telefon einen Resync.
10. Prüfe den erfolgreichen Dateiabruf in der TalkOps-Provisionierungsanfrageliste.

Verwende die **Provisionierungszugangsdaten**, nicht Web-Login, SIP-Konto oder
Telefon-Administratorpasswort. Die explizite URL bestimmt den Dateinamen.
`$MA` kann die kleingeschriebene MAC im Dateinamen ersetzen; im Gerätepfad bleibt
die tatsächliche MAC stehen. Trage nicht nur das Verzeichnis ein. Nutze für
diesen Bootstrap keine DHCP-TFTP-Standardwerte. Lasse Profile Rule B/C/D auf
einem ausschließlich von TalkOps verwalteten Gerät leer.
Die erzeugte Datei behält die ursprüngliche Profile Rule und enthält keine
Downloadreferenzen. Sie setzt das TalkOps-Telefonadministratorpasswort.
Halte dieses Passwort vor dem Resync bereit. Weitere Abrufe verwenden die
gespeicherte Profile Rule samt Authentifizierung.

SIP verwendet zugewiesenen Benutzernamen, unabhängiges Passwort, Anzeigenamen
und konfigurierten Registrar samt Port. Der aktuelle native TalkOps-Kontenkontext
verwendet UDP. Der Proxy enthält den Zielport. `SIP_Port` ist der lokale
Telefonport, nicht der Registrarport; das Profil lässt ihn unverändert.

NTP und Voicemail verwenden die gemeinsamen TalkOps-Einstellungen. Unterstützte
Zeitzonen sind UTC, Europe/London und die mitteleuropäischen Zonen Berlin,
Wien, Zürich, Paris, Rom, Madrid und Amsterdam einschließlich Sommerzeitregel.
Andere Zonen erzeugen einen ausdrücklichen Renderingfehler. Herstellerfelder
können die ausgegebenen Zeitwerte überschreiben.

Englisch ist integriert. Deutsch setzt `German` und `de-DE`. Die deutsche
Anzeige benötigt zusätzlich ein zur Firmware passendes Cisco-Wörterbuch.
Stelle das lizenzierte Wörterbuch separat bereit und setze
**Dictionary_Server_Script** in den Modelleinstellungen, zum Beispiel
`serv=https://locales.example/;d1=German;x1=ACTUAL_FILE.xml`.
TalkOps liefert weder Wörterbücher noch Firmware mit. Der externe Server hat
eigene Zugriffsregeln; die TalkOps-Geräteauthentifizierung gilt dort nicht.

### Gerätetest

Erfasse zuerst vollständige PID, Hardwareversion und Active Load.
Das vorhandene Gerät ist `CP-7861-K9= V09` mit Active Load
`sip78xx.14-2-1-0001-14` (Enterprise 14.2(1)). Diese Firmware kann das MPP-Profil
nicht verwenden. Nutze stattdessen den Enterprise-Test unten.
Ein Werksreset belegt keine MPP-Kompatibilität. Ändere für diesen Test keine Firmware.

Für ein Telefon mit bestätigter MPP-Firmware:

1. Erfasse PID, Firmware, Modell-ID und Testdatum.
2. Prüfe HTTP 401 für einen Abruf ohne Authentifizierung.
3. Starte einen Resync und prüfe HTTP 200 für die deklarierte Hauptdatei.
4. Prüfe HTTP 404 für einen fremden MAC-Dateinamen im Geräteverzeichnis.
5. Prüfe zwei unterschiedliche Kontenregistrierungen, sofern das Modell dies erlaubt.
6. Telefoniere über jedes zugewiesene Konto ein- und ausgehend.
7. Prüfe Sprache in beide Richtungen, Halten, Vermitteln und DTMF.
8. Prüfe Kontenbeschriftungen und deaktivierte freie Slots.
9. Prüfe Voicemail über die Nachrichtentaste und protokolliere das MWI-Ergebnis.
10. Prüfe NTP-Zeit, Sommerzeit und Anzeigesprache.
11. Starte das Telefon neu und prüfe authentifizierten Abruf sowie Registrierung erneut.
12. Speichere die Ergebnisse ohne Zugangsdaten und kennzeichne fehlgeschlagene Schritte.

BLF, eigene Tastenfunktionen, Kontakte und Fernbefehle gehören nicht zu diesem
Profiltest. Erfolgreiches XML-Rendering ist kein Hardwaretest.

Siehe [Cisco-Quellen und Implementierungsgrenzen](../research/cisco-7800.md).

## Cisco-7800-Telefone mit Enterprise-SIP (experimentell)

Die separaten Profile `cisco-7811-enterprise`, `cisco-7821-enterprise`,
`cisco-7841-enterprise` und `cisco-7861-enterprise` richten nicht abgesichertes
Enterprise-SIP ein. Erste Zielfirmware ist 14.2(1), einschließlich
`sip78xx.14-2-1-0001-14`. Ein `CP-7861-K9` mit diesem Load hat am 28.10.2026
die SEP-Datei und `dialplan.xml` geladen und sich per SIP-TCP registriert.
Anrufe, Audio, DTMF und Voicemail sind **noch nicht getestet**. 7811, 7821 und
7841 bleiben **am Gerät ungetestet**.
Dies sind TalkOps-Integrationsprofile, keine Cisco-Zertifizierung für FreeSWITCH.

Jedes Enterprise-Profil erlaubt **ein unabhängiges SIP-Konto auf Platz 1**.
Mehr physische Leitungstasten belegen keine Unterstützung unabhängiger
Digest-Zugangsdaten pro Leitung. TalkOps vereinheitlicht oder schwächt keine
Kontenpasswörter, um zusätzliche Leitungen einzurichten. Die MPP-Kontengrenzen
bleiben erhalten. Firmwareupdates und BLF-Besetztlampen sind nicht enthalten.
Resync, Neustart, Klingeltöne, Kurzwahltasten, hochgeladene Sprachpakete und
das Telefonbuch stellt TalkOps bereit (siehe unten). NTP und die unterstützten Zeitzonen UTC, Mitteleuropa und
London verwenden die gemeinsamen Einstellungen.

### Optionale TFTP-Bereitstellung aktivieren

Voraussetzungen sind ein Linux-Docker-Host und ein Server-Image aus diesem
Entwicklungsstand. Ältere veröffentlichte Images enthalten diese Funktion nicht.
TFTP ist unverschlüsselt und hat keine Authentifizierung. Aktiviere es nur in
einem vertrauenswürdigen Telefon-LAN. Die Quell-IP-Prüfung verhindert kein
Mitlesen oder IP-Spoofing durch Angreifer in diesem LAN. Die normale
authentifizierte HTTP-Provisionierung bleibt unverändert.

1. Reserviere eine feste IPv4-DHCP-Adresse für das Telefon.
2. Lege das genaue Modell **Enterprise SIP (experimental)** in TalkOps an.
3. Trage die Telefon-MAC ein und weise Nebenstelle und Konto 1 zu.
4. Setze den SIP-Host auf die vom Telefon erreichbare PBX-Adresse.
5. Öffne Provisionierung unter **Modelleinstellungen** und setze
   **TFTP-Client-IPv4-Adresse** auf die reservierte Telefonadresse.
   Jedes exportierte Telefon benötigt eine eindeutige Adresse.
6. Setze `TALKOPS_TFTP_BIND_IP` in der Deployment-`.env` auf die vertrauenswürdige
   LAN-Adresse des PBX-Hosts. Das ist die Serveradresse, nicht die Telefonadresse.
7. Starte die optionale Bereitstellung:

   ```sh
   docker compose -f docker-compose.yml -f docker-compose.cisco-tftp.yml up -d
   ```

8. Begrenze UDP 69 und UDP 30000–30031 über die Host-Firewall auf das Telefon-LAN.
9. Erlaube SIP-TCP auf dem konfigurierten Telefon-SIP-Port (Standard 5060) und
   den vorhandenen FreeSWITCH-Medienportbereich.

Der Dienst bildet Host-UDP 69 auf Container-UDP 1069 ab. Übertragungen verwenden
UDP 30000–30031. tftpd-hpa muss als root starten, um für jede Anfrage die
Rechte abzugeben. Der Container behält nur die Capabilities `SETUID`, `SETGID`
und `DAC_READ_SEARCH` und nutzt `no-new-privileges` sowie ein schreibgeschütztes
Dateisystem. Jede Übertragung läuft als UID 10001. Docker muss die echte LAN-Client-IP erhalten.
Ein Proxy oder NAT, das alle Clientadressen ersetzt, ist damit nicht vereinbar.
TalkOps exportiert ausschließlich die deklarierte SEP-Konfiguration, `dialplan.xml`
und bei hochgeladenen Klingeltönen `Ringlist-wb.xml` mit den `.rwb`-Klingeltönen
in ein privates flüchtiges tmpfs-Volume. Der TFTP-Dienst bindet es
schreibgeschützt ein. Dateien erhalten Modus 0600, Verzeichnisse Modus 0700.
Die Exporte werden alle 30 Sekunden erneuert. Doppelte Client-IPs, fehlende
SIP-Hosts und ungültige Profile werden ausgelassen. Entfernte Kontenzuordnungen
und Telefone verlieren ihren alten Export beim nächsten Lauf. Datenbankfehler
sperren den bisherigen Export. Ohne frischen Export stoppt der TFTP-Dienst
nach Ablauf des 90-Sekunden-Leases, auch nach einem TalkOps-Absturz. Die Prüfung
erfolgt jede Sekunde. Nach fünf Sekunden ohne Beendigung wird die gesamte
TFTP-Prozessgruppe zwangsweise beendet.
Das Volume liegt getrennt von persistenten Provisionierungs- und Backupdaten.
Gerätekopien übernehmen die Client-IP nicht.

### DHCP gemeinsam für Yealink und Cisco verwenden

Beide Gerätetypen können denselben DHCP-Server im Telefonnetz verwenden.
Stelle zwei unterschiedliche Optionen bereit:

| Client | DHCP-Option | Wert |
| --- | --- | --- |
| Vorhandene Yealink-Telefone | 66 | Bestehende HTTP(S)-URL mit `/provisioning` unverändert lassen |
| Cisco-Enterprise-Telefone | 150 | IPv4-Adresse des optionalen TFTP-Servers ohne URL-Pfad |

Cisco empfiehlt Option 150 für die 7800-Reihe. UniFi erlaubt zusätzliche
benutzerdefinierte DHCP-Optionen per Optionscode. Ergänze Option 150 in den
DHCP-Einstellungen des Telefonnetzes. Verwende den Typ IPv4-Adressliste, keine
ASCII-URL und keinen Hostnamen. Die genauen Feldnamen hängen von der
UniFi-Version ab. Behalte die DHCP-Suchreihenfolge der Yealinks bei; stelle
diese Telefone nicht auf Option 150 um.

Sobald der optionale TFTP-Dienst läuft, bleibt **Alternativer TFTP** am Cisco
deaktiviert, damit DHCP die Serveradresse liefert. Erneuere den Lease oder
starte das Cisco neu. Prüfe die angezeigte Adresse von TFTP-Server 1.
Prüfe zusätzlich einen Yealink-Resync auf unveränderte Funktion. Kann der
DHCP-Server keine getrennten Optionen liefern, nutze den manuellen Cisco-Eintrag
unten. Ersetze die gemeinsame Option-66-URL nicht durch eine reine TFTP-Adresse.

Die feste Telefon-IP bleibt für die Dateifreigabe erforderlich. DHCP-Servererkennung
und Freigabe der Dateien pro Telefon sind getrennte Prüfungen. Liegen Telefon
und PBX in unterschiedlichen VLANs, müssen Routing und Firewall die Verbindung
zulassen. TalkOps verändert weder DHCP-Server noch Gateway-Konfiguration.

### Bootstrap-Adresse am Telefon einstellen

1. Öffne **Anwendungen > Admin-Einstellungen > Netzwerkeinrichtung > IPv4-Einrichtung**.
2. Setze **Alternativer TFTP** auf **Ja**.
3. Setze **TFTP-Server 1** auf die LAN-IP aus `TALKOPS_TFTP_BIND_IP`.
4. Übernimm die Einstellungen und starte das Telefon manuell neu.

Die Menünamen hängen von der Firmware ab. Alternativ kann DHCP-Option 150 dieselbe
Server-IP liefern. Trage dort weder eine HTTP-URL noch TalkOps-Zugangsdaten ein.

Ein Telefon mit Beispiel-MAC `80:5E:C0:01:02:03` lädt
`SEP805EC0010203.cnf.xml` und danach `dialplan.xml`. Es verwendet SIP-TCP und die
eigenen TalkOps-Digest-Zugangsdaten. HTTP-Exporte und maskierte Vorschauen stehen
weiter über die normalen verwalteten Gerätepfade zur Verfügung. TFTP-Abrufe
erscheinen nicht in der HTTP-Provisionierungsanfrageliste. Prüfe den tatsächlichen
Gerätestand über Telefon-Statusmeldungen und SIP-Registrierung. Exportprotokolle
belegen ausschließlich die Dateierzeugung.

Der TFTP-Dienst verweigert Uploads, Pfadwechsel, fremde Telefondateien, generische
Fallback-Profile, Firmware sowie Signatur- und Vertrauensdateien. Fehlende
CTL-/ITL-Anfragen werden nicht mit erfundenen Dateien beantwortet. Vorhandene
CUCM-Vertrauenslisten können unsignierte Konfigurationen blockieren. Stoppe in
diesem Fall und verwende das vom Administrator freigegebene Cisco-Migrationsverfahren.
TalkOps löscht keine Vertrauenslisten und ersetzt keine Zertifikate. Abgesicherter
CUCM-Betrieb, CAPF, TLS-Zertifikate und Firmwarekonvertierung sind nicht implementiert.

### Resync, letzter Kontakt, Klingeltöne und Kontakte

**Resync und Neustart.** Die Schaltflächen **Resync** und **Neustarten** auf der
Telefonseite senden ein SIP NOTIFY mit `Event: service-control` an das
registrierte Telefon. Resync sendet `action=restart`: Das Telefon lädt alle
Dateien erneut per TFTP und registriert sich neu. Neustart sendet
`action=reset`: Das Telefon startet vollständig neu. Das Telefon nimmt das
NOTIFY nur mit der Call-ID seiner aktuellen Registrierung an. Es muss also
registriert sein. Sonst zeigt die Seite, dass nichts gesendet wurde. Jede
Anfrage erzeugt einen Audit-Eintrag.

Jede SEP-Datei enthält einen `versionStamp`, der ein Hash des Dateiinhalts ist.
Eine geänderte Einstellung ändert damit auch den Stempel.

**Letzter Kontakt.** Das Telefon lädt seine Dateien per TFTP; das sieht
TalkOps nicht. TalkOps wertet deshalb die SIP-Registrierung eines
Cisco-Enterprise-Telefons als letzten Kontakt. Telefonseite und Seitenpanel
zeigen Zeitpunkt, IP-Adresse und die Firmwareversion aus dem User-Agent (zum
Beispiel `14.2.1`). TalkOps aktualisiert die Werte höchstens einmal pro Minute.

**Klingeltöne.** Lade einen Klingelton unter **Einstellungen → Telefone** hoch
(WAV, 8 kHz, mono, 16 Bit, höchstens 160 KB). Wähle ihn auf der Telefonseite.
TalkOps wandelt alle hochgeladenen Klingeltöne in das Cisco-Breitbandformat um
(`.rwb`, 16 kHz, höchstens 10 Sekunden; längere Töne werden gekürzt). Der
TFTP-Export enthält `Ringlist-wb.xml` und die `.rwb`-Dateien, der gewählte
Klingelton steht an erster Stelle. Die Konfigurationsdatei kann keinen eigenen
Klingelton auswählen. Wähle ihn nach dem nächsten Resync am Telefon unter
**Einstellungen → Klingelton** aus. Ohne gewählten Klingelton enthält die
Liste alle Klingeltöne in der Reihenfolge des Hochladens. TalkOps liefert keine
eigenen Cisco-Klingeltöne mit. Pro Telefon werden höchstens 50 Klingeltöne und
8 MB exportiert.

**Tasten.** Die Profile 7821, 7841 und 7861 haben die Tastengruppe **line**.
Taste 1 ist die SIP-Leitung. Tasten ab 2 werden Kurzwahltasten (`featureID`
21) mit Beschriftung und Nummer. Eine BLF-Taste wird ebenfalls eine Kurzwahl:
Die Besetztlampe braucht die Präsenz von Cisco Unified CM. Ohne Beschriftung
zeigt das Telefon die Nummer.

**Sprachpaket pro Telefon.** Der Block **Sprache und Uhrzeit** eines
Cisco-Enterprise-Telefons hat das Feld **Cisco-Sprachpaket**. *Automatisch*
verwendet das hochgeladene Paket zur Telefonsprache. Wähle ein Paket, um es zu
verwenden, zum Beispiel Niederländisch, obwohl TalkOps als Telefonsprache nur
Deutsch und Englisch anbietet.

**Kontakte.** Die SEP-Datei enthält eine `directoryURL`. Die Taste
**Verzeichnisse** bzw. **Kontakte** am Telefon zeigt dann das TalkOps-Telefonbuch:
die aktiven Nebenstellen (Wahl mit `**`), die globalen Kontakte und die Kontakte
der für dieses Telefon gewählten Telefonbuchbereiche. Die Liste hat Seiten mit
32 Einträgen und eine Suchtaste.

Das Telefon kann Benutzername und Passwort der Provisionierung nicht senden.
Die URL enthält deshalb ein Token pro Telefon. **Erzeuge** die
Provisionierungszugangsdaten **neu**, um alle alten Verzeichnis-URLs ungültig
zu machen. Die URL enthält kein SIP-Passwort.

TalkOps braucht eine Adresse, die das Telefon erreicht. Der TFTP-Export kennt
die Adresse von TalkOps nicht. Setze deshalb eine Provisionierungsadresse.
Ohne diese Adresse enthält die SEP-Datei keine `directoryURL`. Die
Enterprise-Firmware prüft HTTPS-Zertifikate gegen ihre eigene
Vertrauensliste. Ein Zertifikat einer öffentlichen CA oder der TalkOps-Domain
kann deshalb scheitern. Trage im vertrauenswürdigen Sprach-LAN eine einfache
HTTP-Adresse als **Provisionierungsadresse für Telefone** des Telefons ein,
zum Beispiel `http://192.168.140.30:8080/provisioning`. HTTP ist unverschlüsselt:
Telefonbuch und Token sind im LAN sichtbar. Verwende das nur in einem
vertrauenswürdigen LAN.

**Deutsche Anzeige** braucht das Cisco-Paket für die Benutzersprache. TalkOps
liefert keine Cisco-Dateien mit. Lade `po-locale-de_DE-<Version>.cop.sha512`
aus deinem Cisco-Download für den CUCM-Locale-Installer herunter und lade es
unter **Telefone → Cisco-Enterprise-Sprachen** hoch. TalkOps liest nur die
Telefondateien (`usr/local/cm/tftp/<Sprache>/`) und führt keine Skripte des
Pakets aus. Ein Cisco-Enterprise-Telefon mit der Gerätesprache Deutsch erhält
dann einen `userLocale`-Eintrag in seiner SEP-Datei und lädt
`German_Germany/sp-sip.jar` per TFTP. Starte einen Resync. Das Telefon lädt
die Sprache und startet seine Oberfläche neu.

Deutsche Rufsignaltöne sind nicht im Paket für die Benutzersprache enthalten.
Sie brauchen das separate Netzwerk-Locale-Paket. TalkOps unterstützt es noch
nicht.

### Vorhandenes Enterprise-Telefon testen

Vorhandenes Testmodell: `CP-7861-K9= V09` mit Enterprise 14.2(1).
Die Schritte 1 bis 5 waren am 28.10.2026 erfolgreich. Die übrigen Schritte sind offen.

Die Statusmeldung „Error Verifying Config Info" bedeutet, dass das Telefon den
Inhalt der SEP-Datei ablehnt. Releases bis 1.8.15 erzeugen eine solche Datei.
Verwende ein Release mit der korrigierten Enterprise-Vorlage. Die Vorlage schaltet
die schreibgeschützten Statusseiten des Telefons unter `http://<Telefon-IP>` ein.
Unter **Device Logs** steht dort die Ursache von Provisionierungs- oder
Registrierungsproblemen. SSH bleibt ausgeschaltet.

1. Erfasse PID, Hardwareversion und Active Load, ohne die MAC zu veröffentlichen.
2. Wähle `cisco-7861-enterprise` und richte die festen Adressen wie oben ein.
3. Prüfe die Vorschau auf maskierte Passwörter.
4. Prüfe den erfolgreichen TFTP-Abruf der genauen SEP-Datei und `dialplan.xml`.
5. Prüfe in TalkOps die SIP-TCP-Registrierung des zugewiesenen Kontos.
6. Telefoniere intern mit `**` ausgehend und nimm einen eingehenden Anruf an.
7. Prüfe Audio in beide Richtungen, DTMF, Halten und Vermitteln.
8. Prüfe Voicemailzugang, Uhrzeit und Leitungsbeschriftung.
9. Starte das Telefon neu und prüfe Abruf sowie Registrierung erneut.
10. Klicke **Resync** und prüfe, dass das Telefon seine Dateien lädt und sich neu registriert.
11. Klicke **Neustarten** und prüfe, dass das Telefon neu startet.
12. Prüfe **Letzter Kontakt**, IP-Adresse und Firmware auf der Telefonseite.
13. Wähle einen Klingelton, löse einen Resync aus und wähle ihn am Telefon unter **Einstellungen → Klingelton**.
14. Öffne **Kontakte** am Telefon, blättere und suche einen Namen.
15. Entferne die TFTP-Client-IP, warte einen Exportlauf ab und prüfe den verweigerten Abruf.
16. Protokolliere Erfolge und Fehler vor einer Änderung des Geräteprüfstatus.

Ändere bei diesem Test weder Firmware noch Vertrauenslisten. Registrierung,
Telefonie, MWI und Zusatzfunktionen bleiben bis zu diesem Gerätetest offen.

## Gigaset-N670-IP-PRO-DECT-Systeme

Wähle **N670 IP PRO** (Modell-ID `gigaset-n670`). Das Profil ist **nicht auf
Hardware getestet**. Eine N670 verwaltet bis zu 20 Mobilteile. Jedes Mobilteil
nutzt ein TalkOps-Konto (Gerät). Bis zu drei N670-Basen bilden mit Firmware
2.38 oder neuer eine Mini-Multicell. Eine Mini-Multicell braucht keine Lizenz.
Die Quellen stehen in [Gigaset N670 evidence](../research/gigaset-n670.md).

Die Basis mit der Rolle „Integrator + DECT-Manager + Basis“ ist der
DECT-Manager (DM). Nur der DM lädt eine Konfigurationsdatei. Die Datei enthält
den SIP-Provider, die Mobilteile und die Liste der Basisstationen. Die anderen
Basen haben die Rolle „Nur DECT-Basis“ und erhalten ihre Einstellungen vom DM.

### Einzelne Basis einrichten

1. Aktualisiere die Basis auf die aktuelle Firmware.
2. Öffne in TalkOps **Telefone** und lege ein Telefon mit der MAC der Basis
   und dem Modell **N670 IP PRO** an.
3. Lege je Nebenstelle ein Gerät auf das Telefon. Jedes Gerät ist ein Mobilteil.
4. Trage in der Karte **DECT-System** die IPUI jedes Mobilteils ein. Die IPUI
   hat 10 Hex-Ziffern. Lass den Zugangscode leer, dann erzeugt TalkOps einen.
5. Öffne in der Weboberfläche der Basis die Provisionierungseinstellungen.
   Setze die Provisionierungs-URL auf die TalkOps-Provisionierungsadresse, zum
   Beispiel `https://pbx.example.com/provisioning/` (mit Schrägstrich am Ende). Schreibe Benutzername und
   Passwort nicht in die URL. Trage beide von der Seite **Telefone** unter
   **System > Sicherheit > HTTP(S)-Authentifizierung** ein.
6. Starte die Provisionierung unter **System > Provisionierung und
   Konfiguration**. Schlägt sie fehl, sieh auf der Seite **Telefone** unter
   **Letzte Konfigurationsabrufe** nach. Kein Eintrag: Die Basis hat TalkOps
   nicht erreicht oder das TLS-Zertifikat abgelehnt. Status 401: Die
   Zugangsdaten sind falsch. Status 404 für `provisioning.xml` ist normal.
7. Starte an jedem Mobilteil die Anmeldung und gib den Zugangscode aus
   TalkOps ein. Nach dem Speichern eines Mobilteils in TalkOps nimmt die Basis
   15 Minuten lang neue Mobilteile an.

### Resync und Neustart

Nach der ersten Provisionierung meldet sich die Basis mit einem eigenen
SIP-Konto `dect-<MAC>` bei TalkOps an. Dieses Konto kann nicht telefonieren.
Speicherst du Mobilteile oder Basisstationen, fordert TalkOps die Basis auf,
ihre Datei zu laden. Auf der Telefonseite gibt es außerdem **Resync** und
**Neustarten**. Das Netzwerk muss SIP-Anfragen von TalkOps zur Basis zulassen.

Meldet TalkOps, dass die Basis nicht angemeldet ist, starte die
Provisionierung einmal an der Basis. Ohne Resync lädt die Basis die Datei
einmal am Tag.

Die Datei setzt auch die Sprache der Weboberfläche, das Tonschema zur
Zeitzone, den Anzeigenamen am Mobilteil und das Vermitteln mit der R-Taste
oder durch Auflegen.

Die Basis fragt zuerst nach `provisioning.xml`. TalkOps hat diese Datei nicht.
Danach lädt die Basis `<MAC>.xml`. DHCP-Option 66 kann dieselbe Adresse liefern,
ebenfalls ohne Zugangsdaten. Die Datei enthält die Zugangsdaten für die
nächsten Abrufe.

### Rolle mit interner Telefonie

Die Basis kann in der Rolle „All in one + internal telephony“ laufen. Dann zeigt
sie das Menü **SIP Konten** und interne Nummern, zum Beispiel `11`. In dieser
Rolle sind SIP-Konten von den Mobilteilen getrennt. Teile TalkOps die Rolle mit:

1. Öffne das Telefon in TalkOps und gehe zur Karte **DECT-System**.
2. Wähle unter **Rolle der Basis** den Eintrag **All in one + internal
   telephony**. TalkOps speichert die Rolle und startet einen Resync. Die Rolle
   an der Basis ändert sich dadurch nicht.
3. Öffne an der Basis **Einstellungen > SIP Konten > Verwaltung**. Jedes
   Mobilteil hat dort ein Konto von `trunk_0000` bis `trunk_0007` mit der
   Mailbox `*97`.
4. Öffne **Einstellungen > SIP Konten > Zuordnungen**. Prüfe, ob jedes
   Mobilteil sein Konto für eingehende und ausgehende Anrufe nutzt.

TalkOps überschreibt das Konto mit der Nummer des Mobilteils: Mobilteil 1 nutzt
`trunk_0000`, Mobilteil 2 nutzt `trunk_0001`. Meldest du ein Mobilteil in
TalkOps ab, wird auch sein Konto an der Basis gelöscht.

Grenzen dieser Rolle: höchstens acht Mobilteile, Konten 1 bis 8 und eine
Basisstation. Die automatische Zuordnung klappt nur bei einem neuen Mobilteil
und ab Firmware 2.70. Nutze sonst **Zuordnungen**.

Für mehr Mobilteile oder Basisstationen stelle die Rolle auf „All in one“:

1. Beachte: Die Basis löscht dabei alle Einstellungen und Anmeldungen.
2. Öffne an der Basis **Einstellungen > System > Neustart und Rücksetzen**.
3. Wähle die Rolle **All in one - Dynamische IP-Adresse** und starte das
   Rücksetzen. Alternative: Halte die Gerätetaste 10 Sekunden, bis alle LEDs
   aus sind. Drücke sie kurz, bis beide LEDs blau leuchten. Halte sie dann
   vier Sekunden.
4. Wähle in TalkOps die Rolle **All in one**.
5. Wiederhole die Schritte 5 bis 7 von „Einzelne Basis einrichten“. Findet das
   Mobilteil die Basis nicht, lösche dort zuerst die alte Basis.

### Mini-Multicell einrichten

1. Richte den DM zuerst als einzelne Basis ein.
2. Setze jede weitere N670 zurück und stelle ihre Rolle in der Weboberfläche
   auf „Nur DECT-Basis“.
3. Wähle in der Karte **DECT-System** **Basisstation hinzufügen**. Der erste
   Eintrag ist die aktuelle Basis und wird DECT-Manager.
4. Trage die MAC jeder weiteren Basis ein. Gib jeder Basis einen Namen.
5. Stelle die Synchronisation ein: Der DM hat normalerweise Sync-Level 1.
   Basen, die sich auf den DM synchronisieren, haben Level 2. Wähle
   **LAN-Sync-Master** für höchstens eine Basis, wenn die Basen über das LAN
   synchronisieren.
6. Wähle **Basisstationen speichern** und starte die Provisionierung am DM.

### DECT-Manager wechseln

1. Wähle den neuen DM in der Spalte **DECT-Manager** und speichere. TalkOps
   gibt dem Telefon die MAC des neuen DM. Das Audit-Log zeichnet den Wechsel auf.
2. Setze den neuen DM zurück und stelle seine Rolle auf
   „Integrator + DECT-Manager + Basis“.
3. Stelle den alten DM auf „Nur DECT-Basis“.
4. Trage am neuen DM die Provisionierungs-URL und die Zugangsdaten ein.

TalkOps ändert die Geräterolle nicht. Ein Rollenwechsel setzt die Basis auf
die Werkseinstellungen zurück.

### Telefonbuch

Die Datei richtet das **zentrale Telefonbuch** der Basis ein (Weboberfläche:
Einstellungen > Online-Telefonbücher > Zentrales Telefonbuch). Die Basis lädt
täglich um 03:00 Uhr eine Datei von TalkOps und speichert sie. Alle angemeldeten
Mobilteile nutzen dieses Telefonbuch.

- **Telefonbuchtaste:** öffnet das zentrale Telefonbuch. Es enthält die globalen
  Kontakte und die Kontakte aus den zugewiesenen Bereichen dieses Telefons. Die
  Basis nutzt es auch für die Anruferkennung.
- **INT-Taste:** öffnet die eigene Liste **Intern** mit den aktiven Nebenstellen
  und den Voicemail-Codes. Sie kommt direkt von TalkOps, ist immer aktuell und
  braucht eine Verbindung zu TalkOps.
- Geänderte Kontakte kommen mit dem nächsten täglichen Abruf. Sofort geht es mit
  **Jetzt aktualisieren** auf der oben genannten Seite der Basis.
- Die Basis speichert 2000 Einträge oder 2 MB. Bei mehr Einträgen lässt TalkOps
  die letzten Kontakte weg und schreibt eine Warnung ins Protokoll.
- Der Wert **99** (Max. Anzahl der Suchergebnisse) begrenzt eine einzelne Suche,
  nicht die Größe des Telefonbuchs.
- Die Sortierung erfolgt nach Nachname. Die Suche findet Text an beliebiger Stelle
  im Namen. Namen kannst du im [Telefonbuch](yealink.md#5-telefonbuch) korrigieren.
- Gigaset hat in diesem Telefonbuch kein Feld für die Firma.
- Abrufzeit und Listenmodus änderst du über `CentralBook.0.*` in den
  Gigaset-Basiseinstellungen von TalkOps.
- Bei ausgehenden Anrufen sendet TalkOps bei deutscher Systemsprache als
  Ersatzbezeichnung „Ausgehender Anruf“. Bei Englisch bleibt „Outbound Call“.
  Eine spätere Namensmeldung der Gegenstelle kann diesen Text ersetzen.
  Die Anzeige auf dem Mobilteil muss noch am Gerät geprüft werden.
- Die Adresse des Telefonbuchs enthält einen Schlüssel für diese Basis. Gib
  sie nicht weiter. Erzeugst du die Provisionierungs-Zugangsdaten neu, ändert
  sich der Schlüssel. Starte dann die Provisionierung an der Basis erneut.
- Starte nach dem Update einmal **Resync**. Klicke danach an der Basis auf
  **Jetzt aktualisieren**. Bis dahin bleiben die Nebenstellen im zentralen
  Telefonbuch.

Ein Gerätetest steht aus. Prüfe die Liste, eine Suche und die Namensanzeige bei
eingehenden, ausgehenden und verpassten Anrufen.

### Eigenes Telefonbuch pro Mobilteil

Das zentrale Telefonbuch ist auf allen Mobilteilen gleich. Sollen die
Mobilteile unterschiedliche Kontakte zeigen, nutze das LDAP-Telefonbuch von
TalkOps. Ein zusätzlicher Server ist nicht nötig.

1. Öffne die Basis unter **Telefone** und gehe zum DECT-System.
2. Stelle **Telefonbücher der Mobilteile** auf **Eigenes Telefonbuch pro
   Mobilteil (LDAP)**.
3. Schalte bei **Telefonbuch dieses Mobilteils** die Option **Bereiche der Basis
   verwenden** aus und wähle die Bereiche. Gib bei Bedarf einen Namen ein, zum
   Beispiel „Familie Zweig“ (höchstens 20 Zeichen). Klicke auf **Telefonbuch
   speichern**.
4. Übernimmt die Basis die Einstellungen nicht, starte **Resync**.

Ergebnis am Mobilteil:

- **Telefonbuchtaste:** öffnet die Liste der Telefonbücher. Sie enthält die
  Kontakte dieses Mobilteils (globale Kontakte und seine Bereiche) und
  **Intern**.
- **INT-Taste:** öffnet **Intern** direkt.
- **Anruferkennung:** nutzt die Kontakte dieses Mobilteils.

Beachte:

- Die Basis verbindet sich mit TCP-Port 10389 von TalkOps. Erlaube das in der
  Firewall, aber nur aus dem Netz der Basis. Die Verbindung ist nicht
  verschlüsselt. Öffne den Port nicht ins Internet.
- Geänderte Kontakte und Bereiche wirken sofort. Ein geänderter Name braucht
  eine Provisionierung der Basis.
- Das Telefonbuch geht nur, solange TalkOps erreichbar ist. Das zentrale
  Telefonbuch geht auch ohne Verbindung.
- Die Basis holt höchstens 50 Einträge pro Suche. Bei mehr Kontakten gib die
  ersten Buchstaben eines Namens ein. Die Suche vergleicht den Anfang des Vor-
  oder Nachnamens.
- Eine Basis hat zehn LDAP-Telefonbücher. TalkOps nutzt sie für diese Funktion
  und ersetzt andere LDAP-Einstellungen der Basis.
- Eine Basis zeigt höchstens neun verschiedene Namen und den Standardnamen. Mehr
  Mobilteile sind möglich: Mobilteile mit gleichem Namen teilen sich ein
  Verzeichnis, aber jedes sieht nur seine eigenen Kontakte.
- `TALKOPS_LDAP_LISTEN` ändert den Port. Ein leerer Wert schaltet das
  LDAP-Telefonbuch ab.

Ein Gerätetest dieser Funktion steht aus. Gigaset dokumentiert nur die Parameter
des ersten LDAP-Telefonbuchs. Zeigt ein Mobilteil mit eigenem Namen kein
Telefonbuch, lösche den Namen. Die Kontakte des Mobilteils bleiben gleich.

### Mobilteil entfernen

1. Stelle die Anmeldung des Mobilteils auf **Abmelden** und speichere.
2. Starte die Provisionierung am DM. Die Basis entfernt das Mobilteil.
3. Lösche die Mobilteildaten in TalkOps.

### Grenzen

- Die Standarddatei nutzt UDP, DTMF nach RFC 2833 und ein MWI-Abonnement. Nutzt ein
  Konto ein Codec-Profil, ist die Codec-Liste G.722, G.711 A-law und
  G.711 µ-law.
- Basisrichtlinien können Web-Zugangsdaten und externe Dienste konfigurieren.
  TalkOps ändert keine Geräterolle und stellt keine XSI-, CSTA- oder
  AML-Server bereit. SIP-Transport und Medienoptionen brauchen passende
  Unterstützung auf der PBX. Diese Erweiterung fügt keinen SIP-TLS-Listener hinzu.
- Der Firmware-Abschnitt braucht eine Version im Namen der hochgeladenen
  Datei, zum Beispiel `n670_2.71.1.bin`.
- Ein Gerätetest muss das MAC-Format der Basisstationen, die Anmeldung der
  Mobilteile, das SIP-Konto der Basis und den Resync bestätigen. Protokolliere die Ergebnisse, bevor du den Prüfstatus
  änderst.


### Basis- und Mobilteilrichtlinien konfigurieren

Öffne die Telefondetailseite und den Bereich **Gigaset-Provisionierung**.
Bestehende Telefone beginnen mit einer leeren Richtlinie. SIP-Konten und
Anmeldedaten bleiben die Quelle für automatisch erzeugte Identitäten.

1. Wähle **Basis und Konten**.
2. Trage die bestätigte Basis-Firmware ein.
3. Ergänze benötigte Parameter aus dem Katalog.
4. Speichere die Einstellungen.
5. Öffne **Gespeicherte Dateien anzeigen**.
6. Wähle **Basis synchronisieren**.
7. Prüfe Anmeldung und einen Testanruf.

Der Katalog enthält Basis-, Provider-, Medien-, Anruferanzeige-, Wahl-,
Verzeichnis-, Dienst-, Webzugangs-, Diagnose- und Funkoptionen. Für Mobilteile
stehen Sprache, Audio, Klingeltöne, Display, Tasten, Menüs und Tastensperre zur
Verfügung. Native Parameternamen bleiben neben der Herstellerquelle sichtbar.
Nicht unterstützte und automatisch erzeugte Identitätsfelder werden abgelehnt.
Ein leeres Firmware-Minimum bedeutet, dass die Quelle kein Minimum belegt.
Gerätetests stehen aus. Dienste und Transportoptionen benötigen passende Server.

**Gemeinsame Vorgaben für alle Systeme** bearbeitet mandantenweite Basis-,
Konto- und Mobilteilvorgaben sowie Modellprofile. System- und individuelle
Mobilteileinstellungen überschreiben diese Vorgaben. Entfernen stellt die
Vererbung wieder her. **Aussetzen** unterdrückt einen geerbten Parameter.
Leerer Text wird ausdrücklich gesendet. Entfernte Verwaltung setzt bereits
übernommene Gerätewerte nicht zurück. Nutze dafür einen dokumentierten Rücksetzwert.

Web-Passwörter und Mobilteil-PINs bleiben nach dem Speichern verborgen.
REDACTED behält den gespeicherten Wert bei. Ein neuer Wert ändert die Zugangsdaten.
Das Basis-Webpasswort wird im dokumentierten kleingeschriebenen SHA-1-Format
übertragen. Es ist nicht das TalkOps-Anmeldepasswort. Prüfe nach dem Resync den
Webzugriff. Halte die bisherigen Zugangsdaten bis dahin zur Wiederherstellung bereit.

### Mobilteil konfigurieren

Registriere seine IPUI zuerst im **DECT-System**. Öffne danach **Mobilteile**
im Gigaset-Bereich. Unterstützte Modelle sind S700H, R700H, SL800H und SL850H.

1. Setze gemeinsame Werte unter **Gemeinsame Mobilteil-Einstellungen**.
2. Nutze **Mobilteilsprache auf Deutsch setzen** für Deutsch.
3. Wähle ein Modell für dessen gemeinsames Profil.
4. Wähle eine zugeordnete IPUI für individuelle Einstellungen.
5. Setze das Modell und erfasse die Firmware-Version.
6. Wähle ein Zeitfenster für Einstellungen.
7. Speichere und synchronisiere die Basis.

Jede Mobilteildatei enthält die aufgelösten Werte für diese IPUI im Format
Gsdecthx. Die Vererbung benötigt keine verschachtelten Downloads. Modellfremde
Parameter werden abgelehnt. Die tatsächliche Mobilteil-Firmware wird über diese
Auslieferungsschnittstelle nicht zurückgelesen.

### Einstellungen und SUOTA planen

Basis-Firmware ab 2.68 ist erforderlich. Unter **Zeitfenster** sind jeweils bis
zu zwei Fenster für Einstellungen und SUOTA möglich. Wähle Tage und Startzeit
in der Ortszeit der Basis. SUOTA benötigt zusätzlich Dauer und Firmwaredatei.
Neue Fenster sind zunächst deaktiviert. Ordne jedes Mobilteil ausdrücklich zu.
Die Modellangabe der Firmware muss zum Mobilteil passen.

Lade Original-Mobilteil-Firmware unter **Dateien** hoch. Wähle Modell und Version.
Die Dateigrenze beträgt 64 MiB. Halte ein früheres Herstellerpaket für dessen
Wiederherstellungsverfahren bereit. TalkOps bestätigt keine Downgrade-Fähigkeit.
Dateien lassen sich löschen, sobald alle gespeicherten Zuordnungen entfernt sind.

Einstellungen benötigen mindestens 20% Akku außerhalb der Ladeschale oder
5% darin. SUOTA benötigt 50% zum Laden und 40% zum Installieren. Die Basis kann
Mobilteildateien eine Stunde zwischenspeichern. Erzwinge erneute Downloads nur
bei Bedarf. Entfernte Fenster werden beim nächsten Resync deaktiviert.
Auswahl, Auslieferung und erfolgreiche Installation sind getrennte Ereignisse.

### Netzwerk- und Zertifikatswartung

Sichere vor Änderungen die bisherigen Adressen, VLAN- und Zertifikatsdaten.
Nutze **Wartung** mit einem verfügbaren Wiederherstellungszugang zur Basis.

1. Trage Netzwerk- oder Zertifikatsänderungen ein.
2. Aktiviere **Netzwerk- und Zertifikatswartung in Downloads aufnehmen**.
3. Speichere und prüfe die Vorschau.
4. Synchronisiere die Basis.
5. Prüfe Webzugriff und einen weiteren Provisionierungsabruf.
6. Wähle **Erreichbarkeit bestätigen und Wartung abschließen**.
7. Synchronisiere erneut für die normale Richtlinie.

Bis zur Abschlussbestätigung bleiben Anweisungen wiederholbar. Ein Download
verbraucht sie nicht. Das Beenden stoppt Wiederholungen, macht aber keine Änderung
rückgängig. Zur Rückkehr alte Werte eintragen, Wartung aktivieren, speichern und
erneut synchronisieren.

PEM-Zertifikate und unverschlüsselte private Schlüssel lassen sich unter
**Dateien** hochladen, jeweils bis 1 MiB. TalkOps prüft das Dateiformat und die
Zusammengehörigkeit eines Client-Zertifikats mit seinem Schlüssel. Dateien
gehören zum System und werden verschlüsselt gespeichert. Die Administratorliste
liefert keinen Inhalt privater Schlüssel zurück.

Das Standard-Client-Zertifikat kann direkt über die geschützte TalkOps-URL
installiert werden. CA-Zertifikate verwenden den dokumentierten Installationsbefehl.
TLS-Dienstprofile benötigen Basis-Firmware ab 2.70. Ein vorhandener Profilname
ändert Dienstzuordnungen. Neue Profile benötigen Dateien bereits unter
`/custom/` auf der Basis. Das ist kein TalkOps-Dateisystempfad. Der dokumentierte
Dienstprofilbefehl belegt kein automatisches Kopieren von URLs in diesen Pfad.

### Auslieferung prüfen

**Auslieferungsstatus** zeigt gewünschte System- und Vorgabenstände sowie den
letzten vollständigen GET je Datei. HEAD und Teilabrufe zählen nicht als
vollständiger Download. Ein Eintrag bestätigt keine erfolgreiche Übernahme.
Prüfe Sprache, Lautstärke, Display, Telefonie und Firmware am echten Gerät.
Die Vorschau zeigt gespeicherte erzeugte Dateien mit verborgenen Geheimnissen.
Manuell hinterlegte Ersatzdateien können die Basisdatei weiterhin überschreiben
und deren dynamische Aktualisierung unterbrechen.

Ressourcen-URLs enthalten einen privaten Systemschlüssel. Gib sie nicht weiter.
Neue Provisionierungs-Zugangsdaten widerrufen diese URLs. Synchronisiere die Basis,
um neue URLs einzuspielen. Der längere Ressourcenschlüssel kann nicht durch den
kurzen Telefonbuchschlüssel ersetzt werden.


### Anrufernummer und Nachrichtentaste

Eingehende SIP-Anzeigenamen enthalten die verfügbare Anrufernummer:
`Gertrud Zweig (030123456)`. In Anrufdatensätzen bleiben Name und Nummer getrennt.
Eine unterdrückte oder fehlende Nummer wird nicht aus einem Namen rekonstruiert.
Ersetzt die Basis diesen Namen durch einen Eintrag ihres zentralen Telefonbuchs,
zeigt das Mobilteil den Namen aus dem Telefonbuch.

Die Gigaset-Umschlagtaste öffnet eine gemeinsame Nachrichtenliste. Wähle darin
die Netz-Sprachmailbox. Mit **1 lange drücken** oder **\*97** ist die Mailbox
direkt erreichbar. TalkOps provisioniert Mailboxnummer, Aktivierung,
SIP-MWI-Abonnement und die Netz-Mailbox-Nachrichtenanzeige. Zusätzlich muss die
Mailbox der Nebenstelle in TalkOps aktiviert sein. Nach dem Update die Basis
synchronisieren und mit einer neuen Sprachnachricht prüfen. Ein Gerätetest muss
Umschlagmenü, langes Drücken von 1 und Wiedergabe bestätigen.
