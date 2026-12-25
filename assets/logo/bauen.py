"""Zeichnet alle Logo-Dateien aus einer Geometrie. Aufruf: python assets/logo/bauen.py [Zwischenordner]
Braucht Pillow und Chrome (ohne sichtbares Fenster) für die PNG- und ICO-Dateien."""
import io, math, os, subprocess, sys, tempfile
from pathlib import Path
from PIL import Image

HIER = Path(__file__).resolve().parent
UI = HIER.parent.parent / "ui"
NACHT, KORALLE, BERNSTEIN = "#1C55A6", "#EE6547", "#F7A233"
SCHNEE, BERG, SEE = "#FFF3DC", "#24355F", "#2F86DC"
SAND = "#FBF3E2"
# Der Rand der Kachel: bis 64 px dunkler, damit sie auch auf Weiß und Hellgrau eine Kante hat.
RAND, RAND_KLEIN = "#CDBB98", "#9C8455"
TINTE, WEISS = "#1B2026", "#EEF1F4"


def n(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


def svg(w, h, inhalt, titel="Pellucid"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n(w)} {n(h)}" role="img"><title>{titel}</title>{inhalt}</svg>\n'


def pfad(farbe, d):
    return f'<path fill="{farbe}" d="{d}"/>'


def felder(*liste):
    """Rechtecke (x, y, Breite, Höhe) als ein Pfad."""
    return "".join(f"M{n(x)} {n(y)}h{n(w)}v{n(h)}h{n(-w)}z" for x, y, w, h in liste)


# Das Schablonen-P in vier Rastern, Schlüssel ist die Höhe in Pixeln des Motivs.
# form: Stab, Steg, gerader Anlauf und Radius der Rundung. Der See beginnt, wo die Rundung endet.
# himmel: Beginn von Koralle und Bernstein. grat: Oberkante des Bergs je Spalte. Dazu Wolken, Schnee, Lichter im Wasser.
MOTIV = {
    12: dict(form=(4, 1, .5, 4.5), himmel=(2, 5), wolken=[], grat=[9, 8, 8, 7, 6, 5, 4, 3, 4, 5],
             schnee="M7 3h1v1h1v1h-3v-1h1z", lichter=[(1, 10, 2, 1)]),
    16: dict(form=(5, 1, .5, 5.5), himmel=(2, 6), wolken=[(BERNSTEIN, [(0, 4, 2, 1)])], grat=[11, 10, 10, 9, 8, 7, 7, 6, 5, 4, 5, 6],
             schnee="M9 4h1v1h1v2h-1v-1h-1v1h-1v-2h1z", lichter=[(1, 12, 3, 1), (2, 14, 2, 1)]),
    18: dict(form=(6, 1, 0, 7), himmel=(3, 7), wolken=[(KORALLE, [(0, 2, 2, 2), (10, 2, 4, 2)]), (BERNSTEIN, [(0, 5, 3, 1), (4, 6, 2, 2)])],
             grat=[13, 12, 12, 11, 10, 9, 8, 7, 6, 5, 4, 5, 6, 8],
             schnee="M10 4h1v1h1v1h1v1h-1v1h-1v-1h-1v2h-1v-1h-1v-2h1v-1h1z", lichter=[(1, 15, 3, 1), (3, 17, 2, 1)]),
    29: dict(form=(10, 2, 0, 11.5), himmel=(5, 12),
             wolken=[(KORALLE, [(0, 4, 4, 2), (16, 4, 8, 2), (19, 3, 5, 2)]), (NACHT, [(5, 4, 4, 2)]),
                     (BERNSTEIN, [(0, 8, 5, 1), (1, 9, 6, 1), (12, 10, 3, 1), (6, 11, 4, 2), (21, 11, 3, 2)]), (KORALLE, [(0, 14, 4, 1)])],
             grat=[21, 20, 20, 19, 18, 18, 17, 16, 15, 14, 14, 13, 12, 11, 10, 9, 8, 7, 8, 9, 10, 12, 13, 14],
             schnee="M17 7h1v1h1v1h1v1h1v2h-1v1h-1v-1h-1v2h-1v1h-1v-2h-1v1h-1v-1h-1v-2h1v-1h1v-1h1v-1h1z",
             lichter=[(3, 24.5, 5, 1), (1, 26.5, 3, 1), (6, 26.5, 3, 1)]),
}
# Bei einem Bildpunkt je Rasterfeld müssen auch die Lichter auf ganzen Pixeln liegen.
MOTIV_40 = MOTIV[29] | dict(lichter=[(3, 24, 5, 1), (1, 26, 3, 1), (6, 26, 3, 1)])


def p_form(hoehe, m):
    stab, steg, anlauf, r = m["form"]
    return f"M0 0h{stab}v{hoehe}h{-stab}zM{stab + steg} 0h{n(anlauf)}a{n(r)} {n(r)} 0 0 1 0 {n(2 * r)}h{n(-anlauf)}z"


def lage(x, y, u, inhalt):
    return f'<g transform="translate({n(x)} {n(y)}) scale({n(u)})">{inhalt}</g>'


def motiv(hoehe, m):
    """Abendhimmel, Berg und See, gesehen durch das P."""
    b, (koralle, bernstein), see = len(m["grat"]), m["himmel"], n(2 * m["form"][3])
    berg = f"M0 {hoehe}" + "".join(f"V{t}h1" for t in m["grat"]) + f"V{hoehe}z"
    bild = (pfad(NACHT, f"M0 0h{b}v{hoehe}h{-b}z") + pfad(KORALLE, f"M0 {koralle}h{b}V{hoehe}h{-b}z") + pfad(BERNSTEIN, f"M0 {bernstein}h{b}V{hoehe}h{-b}z")
            + "".join(pfad(f, felder(*w)) for f, w in m["wolken"]) + pfad(BERG, berg) + pfad(SCHNEE, m["schnee"])
            + pfad(SEE, f"M0 {see}h{b}V{hoehe}h{-b}z") + pfad(BERNSTEIN, felder(*m["lichter"])))
    return f'<clipPath id="p"><path d="{p_form(hoehe, m)}"/></clipPath><g clip-path="url(#p)">{bild}</g>'


def einfarbig(hoehe, farbe, x, y, u):
    """Nur das P, ohne Kachel. Schnee und Lichter im Wasser werden echte Löcher."""
    m = MOTIV[hoehe]
    return lage(x, y, u, f'<path fill="{farbe}" fill-rule="evenodd" d="{p_form(hoehe, m)}{m["schnee"]}{felder(*m["lichter"])}"/>')


def kachel(g, ecke, rand, farbe):
    def flaeche(i):
        s, r = g - 2 * i, ecke - i
        k = s - 2 * r
        a = f"a{n(r)} {n(r)} 0 0 1 "
        return f"M{n(ecke)} {n(i)}h{n(k)}{a}{n(r)} {n(r)}v{n(k)}{a}{n(-r)} {n(r)}h{n(-k)}{a}{n(-r)} {n(-r)}v{n(-k)}{a}{n(r)} {n(-r)}z"
    return pfad(farbe, flaeche(0)) + pfad(SAND, flaeche(rand))


GROSS = lage(45, 26.5, 7, motiv(29, MOTIV[29]))
ZEICHEN = kachel(256, 56, 5, RAND) + GROSS
KLEIN = kachel(16, 3.5, 1, RAND_KLEIN) + lage(3, 2, 1, motiv(12, MOTIV[12]))
# Eigene Zeichnung je ICO-Größe. Bis 48 px liegt jedes Rasterfeld auf ganzen Pixeln, 64 ist das große Zeichen mit kräftigerem Rand.
ICO = {
    16: KLEIN,
    20: kachel(20, 4.5, 1, RAND_KLEIN) + lage(4, 2, 1, motiv(16, MOTIV[16])),
    24: kachel(24, 5, 1, RAND_KLEIN) + lage(5, 3, 1, motiv(18, MOTIV[18])),
    32: kachel(32, 7, 1, RAND_KLEIN) + lage(6, 4, 2, motiv(12, MOTIV[12])),
    40: kachel(40, 8.5, 1, RAND_KLEIN) + lage(8, 5, 1, motiv(29, MOTIV_40)),
    48: kachel(48, 10, 1, RAND_KLEIN) + lage(10, 6, 2, motiv(18, MOTIV[18])),
    64: kachel(64, 14, 1.25, RAND_KLEIN) + f'<g transform="scale(.25)">{GROSS}</g>',
}


# --- Wortmarke: aus Kreis und Stamm gebaut -------------------------------------------------
R, S, SW = 54, 22, 19          # Radius der Rundung, Stamm, dünnere Waagrechte
GRUND, AUF, AB = 188, 160, 46  # Schrift steht mittig neben dem Zeichen


def ring(cx, cy):
    ix, iy = R - S, R - SW
    return (f"M{n(cx-R)} {n(cy)}A{R} {R} 0 0 1 {n(cx+R)} {n(cy)}A{R} {R} 0 0 1 {n(cx-R)} {n(cy)}Z"
            f"M{n(cx-ix)} {n(cy)}A{ix} {iy} 0 0 0 {n(cx+ix)} {n(cy)}A{ix} {iy} 0 0 0 {n(cx-ix)} {n(cy)}Z")


def stamm(x, oben, unten):
    return f"M{n(x)} {n(oben)}H{n(x+S)}V{n(unten)}H{n(x)}Z"


def punkt(cx, cy, rx, ry, grad):
    a = math.radians(grad)
    return cx + rx * math.cos(a), cy + ry * math.sin(a)


def c_form(cx, cy, von, bis):
    """Offener Ring von Winkel `von` im Uhrzeigersinn bis `bis` (Grad, 0 = rechts, nach unten positiv)."""
    ix, iy = R - S, R - SW
    a, b = punkt(cx, cy, R, R, von), punkt(cx, cy, R, R, bis)
    c, d = punkt(cx, cy, ix, iy, bis), punkt(cx, cy, ix, iy, von)
    return f"M{n(a[0])} {n(a[1])}A{R} {R} 0 1 1 {n(b[0])} {n(b[1])}L{n(c[0])} {n(c[1])}A{ix} {iy} 0 1 0 {n(d[0])} {n(d[1])}Z"


def wort(x):
    """Gibt (Pfad der Buchstaben, Pfad des i-Punkts, rechte Kante) zurück."""
    cy, oben = GRUND - R + 1, GRUND - 2 * R + 2
    hoch = GRUND - AUF
    d = ""
    GERADE, RUND = 27, 14
    # p
    d += stamm(x, oben, GRUND + AB) + ring(x + R, cy); x += 2 * R + RUND
    # e: offener Ring und Querbalken
    cx = x + R
    d += c_form(cx, cy, 48, -0.01)
    d += f"M{n(cx-R+S/2)} {n(cy-SW/2)}H{n(cx+R-S/2)}V{n(cy)}H{n(cx+R)}V{n(cy+SW/2)}H{n(cx-R+S/2)}Z"
    x += 2 * R + RUND + 7
    # l l
    d += stamm(x, hoch, GRUND); x += S + GERADE
    d += stamm(x, hoch, GRUND); x += S + GERADE
    # u
    b = 45  # halbe Breite
    ib = b - S
    m = GRUND + 1 - b
    d += (f"M{n(x)} {n(oben)}H{n(x+S)}V{n(m)}A{ib} {n(b-SW)} 0 0 0 {n(x+2*b-S)} {n(m)}V{n(oben)}H{n(x+2*b)}V{n(m)}"
          f"A{b} {b} 0 0 1 {n(x)} {n(m)}Z")
    x += 2 * b + RUND + 7
    # c
    d += c_form(x + R, cy, 46, -46); x += 2 * R - 12 + RUND
    # i
    d += stamm(x, oben, GRUND)
    p = f"M{n(x)} {n(hoch)}H{n(x+S)}V{n(hoch+S)}H{n(x)}Z"
    x += S + RUND + 7
    # d
    d += ring(x + R, cy) + stamm(x + 2 * R - S, hoch, GRUND); x += 2 * R
    return d, p, x


def wortbild(zeichen, schrift, i_punkt, x=300):
    d, p, rechts = wort(x)
    return svg(rechts + 38, 256, zeichen + f'<path fill="{schrift}" d="{d}"/><path fill="{i_punkt}" d="{p}"/>')


# --- Ausgabe -----------------------------------------------------------------------------------
def chrome():
    for p in (os.environ.get("CHROME", ""), r"C:\Program Files\Google\Chrome\Application\chrome.exe",
              r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"):
        if p and Path(p).exists():
            return p
    sys.exit("Chrome oder Edge nicht gefunden, Pfad in CHROME angeben")


def png(inhalt, groesse, tmp):
    """Rendert ein quadratisches SVG in exakt `groesse` Pixeln mit durchsichtigem Grund."""
    seite, bild = Path(tmp) / "s.html", Path(tmp) / "s.png"
    seite.write_text(f'<!doctype html><body style="margin:0;overflow:hidden">{inhalt.replace("<svg ", f"<svg style=display:block width={groesse} height={groesse} ", 1)}', encoding="utf-8")
    bild.unlink(missing_ok=True)
    subprocess.run([chrome(), "--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1",
                    f"--user-data-dir={Path(tmp) / 'chrome'}", "--default-background-color=00000000", "--window-size=600,600",
                    f"--screenshot={bild}", seite.as_uri()], check=True, capture_output=True, timeout=60)
    return Image.open(io.BytesIO(bild.read_bytes())).convert("RGBA").crop((0, 0, groesse, groesse))


def ico(bilder, ziel):
    """ICO mit unveränderten PNG-Bildern; Pillow würde sonst selbst verkleinern."""
    daten = []
    for b in bilder:
        s = io.BytesIO(); b.save(s, "PNG", optimize=True); daten.append(s.getvalue())
    kopf, ab = b"\0\0\1\0" + len(bilder).to_bytes(2, "little"), 6 + 16 * len(bilder)
    for b, d in zip(bilder, daten):
        g = b.width % 256
        kopf += bytes([g, g, 0, 0, 1, 0, 32, 0]) + len(d).to_bytes(4, "little") + ab.to_bytes(4, "little")
        ab += len(d)
    ziel.write_bytes(kopf + b"".join(daten))


def main():
    def schreib(name, text, ordner=HIER):
        (ordner / name).write_text(text, encoding="utf-8", newline="\n")

    farbe = svg(256, 256, ZEICHEN)
    schreib("zeichen-farbe.svg", farbe)
    schreib("klein-farbe.svg", svg(16, 16, KLEIN))
    schreib("wortbild-hell.svg", wortbild(ZEICHEN, TINTE, KORALLE))
    schreib("wortbild-dunkel.svg", wortbild(ZEICHEN, WEISS, KORALLE))
    for name, f in (("schwarz", "#000"), ("weiss", "#fff")):
        gross = einfarbig(29, f, 34, 12, 8)
        schreib(f"zeichen-{name}.svg", svg(256, 256, gross))
        schreib(f"klein-{name}.svg", svg(16, 16, einfarbig(12, f, 3, 2, 1)))
        schreib(f"wortbild-{name}.svg", wortbild(gross, f, f, 262))
    schreib("logo.svg", farbe, UI)

    with tempfile.TemporaryDirectory(dir=sys.argv[1] if len(sys.argv) > 1 else None, ignore_cleanup_errors=True) as tmp:
        for g in (256, 512):
            png(farbe, g, tmp).save(HIER / f"pellucid-{g}.png", optimize=True)
        bilder = [png(svg(g, g, z), g, tmp) for g, z in ICO.items()]
        ico(bilder + [Image.open(HIER / "pellucid-256.png")], HIER / "pellucid.ico")


if __name__ == "__main__":
    main()
