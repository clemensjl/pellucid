"""Zeichnet alle Logo-Dateien aus einer Geometrie. Aufruf: python assets/logo/bauen.py [Zwischenordner]
Braucht Pillow und Chrome (ohne sichtbares Fenster) für die PNG- und ICO-Dateien."""
import io, math, os, subprocess, sys, tempfile
from pathlib import Path
from PIL import Image

HIER = Path(__file__).resolve().parent
UI = HIER.parent.parent / "ui"
GLAS, KORALLE, LICHT = "#0B8781", "#FF6552", "#FFE98A"
TINTE, WEISS = "#1B2026", "#EEF1F4"


def n(v):
    return f"{v:.2f}".rstrip("0").rstrip(".")


def svg(w, h, inhalt, titel="Pellucid"):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {n(w)} {n(h)}" role="img"><title>{titel}</title>{inhalt}</svg>\n'


def stufen(r):
    """Breite jeder Pixelzeile einer halben Scheibe mit Radius r Pixel."""
    return [round(math.sqrt(r * r - (i - r + 0.5) ** 2)) for i in range(2 * r)]


def geometrie(x, y, u, scheibe, hoehe, rand, radius, ecke, zeilen):
    """Scheibe (Glas), Halbkreis darin (klar) und Pixelhälfte daneben. Maße in Einheiten der Zeichenfläche."""
    k, oben, r, e = x + scheibe, y + rand, radius, ecke
    glas = (f"M{n(x+e)} {n(y)}H{n(k-e)}A{n(e)} {n(e)} 0 0 1 {n(k)} {n(y+e)}V{n(y+hoehe-e)}A{n(e)} {n(e)} 0 0 1 {n(k-e)} {n(y+hoehe)}"
            f"H{n(x+e)}A{n(e)} {n(e)} 0 0 1 {n(x)} {n(y+hoehe-e)}V{n(y+e)}A{n(e)} {n(e)} 0 0 1 {n(x+e)} {n(y)}Z")
    klar = f"M{n(k)} {n(oben)}A{n(r)} {n(r)} 0 0 0 {n(k)} {n(oben+2*r)}"
    pixel, yy, alt = f"M{n(k)} {n(oben)}", oben, None
    for i, w in enumerate(zeilen):
        if w != alt:
            pixel += (f"V{n(yy)}" if i else "") + f"H{n(k+w*u)}"
        yy, alt = yy + u, w
    return glas, klar + "Z", pixel + f"V{n(yy)}H{n(k)}Z", f"v{n(-u/2)}h{n(u/2)}V{n(oben+u/2)}h{n(-u/2)}"


def farbig(g):
    # Das Licht reicht ein Stück unter die Pixelhälfte, damit an der Kante keine Naht entsteht.
    licht = g[1].replace("Z", g[3] + "Z")
    return f'<path fill="{GLAS}" d="{g[0]}"/><path fill="{LICHT}" d="{licht}"/><path fill="{KORALLE}" d="{g[2]}"/>'


def einfarbig(g, farbe):
    return f'<path fill="{farbe}" fill-rule="evenodd" d="{g[0]}{g[1]}{g[2]}"/>'


# Hauptzeichen: Raster 20, Scheibe 5 x 12, Sonne Radius 4, ringsum 1 Einheit Glas.
ZEICHEN = geometrie(38, 8, 20, 100, 240, 20, 80, 20, stufen(4))
# Kleinfassung auf dem 16er-Pixelraster: gröbere Stufen, kaum Ecken.
KLEIN = geometrie(1, 0, 2, 7, 16, 1, 6, 1, [1.5, 3, 3, 3, 3, 1.5])
# Eigene, auf ganze Pixel gesetzte Zeichnung je ICO-Größe.
ICO = {
    16: KLEIN,
    20: geometrie(2, 0, 2, 8, 20, 1, 7, 1, [1.5, 2.5, 3.5, 3.5, 3.5, 2.5, 1.5]),
    24: geometrie(3, 0, 2, 10, 24, 2, 8, 2, stufen(4)),
    32: geometrie(2, 0, 3, 15, 32, 2, 12, 2, stufen(4)),
    40: geometrie(3, 0, 3, 18, 40, 3, 15, 3, stufen(5)),
    48: geometrie(6, 0, 4, 20, 48, 4, 16, 4, stufen(4)),
    64: geometrie(9, 2, 5, 25, 60, 5, 20, 5, stufen(4)),
}


# --- Wortmarke: aus Kreis und Stamm gebaut -------------------------------------------------
R, S, SW = 54, 22, 19          # Radius der Rundung, Stamm, dünnere Waagrechte
GRUND, AUF, AB = 188, 160, 46  # Oberlängen und Grundlinie schließen mit der Scheibe der Sonne ab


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


def wortbild(zeichen, schrift, i_punkt):
    d, p, rechts = wort(262)
    return svg(rechts + 38, 256, zeichen + f'<path fill="{schrift}" d="{d}"/><path fill="{i_punkt}" d="{p}"/>')


# --- Entwürfe B und C ------------------------------------------------------------------------
def entwurf_b(f):
    kachel, himmel, boden = f
    # Fenster in P-Form, darin ein Pixel-Horizont auf dem 16er-Raster.
    p = "M80 48H136A48 48 0 0 1 136 144H120V208H80Z"
    b = "M80 128H96V112H112V96H136V80H152V64H172.66A48 48 0 0 1 136 144H120V208H80Z"
    k = "M72 16H184A56 56 0 0 1 240 72V184A56 56 0 0 1 184 240H72A56 56 0 0 1 16 184V72A56 56 0 0 1 72 16Z"
    if himmel is None:
        return svg(256, 256, f'<path fill="{kachel}" fill-rule="evenodd" d="{k}{p}"/><path fill="{kachel}" d="{b}" opacity=".45"/>')
    return svg(256, 256, f'<path fill="{kachel}" d="{k}"/><path fill="{himmel}" d="{p}"/><path fill="{boden}" d="{b}"/>')


def entwurf_c(f):
    rahmen, hinten = f
    def fluegel(s):
        X = lambda v: n(128 + s * v)
        a, i = (1, 0) if s > 0 else (0, 1)
        vorn = (f"M{X(-3)} 140V108A92 92 0 0 {a} {X(92)} 24H{X(120)}V48A92 92 0 0 {a} {X(28)} 140Z"
                f"M{X(20)} 120H{X(32)}A72 72 0 0 {i} {X(100)} 48V44H{X(92)}A72 72 0 0 {i} {X(20)} 112Z")
        hint = (f"M{X(-3)} 132H{X(38)}A54 54 0 0 {a} {X(92)} 186V228H{X(56)}A56 56 0 0 {a} {X(-3)} 172Z"
                f"M{X(20)} 152V172A36 36 0 0 {i} {X(56)} 208H{X(72)}V186A34 34 0 0 {i} {X(38)} 152Z")
        fuell = f"M{X(20)} 152V172A36 36 0 0 {i} {X(56)} 208H{X(72)}V186A34 34 0 0 {i} {X(38)} 152Z"
        return vorn, hint, fuell
    out = ""
    for s in (-1, 1):
        v, h, g = fluegel(s)
        if hinten:
            out += f'<path fill="{hinten}" d="{g}"/>'
        out += f'<path fill="{rahmen}" fill-rule="evenodd" d="{v}"/><path fill="{rahmen}" fill-rule="evenodd" d="{h}"/>'
    return svg(256, 256, out)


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

    farbe = svg(256, 256, farbig(ZEICHEN))
    schreib("zeichen-farbe.svg", farbe)
    schreib("zeichen-schwarz.svg", svg(256, 256, einfarbig(ZEICHEN, "#000")))
    schreib("zeichen-weiss.svg", svg(256, 256, einfarbig(ZEICHEN, "#fff")))
    schreib("klein-farbe.svg", svg(16, 16, farbig(KLEIN)))
    schreib("klein-schwarz.svg", svg(16, 16, einfarbig(KLEIN, "#000")))
    schreib("klein-weiss.svg", svg(16, 16, einfarbig(KLEIN, "#fff")))
    schreib("wortbild-hell.svg", wortbild(farbig(ZEICHEN), TINTE, KORALLE))
    schreib("wortbild-dunkel.svg", wortbild(farbig(ZEICHEN), WEISS, KORALLE))
    schreib("wortbild-schwarz.svg", wortbild(einfarbig(ZEICHEN, "#000"), "#000", "#000"))
    schreib("wortbild-weiss.svg", wortbild(einfarbig(ZEICHEN, "#fff"), "#fff", "#fff"))
    schreib("logo.svg", farbe, UI)
    e = HIER / "entwuerfe"
    e.mkdir(exist_ok=True)
    schreib("b-ausschnitt.svg", entwurf_b((GLAS, LICHT, KORALLE)), e)
    schreib("b-ausschnitt-schwarz.svg", entwurf_b(("#000", None, None)), e)
    schreib("c-glasfluegler.svg", entwurf_c((GLAS, LICHT)), e)
    schreib("c-glasfluegler-schwarz.svg", entwurf_c(("#000", None)), e)

    with tempfile.TemporaryDirectory(dir=sys.argv[1] if len(sys.argv) > 1 else None, ignore_cleanup_errors=True) as tmp:
        for g in (256, 512):
            png(farbe, g, tmp).save(HIER / f"pellucid-{g}.png", optimize=True)
        bilder = [png(svg(g, g, farbig(z)), g, tmp) for g, z in ICO.items()]
        ico(bilder + [Image.open(HIER / "pellucid-256.png")], HIER / "pellucid.ico")


if __name__ == "__main__":
    main()
