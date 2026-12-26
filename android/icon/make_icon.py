#!/usr/bin/env python3
"""Icona adattiva di Glance da icon/sorgente.jpg (occhio nella ragnatela).

Uso: python3 -I icon/make_icon.py   (dalla cartella android/)
Scrive in app/src/main/res/mipmap-*/:
  ic_launcher_foreground.png  il disegno, ridimensionato per stare nella zona sicura (66 dp su 108)
  ic_launcher_monochrome.png  la sagoma bianca (icone a tema di Android 13+)
e il colore dello sfondo in values/ic_launcher_background.xml.
"""
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

QUI = Path(__file__).resolve().parent
RES = QUI.parent / "app/src/main/res"
BG = (5, 25, 58)                      # blu notte dello sfondo della sorgente
DENS = {"mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432}
LATO = 0.64                           # quota del riquadro occupata dal disegno (la maschera taglia i bordi)

src = Image.open(QUI / "sorgente.jpg").convert("RGB")
w, h = src.size

# Quanto ogni pixel si stacca dallo sfondo: alfa morbido, così gli angoli bianchi
# del riquadro arrotondato restano fuori dal ritaglio e i bordi non hanno aloni.
diff = ImageChops.difference(src, Image.new("RGB", src.size, BG)).split()
alfa = ImageChops.add(ImageChops.add(diff[0], diff[1]), diff[2])   # somma satura a 255
alfa = alfa.point(lambda v: min(255, max(0, (v - 18) * 4)))
# gli angoli bianchi fuori dal riquadro arrotondato non fanno parte del disegno
r = int(w * 0.2)
for cx, cy in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)]:
    m = Image.new("L", src.size, 0)
    d = ImageDraw.Draw(m)
    x0, y0 = (0 if cx == 0 else w - r), (0 if cy == 0 else h - r)
    d.rectangle([x0, y0, x0 + r, y0 + r], fill=255)
    d.ellipse([(0 if cx == 0 else w - 2 * r), (0 if cy == 0 else h - 2 * r),
               (2 * r if cx == 0 else w), (2 * r if cy == 0 else h)], fill=0)
    alfa.paste(0, mask=m)

disegno = src.copy()
disegno.putalpha(alfa)
box = alfa.point(lambda v: 255 if v > 40 else 0).getbbox()
disegno = disegno.crop(box)

# monocromatico: la luminosità sopra lo sfondo diventa opacità del bianco
lum = src.convert("L").crop(box)
fondo = sum(BG) // 3
mono_a = lum.point(lambda v: min(255, max(0, (v - fondo - 25) * 3)))
mono_a = Image.composite(mono_a, Image.new("L", mono_a.size, 0), alfa.crop(box))
mono = Image.new("RGBA", mono_a.size, (255, 255, 255, 0))
mono.putalpha(mono_a.filter(ImageFilter.GaussianBlur(1)))

def piazza(img, n):
    tela = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    k = n * LATO / max(img.size)
    im = img.resize((round(img.width * k), round(img.height * k)), Image.LANCZOS)
    tela.alpha_composite(im, ((n - im.width) // 2, (n - im.height) // 2))
    return tela

for nome, n in DENS.items():
    cart = RES / f"mipmap-{nome}"
    cart.mkdir(exist_ok=True)
    piazza(disegno, n).save(cart / "ic_launcher_foreground.png", optimize=True)
    piazza(mono, n).save(cart / "ic_launcher_monochrome.png", optimize=True)

(RES / "values/ic_launcher_background.xml").write_text(
    '<?xml version="1.0" encoding="utf-8"?>\n'
    '<!-- generato da icon/make_icon.py -->\n'
    f'<resources>\n    <color name="ic_launcher_background">#{BG[0]:02X}{BG[1]:02X}{BG[2]:02X}</color>\n</resources>\n')
print("ok", box)


# ---------------------------------------------------------------------------------------------
# Icone dei temi: il disegno ricolorato con la tavolozza di ogni tema di ui/theme/Themes.kt.
# Ogni tema ha un activity-alias nel manifest (blocco generato qui sotto); l'app abilita quello
# del tema attivo quando l'utente esce (AppIcon.kt). macrofalco-dark usa l'icona originale.
# Un solo primo piano per tema (432 px, webp in drawable-nodpi) e il monocromatico in comune:
# le sagome sono identiche e 5 densità × 40 temi peserebbero troppo.
import re

import numpy as np

ORIGINALE = "macrofalco-dark"
KT = QUI.parent / "app/src/main/java/it/glance/app/ui/theme/Themes.kt"
MANIFEST = QUI.parent / "app/src/main/AndroidManifest.xml"
INIZIO, FINE = "<!-- icone dei temi: generate da icon/make_icon.py -->", "<!-- fine icone dei temi -->"


def temi():
    testo = KT.read_text()
    for m in re.finditer(r'(?:dark|light)\(\s*"([^"]+)",\s*"[^"]+",.*?pal\(([^)]*)\)', testo, re.DOTALL):
        yield m.group(1), [int(x.strip()[2:], 16) for x in m.group(2).split(",")]


def chiave(tema_id):
    return tema_id.replace("-", "_")


def hx(v):
    return np.array([(v >> 16) & 255, (v >> 8) & 255, v & 255], np.float32) / 255


def ricolora(fg, pal):
    """Luminosità del disegno → sfondo, accento, testo del tema; iride all'accento; mosca e venature restano."""
    a = np.asarray(fg).astype(np.float32) / 255
    rgb, al = a[..., :3], a[..., 3]
    r, g, b = rgb[..., 0], rgb[..., 1], rgb[..., 2]
    lum = rgb @ np.array([.299, .587, .114], np.float32)
    sat = (rgb.max(2) - rgb.min(2)) / (rgb.max(2) + 1e-6)
    bg, testo, acc = hx(pal[0]), hx(pal[1]), hx(pal[3])
    t = np.clip((lum - 0.08) / 0.85, 0, 1)[..., None]
    out = np.where(t < 0.5, bg + (acc - bg) * np.clip(t * 2, 0, 1), acc + (testo - acc) * np.clip(t * 2 - 1, 0, 1))
    iride = (sat > 0.5) & (b > r + 0.2)
    out = np.where(iride[..., None], acc * (0.5 + 0.8 * lum[..., None]), out)
    propri = ((r > b + 0.15) | (g > b + 0.1)) & (sat > 0.35)
    out = np.where(propri[..., None], rgb, np.clip(out, 0, 1))
    return Image.fromarray((np.dstack([out, al]) * 255).astype(np.uint8), "RGBA")


base = piazza(disegno, DENS["xxxhdpi"])
nodpi = RES / "drawable-nodpi"
nodpi.mkdir(exist_ok=True)
for vecchio in nodpi.glob("ic_fg_*.webp"):
    vecchio.unlink()
for vecchio in (RES / "mipmap-anydpi-v26").glob("ic_launcher_*.xml"):
    vecchio.unlink()
colori, alias = [], []
for tema_id, pal in temi():
    k = chiave(tema_id)
    icona = "@mipmap/ic_launcher"
    if tema_id != ORIGINALE:
        ricolora(base, pal).save(nodpi / f"ic_fg_{k}.webp", "WEBP", quality=90, method=6)
        colori.append(f'    <color name="ic_bg_{k}">#{pal[0]:06X}</color>')
        (RES / f"mipmap-anydpi-v26/ic_launcher_{k}.xml").write_text(
            '<?xml version="1.0" encoding="utf-8"?>\n<!-- generato da icon/make_icon.py -->\n'
            '<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n'
            f'    <background android:drawable="@color/ic_bg_{k}" />\n'
            f'    <foreground android:drawable="@drawable/ic_fg_{k}" />\n'
            '    <monochrome android:drawable="@mipmap/ic_launcher_monochrome" />\n'
            '</adaptive-icon>\n')
        icona = f"@mipmap/ic_launcher_{k}"
    alias.append(
        f'        <activity-alias android:name=".Icona_{k}" android:targetActivity=".MainActivity"\n'
        f'            android:icon="{icona}" android:exported="true" android:enabled="{"true" if tema_id == ORIGINALE else "false"}">\n'
        '            <intent-filter><action android:name="android.intent.action.MAIN" />'
        '<category android:name="android.intent.category.LAUNCHER" /></intent-filter>\n'
        '        </activity-alias>')

(RES / "values/ic_launcher_temi.xml").write_text(
    '<?xml version="1.0" encoding="utf-8"?>\n<!-- generato da icon/make_icon.py -->\n<resources>\n'
    + "\n".join(colori) + "\n</resources>\n")
man = MANIFEST.read_text()
a, b = man.index(INIZIO) + len(INIZIO), man.index(FINE)
MANIFEST.write_text(man[:a] + "\n" + "\n".join(alias) + "\n        " + man[b:])
print("temi:", len(alias))
