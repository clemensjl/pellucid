"""Run from any directory with Python 3.10+. Serve _tmp/site over HTTP."""
from pathlib import Path
from shutil import copyfile
from sys import argv

here = Path(__file__).resolve().parent
root = next(p for p in here.parents if (p / 'Cargo.toml').exists())
out = root / '_tmp/site'
out.mkdir(parents=True, exist_ok=True)
base = argv[1].rstrip('/') + '/' if len(argv) > 1 else './'
repo = 'https://github.com/clemensjl/pellucid'
docs = repo + '/blob/main'
for file in ['landscape.js', 'style.css']:
    copyfile(here / file, out / file)
for file in ['wortbild-hell.svg','wortbild-dunkel.svg','pellucid-256.png']:
    copyfile(root / 'assets/logo' / file, out / file)
for file in ['split-view','quick-search','pdf-viewer','task-manager','start-page']:
    copyfile(root / f'docs/bilder/{file}.webp', out / f'{file}.webp')


def render(de):
    def t(german, english):
        return german if de else english

    lang = t('de','en')
    page, other = t('de.html','index.html'), t('index.html','de.html')
    title = t('Pellucid – Open-Source-Browser für Windows', 'Pellucid – Open source browser for Windows')
    desc = t('Vergleiche Seiten nebeneinander und blockiere Werbung direkt im Browser. Pellucid für Windows funktioniert ohne Konto.',
             'Compare pages side by side and block ads right in your browser. Pellucid works on Windows without an account.')
    items = [
        ('split-view', t('Geteilte Ansicht','Split view'),
         t('Zieh einen Tab an den Fensterrand. So kannst du zwei Reiseziele vergleichen, ohne ständig den Tab zu wechseln.',
           'Drag a tab to the edge of the window to compare two destinations without switching back and forth.'),
         t('Zwei Wikipedia-Artikel über Geysire nebeneinander','Two Wikipedia articles about geysers side by side')),
        ('quick-search', t('Schnellsuche','Quick search'),
         t('Drück Strg + K und gib einen Teil des Seitentitels ein. Pellucid durchsucht offene Tabs, Lesezeichen und deinen Verlauf.',
           'Press Ctrl + K and type part of a title. Pellucid searches your open tabs, bookmarks and history.'),
         t('Suchtreffer für sourd in Tabs und Lesezeichen','Results for sourd in tabs and bookmarks')),
        ('pdf-viewer', t('PDF bearbeiten','PDF editor'),
         t('Markiere Text und schreibe Notizen direkt in eine PDF. Die Datei bleibt dabei auf deinem Rechner.',
           'Highlight a sentence and add a note directly to a PDF. The file stays on your computer.'),
         t('PDF mit gelb markierter Textstelle','PDF open with a highlighted sentence')),
        ('task-manager', t('Vorschau auf 0.1.1','Preview of 0.1.1'),
         t('Im kommenden Update zeigt Umschalt + Esc den Speicherbedarf der Seitenprozesse. Du kannst Hintergrundtabs schlafen legen oder einzelne Seiten wach halten.',
           'In the upcoming update, Shift + Esc shows memory use by page process. Put a background tab to sleep or keep a site awake.'),
         t('Task-Manager mit Speichernutzung und ruhendem Tab','Task manager showing memory use and a sleeping tab'))]
    tour = ''.join(f"""<details name="tour" {'open' if i == 0 else ''}>
      <summary>{label}</summary><p>{body}</p>
      <a class="shot" href="{key}.webp"><img width="1344" height="852" src="{key}.webp" alt="{alt}"></a>
    </details>""" for i,(key,label,body,alt) in enumerate(items))
    privacy = t('Datenschutz','Privacy')
    install = t('Installation','Install')
    features = t('Funktionen','Features')
    download = t('Für Windows laden','Download for Windows')
    html = f"""<!doctype html>
<html lang="{lang}">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>{title}</title>
<meta name="description" content="{desc}">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{desc}">
<meta property="og:image" content="{base}start-page.webp">
<meta property="og:type" content="website">
<link rel="alternate" hreflang="de" href="{base}de.html">
<link rel="alternate" hreflang="en" href="{base}index.html">
<link rel="icon" href="pellucid-256.png">
<link rel="stylesheet" href="style.css">
<script defer src="landscape.js"></script>
<body>
<a class="skip" href="#main">{t('Zum Inhalt','Skip to content')}</a>
<div class="hero">
<canvas aria-hidden="true"></canvas>
<header>
<picture><source media="(prefers-color-scheme:dark)" srcset="wortbild-dunkel.svg"><img src="wortbild-hell.svg" width="145" height="35" alt="Pellucid"></picture>
<nav><a href="#tour">{features}</a><a href="#install">{install}</a>
<a href="{repo}">GitHub ↗</a><a lang="{t('en','de')}" href="{other}">{t('English','Deutsch')}</a></nav>
</header>
<main id="main">
<div class="intro">
<h1>{t('Mehr Platz<br>fürs Web.', 'Make room<br>for the web.')}</h1>
<p>{t('Pellucid ist ein freier Browser für Windows. Zwei Seiten passen in ein Fenster und der Werbeblocker ist schon an.',
       'Pellucid is an open source browser for Windows. Put two pages in one window and block ads from the start.')}</p>
<a class="download" href="{repo}/releases/latest/download/pellucid.exe">
<svg aria-hidden="true" width="20" height="20" viewBox="0 0 20 20" fill="currentColor"><path d="M0 3 8 2v7H0zm10-1.3L20 0v9H10zM0 11h8v7l-8-1zm10 0h10v9l-10-1.7z"/></svg>{download}</a>
<div class="meta">Windows 10 / 11 · x64 · <a href="#install">{t('Vor dem Start','Before you install')}</a></div>
</div>
</main>
</div>
<section id="tour">
<h2>{t('Ein Blick in Pellucid', 'Inside Pellucid')}</h2>
<div class="tour">{tour}</div>
</section>
<section id="install">
<h2>{t('Bevor du loslegst', 'Before you install')}</h2>
<div class="guide">
<p>{t('Pellucid ist noch eine frühe Version. Nutze fürs Onlinebanking weiter deinen bisherigen Browser. Synchronisierung und Passwortmanager fehlen noch.',
'Pellucid is an early release. Keep using your usual browser for banking. Sync and a password manager are still missing.')}</p>
<p>{t('Der Download kommt von GitHub. Windows kann einen unbekannten Herausgeber melden. Prüfe die Datei vor dem Öffnen anhand der','The download comes from GitHub. Windows may show an unknown publisher warning. Before opening the file, check it against the')}
<a href="{repo}/releases/latest">{t('Prüfsumme im Release','checksum in the release notes')}</a>.</p>
<p>{t('Pellucid zeigt Webseiten mit Microsoft WebView2 an. Du brauchst kein Konto. KI bleibt aus, bis du sie aktivierst.',
'Pellucid uses Microsoft WebView2 to display websites. No account is required. AI stays off unless you enable it.')}</p>
<a href="{docs}/{t('README.de.md#installieren','README.md#install')}">{t('Zur Installationsanleitung','Read the installation guide')} ↗</a>
</div></section>
<footer><span>Pellucid · <a href="{docs}/LICENSE">{t('Lizenz','License')}</a></span>
<a href="{docs}/docs/privacy{t('.de','')}.md">{t('Browser-Datenschutz','Browser privacy')}</a>
<a href="{repo}/issues">{t('Fehler melden','Report a bug')}</a>
<a href="{docs}/CONTRIBUTING.md">{t('Mitmachen','Contribute')}</a></footer>
</body></html>"""
    (out / page).write_text(html, encoding='utf-8')


render(True)
render(False)
(out / '404.html').write_text(f'''<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1"><title>404 · Pellucid</title>
<link rel="stylesheet" href="{base}style.css"><section><h1>404</h1><p>Page not found.</p>
<a href="{base}index.html">Pellucid home</a> · <a lang="de" href="{base}de.html">Zur Startseite</a></section></html>''',encoding='utf-8')
if base != './':
    (out / 'robots.txt').write_text(f'User-agent: *\nAllow: /\nSitemap: {base}sitemap.xml\n')
    urls = ''.join(f'<url><loc>{base}{p}</loc></url>' for p in ['index.html','de.html'])
    (out / 'sitemap.xml').write_text(f'<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{urls}</urlset>')
