# KI-Anbieter

Code: `crates/ai/src/providers/`. Ausprobieren: `cargo run -p pellucid-ai --example anbieter -- list` (Aufrufe im Kopf der Datei).

| Kennung | Weg | Anmeldung |
|---|---|---|
| `anthropic` | Messages API, `anthropic-version: 2026-10-21` | API-Schlüssel |
| `openai` | Responses API, `store: false` | API-Schlüssel |
| `openrouter` | Chat Completions | API-Schlüssel |
| `compatible` | Chat Completions unter der Adresse aus `base_url` | Schlüssel freiwillig |
| `ollama` | eigene Schnittstelle `/api/chat`, Adresse aus `OLLAMA_HOST`, sonst `127.0.0.1:11434` | keine |
| `lmstudio` | Chat Completions auf `127.0.0.1:1234` | keine |
| `claude_code` | installiertes Programm `claude -p` | im Programm selbst |
| `codex` | Responses API über das ChatGPT-Abo, ohne eigene Anmeldung das installierte Programm `codex app-server` | „Sign in with ChatGPT“ in Pellucid (`providers::sign_in`) oder im Programm selbst |

- Schlüssel liegen nur in den Windows-Anmeldeinformationen unter `Pellucid/<kennung>`. Fehlermeldungen enthalten nie einen Schlüssel.
- `max_tokens` hat eine Untergrenze (Anthropic 8192, OpenAI 16384, sonst 4096), weil Nachdenken mitzählt. Claude Code und Codex kennen keine solche Grenze, dort wird der Wert ignoriert.
- Denkblöcke früherer Runden schickt Pellucid nicht zurück, der Vertrag hat keinen Platz dafür. Erlaubt ist das, das Modell denkt nach einem Werkzeugergebnis aber neu nach.
- Ollama über `compatible` geht, dort schneidet Ollama aber je nach Grafikkarte ab 4096 Token ab. `ollama` setzt den Kontext selbst passend.

## Claude Code: Rechtslage
Stand 25.12.2026. Quellen: [Legal and compliance](https://code.claude.com/docs/en/legal-and-compliance), [Support-Artikel 15036540](https://support.claude.com/en/articles/15036540). Keine Rechtsberatung.

- **Erlaubt:** Nutzer dürfen sich am unveränderten Programm Claude Code mit ihrem eigenen Abo anmelden. `claude -p` und die Nutzung durch fremde Programme zählen derzeit zum Kontingent des Abos. Den Namen im Klartext zu nennen ist erlaubt, Logo und Name als Teil des eigenen Produkts sind es nicht.
- **Verboten:** eine Claude-Anmeldung im eigenen Programm anbieten, Anfragen im Namen von Nutzern über deren Abo leiten, Zugangsdaten oder Tokens sammeln, speichern oder vermitteln. Pellucid tut nichts davon: Es startet das Programm, das der Nutzer selbst installiert und angemeldet hat, und liest keine Anmeldedaten.
- **Unklar:** ob ein Browser, der das lokale Programm startet, schon Anfragen „im Namen seiner Nutzer“ leitet. Anthropic verweist Entwickler auf API-Schlüssel, geht bei Abos von gewöhnlicher Einzelnutzung aus und darf ohne Vorwarnung eingreifen. Die Abrechnung über das Abo gilt laut Support-Artikel nur vorläufig.
- **Sicherer Weg:** der API-Schlüssel (`anthropic`). Dafür ist er vorgesehen, die Nutzung ist klar geregelt und niemand riskiert sein Abo. Manche Abos enthalten monatliches API-Guthaben.

Ist `ANTHROPIC_API_KEY` in der Umgebung gesetzt, rechnet `claude -p` immer darüber ab und nicht über das Abo. Pellucid ändert daran nichts.

## Codex: Rechtslage
Stand 25.12.2026. Quellen: [Codex app-server, Auth endpoints](https://developers.openai.com/codex/app-server), [Token sharing for open source](https://developers.openai.com/siwc/token-sharing-open-source).

OpenAI erlaubt lokalen und quelloffenen Programmen, die die Anmeldung von `codex app-server` bereits nutzen, das weiter zu tun, und empfiehlt den Umstieg auf „Sign in with ChatGPT“. Für kommerzielle oder gehostete Dienste war dieser Weg nie erlaubt. Pellucid ist lokal und quelloffen, aber neu; der Satz spricht von bestehenden Programmen. Ob er Pellucid deckt, ist also offen.

Ausdrücklich vorgesehen ist für neue Programme „Sign in with ChatGPT“ mit eigener Anmeldung im Browser. Pellucid kann das (`chatgpt.rs`) und nimmt es, sobald der Nutzer sich so angemeldet hat. Vorher dient das installierte Programm als Übergang. Vor einer Veröffentlichung sollte dieser Übergang weg. Wird Pellucid kommerziell oder gehostet, sind beide Wege neu zu prüfen.

**Anmeldung:** `providers::sign_in("codex", open, cancel)` öffnet über `open` die Seite von OpenAI in einem Tab und wartet auf die Rückkehr an eine Adresse auf `127.0.0.1` (PKCE, `state`, `nonce`, geprüfter Ausweis). `providers::sign_out("codex")` widerruft sie. Tokens und die Kennung dieses Rechners liegen in den Windows-Anmeldeinformationen unter `Pellucid/chatgpt`. Mit echtem Konto ist das noch nicht geprüft.

Vorgaben von OpenAI für die Oberfläche: Knopf „Continue with ChatGPT“, nach der ersten Anmeldung ein Hinweis, dass Anfragen das Abo nutzen, am Eingabefeld „Using ChatGPT plan“ mit Link „Manage usage“ auf https://chatgpt.com/settings/usage.

## Warum die Programme auf dem Rechner nichts tun können
In den Anfragen steht Text fremder Webseiten. Deshalb gilt für beide Programme: leerer eigener Ordner, der danach gelöscht wird, kein Fenster, Text nur über die Standardeingabe, Abbruch beendet auch alle Unterprozesse (Job-Objekt), Umgebungsvariablen einer umgebenden Sitzung werden entfernt.

**Claude Code** (geprüft mit 2.1.358): `--tools ""` nimmt alle eingebauten Werkzeuge, `--strict-mcp-config` MCP-Server, `--setting-sources ""` Einstellungen und Hooks, `--disable-slash-commands` Skills und Befehle, `--no-session-persistence` das Speichern. `--safe-mode`, `--restricted`, `--permission-mode dontAsk` und Umgebungsvariablen (`CLAUDE_CODE_DISABLE_ATTACHMENTS` gegen `@datei` und weitere) liegen als zweite Schicht darunter. Das Programm meldet beim Start, was geladen ist. Sind dort Werkzeuge oder MCP-Server, bricht Pellucid ab. `--bare` ginge weiter, kennt aber die Abo-Anmeldung nicht. Vom Betreiber verwaltete Richtlinien (Firmenrechner) gelten weiter.

Unsere Werkzeuge laufen über ein Textprotokoll (`protocol.rs`): Abschnitte und Aufrufe tragen einen zufälligen Schlüssel je Anfrage, den eine Webseite nicht kennt.

**Codex** (geprüft mit 0.180.0): flüchtiger Faden mit `isolatedDynamicTools`, ohne Umgebung für Befehle, Sandbox `read-only`, Rückfragen `never`, alle Funktionen mit eigenen Werkzeugen per `-c` aus. Gesprächstext geht erst hinaus, wenn Codex die Abschottung bestätigt hat. Meldet Codex etwas anderes als Text, Nachdenken und unsere Werkzeuge, bricht Pellucid ab. Unsere Werkzeuge gibt Codex dem Modell direkt weiter, die Aufrufe werden nur gelesen.
