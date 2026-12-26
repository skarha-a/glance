#!/usr/bin/env python3
"""Prepares the attention training sounds of `glance` in suoni/ next to the Glance vault (once; run it again to fill what is missing).

  suoni/<category>/*.ogg    one folder per category; add your own by hand if you like, long podcasts included
                            (ogg, mp3, flac, wav, m4a)
  suoni/<category>/<Type>/*.ogg   optional: types (breeds, species, pieces); the voice names the type.
                            `_ordine.txt`: most common first; `_english.tsv`: English names
  suoni/_voce/_<voice>/      the guide voices, in `it/` and `en/`: categories, types and phrases
  suoni/crediti.txt         author and licence of every sound

Sounds: FSD50K and LAION (Freesound clips), DogSpeak, iNaturalist (via GBIF) and other archives under Creative Commons
licences, non-commercial ones included; OnClassical and Musopen (archive.org); BBC Sound Effects (personal use). So do not
redistribute them. Speaking voices: LibriVox (public domain). Guide voice: Kokoro, on this computer.
It only downloads, it sends nothing. Needs ffmpeg and uv.
"""
import tomllib
import json, os, random, re, subprocess, sys, tempfile, threading, time, urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

FSD = "https://huggingface.co/datasets/Fhrozen/FSD50k/resolve/main/"
LAION = "https://huggingface.co/datasets/benjamin-paine/freesound-laion-640k/resolve/main/"
DOGS = "https://huggingface.co/datasets/ArlingtonCL2/DogSpeak_Dataset/resolve/main/dogspeak_released/"
BBC = "https://sound-effects-media.bbcrewind.co.uk/mp3/"
VOICES = ["heart", "bella"]  # voci di Kokoro (af_…), come SPEAKERS in crates/glance-att/src/audio.rs
JOBS = 4
KOKORO = ["uv", "run", "-q", "--no-project", "--python", "3.12", "--index", "https://download.pytorch.org/whl/cpu", "--index-strategy", "unsafe-best-match",
          "--with", "kokoro", "--with", "soundfile", "--with", "misaki[en]", "--with", "pip", "python"]
# Via il silenzio ai bordi; le pause interne al massimo 1 s, così il suono da seguire c'è sempre.
TRIM = "highpass=f=40,silenceremove=start_periods=1:start_threshold=-50dB:stop_periods=-1:stop_duration=1:stop_threshold=-50dB"

SPEECH = {  # cartella: capitoli letti sempre dalla stessa persona
    "voce-femminile": ("lanno3000_2306_librivox", ["lanno3000_%02d_mantegazza_64kb.mp3" % i for i in (1, 2, 3)], "L'anno 3000, legge Claudia Caldi"),
    "voce-maschile": ("mattia_pascal_1012_librivox", ["mattiapascal_%02d_pirandello_64kb.mp3" % i for i in (1, 2, 3)], "Il fu Mattia Pascal, legge Riccardo Fasol"),
}
NAMES = {  # con l'articolo: una parola corta da sola perde l'attacco ("cani" si sente "ani")
    "uccelli": "gli uccelli", "pioggia": "la pioggia", "cani": "i cani", "scrittura-a-mano": "la scrittura a mano",
    "campanelle-a-vento": "le campanelle a vento", "martello": "il martello", "tastiera": "la tastiera",
    "orologio": "l'orologio", "grilli": "i grilli", "cicale": "le cicale", "passi": "i passi", "pianoforte": "il pianoforte", "treno": "il treno",
    "gatti": "i gatti", "onde-del-mare": "le onde del mare", "fuoco": "il fuoco", "rane": "le rane", "chitarra": "la chitarra",
    "sega": "la sega", "campane": "le campane", "stoviglie": "le stoviglie", "voce-femminile": "la voce femminile",
    "voce-maschile": "la voce maschile",
    "Huberman": "hiùberman", "Chris Williamson": "cris uìlliamson",
}
PHRASES = {
    "_inizio": "Guarda un punto fermo davanti a te. Porta l'attenzione al suono che ti indico. Se arriva un pensiero, lascialo passare e torna al suono.",
    "_alternanza": "Ora passa da un suono all'altro più in fretta.",
    "_divisa": "Ora ascolta tutti i suoni insieme.",
    "_fine": "L'esercizio è finito.",
}

NAMES_EN = {  # come `category` in crates/glance-tui/src/nomi.rs
    "uccelli": "birds", "pioggia": "rain", "cani": "dogs", "scrittura-a-mano": "handwriting", "campanelle-a-vento": "wind chimes",
    "martello": "the hammer", "tastiera": "the keyboard", "orologio": "the clock", "grilli": "crickets", "cicale": "cicadas",
    "passi": "footsteps", "pianoforte": "the piano", "treno": "trains", "gatti": "cats", "onde-del-mare": "sea waves", "fuoco": "fire",
    "rane": "frogs", "chitarra": "the guitar", "sega": "the saw", "campane": "bells", "stoviglie": "dishes",
    "voce-femminile": "the female voice", "voce-maschile": "the male voice",
}
PHRASES_EN = {
    "_inizio": "Look at a fixed point in front of you. Bring your attention to the sound I name. If a thought comes, let it pass and go back to the sound.",
    "_alternanza": "Now switch between sounds more quickly.",
    "_divisa": "Now listen to all the sounds together.",
    "_fine": "The exercise is over.",
}
ANIMALS = {"cani", "gatti", "uccelli", "rane", "grilli", "cicale"}  # in inglese col «the»


def tr(it, en):
    system = next((v for k in ("LC_ALL", "LC_MESSAGES", "LANG") if (v := os.environ.get(k))), "")
    return it if system.startswith("it") else en


def sounds():
    """suoni/ accanto al vault configurato (Syncthing la porta sul telefono), se no in ~/.local/share."""
    home = Path.home()
    try:
        with open(Path(os.environ.get("XDG_CONFIG_HOME") or home / ".config") / "glance/tracker.toml", "rb") as f:
            vault = Path(tomllib.load(f)["root"])
        if vault.is_dir():
            return vault / "suoni"
    except (OSError, KeyError, tomllib.TOMLDecodeError):
        pass
    return Path(os.environ.get("XDG_DATA_HOME") or home / ".local/share") / "glance/suoni"


root = sounds()


slow = threading.Lock()


def get(url, dest):
    if "wikimedia.org" in url:  # vuole un file alla volta, con calma
        with slow:
            time.sleep(8)
            return fetch(url, dest)
    return fetch(url, dest)


def fetch(url, dest):
    for wait in (10, 60, 120, 0):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "suoni/1"}), timeout=60) as r, open(dest, "wb") as f:
                while b := r.read(1 << 16):
                    f.write(b)
            return dest
        except OSError as e:
            if not wait:
                raise
            if getattr(e, "code", 0) == 429:  # il server chiede di rallentare
                time.sleep(wait + random.random() * 5)


def ffmpeg(src, dest, *before, filters, q):
    subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", *before, "-i", src, "-vn", "-map_metadata", "-1", "-af", filters,
                    "-ac", "1", "-ar", "48000", "-c:a", "libvorbis", "-q:a", str(q), dest], check=True)


def seconds(p):
    o = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", p], capture_output=True, text=True).stdout
    return float(o) if re.fullmatch(r"[\d.]+\s*", o) else 0.0


def missing(name):
    d = root / name
    return not d.is_dir() or not any(d.iterdir())


def table():
    return json.loads((Path(__file__).parent / "suoni.json").read_text())


def kinds(tmp, credit):
    """Categorie divise in tipi (razze, specie, brani): suoni.json dice da dove viene ogni pezzo e quali secondi tenere."""
    todo = [(f"{c}/{k['name']}", n, x) for c, ks in table().items() for k in ks if missing(f"{c}/{k['name']}") for n, x in enumerate(k["clips"], 1)]

    # I pezzi dell'archivio LAION stanno dentro file Parquet: si leggono tutti insieme, con uv.
    packed = {x["src"].removeprefix("laion:") for _, _, x in todo if x["src"].startswith("laion:")}
    if packed:
        (tmp / "laion").mkdir()
        (tmp / "laion.json").write_text(json.dumps(sorted(packed)))
        subprocess.run(["uv", "run", "-q", "--no-project", "--python", "3.12", "--with", "pyarrow,fsspec,aiohttp,requests", "python", "-c", UNPACK, LAION, tmp / "laion.json", tmp / "laion"], check=True)

    def one(job):
        folder, n, x = job
        where, name = x["src"].split(":", 1)
        raw = tmp / re.sub(r"\W", "_", f"{folder}-{n}")
        try:
            if where == "laion":
                raw = tmp / "laion" / name.split("#")[-1]
            else:
                get({"fsd": f"{FSD}clips/{name}.wav", "dogspeak": f"{DOGS}{name}.wav", "bbc": f"{BBC}{name}.mp3"}.get(where, x["src"]), raw)
            out = tmp / f"{raw.name}-{n}.ogg"
            cut = ["-ss", str(x["start"]), "-t", str(x["len"])]
            # Le registrazioni deboli si alzano prima, se no sembrano silenzio.
            low = subprocess.run(["ffmpeg", "-nostdin", "-hide_banner", *cut, "-i", raw, "-vn", "-af", "highpass=f=120,volumedetect", "-f", "null", "-"], capture_output=True, text=True, errors="replace").stderr
            up = re.search(r"max_volume: (-[\d.]+) dB", low)
            clean = f"highpass=f=120,volume={-float(up[1]) - 1 if up else 0}dB,{TRIM}"
            if x.get("music"):  # i brani interi, coi pianissimo alzati: il suono da seguire deve sentirsi sempre
                clean = f"{TRIM},dynaudnorm=f=500:g=31:m=8"
            ffmpeg(raw, out, *cut, filters=clean, q=3 if x.get("music") else 5)
            if seconds(out) < 0.2:
                raise OSError(tr("vuoto", "empty"))
        except (OSError, subprocess.CalledProcessError) as e:
            print(f"  {tr('saltato', 'skipped')} {folder} {x['src']}: {e}", flush=True)
            return None
        (root / folder).mkdir(parents=True, exist_ok=True)
        (root / folder / f"{n}.ogg").write_bytes(out.read_bytes())
        out.unlink()
        if where != "laion":
            raw.unlink()
        return f"{folder}/{n}.ogg: {x['credit']}"

    with ThreadPoolExecutor(6) as ex:
        for i, line in enumerate(ex.map(one, todo), 1):
            if line:
                credit(line)
            if i % 100 == 0:
                print(tr(f"tipi: {i} suoni su {len(todo)}", f"types: {i} sounds of {len(todo)}"), flush=True)
    for c, ks in table().items():
        (root / c / "_ordine.txt").write_text("".join(k["name"] + "\n" for k in ks))
        (root / c / "_english.tsv").write_text("".join(f"{k['name']}\t{k['en']}\n" for k in ks if k.get("en")))
        print(f"{c}: {sum(not missing(f'{c}/{k['name']}') for k in ks)} {tr('tipi', 'types')}", flush=True)


def speech(tmp, credit):
    def one(job):
        name, item, f = job
        raw = get(f"https://archive.org/download/{item}/{f}", tmp / f)
        # Si salta l'annuncio di LibriVox all'inizio; le pause al massimo 0,7 s.
        (root / name).mkdir(parents=True, exist_ok=True)
        ffmpeg(raw, tmp / f"{f}.ogg", "-ss", "45", filters="highpass=f=70,silenceremove=stop_periods=-1:stop_duration=0.7:stop_threshold=-42dB", q=3)
        (root / name / f.replace("_64kb.mp3", ".ogg")).write_bytes((tmp / f"{f}.ogg").read_bytes())

    todo = {k: v for k, v in SPEECH.items() if missing(k)}
    with ThreadPoolExecutor(3) as ex:
        list(ex.map(one, [(k, item, f) for k, (item, fs, _) in todo.items() for f in fs]))
    for k, (item, _, what) in todo.items():
        credit(f"{k}: {what}, archive.org/details/{item}, pubblico dominio")
        print(f"{k}: {tr('fatto', 'done')}", flush=True)


UNPACK = """
import collections, fsspec, json, sys, time, pyarrow.parquet as pq
from concurrent.futures import ThreadPoolExecutor
groups = collections.defaultdict(list)
for x in json.load(open(sys.argv[2])):
    file, group, row, clip = x.split("#")
    groups[file, int(group)].append((int(row), clip))
def one(job):
    (file, group), rows = job
    for wait in (20, 60, 120, 240, 0):  # troppe richieste: si aspetta
        try:
            with fsspec.open(sys.argv[1] + file, "rb", block_size=1 << 22, cache_type="readahead").open() as f:
                t = pq.ParquetFile(f).read_row_group(group, columns=["audio", "freesound_id"])
            break
        except Exception:
            if not wait:
                raise
            time.sleep(wait)
    for row, clip in rows:
        x = t.slice(row, 1).to_pylist()[0]
        assert x["freesound_id"] == int(clip)
        open(sys.argv[3] + "/" + clip, "wb").write(x["audio"]["bytes"])
with ThreadPoolExecutor(6) as ex:
    list(ex.map(one, groups.items()))
"""

SAY = """
import json, sys, warnings
warnings.filterwarnings("ignore")
import numpy as np, soundfile as sf, torch
if not hasattr(torch.jit, "script"):  # tolto da PyTorch 2.16, una dipendenza di Kokoro lo usa ancora
    torch.jit.script = lambda f, *a, **k: f
from kokoro import KPipeline
pipe = {}
for path, lang, who, text in json.load(open(sys.argv[1])):
    code = {"it": "i", "en": "a"}[lang]
    p = pipe.get(code) or pipe.setdefault(code, KPipeline(lang_code=code, repo_id="hexgrad/Kokoro-82M"))
    # Respiro e meditazione: più lenta, con una pausa vera fra una frase e l'altra.
    calm = "/_calma/" in path
    out = []
    for part in text.replace("? ", "?|").replace(". ", ".|").split("|") if calm else [text]:
        out += [np.asarray(r.audio) for r in p(part, voice="af_" + who, speed=0.8 if calm else 0.9)] + [np.zeros(14400, np.float32)]
    sf.write(path, np.concatenate(out[:-1]), 24000, format="OGG", subtype="VORBIS")
"""


FEMALE = {"amazzone", "calliope", "coturnice", "gru", "pernice", "rondine"}  # le altre in -a
MALE = {"cacatua", "chihuahua"}
SPELL = {  # come farle dire a una voce italiana
    "Jack russell": "gek rassel", "Parson russell": "parson rassel", "Chihuahua": "ciuàua", "Yorkshire": "iorksciaer",
    "Golden retriever": "golden retrìver", "Beagle": "bìgol", "Shih tzu": "sci tzu", "Shiba inu": "sciba inu",
    "Siberian husky": "siberian aski", "Alaskan malamute": "alaskan màlamut", "Border collie": "border colli", "Collie": "colli",
    "West highland terrier": "uest ailand terrier", "Cairn terrier": "chern terrier", "Bloodhound": "blad aund",
    "Redbone coonhound": "redbon cun aund", "Rhodesian ridgeback": "rodesian rigbek", "Schnauzer": "snauzer",
    "Schnauzer nano": "snauzer nano", "Rottweiler": "ròttvailer", "Staffordshire bull terrier": "stafford bull terrier",
    "Papillon": "papiòn", "Cockapoo": "coccapù", "Pitbull": "pit bull", "Cavalier king": "cavalièr king", "Sealyham terrier": "siliam terrier",
}


def spoken(name):
    """Il nome con l'articolo: «Zigolo nero» → «Lo zigolo nero.»"""
    text = SPELL.get(name, name[0].lower() + name[1:])
    first = name.split()[0].split("'")[0].lower()
    female = first in FEMALE or first.endswith("a") and first not in MALE
    if first[0] in "aeiou":
        return f"L'{text}."
    if female:
        return f"La {text}."
    return ("Lo " if re.match(r"s[^aeiou]|z|gn|ps|y|x", first) else "Il ") + text + "."


def voice(tmp):
    """Voce guida, nelle due lingue, per le frasi e per ogni cartella (anche aggiunta a mano) che non ce l'ha."""
    kinds = {f"{c}/{k['name']}": k for c, ks in table().items() for k in ks}
    names = sorted(d.name for d in root.iterdir() if d.is_dir() and not d.name.startswith("_"))
    types = sorted(f"{d.parent.name}/{d.name}" for d in root.glob("*/*/") if not d.parent.name.startswith("_"))

    def italian(t):
        k = kinds.get(t, {})
        return k["say"] + "." if "say" in k else spoken(t.split("/")[1])

    def english(t):
        name = kinds.get(t, {}).get("en") or t.split("/")[1]
        return ("The " if t.split("/")[0] in ANIMALS else "") + name.split(" (")[0].replace("no. ", "number ").replace("op. ", "opus ") + "."

    text = {
        "it": {**{n: NAMES.get(n, n.replace("-", " ")).capitalize() + "." for n in names}, **{t: italian(t) for t in types}, **PHRASES},
        "en": {**{n: (NAMES_EN[n].capitalize() if n in NAMES_EN else n.replace("-", " ")) + "." for n in names}, **{t: english(t) for t in types}, **PHRASES_EN},
    }
    # Respiro e meditazione: le stesse frasi del programma (crates/glance-att/src/calma.rs).
    phrases = json.loads((Path(__file__).resolve().parent.parent / "crates/glance-att/src/frasi.json").read_text())
    for lang in text:
        text[lang] |= {f"_calma/{k}-{i}": t for k, v in phrases.items() for i, t in enumerate(v[lang], 1)}
    todo = []
    for who in VOICES:
        for lang, texts in text.items():
            todo += [(str(f), lang, who, t) for n, t in texts.items() if not (f := root / "_voce" / f"_{who}" / lang / f"{n}.ogg").exists()]
    if not todo:
        return
    print(tr(f"voce guida: {len(todo)} frasi", f"guide voice: {len(todo)} phrases"), flush=True)
    for f, *_ in todo:
        Path(f).parent.mkdir(parents=True, exist_ok=True)
    # In più processi: ognuno usa pochi core.
    parts = [todo[i::JOBS] for i in range(JOBS)]
    env = {**os.environ, "OMP_NUM_THREADS": "2", "HF_HUB_DISABLE_TELEMETRY": "1"}
    def run(i):
        (tmp / f"frasi{i}.json").write_text(json.dumps(parts[i]))
        subprocess.run([*KOKORO, "-c", SAY, tmp / f"frasi{i}.json"], check=True, env=env)
    subprocess.run([*KOKORO, "-c", "pass"], check=True, env=env)  # prepara l'ambiente una volta sola
    with ThreadPoolExecutor(JOBS) as ex:
        list(ex.map(run, [i for i in range(JOBS) if parts[i]]))


def main():
    root.mkdir(parents=True, exist_ok=True)
    lines = []
    with tempfile.TemporaryDirectory(prefix="glance-suoni-") as t:
        tmp = Path(t)
        try:
            with ThreadPoolExecutor(2) as ex:
                for f in [ex.submit(kinds, tmp, lines.append), ex.submit(speech, tmp, lines.append)]:
                    f.result()
        finally:
            with open(root / "crediti.txt", "a") as f:
                f.writelines(l + "\n" for l in lines)
        voice(tmp)
    print(tr(f"Pronti in {root}", f"Ready in {root}"))


if __name__ == "__main__":
    sys.exit(main())
