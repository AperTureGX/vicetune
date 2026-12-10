# ViceTune

**A lightweight, native Spotify player with lyrics, an equaliser, a Winamp mini player and a car radio mode.**

## Download (Windows)

Go to **Releases**, open the newest **ViceTune 1.0.x** and download `vicetune-v1.0.x-x86_64-pc-windows-msvc-setup.exe`. Run it. ViceTune installs for your user only (no administrator rights) into `%LOCALAPPDATA%\Programs\ViceTune`, with a **desktop shortcut** and a Start menu entry. Uninstall it from **Settings → Apps** like any other program.

Windows may show "Windows protected your PC" the first time, because the app isn't code-signed. Click **More info → Run anyway**.

The `.zip` next to it is a portable copy: unzip it anywhere and run `vicetune.exe`. It updates itself too, and keeps its settings in a `vicetune-data` folder beside it.

### Updates

Every change pushed to `main` is built by GitHub Actions (`.github/workflows/windows.yml`) and published as a new numbered release. ViceTune checks for new releases itself, downloads the update, checks its signature, and installs it: an installed copy runs the new setup silently in the background, a portable copy replaces itself. You never have to download it again. **Settings → Updates** has the switch for automatic updates and a **Check for updates** button.

## First start (once)

1. On the [Spotify developer dashboard](https://developer.spotify.com/dashboard), click **Create app**. The account that registers it needs Spotify Premium.
2. Redirect URI: `http://127.0.0.1:8989/login`. Tick **Web API**, then save.
3. Paste the app's **Client ID** into ViceTune and choose **Sign in with Spotify**.
4. To play on this computer, open the device menu in the player bar and choose **Set up playback here**.


## Car radio mode 🚗

Click the **car button** in the top bar and choose **Car radio**, or press **Ctrl+Shift+R** (Cmd+Shift+R on a Mac). ViceTune turns into a single-DIN car stereo in a window of its own, with no title bar or frame, just the radio on your desktop. Drag it by its body to move it. Drag the **grip in its bottom-right corner** to make it bigger or smaller (it keeps its shape), or press **+** and **−**. It remembers its size. Press **Esc** or the ✕ that appears in its corner to go back.

It behaves like the real thing. It says HELLO and SPOTIFY when it starts. The volume knob is an endless encoder that clicks a step at a time. The keys press in and their backlit legends flash. The dot-matrix display sits behind glass. Holding SRC says GOOD BYE and leaves a dim clock showing. Any key wakes the unit and resumes the music.

| Control | Press | Hold |
|---|---|---|
| **Knob** | Play / pause (or pick in LIST) | Scroll or drag to turn: volume 0–35 |
| **SRC** | Next Spotify Connect device | Power off (pauses) |
| **DISP** | Title → artist → album → time → clock → **lyrics** → **spectrum** | Light colour: red, pink, blue, green, amber, white, **rainbow** |
| **BAND** | Preset mode (P-CH) / back out of LIST | Dimmer |
| **EQ** | Sound mode: Car Speakers → Bass Boost → Club Night → Rock → Pop → Dance → Live → Classical → Soft → off | **LIST**: choose a playlist with the knob |
| **◀◀ ▶▶** | Previous / next track | Rewind / fast-forward 10 s |
| **1 / 2** | Previous / next playlist | Store preset |
| **3** | Like / unlike the song | Store preset |
| **4** | Play / pause | Store preset |
| **5 / 6** | Shuffle / repeat | Store preset |

### Radio stations

Presets 1–6 are FM stations: **VICE 101.5, NEON 94.3, PALM 88.7, OCEAN 106.1, SUNSET 92.5 and NIGHT 99.9**. In preset mode (BAND), pressing one turns the dial on the display to its frequency with a burst of static, then the music on that preset comes in and the display names the station and what's on it. Hold the button to store what's playing there.
Keyboard: ↑/↓ volume, ←/→ track, Space play/pause, 1–6, Esc to leave.
The equaliser and the spectrum use the sound of the built-in player on this computer. Music playing on another device can be controlled, but its sound never reaches ViceTune.

## Radio stations that play themselves

On the car radio, an **empty** preset button is that station's own sound: VICE plays synthwave, NEON club hits, PALM chill, OCEAN summer hits, SUNSET 80s hits and NIGHT night-drive music. ViceTune first looks for a playlist in your library whose name matches the mood (say, "Chill vibes" for PALM), then for the best Spotify playlist, and plays it shuffled. A button you stored a preset on plays that instead.

Every station has its own **DJ**, with a name, a personality and a realistic voice:

| Station | DJ | Sound |
|---|---|---|
| VICE 101.5 | Rico Vance | smooth, unhurried synthwave cool |
| NEON 94.3 | Jade Nova | high-energy club host |
| PALM 88.7 | Marley Shore | warm, laid-back, gentle |
| OCEAN 106.1 | Kai Rivers | sunny surfer, always on beach time |
| SUNSET 92.5 | Diane Starr | glamorous British 80s host |
| NIGHT 99.9 | Lou Midnight | deep, slow, late-night driver |

Each DJ has about 55 recorded lines: station IDs over a jingle, a welcome when you tune in, banter between songs, teases for what's next, and lines for the morning, afternoon, evening and late at night. They download into the cache the first time you tune in (about a megabyte a station). The music dips under the voice, like on the radio. **Car button → Radio DJ** lets you hear each DJ and choose how often they talk: every song, sometimes (every second song), rarely or never.

### AI DJ (Claude)

With the **AI DJ** on, Claude writes what the DJ says about the song coming up, in that DJ's own personality, and the DJ's own voice says it over the start of the song. Set it up in **Car button → Radio DJ**:

1. Paste an Anthropic API key from [console.anthropic.com](https://console.anthropic.com/settings/keys). It is kept sealed for your Windows user. Each line costs a tiny fraction of a cent.
2. Download the voices once (about 155 MB): the open-source [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) voice program and the Kokoro voices the DJs were recorded with. The downloads are checked against fixed SHA-256 checksums before anything runs, and lines are then spoken on your computer, offline.
3. Press **Hear … introduce this song** to try it.

While a song plays, ViceTune looks at what's next in the queue and has the line ready before the song ends. If it isn't ready in time, the DJ uses a recorded line instead. The lines are in `voices/`, and the scripts and personas in `tools/voices/scripts.py`.

## Crossfade

**Settings → Playback → Crossfade** blends each song into the next like a DJ: Off, 3, 6, 9 or 12 seconds. The car radio's stations always blend over 9 seconds. Crossfade needs the music to be playing on this computer.

## DJ transitions

Like Spotify's mixes, you can choose how one song hands over to the next. In a playlist or album, point at the line between two songs and a **Transition** chip appears; click it and pick one:

| Transition | What it does |
|---|---|
| Auto | Blends songs with a similar tempo, fades the rest |
| Fade | A simple crossfade |
| Rise | The first song thins out (its bass sweeps away) as the next rises |
| Blend | A long, smooth mix |
| Wave | Swells back and forth on the beat |
| Melt | The first song melts into a muffled haze |
| Slam | A hard cut on the last beat |
| Dissolve | The first song dissolves into echoes |
| Surge | The next song surges in as its sound opens up |
| Afterglow | The first song lingers, warm, under the next |
| No transition | Straight into the next song |

The chip stays between the two songs and plays whenever that playlist plays in its own order. Lengths are in bars: ViceTune works out each song's tempo (BPM) by listening the first time it plays here, then remembers it, because Spotify no longer gives apps tempo data. Until a song's tempo is known, 120 BPM is assumed. Transitions are kept in ViceTune; Spotify doesn't let other apps read or change the mixes made in Spotify. They need the music to be playing on this computer.

## Share cards and Vice Wrapped

Car button → **Share now playing** makes a neon card of the song, its cover and the scene. **Vice Wrapped** sums up your last seven days of listening in ViceTune: hours listened, songs, artists, your streak, top songs and artists, your biggest day and prime time, and a rank from STREET LEVEL to KING OF THE CITY. Wrapped opens with a short intro: a square, a green circle and a triangle pop in on a dark stage, orbit, gather, and the square grows into the card while the circle bursts into a neon ring (click to skip). The same intro is in `docs/wrapped-intro.css` for the web. **Save & copy picture** copies the card to the clipboard and saves it as a PNG in **Pictures\ViceTune**.

## Windows integration

The song shows in the Windows volume popup and on the lock screen, media keys and headphone buttons work, and play, previous and next buttons sit under the taskbar thumbnail.

## Compare with the Spotify app

`tools/compare-with-spotify.ps1` measures ViceTune and the official Spotify app on your PC: how long each takes to open its window, the memory of all its processes, and its disk space. Close both apps and run `powershell -ExecutionPolicy Bypass -File tools\compare-with-spotify.ps1 -Runs 3`.

## Website

The landing page is in `docs/` and is published with GitHub Pages.

## Sound modes

ViceTune plays the music itself, so its equaliser changes the real sound. Besides Winamp's presets it has three of its own: **Car Speakers** (fuller bass and clearer highs for small speakers), **Bass Boost** and **Club Night**. Pick them in the equaliser, or with the car radio's EQ key.

## Neon themes

**Settings → Appearance → ViceTune colours** recolours the whole app to match a neon scene: **Vice Night** (pink and violet, with the Neon Skyline), **Sunset** (orange and rose, with Vice Sunset) or **Ocean** (teal, with Ocean Drive). **Time of day** switches by itself: Ocean by day, Sunset from 5 pm, Vice Night after 9 pm.

## Discord status

While the Discord app is open on the same computer, your profile shows **Listening to ViceTune** with the song, artist, cover and time left. It clears when you pause. Turn it off under **Settings → Appearance → Discord status**.

## Comfort and getting started

- **ViceTune settings → Comfort:** a text and interface size slider, **High contrast** (solid panels instead of glass, brighter text, firmer edges, a fainter background), **Calm** (all motion off in one click, whatever Windows says), and **Save power** (Off, On battery, Always: the background holds still and the window redraws only when something changes).
- **Keyboard:** Tab moves between every button, tile and field, with a visible ring around the one you're on; Enter or Space presses it. Ctrl+I opens This song.
- **Welcome tour:** a short tour of stations, DJs, Jams and settings on the first start; open it again from Comfort.
- **Spotify Free:** Home says up front that browsing is free and playing music and hosting Jams need Premium; the Jam window lets Free accounts join a friend's Jam.

## Discover

- **This song** (right-click the playing song, the car button, or Ctrl+I): why it's playing (the station, playlist or Endless that picked it, when you liked it, how often you've played it, its tempo), its release date and length, and — with a Claude key — its story: why it fits your listening, a fact or two, and similar artists. *Let the DJ say it* reads it out in a station DJ's voice.
- **Mood dial:** in the queue under ∞ Endless. Turn it toward calmer or more energy and Endless picks accordingly (Claude judges each song when there's a key; otherwise the tempos ViceTune has measured decide).
- **Rediscover** (on Home): songs you liked over a year ago and haven't played in three months.
- **Smart playlists** (car button): rules over your Liked Songs — faster or slower than a tempo, not played in so many days, liked recently or long ago, an artist — played at once or saved to Spotify. Tempo rules only find songs you've played in ViceTune, since that's where tempo is measured.
- **Find duplicates** (the "…" menu of a playlist you own): the same song twice, or the same title by the same artist (a remaster), with the extra copies removed in one go.

## Fun

- **Seasons:** snow and red and green at Christmas, fireworks around midnight on New Year's Eve, embers at Halloween, warm colours in summer.
- **Desktop bubble:** a small always-on-top now-playing window with the ink inside; drag it anywhere, double-click for the big window.
- **Sound effects** (each optional): a soft click when you play, pause or skip, a tape rewind when you go back, vinyl crackle under songs from before 1985.
- **Streaks:** listening days in a row unlock ink colour sets (Sunset at 3 days, Aurora at 7, Gold at 14, Chrome at 30), the On a Roll achievement, and a shout-out from the AI DJ.
- **Backup and restore** (Sounds & extras): your settings, achievements, stations, smart playlists and measured tempos in one file, without passwords.
- **Start with Windows:** in the tray, ready in the background.

## Jams

Listen together, like in Spotify. Open **Jam** from the car button (or *Start a Jam* under the devices list) and start one: ViceTune shows an invite link and a QR code. Friends scan the code with their phone or open the link, and it opens in their own Spotify app, on any phone or computer. Everyone can add songs to the queue, and the music plays on ViceTune. The window shows who's listening; the host can end the Jam, a guest can leave it.

It is a real Spotify Jam, made through the same Spotify service the Spotify apps use, so it works both ways: paste a friend's invite link into the Jam window (or the search box, or open the link with ViceTune) to join a Jam started in Spotify, and a Jam you started in Spotify shows up when you open the window. Starting a Jam needs Spotify Premium; Spotify has no public API for Jams, so if Spotify changes theirs, this may stop working until ViceTune catches up.

## Liquid glass

ViceTune's look: ink swirling in dark water behind the whole window, in the colours of the song that's playing, with the sidebar, the player bar, cards and windows as dark see-through glass with hairline edges and white pill buttons. The music stirs the ink: it flows faster when the music is louder, each kick drum gives it a push that eases off like a stirred liquid, and the cloud drifts and turns around the window. It never flashes or brightens, it only moves, and when the music stops it coasts to a standstill. ViceTune settings → Look sets the background (Liquid, Cover or Plain), how strongly it shows, and turns liquid glass off. Choosing a theme in Settings also turns it off, so the theme shows; turn it back on in Settings → Appearance → Liquid glass.

## It feels alive

Everything below can be adjusted in **ViceTune settings**: the car button → ViceTune settings, or Settings → Appearance → ViceTune settings. It has tabs for Look, Motion & beat, Weather & sky, Radio & DJs, Achievements, Home & queue, and Discord, plus *Reset to defaults*.

- **Colours from the cover.** The neon glow, the player bar's edge, the scenes and the visualizer take the most vivid colour of the playing song's cover, and fade into the next song's colour when it changes. (A Neon theme, when one is chosen, keeps its own colours.)
- **The cover behind everything.** Choose Background → Cover in ViceTune settings and the playing song's cover, softened, fills the background instead of the ink. It drifts slowly, swells on every beat, and crossfades into the next song's cover.
- **Moves with the beat.** ViceTune hears the kick drum in what is playing on your computer: the play button's ring, the player bar's neon edge, the car radio's display and the Home station tiles all pulse with it.
- **Smooth motion.** Pages slide in, a new song's cover zooms in gently, and a title too long for the player bar scrolls like a radio display. Windows' "reduce animations" setting turns this off.
- **Weather and time.** Type your town under *Weather outside* in the Radio DJ window (car button → Radio DJ). The scenes then rain, snow, fog over or storm when it does where you are, the sky darkens with the real time of day, the moon shows tonight's real phase, and the car radio shows the outside temperature. The weather comes from [Open-Meteo](https://open-meteo.com), only once you name a town, every 20 minutes.
- **DJs that know your music.** The AI DJ is told what you have been playing tonight, an artist on repeat ("three Kavinsky in a row"), your number one artist this week from Vice Wrapped, when you come back after a break, and the weather outside, and works one of them in when it fits.
- **Achievements.** Sixteen to unlock, some of them secret (try listening past 3 am). Each one shows as a neon popup; car button → Achievements lists them.
- **Home built for you.** *Continue where you left off*, your six stations (the one on air first), *Your Vice Wrapped is ready* once you have listened enough this week, and Recently played, all at the top.
- **Smarter queue.** Drag songs to reorder them, right-click a song for *Play next*, and switch on **∞ Endless** in the queue: when it runs low, songs like the one playing join it.

## Neon visualizer

The player bar has its own visualizer behind the controls. **Click any empty space in the bar** to step through the modes: Spectrum, Waveform and four neon scenes in a Vice City sunset palette:

- **Vice Sunset:** a golden-hour beach: the sun sinking into the sea under lit clouds, its glitter path on the water following the spectrum, a far-off skyline with twinkling windows and palm silhouettes swaying with the bass.
- **Neon Skyline:** a night city whose towers rise with the spectrum, windows lighting up with the loudness, mirrored in rippling water.
- **Ocean Drive:** a sun setting into the sea, with neon waves traced by the music's own waveform and sparkles on the crests.
- **Neon Signs:** the spectrum as glowing neon tubes, reflected on a wet street.

Hover the bar to see the current scene and the next one. **Settings → Appearance** lists them all too. The scenes move with the music played on this computer; with music on another device they rest in place.

## Building it yourself

Install Rust (the version in `rust-toolchain.toml`) and, on Windows, Visual Studio Build Tools with C++, then run:

```
cargo build --release
```

The program is `target/release/vicetune(.exe)`.

## Licence

MIT, see [LICENSE](LICENSE). Original work © ViceTune AperTureGX.
