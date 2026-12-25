# ViceTune for Linux

Download a package for x86_64 from [Releases](https://github.com/AperTureGX/vicetune/releases/latest).
See the [installation commands](https://github.com/AperTureGX/vicetune#download) for Debian, Fedora, Arch, and AppImage.

## Building from source

You need Rust (edition 2021), `pkg-config`, and the development packages:

```sh
sudo apt install build-essential pkg-config libasound2-dev libssl-dev \
  libxkbcommon-dev libwayland-dev libx11-dev libvulkan-dev libzstd-dev zlib1g-dev
cargo build --locked --release --workspace
./target/release/ViceTune
```

Prebuilt packages are published to GitHub Releases by
`.github/workflows/release.yml`. You can also build them locally:

```sh
sudo apt install rpm libarchive-tools file curl zstd
bash scripts/package-linux.sh
# outputs in dist/linux: .deb, .rpm, Arch .pkg.tar.zst, AppImage, .tar.gz,
# raw binary for the in-app updater, and SHA256SUMS.txt
```

## Runtime dependencies (Ubuntu/Debian)

```sh
sudo apt install libasound2t64 libssl3t64 libxkbcommon0 libwayland-client0 \
  libx11-6 libvulkan1 libzstd1 zlib1g zenity xdg-utils
```

## Data

Settings, session, and cache: `~/.local/share/vicetune` (`$XDG_DATA_HOME/vicetune`).
Login uses the in-app OAuth device flow; the Windows Spotify session and
`dbrts` are not used on Linux.

## What works

- catalog, search, library, playlists, likes, queue, autoplay, and lyrics;
- Spotify Connect (beta): control playback and switch devices from the player bar;
- Ogg/FLAC/local file playback via ALSA (`cpal`);
- Basic/Pro equalizer and effects Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb;
- glass UI (Vulkan via wgpu, Wayland/X11 via winit);
- media keys and headphone controls via MPRIS2 (`org.mpris.MediaPlayer2.vicetune`):
  Play/Pause/Next/Previous/Stop/Seek and track metadata for desktop widgets and panels;
- opening links via `xdg-open` and folder picking via `zenity`/`kdialog`;
- Discord Rich Presence via Unix sockets (`$XDG_RUNTIME_DIR`/`$TMPDIR`/`/tmp`).

## Limitations

- Canvas video (MP4) is not decoded yet (stub instead of Windows Media Foundation);
- Widevine / MP4 video tracks are not supported;
- CI packages are built on Ubuntu 24.04 (glibc ≥ 2.39); local builds require the glibc of the build distribution.
