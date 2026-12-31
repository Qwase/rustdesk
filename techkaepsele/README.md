# techkäpsele Support

Portabler Windows-Client für spontane Fernwartung, auf Basis von
[RustDesk](https://github.com/rustdesk/rustdesk) (AGPL-3.0). Er verbindet sich nur mit
`rd.quasebarth.org`, nimmt nur eingehende Verbindungen an, und jede Verbindung muss
am Gerät bestätigt werden. Installation und Einstellungen sind abgeschaltet.
Steht im Dateinamen ein Code der Support-Seite, meldet das Programm seine ID
selbst an `support.quasebarth.org` (`melden.rs`). Nach dem Beenden löscht es
seine Daten, nach einer Sitzung auch die heruntergeladene Datei
(`aufraeumen.rs`); der Build prüft das (`probelauf.ps1`, `aufraeumprobe.ps1`).

Die Upstream-Dateien in diesem Fork sind unverändert. Alle Anpassungen macht
`anpassen.py` beim Bauen, die Einstellungen stehen in `client.json`.

## Variante "techkäpsele Fernzugriff"

Mit `variante: fernzugriff` entsteht statt des portablen Programms ein fester
Zugang (`fernzugriff.json`, `einrichten.rs`): Der Doppelklick installiert ihn als
Windows-Dienst. Der Einmal-Code im Dateinamen holt das Passwort vom Cockpit
(`support.quasebarth.org/z`); in der Datei selbst steht kein Passwort. Der Build
richtet den Dienst zur Probe ein und entfernt ihn wieder (`fernzugriffprobe.ps1`). Die Deinstallation nimmt
auch Einstellungen und Protokolle mit; erneutes Einrichten behält die ID.

## Neue Fassung

1. Fork auf GitHub mit "Sync fork" abgleichen.
2. Actions, "techkaepsele Support", "Run workflow". Hat Upstream eine
   angepasste Stelle geändert, bricht der Schritt "Anpassen" mit Dateinamen ab.
3. Das Ergebnis ist verschlüsselt und wird auf dem Server abgeholt.
4. Zum Signieren gibt der Lauf die inneren Dateien verschlüsselt weiter. Ihre
   Signaturen (`signaturen/`, abgenommen mit `signaturen.py`) kommen ins Repo,
   "techkaepsele Support packen" baut daraus das Programm. Dieses wird zuletzt
   selbst signiert.
