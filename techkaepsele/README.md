# techkäpsele Support

Portabler Windows-Client für spontane Fernwartung, auf Basis von
[RustDesk](https://github.com/rustdesk/rustdesk) (AGPL-3.0). Er verbindet sich nur mit
`rd.quasebarth.org`, nimmt nur eingehende Verbindungen an, und jede Verbindung muss
am Gerät bestätigt werden. Installation und Einstellungen sind abgeschaltet.
Nach dem Beenden löscht das Programm seine Daten selbst (`aufraeumen.rs`), der
Build prüft das (`aufraeumprobe.ps1`).

Die Upstream-Dateien in diesem Fork sind unverändert. Alle Anpassungen macht
`anpassen.py` beim Bauen, die Einstellungen stehen in `client.json`.

## Neue Fassung

1. Fork auf GitHub mit "Sync fork" abgleichen.
2. Actions, "techkaepsele Support", "Run workflow". Hat Upstream eine
   angepasste Stelle geändert, bricht der Schritt "Anpassen" mit Dateinamen ab.
3. Das Ergebnis ist verschlüsselt und wird auf dem Server abgeholt.
4. Zum Signieren gibt der Lauf die inneren Dateien verschlüsselt weiter. Ihre
   Signaturen (`signaturen/`, abgenommen mit `signaturen.py`) kommen ins Repo,
   "techkaepsele Support packen" baut daraus das Programm. Dieses wird zuletzt
   selbst signiert.
