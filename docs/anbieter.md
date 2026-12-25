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
| `codex` | Responses API über das ChatGPT-Abo | „Sign in with ChatGPT“ in Pellucid (`providers::sign_in`) |

- Schlüssel liegen nur in den Windows-Anmeldeinformationen unter `Pellucid/<kennung>`. Fehlermeldungen enthalten nie einen Schlüssel.
- Der Schlüssel für `compatible` gilt nur für seine Adresse. Unverschlüsselt (http) geht er nur an diesen PC, sonst erst nach einer Warnung und einem eigenen Klick. Ein früher gespeicherter Schlüssel für eine http-Adresse muss deshalb einmal neu eingegeben werden.
- `max_tokens` hat eine Untergrenze (Anthropic 8192, OpenAI 16384, sonst 4096), weil Nachdenken mitzählt. Claude Code und das ChatGPT-Abo kennen keine solche Grenze, dort wird der Wert ignoriert.
- Denkblöcke früherer Runden schickt Pellucid nicht zurück, der Vertrag hat keinen Platz dafür. Erlaubt ist das, das Modell denkt nach einem Werkzeugergebnis aber neu nach.
- Ollama über `compatible` geht, dort schneidet Ollama aber je nach Grafikkarte ab 4096 Token ab. `ollama` setzt den Kontext selbst passend.

## Claude Code: Rechtslage
Gelesen am 25.12.2026: [Legal and compliance](https://code.claude.com/docs/en/legal-and-compliance), [Support-Artikel 15036540](https://support.claude.com/en/articles/15036540) (Stand 30.10.2026), [Consumer Terms](https://www.anthropic.com/legal/consumer-terms). Keine Rechtsberatung.

- **Erlaubt:** Die Bedingungen hindern Nutzer ausdrücklich nicht daran, sich am unveränderten Programm Claude Code mit ihrem eigenen Abo anzumelden. `claude -p` und die Nutzung durch fremde Programme zählen laut Support-Artikel weiter zum Kontingent des Abos, eine angekündigte Änderung ist ausgesetzt. Den Namen im Klartext zu nennen ist erlaubt, Logo und Name als Teil des eigenen Produkts sind es nicht.
- **Verboten:** eine Claude-Anmeldung im eigenen Programm anbieten, Anfragen im Namen von Nutzern über deren Abo leiten, das Programm verändern oder seine Anmeldewege einschränken, Zugangsdaten oder Tokens sammeln, speichern oder vermitteln. Wer Claude Code in seinem Produkt mitliefert, braucht die Commercial Terms.
- **Was Pellucid tut:** Es startet das Programm, das der Nutzer selbst installiert und angemeldet hat, nur auf dessen Klick und nur auf dessen Rechner. Es liefert nichts mit, liest keine Anmeldedaten und bietet keine Anmeldung an.
- **Unklar:** ob schon das ein Weiterleiten „im Namen seiner Nutzer“ ist. Anthropic verweist Entwickler auf API-Schlüssel, geht bei Abos von gewöhnlicher Einzelnutzung aus, erlaubt automatisierten Zugriff nur mit Schlüssel oder ausdrücklicher Freigabe und darf ohne Vorwarnung eingreifen.

**Empfehlung für das öffentliche, kostenlose Projekt:** vertretbar, solange der Weg freiwillig ist, nie voreingestellt, und der API-Schlüssel daneben als der eindeutig vorgesehene Weg steht. So ist es gebaut: Findet Pellucid ein angemeldetes Claude Code, bietet es das an, übernimmt es aber erst nach einem Klick, und der Hinweis auf Bedingungen und API-Schlüssel steht direkt darunter. Vor Werbung mit diesem Weg eine schriftliche Auskunft von Anthropic holen. Wird Pellucid kommerziell, gehostet oder liefert es das Programm mit, muss der Weg weg oder neu geprüft werden.

Ist `ANTHROPIC_API_KEY` in der Umgebung gesetzt, rechnet `claude -p` immer darüber ab und nicht über das Abo. Pellucid ändert daran nichts.

## ChatGPT und Codex: Rechtslage
Gelesen am 25.12.2026: [Codex app-server](https://learn.chatgpt.com/docs/app-server), [Token sharing for open source](https://developers.openai.com/siwc/token-sharing-open-source), [Anmeldung](https://developers.openai.com/siwc/sign-in), [Vorgaben für die Oberfläche](https://developers.openai.com/siwc/ui-ux-guidelines).

- **Für neue Programme gibt es nur „Sign in with ChatGPT“.** Die Anmeldung über `codex app-server` dürfen nur Programme weiter nutzen, die schon darauf gebaut sind, für kommerzielle oder gehostete Dienste war sie nie erlaubt. Pellucid hatte diesen Weg als Übergang und hat ihn vor der Veröffentlichung entfernt. Ein installiertes Codex dient nur noch als Hinweis, dass es ein ChatGPT-Abo gibt (`codex login status`), benutzt wird es nicht.
- **Gedeckt** sind quelloffene und lokal laufende Programme. Ein bezahltes oder gehostetes Pellucid müsste sich bei OpenAI erst um Zugang bewerben.
- **Keine Registrierung nötig,** kein Partnerschlüssel, kein Geheimnis. Die erste Anmeldung läuft unter der festen Kennung `dynamic_agent_client` mit `agent_name_hint=Pellucid`, OpenAI vergibt dabei eine eigene Kennung je Rechner, die ab dann gilt. So macht es `chatgpt.rs`.
- **Wer die Nutzung des Abos ablehnt,** ist nicht angemeldet und erfährt, dass er sie erlauben oder einen API-Schlüssel nehmen kann. Der nächste Versuch fragt mit `prompt=consent` neu.

**Anmeldung:** `providers::sign_in("codex", open, cancel)` öffnet über `open` die Seite von OpenAI in einem Tab und wartet bis zu zehn Minuten auf die Rückkehr an eine Adresse auf `127.0.0.1` (PKCE, `state`, `nonce`, geprüfter Ausweis). `providers::sign_out("codex")` widerruft sie. Tokens und die Kennung dieses Rechners liegen in den Windows-Anmeldeinformationen unter `Pellucid/chatgpt`. Mit echtem Konto ist das noch nicht geprüft. Ausprobieren ohne Konto: Debug-Bau mit `--set PELLUCID_TEST_AUTH=http://127.0.0.1:<port>`, dann liegt alles getrennt unter `Pellucid/chatgpt-probe`.

**Vorgaben für die Oberfläche,** alle umgesetzt: Knopf „Continue with ChatGPT“ mit dem Logo in Schwarz oder Weiß (`ui/pages/chatgpt.svg`, unverändert von OpenAI), nach der ersten Anmeldung einmal ein Hinweis, dass Anfragen das Abo nutzen, am Eingabefeld „Using ChatGPT plan“ mit „Manage usage“ auf https://chatgpt.com/settings/usage, bei erreichter Grenze derselbe Link als erster Knopf.

## Warum Claude Code auf dem Rechner nichts tun kann
In den Anfragen steht Text fremder Webseiten. Deshalb gilt: leerer eigener Ordner, der danach gelöscht wird, kein Fenster, Text nur über die Standardeingabe, Abbruch beendet auch alle Unterprozesse (Job-Objekt), Umgebungsvariablen einer umgebenden Sitzung werden entfernt.

Geprüft mit 2.1.358: `--tools ""` nimmt alle eingebauten Werkzeuge, `--strict-mcp-config` MCP-Server, `--setting-sources ""` Einstellungen und Hooks, `--disable-slash-commands` Skills und Befehle, `--no-session-persistence` das Speichern. `--safe-mode`, `--restricted`, `--permission-mode dontAsk` und Umgebungsvariablen (`CLAUDE_CODE_DISABLE_ATTACHMENTS` gegen `@datei` und weitere) liegen als zweite Schicht darunter. Das Programm meldet beim Start, was geladen ist. Sind dort Werkzeuge oder MCP-Server, bricht Pellucid ab. `--bare` ginge weiter, kennt aber die Abo-Anmeldung nicht. Vom Betreiber verwaltete Richtlinien (Firmenrechner) gelten weiter.

Unsere Werkzeuge laufen über ein Textprotokoll (`protocol.rs`): Abschnitte und Aufrufe tragen einen zufälligen Schlüssel je Anfrage, den eine Webseite nicht kennt.
