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

## Sound modes

ViceTune plays the music itself, so its equaliser changes the real sound. Besides Winamp's presets it has three of its own: **Car Speakers** (fuller bass and clearer highs for small speakers), **Bass Boost** and **Club Night**. Pick them in the equaliser, or with the car radio's EQ key.

## Neon themes

**Settings → Appearance → ViceTune colours** recolours the whole app to match a neon scene: **Vice Night** (pink and violet, with the Neon Skyline), **Sunset** (orange and rose, with Vice Sunset) or **Ocean** (teal, with Ocean Drive). **Time of day** switches by itself: Ocean by day, Sunset from 5 pm, Vice Night after 9 pm.

## Karaoke

Car button → **Karaoke**, the mic button on the lyrics panel, or **Ctrl+Shift+L**. The lyrics fill the screen in big neon letters over the moving neon scene. The line being sung lights up from left to right, with the line before above and the next two below. Esc leaves.

## Dashboard

Car button → **Dashboard**, or **Ctrl+Shift+D**: a full-screen layout for a car PC or tablet, with a clock, a big cover, extra-large play, skip, shuffle and repeat buttons, a thick seek bar you can tap, and big volume, like, karaoke and car radio buttons. Esc leaves.

## Discord status

While the Discord app is open on the same computer, your profile shows **Listening to ViceTune** with the song, artist, cover and time left. It clears when you pause. Turn it off under **Settings → Appearance → Discord status**.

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
