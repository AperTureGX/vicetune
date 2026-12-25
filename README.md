<p align="center">
  <img src="assets/vicetune_logo.png" width="104" alt="ViceTune logo">
</p>

<h1 align="center">ViceTune</h1>

<p align="center">
  <strong>An independent native Spotify client written in Rust — its own playback engine, catalog, and Liquid Glass UI.</strong>
</p>

<p align="center">
  <a href="https://github.com/AperTureGX/vicetune/releases/latest"><img src="https://img.shields.io/github/v/release/AperTureGX/vicetune?style=flat-square&label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-5A67D8?style=flat-square" alt="Platforms: Windows, Linux, macOS">
  <img src="https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/AperTureGX/vicetune?style=flat-square" alt="MIT license"></a>
</p>

<p align="center">
  <a href="#download"><strong>Download</strong></a>
  &nbsp;·&nbsp;
  <a href="LINUX.md">Linux notes</a>
  &nbsp;·&nbsp;
  <a href="MACOS.md">macOS notes</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="ViceTune home screen" width="100%">
</p>

ViceTune is not affiliated with Spotify AB. Playback, login, catalog, caching, and audio processing are implemented in this project; the app does not require the official Spotify client to be installed.

## Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/don-toliver.png" alt="Artist page — Don Toliver">
      <br>
      <sub><b>Artist pages</b> — top tracks, albums, singles, bio and verified badges</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/equalizer.png" alt="Equalizer — 6-band Basic mode with Underwater effect">
      <br>
      <sub><b>Equalizer &amp; effects</b> — 6/12 bands, presets, auto preamp, limiter, spectrum and effects</sub>
    </td>
  </tr>
</table>

## Download

<!-- downloads:start -->
<p align="center">
  <a href="https://github.com/AperTureGX/vicetune/releases/latest"><strong>Download the latest ViceTune for Windows</strong></a>
</p>

Each release has `vicetune-v<version>-x86_64-pc-windows-msvc-setup.exe` (installer), `ViceTune-<version>-windows-x86_64.exe` (portable) and the checksums. Copies of the earlier ViceTune update to this one by themselves.
<!-- downloads:end -->

### NixOS / Nix (flake)

NixOS and other Nix users can build or run ViceTune directly from `main` with flakes enabled:

```sh
nix run github:AperTureGX/vicetune
```

Install it into your profile:

```sh
nix profile install github:AperTureGX/vicetune
```

Or add it as a flake input:

```nix
inputs.vicetune.url = "github:AperTureGX/vicetune";
# ...
environment.systemPackages = [ inputs.vicetune.packages.${pkgs.system}.default ];
```

The `.deb`, `.rpm`, Arch, AppImage, and `.tar.gz` downloads remain the standard Linux packages for other distributions.

## Features

- OAuth device-flow login;
- Home with filters, search, library, playlists, albums, artists, and podcasts;
- queue, shuffle, repeat, autoplay, and smooth track transitions;
- Incremental playback of Ogg Vorbis, FLAC, and local files with a small audio buffer and a disk cache;
- Basic/Pro equalizer (6/12 bands), presets, auto preamp, limiter, spectrum, and effects: Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb;
- Lyrics, Canvas, and Discord Rich Presence with a built-in application;
- system media keys and headphone controls: SMTC on Windows, MPRIS2 on Linux, Now Playing on macOS;
- Spotify DJ for eligible Premium accounts: open DJ beside the volume slider, then type a request, pick a suggestion, or let DJ choose. DJ's spoken introductions bypass the music equalizer. Use **Skip speech** to skip one introduction or **Auto-skip voice** to skip all of them;
- [Spotify Connect (beta)](#spotify-connect-beta) for two-way playback control and device switching;
- GitHub Releases auto-updates in an iOS-style sheet: **Update Now / Not Now**, download progress/pause, and SHA-256 verification;
- one running copy: launching ViceTune again brings the open window forward, and reinstalling closes it automatically;
- Windows: per-user installer and portable `.exe`; Linux: `.deb`, `.rpm`, `.pkg.tar.zst`, AppImage, `.tar.gz`, and NixOS/Nix flake; macOS: universal `.dmg` and `.zip`.

## Discord Rich Presence

Open the Discord desktop app and enable **Settings → Discord Rich Presence → Share listening activity** in ViceTune. ViceTune uses its registered Discord application (`1577018633153151086`) through [Discord's desktop RPC](https://docs.discord.com/developers/discord-social-sdk/development-guides/setting-rich-presence#rich-presence-without-authentication). No bot token or separate launcher is needed.

The activity shows the title, artist, and playback progress. For public Spotify tracks and episodes, click the title or cover art to open Spotify. The **GitHub** button opens the [ViceTune repository](https://github.com/AperTureGX/vicetune). Discord only shows this button to other viewers. Pausing hides the timer, and stopping playback clears the activity. Discord's Activity Privacy settings control who can see it.

Spotify Connect reports playback as a regular session, so completed plays can appear in Spotify listening history, Last.fm, Wrapped, and Spotify's own Discord integration. ViceTune's Discord Rich Presence shows the ViceTune activity.

## Spotify Connect (beta)

Sign in to the same Spotify account on both devices and enable **Settings → Playback → Spotify Connect (beta)** in ViceTune.

- To control ViceTune from your phone, select **ViceTune** in Spotify’s device picker.
- To control another device from ViceTune, start playback on that device and use ViceTune’s player bar.
- To move playback, open **Connect** in the player bar and choose a device.

Remote volume control depends on the device. If the slider is disabled, adjust the volume on the device playing the music.

## Windows installation

Run the portable `.exe` directly or use **Setup** to install ViceTune for your Windows account.

Open **Setup** or choose **Settings → Install ViceTune** in a portable copy. The default folder is `%LOCALAPPDATA%\Programs\ViceTune`. Click the free space indicator to switch drives, or use **Browse** to choose a folder. The bar shows how much space is in use. Setup adds a Start menu shortcut and, by default, a desktop shortcut. ViceTune opens automatically when installation finishes. You can delete the downloaded installer afterwards.

Updates replace `ViceTune.exe` in place and show a short list of changes once on Home. Reinstalling closes any open ViceTune window before replacing the app, and launching ViceTune while it is already open brings that window forward. To remove the app, use **Settings → Apps → Installed apps** in Windows. Uninstalling keeps your local data and sign-in. Sign out first if you want to remove the saved ViceTune session.

## Platforms

| OS | Build / run |
| --- | --- |
| Windows | `cargo build --locked --release --workspace`, then run `target\release\ViceTune.exe`. Run `.\scripts\package-windows.ps1` to create both downloads in `dist\windows`. |
| Linux | Build from source with `cargo build --release --workspace`; dependencies and run notes are in [LINUX.md](LINUX.md) |
| macOS | The GitHub Actions workflow `.github/workflows/release.yml` builds universal `.app`/`.dmg`/`.zip` bundles; see [MACOS.md](MACOS.md) |

## Building from source

You need Rust (edition 2021) and the system audio/graphics libraries:

- Linux: `libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libvulkan-dev`, `pkg-config`;
- macOS: Xcode Command Line Tools (CI uses `macos-latest`);
- Windows: MSVC toolchain and Windows SDK.

```sh
cargo build --release --workspace
cargo test --offline --workspace
```

## Credits

ViceTune is built on [Rustify](https://github.com/Davidonchik/rustify) by Davidonchik and the Rustify contributors, used under the MIT licence. Its design, playback engine and Liquid Glass UI come from Rustify.

## Data and privacy

Spotify Connect is enabled by default. It registers this installation with Spotify and shares playback state, including the current Spotify track, position, volume, and upcoming tracks. Local files are excluded. You can turn it off in **Settings → Playback**.

When Connect is enabled, ViceTune also reports completed plays to Spotify (recently played / play history, stream summaries, and listening-activity presence) so Recents, Last.fm and stats match the official client. It sends two playback events plus resume-point and presence updates per play, not the full desktop telemetry stream.

ViceTune keeps a local `connect.log` in its data directory for troubleshooting. It records timestamps, connection and playback events, status codes, and retry delays. It resets at 64 KiB and excludes tokens, device IDs, and track details.

Tokens and settings are stored locally:

- Windows: `%LOCALAPPDATA%\vicetune`
- Linux: `~/.local/share/vicetune` (`$XDG_DATA_HOME/vicetune`)
- macOS: `~/Library/Application Support/vicetune`

Tokens, keys, and `session.json` are never committed to the repository.

## Limitations

- Widevine / MP4 video tracks (music videos, video podcasts) are not supported;
- audiobooks on a free account may require Premium (PlayPlay license 403);
- Connect is experimental. Remote queue reordering, local network pairing, and Jam are unavailable;
- Spotify DJ plays spoken introductions between tracks.

## License and third-party resources

The project code is licensed under [MIT](LICENSE) (Copyright (c) 2026 Rustify contributors). The binary embeds clean-room PlayPlay resources from [SpotiRip-Lossless](https://github.com/mcbabel/SpotiRip-Lossless), licensed under CC BY-NC-SA 4.0; see `crates/vicetune-core/src/playplay/data/NOTICE.md` for details.
