# Glance

Your daily-life data in one place, encrypted, on your own devices: PC and phone usage, sleep and HRV, study, food,
personal ratings, a diary. No cloud, no accounts, no online AI. It also has an attention training with real sounds
placed around you, slow breathing and meditation.

> [!WARNING]
> - It is a personal project, written with the help of an AI assistant (Claude) and used every day on **Linux, KDE Plasma and Konsole**,
>   and on one Android phone. Other setups are untested.
> - The encryption uses well-known algorithms, but nobody has audited it.
> - It is not a medical device: the graphs and exercises are for curiosity, not for diagnosis.

## Contents

[What it looks like](#what-it-looks-like) ·
[What is in it](#what-is-in-it) ·
[Install](#install) ·
[Android app](#android-app) ·
[Language](#language) ·
[Dashboard](#dashboard-glance) ·
[Attention training](#attention-training) ·
[Slow breathing and meditation](#slow-breathing-and-meditation) ·
[Sounds](#sounds) ·
[Tracker](#tracker-glance-tracker) ·
[Where the data comes from](#where-the-data-comes-from) ·
[Development](#development) ·
[Credits and licence](#credits-and-licence)

## What it looks like

Real screenshots, with invented data. In the terminal, font and colours are the ones of your own profile. Click a picture to see it
larger.

### Terminal

**Main Quest**, the first tab: your main goal, whatever it is, as a timeline. Exams, chapters, levels: each step has a name and, if you want, a column
("Year 1"), a weight (credits, km, pages), a date and a result. You see how far you are and all the columns; the selected one is also drawn as a metro line, with
a stop for each step and the next one highlighted. Put the stops still to do in the order you want. On the
phone it is the first tab too: tap a stop to edit it, long-press and drag to reorder. Steps can be written in the tab, or
many at once in a file: `glance quest export > quest.toml`, edit it, `glance quest import quest.toml --replace`.

```toml
name = "Become an astronomer"
unit = "credits"

[[steps]]
name = "Calculus"
group = "Year 1"
weight = 9
done = true
date = "2025-07-28"   # done on, or planned for
result = "27"
```

![Main Quest: progress on top, the second year drawn as a metro line with four stops, and below the columns of the three years](docs/screenshots/terminal-quest.webp)

**Overview**: your graphs, today's numbers and the events of the diary:

![Overview: on the left boxes with today's values, on the right the graph of study time and mental clarity over 90 days](docs/screenshots/terminal-overview.webp)

| Graphs: put any values together | Diary, with emotions |
|---|---|
| ![List of all the values by group, next to the graph of the selected ones](docs/screenshots/terminal-graphs.webp) | ![Diary entries by day, each with an emotion and its intensity](docs/screenshots/terminal-diary.webp) |
| **Exercises: settings and sounds** | **Where each sound comes from** |
| ![Settings of the attention training and list of the sound categories](docs/screenshots/terminal-exercises.webp) | ![Map of the sounds in front of the listener: birds and bells up high, dogs and footsteps down low](docs/screenshots/terminal-map.webp) |

### Android

Taken before Main Quest: the bar at the bottom now starts with it, and has no "+".

| Graphs | Exercises | Slow breathing | Values |
|---|---|---|---|
| ![Two graphs, study and clarity, sleep and HRV](docs/screenshots/android-graphs.webp) | ![List of the exercises with the minutes of the week, and the tests](docs/screenshots/android-exercises.webp) | ![A circle that shrinks while you breathe out](docs/screenshots/android-breathing.webp) | ![Personal values of the day: two scales and a yes or no](docs/screenshots/android-values.webp) |

## What is in it

- **`glance`**: terminal dashboard (Linux), keyboard and mouse
- **`glance-tracker`**: records which app is in use on KDE Plasma 6 (Wayland), as a systemd user service
- **`glance-podcast`**: downloads podcast episodes to use as sounds in the attention training
- **Android app** (`android/`): enter values and diary events, see graphs, take the tests

Data lives in one folder that you can keep in sync with something like Syncthing. What Glance writes there is encrypted;
the password is only needed to read it.

## Install

You need Linux, a recent stable Rust, `ffmpeg` and [`uv`](https://docs.astral.sh/uv/) (sounds and guide voice). The tracker needs KDE Plasma 6 on Wayland;
the dashboard does not.

```sh
git clone https://github.com/skarha-a/glance
cd glance
./install.sh              # builds and installs into ~/.local/bin
mkdir -p ~/share/glance   # the shared folder is ~/share; the vault is always its subfolder "glance"
glance-tracker init ~/share/glance   # creates (or connects to) the vault; asks for a password
systemctl --user enable --now glance-tracker
packaging/suoni.py        # optional, once: sounds and guide voice for the attention training
```

**If you lose the password, the data cannot be recovered.**

To look around first, with invented data and without touching anything of yours:

```sh
cargo run --release -p glance-data --example demo -- /tmp/glance-demo    # password: demodemo
cargo run --release -p glance-tui -- /tmp/glance-demo
```

## Android app

There is no ready-made APK: build it with the Android SDK and NDK (Android 12 or later; the NDK version is in
`android/compila-nucleo.sh`).

```sh
rustup target add aarch64-linux-android x86_64-linux-android
android/compila-nucleo.sh                         # the Rust core
cd android && ./gradlew :app:assembleRelease      # signed with your debug key
adb install app/build/outputs/apk/release/app-release.apk
```

Keep the shared folder in sync with the phone, for example with Syncthing, in `/sdcard/syncthing/share` (you can change it in the app's
settings). The app asks for access to all files because that is an ordinary folder. It has no network permission.

## Language

English or Italian. Glance follows the system language (`LC_ALL`, `LC_MESSAGES`, `LANG`); press `F2` in the dashboard, or
click `EN`/`IT` at the top right, to switch. The choice also applies to the guide voice and to the other commands.
The Android app has its own language setting. In its settings, "Charts synced with the PC" shares the graphs between phone and
dashboard: the latest change wins.

## Dashboard: `glance`

```sh
glance [FOLDER]        # FOLDER: the shared folder; default: the one used by glance-tracker
glance boot            # the vault opens by itself at every boot (key in /etc/cryptsetup-keys.d, asks for sudo)
glance boot --remove   # go back to asking for the password
```

Use `glance boot` only if the system disk is encrypted: the key is stored on it.

| Key | |
|---|---|
| `m` `o` `g` `v` `d` `e`, `tab` | Main Quest, Overview, Graphs, Values, Diary, Exercises |
| `+` `-` | longer / shorter period |
| arrows, `space`, `enter` (Main Quest) | pick a step, mark it done, edit it |
| `n`, `del`, `,` `.`, `u`, `i` (Main Quest) | new step, delete, move, undo, name and unit |
| `g` or `enter` (Overview) | edit the selected graph: `space` adds or removes a value |
| `n`, `t`, `del` (Overview, Graphs) | new graph, rename, delete; with the graphs synced, on the phone too |
| `/`, `f`, `c` (Graphs) | search, show in Overview, clear |
| `1`–`9`, `,` `.` | the graphs of the phone, when they are synced (app: Settings, "Charts synced with the PC") |
| `p`, `l` | open, close the vault |
| `F2` | language |
| `?`, `q` | all the keys, quit |

All the keys are in `?`; everything also works with the mouse.

## Attention training

Look at a fixed point and move your attention between sounds, as the voice tells you:

1. **selective**: one sound for a long time
2. **switching**: quick changes, at irregular times
3. **divided**: all the sounds together

Each sound has its own direction, sideways and in height (HRTF), and all are at the same distance: all around you with
headphones, in front of you with two speakers. Directions are random unless you fix them on the map (`m`), which shows what
you would see looking ahead: high sounds at the top. Heights are realistic: dogs and footsteps
on the ground, church bells up high, birds anywhere. Every session is different: sounds, order, times, positions, and the breed, species or piece you
hear. The number of sounds and the speed set the difficulty.

At the start the sounds drawn are balanced against each other, so that quiet or brief ones (a clock, footsteps) can be made
out before the voice names them. This is off when breeds and species change during the session.

- **Named sound**: how much louder the sound named by the voice gets while you follow it. "Unchanged" by default; raise it if
  you cannot find the sounds.
- **Voice**: language of the guide voice and of the names during the exercise; it can differ from the interface.

In the list of categories, `space` switches between always, never and random; `a` plays a sample.

### Session log

Every session longer than 10 seconds is saved, encrypted, in the vault: duration, settings, sounds with their position and volume,
timeline, pauses. The minutes per day are a value like the others (Graphs, "Attention training").

```sh
glance sessions        # the last 20
glance sessions 1      # everything about the latest one
```

## Slow breathing and meditation

Two more exercises share the same tab (keys `2` and `3`, or the list on the phone):

- **Slow breathing**: 6 breaths a minute by default, led by a soft sound that rises and falls. On the phone also by vibration, so you can hold it
  with your eyes closed: two taps and a growing hum to breathe in, one long tap and fading beats to breathe out.
- **Meditation** on the breath: a few words at the start and at the end, silence in between, and as many reminders as you choose (or only bells).

Their voice comes from `packaging/suoni.py`: run it again if you had the sounds before this feature.

If you feel dizzy, stop and breathe normally. Never do them while driving or in water.

### With a heart rate band (phone, experimental)

With a Garmin band connected to [Gadgetbridge](https://gadgetbridge.org), the phone can read the time between heartbeats during slow
breathing, and only then:

- **Follow my heart**: the pace moves slowly to where your heart follows the breath most.
- **Find my pace**: once, 11 minutes; tries five paces and keeps the best one.

It needs a version of Gadgetbridge with the Bluetooth intent API. In the settings of the band in Gadgetbridge, let other apps receive
its notifications and write to it, and add the package `it.glance.app`. When the exercise ends, or you close it, Glance asks the band to
stop. Tried with one band only.

## Sounds

`packaging/suoni.py` downloads the sounds into `<your vault>/suoni`, so that Syncthing brings them to the phone too (without a vault: `~/.local/share/glance/suoni`); running it again only fills what is missing.
Many categories are divided into types that the voice names: dogs by breed; cats; birds, frogs, crickets and cicadas by
species; trains by model; bells by place; piano and guitar by piece; rain, sea, fire, clocks, footsteps and hand tools by kind.

To add your own, make a folder there and put audio files in it (`ogg`, `mp3`, `flac`, `wav`, `m4a`): the folder is the category.
Subfolders become types. Run `packaging/suoni.py` again to give them a voice.

The sounds are **not** part of this repository and must not be redistributed: they come from FSD50K, Freesound (LAION), DogSpeak,
iNaturalist, archive.org, Wikimedia Commons, LibriVox and BBC Sound Effects, some under non-commercial or personal-use
terms. Author and licence of each one are in `crediti.txt`, next to the sounds.

### Podcasts: `glance-podcast`

One folder, and one category, per podcaster. Without arguments it opens a menu.

```sh
glance-podcast status                  # what is there
glance-podcast more chris 10           # 10 more episodes, the most recent ones never downloaded before
glance-podcast renew huberman 10       # download the 10 most recent ones and delete the old ones
glance-podcast delete huberman 1 3 5-8 # delete some, or "all"
glance-podcast add "Name" https://example.com/feed.xml 30
glance-podcast links chris 20          # YouTube links of the most recent clips, for another downloader
```

Episodes come from the podcast's official RSS feed. Of the ones longer than 30 minutes (or the number given to `add`), a random
piece that long is kept. Only files downloaded by this command are ever deleted.

`more` and `renew` also accept `youtube` at the end, to take the channel's clips with `yt-dlp` instead. YouTube's terms do not
allow downloads and it often refuses connections through a VPN: that choice is yours.

## Tracker: `glance-tracker`

```sh
glance-tracker init [FOLDER]   # create or connect the vault
glance-tracker report [DATE]   # summary of a day (YYYY-MM-DD)
glance-tracker dump [DATE]     # the same day as JSON
journalctl --user -u glance-tracker -f   # log
```

Window titles are saved encrypted; those of private browsing windows are never saved. `~/.config/glance/tracker.toml` has the
settings: `idle_seconds`, `record_titles`, `hide_titles_for`.

## Where the data comes from

Every source is optional. They are looked for in the shared folder:

| Folder | What |
|---|---|
| `glance/` | The vault: PC use, phone unlocks, personal values, diary, tests, exercises. All encrypted |
| `gadgetbridge/Gadgetbridge.db` | Sleep, HRV, heart rate, steps: the automatic export of Gadgetbridge (Garmin bands) |
| `ankidata/stats.json` | Anki reviews per day, in the format read by `crates/glance-data/src/anki.rs` |
| `macrofalco/*.jsonl` | Food and weight, from a food diary of mine that is not public; format in `crates/glance-data/src/macrofalco.rs` |

The last three are written by other programs, so they are **not encrypted**.

**How the vault is encrypted.** Devices only need the public key to write (X25519, HKDF-SHA256, XChaCha20-Poly1305), so the tracker
never knows your password. The private key is in the vault, encrypted with the password (Argon2id). File names, which contain dates, and
the names of the sound folders are not hidden. Details at the top of `crates/glance-core/src/crypto.rs` and `vault.rs`.

## Development

```sh
cargo test                                             # core, data, exercises, tracker and dashboard
cd android && ./gradlew :app:testDebugUnitTest         # app
```

Code comments are in Italian; the design notes that some of them mention are not published.

## Credits and licence

- Sound directions: [HRTF measurements of a KEMAR dummy head](https://sound.media.mit.edu/resources/KEMAR.html), Bill Gardner and Keith
  Martin, MIT Media Lab, 1994.
- Guide voices: [Kokoro](https://github.com/hexgrad/kokoro), generated on your computer by `packaging/suoni.py`; not included here.
- Sounds: authors in `crediti.txt`, created next to them; not included here.
- Terminal interface: [ratatui](https://ratatui.rs). App: Jetpack Compose.
- App themes: the palettes come from the projects named next to each one in `Themes.kt`.
- Not affiliated with Garmin, Gadgetbridge or Anki.

Glance is free software under the [GNU GPL, version 3 or later](LICENSE).
