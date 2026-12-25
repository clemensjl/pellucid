# Updates, Einrichten, Veröffentlichen

## Ablauf beim Nutzer
1. 20 Sekunden nach dem ersten Bild und danach höchstens alle sechs Stunden holt Pellucid `releases/latest/download/update.json` von GitHub. Nach einem Fehlschlag nach 30 Minuten wieder.
2. Stimmt die Unterschrift und ist die Version neuer, lädt es `releases/download/v<Version>/pellucid.exe` als `pellucid.neu.exe` in den Programmordner. Die Adresse baut Pellucid selbst, im Manifest steht keine.
3. Am Menüknopf erscheint ein Punkt. Erst ein Klick setzt die Version ein: Prüfsumme noch einmal, laufende exe wird zu `pellucid.alt.exe`, neue an ihren Platz, Neustart mit denselben Tabs.
4. Der alte Prozess bleibt ohne Fenster dabei, bis die neue Version ihr erstes Bild meldet. Endet oder hängt sie zweimal vorher, dreht er zurück. Ist er selbst weg, zählt die neue Version ihre Starts und dreht beim dritten zurück.

Aus einem anderen Ordner als `%LOCALAPPDATA%\Programs\Pellucid` oder ohne Schreibrecht dort gibt es nur den Hinweis mit Link. Andere Profile (`--data-dir`) teilen sich den Programmordner: `update.lock` lässt nur einen laden oder tauschen, die übrigen merken am Eintrag `current` in `update.json`, dass ein Neustart genügt.

## Manifest
`update.json`: `{"signed": "<Text>", "signature": "<Ed25519, hex>"}`. Unterschrieben ist `pellucid-update-1`, ein Zeilenumbruch und der Text. Darin steht:
`{"version", "oldest", "size", "sha256", "notes": {"de", "en"}}`. Versionen vor `oldest` können nicht direkt wechseln und bekommen den Link.

Der öffentliche Schlüssel liegt in `assets/update-key.pub` und fest in der exe, der private in `~/.pellucid-signing/ed25519.pem`. **Geht der private verloren, bekommt keine ausgelieferte Version je wieder ein Update.** Er braucht eine Sicherung außerhalb dieses PCs. Lesen darf ihn nur der eigene Benutzer: Das Skript setzt die Rechte vor jedem Lauf neu, weil sich andere Programme dort eintragen können.

## Veröffentlichen
`version` in `crates/app/Cargo.toml` erhöhen, committen, pushen, dann:

```
powershell -ExecutionPolicy Bypass -File tools\veroeffentlichen.ps1 -Neu "Was neu ist" -New "What is new"
```

Ohne `-Fertig` entsteht ein Entwurf, den noch niemand bekommt. `-NurBauen` lässt GitHub ganz weg und legt alles in den Ausgabeordner.

## Testen ohne GitHub
Nur im Debug-Bau: Liegt im Datenordner eine `update-test.json`, gelten ihre Quelle, ihr Schlüssel und ihr Programmordner. Eintrag unter „Installierte Apps“ ist dann `PellucidTest`, Startmenü und KI-Schlüssel bleiben unberührt.

```
{"base": "http://127.0.0.1:8842", "key": "<öffentlicher Testschlüssel, hex>", "program": "D:\\ordner\\Programm"}
```

`base` steht für `https://github.com/clemensjl/pellucid/releases`, darunter werden `/latest/download/update.json` und `/download/v<Version>/pellucid.exe` geholt.
