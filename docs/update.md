# Updates, Einrichten, Veröffentlichen

*English: How updates are found, verified, installed and rolled back, and how a release is made. Written in German; the manifest format and the commands are readable without it.*

## Ablauf beim Nutzer
1. 20 Sekunden nach dem ersten Bild und danach höchstens alle sechs Stunden holt Pellucid `releases/latest/download/update.json` von GitHub. Nach einem Fehlschlag nach 30 Minuten wieder.
2. Stimmt die Unterschrift und ist die Version neuer, lädt es `releases/download/v<Version>/pellucid.exe` als `pellucid.neu.exe` in den Programmordner. Die Adresse baut Pellucid selbst, im Manifest steht keine.
3. Am Menüknopf erscheint ein Punkt. Erst ein Klick setzt die Version ein: Prüfsumme noch einmal, laufende exe wird zu `pellucid.alt.exe`, neue an ihren Platz, Neustart mit denselben Tabs.
4. Der alte Prozess bleibt ohne Fenster dabei, bis die neue Version ihr erstes Bild meldet. Endet oder hängt sie zweimal vorher, dreht er zurück. Ist er selbst weg, zählt die neue Version ihre Starts und dreht beim dritten zurück.

Aus einem anderen Ordner als `%LOCALAPPDATA%\Programs\Pellucid` oder ohne Schreibrecht dort gibt es nur den Hinweis mit Link. Andere Profile (`--data-dir`) teilen sich den Programmordner: `update.lock` lässt nur einen laden oder tauschen, die übrigen merken am Eintrag `current` in `update.json`, dass ein Neustart genügt.

## Manifest
`update.json`: `{"signed": "<Text>", "signature": "<Ed25519, hex>"}`. Unterschrieben ist `pellucid-update-1`, ein Zeilenumbruch und der Text. Darin steht:
`{"version", "oldest", "size", "sha256", "notes": {"de", "en"}}`. Versionen vor `oldest` können nicht direkt wechseln und bekommen den Link.

Der öffentliche Schlüssel liegt in `assets/update-key.pub` und fest in der exe, der private nur beim Herausgeber, weder im Repo noch bei GitHub. Wer das Konto bei GitHub übernimmt, kann damit noch kein Update ausliefern, das Pellucid annimmt. Geht der private Schlüssel verloren, bekommt keine ausgelieferte Version je wieder ein Update.

## Veröffentlichen
Für Builds mit Herkunftsnachweis auf dem geprüften Stand von `main` den Workflow „Build release artifacts“ starten. Er erzeugt `pellucid.exe` und `pellucid-portable.zip` auf einem GitHub-Runner. Der private Update-Schlüssel bleibt lokal. Beim Aufruf des Skripts unten zusätzlich `-BuildRun <numerische Lauf-ID>` angeben. Vor der Manifest-Signatur prüft das Skript beide Dateien gegen Workflow, Branch und den lokalen Commit. Ohne diese Option baut es lokal und erzeugt keinen GitHub-Herkunftsnachweis.

Vor der Freigabe den Entwurf prüfen. GitHub sperrt bei aktiviertem Release-Schutz nach der Veröffentlichung die Dateien und den Tag. Für Korrekturen eine neue Versionsnummer verwenden. Die 0.1.0 zeigt den Update-Hinweis am Menü. Ab 0.1.1 erscheint für installationsbereite Updates ein Dialog mit „Später“ als erster Tastaturauswahl.

Für die isolierte Wechselprobe die Vorgängerversion aus dem öffentlichen Release mit `update.json` und `pellucid.exe` unter `PELLUCID_PREVIOUS_DIR` bereitstellen. `PELLUCID_CANDIDATE` zeigt auf die neue EXE. Dann `cargo test --release --locked -p pellucid -- --ignored --exact update::program::tests::upgrade_from_release` ausführen. Die Probe verifiziert die Signatur der Vorgängerversion, tauscht Kopien und simuliert beide Startausgänge. Die Prüfung mit signiertem Kandidaten über den Update-Server bleibt ein eigener Freigabeschritt.

`version` in `crates/app/Cargo.toml` erhöhen, committen, pushen, dann mit dem Ort des privaten Schlüssels in `PELLUCID_SIGNING_KEY` (oder `-Schluessel`):

```
powershell -ExecutionPolicy Bypass -File tools\veroeffentlichen.ps1 -Neu "Was neu ist" -New "What is new"
```

Der Schlüssel braucht einen eigenen Ordner, weil das Skript dessen Rechte bei jedem Lauf auf den eigenen Benutzer beschränkt. Ohne `-Fertig` entsteht ein Entwurf, den noch niemand bekommt. `-NurBauen` lässt GitHub ganz weg und legt alles in den Ausgabeordner.

## Testen ohne GitHub
### Signierter Wechsel über den lokalen Server

Auf Windows x64 braucht die Probe Python mit `psutil`, `pywin32` und `websocket-client`. Baue den vorherigen Tag ohne `--release` in einem separaten Checkout. Übergib die EXE dieses Entwicklerbaus und den Ordner mit der signierten `update.json` und der dazugehörigen neuen Release-EXE.

```powershell
python tools/update_smoke.py --old-debug C:\Test\alt\debug\pellucid.exe --release C:\Test\Kandidat
```

Die Probe startet den alten Browser mit einem Wegwerfprofil auf einem eigenen unsichtbaren Desktop. Der Testserver liefert nur die beiden Dateien über die Loopback-Adresse. Der Browser prüft den eingebauten Projektschlüssel und die Datei. Die Probe löst das Update nach der Prüfung aus, kontrolliert den Neustart und den erhaltenen Tab und schließt den Browser wieder. Ein vorhandener Windows-Testeintrag `PellucidTest` führt zum Abbruch. Die normale Installation wird nicht benutzt.

Am 1. Januar 2027 funktionierte der Wechsel vom Entwicklerbau des Tags `v0.1.0` auf die Release-EXE 0.1.1 mit SHA-256 `d5d9f51aa697243900a53c5a36de46fdf206007da3b7f742d4492e86ed0739f1`. Das prüft den lokalen Updateweg. Nach Veröffentlichung bleibt die Kontrolle des öffentlichen GitHub-Downloads mit einer installierten Vorversion erforderlich.

### Eigene Quelle für Entwickler

Nur im Debug-Bau: Liegt im Datenordner eine `update-test.json`, gelten ihre Quelle, ihr Schlüssel und ihr Programmordner. Eintrag unter „Installierte Apps“ ist dann `PellucidTest`, Startmenü und KI-Schlüssel bleiben unberührt.

```
{"base": "http://127.0.0.1:8842", "key": "<öffentlicher Testschlüssel, hex>", "program": "D:\\ordner\\Programm"}
```

`base` steht für `https://github.com/clemensjl/pellucid/releases`, darunter werden `/latest/download/update.json` und `/download/v<Version>/pellucid.exe` geholt.
