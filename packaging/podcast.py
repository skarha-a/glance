#!/usr/bin/env python3
"""glance-podcast: podcast clips for the attention training, one folder per podcaster.

  glance-podcast                          menu
  glance-podcast status                   what is there
  glance-podcast more NAME [N]            download the N most recent ones never downloaded before (10)
  glance-podcast renew NAME [N]           download the N most recent ones and delete the old ones
  glance-podcast delete NAME [1 3 5-8 | all]
  glance-podcast add NAME ADDRESS [MINUTES]   another podcaster: an RSS feed or a YouTube channel
  glance-podcast links NAME [N]           print the YouTube links of the N most recent clips (for JDownloader)

Episodes come from the official RSS feed; of the ones longer than MINUTES (30) a random piece that long is kept.
With "youtube" at the end, more and renew take the clips of the YouTube channel instead, skipping videos longer than
MINUTES; YouTube often refuses connections through a VPN. Files downloaded in another way (ogg, mp3, flac, wav, m4a) can
simply be put in the podcaster's folder.

NAME can be shortened ("hub", "chris"). Clips are in glance/suoni/<Podcaster>/, sources in
~/.config/glance/podcast.json. Only files downloaded by this command (`_elenco.tsv`) are ever deleted; `_visti.txt` also
remembers deleted clips, so "more" does not take them again. Needs ffmpeg, uv for the guide voice, yt-dlp for YouTube.
"""
import hashlib, importlib.util, json, os, random, re, subprocess, sys, tempfile, tomllib, urllib.request
import xml.etree.ElementTree as ET
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HOME = Path.home()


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


ROOT = sounds()
CONF = Path(os.environ.get("XDG_CONFIG_HOME") or HOME / ".config") / "glance/podcast.json"
START = {
    "Huberman": {"canale": "https://www.youtube.com/@HubermanLabClips/videos", "feed": "https://feeds.megaphone.fm/hubermanlab", "minuti": 30},
    "Chris Williamson": {"canale": "https://www.youtube.com/@ChrisWillx/videos", "feed": "https://feeds.megaphone.fm/modernwisdom", "minuti": 30},
}


HELP_IT = """glance-podcast: le clip dei podcast per l'attention training, una cartella per podcaster.

  glance-podcast                          menu
  glance-podcast status                   cosa c'è
  glance-podcast more NOME [N]            scarica le N più recenti mai scaricate (10)
  glance-podcast renew NOME [N]           scarica le N più recenti e cancella quelle vecchie
  glance-podcast delete NOME [1 3 5-8 | all]
  glance-podcast add NOME INDIRIZZO [MINUTI]   un altro podcaster: feed RSS o canale YouTube
  glance-podcast links NOME [N]           stampa i link YouTube delle N clip più recenti (per JDownloader)

Gli episodi vengono dal feed RSS ufficiale; di quelli più lunghi di MINUTI (30) si tiene un pezzo a caso di quella durata.
Con «youtube» in fondo, more e renew prendono invece le clip del canale YouTube, saltando i video più lunghi di MINUTI;
YouTube spesso rifiuta le connessioni con la VPN. I file scaricati in altro modo (ogg, mp3, flac, wav, m4a) basta metterli
nella cartella del podcaster.

NOME può essere abbreviato («hub», «chris»). Le clip stanno in glance/suoni/<Podcaster>/, le fonti in
~/.config/glance/podcast.json. Si cancellano solo i file scaricati da questo comando.
"""


def language():
    """La lingua scelta in Glance (F2), se no quella del sistema."""
    try:
        chosen = tomllib.loads(CONF.with_name("dashboard.toml").read_text()).get("language")
    except (OSError, ValueError):
        chosen = ""
    system = next((v for k in ("LC_ALL", "LC_MESSAGES", "LANG") if (v := os.environ.get(k))), "")
    return chosen or ("it" if system.startswith("it") else "en")


def tr(it, en):
    return it if language() == "it" else en


def channels():
    return json.loads(CONF.read_text()) if CONF.exists() else START


def find(name):
    found = [n for n in channels() if n.lower() == name.lower()] or [n for n in channels() if name.lower() in n.lower()]
    if len(found) != 1:
        sys.exit(tr("Quale? Ci sono: ", "Which one? There are: ") + ", ".join(channels()))
    return found[0]


def clips(name):
    """Le clip presenti: (id, titolo, secondi, file)."""
    f = ROOT / name / "_elenco.tsv"
    rows = [r.split("\t") for r in f.read_text().splitlines()] if f.exists() else []
    return [(i, t, float(s), p) for i, t, s in rows if (p := ROOT / name / f"{i}.ogg").exists()]


def save(name, rows):
    (ROOT / name / "_elenco.tsv").write_text("".join(f"{i}\t{t}\t{s:.0f}\n" for i, t, s, _ in rows))


def seen(name):
    f = ROOT / name / "_visti.txt"
    return set(f.read_text().split()) if f.exists() else set()


def newest(name, count, skip):
    """Le `count` clip più recenti del canale, senza quelle troppo lunghe e senza `skip`."""
    c = channels()[name]
    if "canale" not in c:
        sys.exit(tr(f"{name} non ha un canale YouTube.", f"{name} has no YouTube channel."))
    for end in (count * 3 + 20, 300, 1500, None):
        cmd = ["yt-dlp", "--flat-playlist", "--ignore-config", "--print", "%(id)s\t%(duration)s\t%(live_status)s\t%(title)s"]
        out = subprocess.run([*cmd, *(["--playlist-end", str(end)] if end else []), "--", c["canale"]], capture_output=True, text=True)
        rows = [r.split("\t", 3) for r in out.stdout.splitlines()]
        if not rows:
            sys.exit(tr("Il canale non risponde: ", "The channel does not answer: ") + out.stderr.strip()[-300:])
        good = [(i, " ".join(t.split())) for i, d, live, t in rows if re.fullmatch(r"[\d.]+", d) and 30 <= float(d) <= c["minuti"] * 60 and live not in ("is_live", "is_upcoming") and i not in skip]
        if len(good) >= count or not end or len(rows) < end:
            break
    return good[:count]


def episodes(name, count, skip):
    """Gli episodi più recenti del feed: (id, titolo, indirizzo, secondi)."""
    url = channels()[name].get("feed") or sys.exit(tr(f"{name} non ha un feed: aggiungi «youtube» in fondo.", f"{name} has no feed: add \"youtube\" at the end."))
    try:
        with urllib.request.urlopen(urllib.request.Request(url, headers={"User-Agent": "podcast/1"}), timeout=60) as r:
            items = ET.fromstring(r.read()).iter("item")
    except (OSError, ET.ParseError) as e:
        sys.exit(tr("Il feed non risponde: ", "The feed does not answer: ") + str(e))
    out = []
    for x in items:
        media, length = x.find("enclosure"), x.findtext("{http://www.itunes.com/dtds/podcast-1.0.dtd}duration") or ""
        if media is None or not re.fullmatch(r"\d+(:\d+){0,2}", length) or not media.get("url", "").startswith("https://"):
            continue
        i = hashlib.sha1((x.findtext("guid") or media.get("url")).encode()).hexdigest()[:11]
        if i not in skip:
            out.append((i, " ".join((x.findtext("title") or "?").split()), media.get("url"), sum(int(n) * 60**k for k, n in enumerate(reversed(length.split(":"))))))
    return out[:count]


def download(name, count, fresh=False, youtube=False):
    folder = ROOT / name
    folder.mkdir(parents=True, exist_ok=True)
    have = clips(name)
    skip = set() if fresh else seen(name) | {c[0] for c in have}
    todo = [(i, t, "", 0) for i, t in newest(name, count, skip)] if youtube else episodes(name, count, skip)
    if not todo:
        print(f"{name}: " + tr("niente di nuovo.", "nothing new."))
        return

    limit = channels()[name]["minuti"] * 60
    refused = []

    def one(job):
        i, title, url, length = job
        if refused:
            return i, title, 0, tr("saltata", "skipped")
        with tempfile.TemporaryDirectory(prefix="glance-podcast-") as t:
            if url:  # ffmpeg legge dal feed solo il pezzo che serve
                start = random.uniform(0.1, 0.9) * (length - limit) if length > limit else 0
                return convert(i, title, t, "-user_agent", "podcast/1", "-ss", f"{start:.0f}", "-t", str(limit), "-i", url)
            r = subprocess.run(["yt-dlp", "--ignore-config", "--no-playlist", "-q", "--no-warnings", "-f", "ba/b", "-o", f"{t}/a.%(ext)s", "--", i], capture_output=True, text=True)
            raw = next(Path(t).glob("a.*"), None)
            if "not a bot" in r.stderr:
                refused.append(i)
            if r.returncode or not raw:
                return i, title, 0, r.stderr.strip()[:200]
            return convert(i, title, t, "-i", raw)

    def convert(i, title, t, *source):
        # Le pause al massimo 0,7 s: il suono da seguire c'è sempre.
        r = subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", *source, "-vn", "-map_metadata", "-1", "-af", "highpass=f=70,silenceremove=stop_periods=-1:stop_duration=0.7:stop_threshold=-42dB", "-ac", "1", "-ar", "48000", "-c:a", "libvorbis", "-q:a", "3", f"{t}/b.ogg"], capture_output=True, text=True)
        if r.returncode:
            return i, title, 0, r.stderr.strip()[-200:]
        d = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", f"{t}/b.ogg"], capture_output=True, text=True).stdout
        tmp = folder / f"_{i}.tmp"
        tmp.write_bytes(Path(t, "b.ogg").read_bytes())
        tmp.rename(folder / f"{i}.ogg")
        return i, title, float(d), ""

    new = []
    with ThreadPoolExecutor(2) as ex:
        for i, title, d, err in ex.map(one, todo):
            print(f"  {'✕' if err else '✓'} {title}" + (f"\n    {err}" if err else f"  ({d / 60:.0f} min)"), flush=True)
            if not err:
                new.append((i, title, d, folder / f"{i}.ogg"))
    if refused:
        print(tr("YouTube rifiuta questa connessione (di solito per la VPN). Senza «youtube» in fondo si usa il feed ufficiale.",
                 "YouTube refuses this connection (usually because of the VPN). Without \"youtube\" at the end the official feed is used."))
    if not new:
        return
    if fresh:  # le vecchie si tolgono solo se le nuove sono arrivate
        ids = {c[0] for c in new}
        for c in have:
            if c[0] not in ids:
                c[3].unlink()
        have = []
    save(name, new + [c for c in have if c[0] not in {n[0] for n in new}])
    (folder / "_visti.txt").write_text("\n".join(sorted(seen(name) | {c[0] for c in new})) + "\n")
    voice()
    print(f"{name}: " + tr(f"{len(new)} clip scaricate, {len(clips(name))} in tutto.", f"{len(new)} clips downloaded, {len(clips(name))} in total."))


def voice():
    """La voce guida dice il nome del podcaster (Piper, sul PC)."""
    spec = importlib.util.spec_from_file_location("suoni", Path(__file__).resolve().parent / "suoni.py")
    sys.dont_write_bytecode = True
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    with tempfile.TemporaryDirectory(prefix="glance-suoni-") as t:
        m.voice(Path(t))


def delete(name, which):
    have = clips(name)
    if which in (["all"], ["tutte"]):
        pick = set(range(1, len(have) + 1))
    else:
        pick = set()
        for w in which:
            if not (m := re.fullmatch(r"(\d+)(?:-(\d+))?", w)):
                sys.exit(tr(f"Non capisco «{w}»: numeri (1 3 5-8) o «all».", f"\"{w}\" is not valid: numbers (1 3 5-8) or \"all\"."))
            pick |= set(range(int(m[1]), int(m[2] or m[1]) + 1))
    gone = [c for n, c in enumerate(have, 1) if n in pick]
    for c in gone:
        c[3].unlink()
    if have:
        save(name, [c for c in have if c not in gone])
    print(f"{name}: " + tr(f"{len(gone)} clip cancellate, ne restano {len(have) - len(gone)}.", f"{len(gone)} clips deleted, {len(have) - len(gone)} left."))


def show(name, titles=True):
    have = clips(name)
    print(f"\n{name}: {len(have)} {tr('clip', 'clips')}, {sum(c[2] for c in have) / 60:.0f} min, {sum(c[3].stat().st_size for c in have) / 1e6:.0f} MB")
    if titles:
        for n, c in enumerate(have, 1):
            print(f"  {n:3}  {c[1][:90]}  ({c[2] / 60:.0f} min)")


def add(name, url, minutes=30):
    rss = "://" in url and "youtu" not in url
    if "/" in name or name.startswith((".", "_")):
        sys.exit(tr("Nome non valido.", "Invalid name."))
    url = url if "://" in url else f"https://www.youtube.com/@{url.lstrip('@')}/videos"
    CONF.parent.mkdir(parents=True, exist_ok=True)
    CONF.write_text(json.dumps({**channels(), name: {"feed" if rss else "canale": url, "minuti": int(minutes)}}, ensure_ascii=False, indent=2) + "\n")
    print(tr(f"{name} aggiunto. Ora: ", f"{name} added. Now: ") + f"glance-podcast more {name!r} 10" + ("" if rss else " youtube"))


def menu():
    ask = lambda q: input(q).strip()
    while True:
        names = list(channels())
        for n in names:
            show(n, titles=False)
        print("\n" + "   ".join(f"{i} {n}" for i, n in enumerate(names, 1)) + tr("   (invio: esci)", "   (enter: quit)"))
        a = ask(tr("Quale podcaster? ", "Which podcaster? "))
        if not a:
            return
        if not a.isdigit() or not 1 <= int(a) <= len(names):
            continue
        name = names[int(a) - 1]
        show(name)
        a = ask(tr("\na altre   r rinnova (prendi le più recenti e cancella le vecchie)   c cancella   (invio: indietro)\n> ",
                   "\nm more   r renew (get the most recent, delete the old ones)   d delete   (enter: back)\n> ")).lower()
        if a in ("a", "m", "r"):
            n = ask(tr("Quante? [10] ", "How many? [10] ")) or "10"
            if n.isdigit() and int(n):
                download(name, int(n), fresh=a == "r", youtube="feed" not in channels()[name])
        elif a in ("c", "d"):
            w = ask(tr("Quali? (1 3 5-8, oppure «all») ", "Which ones? (1 3 5-8, or \"all\") ")).split()
            if w:
                delete(name, w)


def main():
    match sys.argv[1:]:
        case []:
            menu()
        case ["status"]:
            for n in channels():
                show(n)
        case ["more" | "renew" as what, name, *rest] if re.fullmatch(r"([1-9]\d*)? ?(youtube)?", " ".join(rest)):
            download(find(name), next((int(m) for m in rest if m != "youtube"), 10), fresh=what == "renew", youtube="youtube" in rest)
        case ["links", name, *n] if len(n) < 2 and all(x.isdigit() and int(x) for x in n):
            for i, _ in newest(find(name), int(n[0]) if n else 10, seen(find(name))):
                print(f"https://www.youtube.com/watch?v={i}")
        case ["delete", name, *which] if which:
            delete(find(name), which)
        case ["add", name, url, *m] if len(m) < 2 and all(x.isdigit() and int(x) for x in m):
            add(name, url, *m)
        case _:
            print(tr(HELP_IT, __doc__))


if __name__ == "__main__":
    try:
        main()
    except (KeyboardInterrupt, EOFError):
        print()
