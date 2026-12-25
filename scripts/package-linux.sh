#!/bin/bash
# Builds Linux release assets (deb, rpm, Arch package, AppImage, tar.gz and a
# raw binary for the in-app updater). Works on Ubuntu/Debian runners.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${VERSION:-$(grep '^version = "' "$ROOT/Cargo.toml" | head -1 | cut -d'"' -f2)}"
GLIBC_MIN="${GLIBC_MIN:-2.39}"
TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
BIN="${1:-$TARGET/release/ViceTune}"
CLI="${2:-$TARGET/release/vicetune-cli}"
OUT="${OUT:-$ROOT/dist/linux}"

test -f "$BIN" || { echo "missing binary: $BIN"; exit 1; }
test -f "$CLI" || { echo "missing CLI: $CLI"; exit 1; }
mkdir -p "$OUT"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
COMMON="$WORK/common"
mkdir -p "$COMMON/usr/bin" "$COMMON/usr/share/applications" \
         "$COMMON/usr/share/icons/hicolor/512x512/apps" \
         "$COMMON/usr/share/doc/vicetune"

install -m 755 "$BIN" "$COMMON/usr/bin/ViceTune"
install -m 755 "$CLI" "$COMMON/usr/bin/vicetune-cli"
strip --strip-unneeded "$COMMON/usr/bin/ViceTune" "$COMMON/usr/bin/vicetune-cli" 2>/dev/null || true
install -m 755 "$COMMON/usr/bin/ViceTune" "$OUT/ViceTune-${VERSION}-linux-x86_64"
install -m 644 "$ROOT/assets/vicetune_logo.png" "$COMMON/usr/share/icons/hicolor/512x512/apps/vicetune.png"
install -m 644 "$ROOT/README.md" "$COMMON/usr/share/doc/vicetune/README.md"
install -m 644 "$ROOT/LINUX.md" "$COMMON/usr/share/doc/vicetune/LINUX.md"
install -m 644 "$ROOT/LICENSE" "$COMMON/usr/share/doc/vicetune/LICENSE"
if [ -f "$ROOT/crates/vicetune-core/src/playplay/data/NOTICE.md" ]; then
    install -m 644 "$ROOT/crates/vicetune-core/src/playplay/data/NOTICE.md" "$COMMON/usr/share/doc/vicetune/PLAYPLAY_NOTICE.md"
fi

cat > "$COMMON/usr/share/applications/vicetune.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=ViceTune
GenericName=Music Player
Comment=Independent Spotify client
Exec=ViceTune
Icon=vicetune
Terminal=false
Categories=AudioVideo;Audio;Player;
Keywords=music;spotify;player;streaming;
StartupNotify=true
EOF

cat > "$COMMON/usr/share/doc/vicetune/copyright" <<EOF
ViceTune ${VERSION}
Copyright (c) 2026 ViceTune contributors

MIT License (full text in /usr/share/doc/vicetune/LICENSE)

Third-party notices:
The compiled binary embeds PlayPlay clean-room resources derived from
SpotiRip-Lossless (https://github.com/mcbabel/SpotiRip-Lossless), licensed
CC BY-NC-SA 4.0 (https://creativecommons.org/licenses/by-nc-sa/4.0/).
See PLAYPLAY_NOTICE.md.
EOF

# Debian / Ubuntu
cp -a "$COMMON" "$WORK/deb"
mkdir -p "$WORK/deb/DEBIAN"
SIZE=$(du -sk "$COMMON" | cut -f1)
cat > "$WORK/deb/DEBIAN/control" <<EOF
Package: vicetune
Version: ${VERSION}
Section: sound
Priority: optional
Architecture: amd64
Maintainer: ViceTune <vicetune@localhost>
Installed-Size: ${SIZE}
Depends: libc6 (>= ${GLIBC_MIN}), libasound2t64, libssl3t64, libgcc-s1, libzstd1, zlib1g, libxkbcommon0, libx11-6, libwayland-client0, libvulkan1
Recommends: xdg-utils, zenity | kdialog, mesa-vulkan-drivers
Description: Independent Spotify client with Liquid Glass UI
 ViceTune is a native Spotify client built in Rust with its own playback engine.
 It supports browsing, search, library, playlists, queue/autoplay, lyrics,
 equalizer with effects, local files and Discord Rich Presence.
EOF
dpkg-deb --build --root-owner-group "$WORK/deb" "$OUT/vicetune_${VERSION}_amd64.deb" >/dev/null

# RPM
mkdir -p "$WORK/rpm-src/vicetune-${VERSION}" "$WORK/rpmbuild/SPECS" "$WORK/rpmbuild/SOURCES"
cp -a "$COMMON/." "$WORK/rpm-src/vicetune-${VERSION}/"
tar -C "$WORK/rpm-src" -czf "$WORK/rpmbuild/SOURCES/vicetune-${VERSION}.tar.gz" "vicetune-${VERSION}"
cat > "$WORK/rpmbuild/SPECS/vicetune.spec" <<EOF
%global debug_package %{nil}
Name: vicetune
Version: ${VERSION}
Release: 1
Summary: Independent Spotify client with Liquid Glass UI
License: MIT AND CC-BY-NC-SA-4.0
BuildArch: x86_64
Source0: %{name}-%{version}.tar.gz
Requires: glibc >= ${GLIBC_MIN}, alsa-lib, openssl-libs, libgcc, zstd, zlib, libxkbcommon, libX11, wayland-client, vulkan-loader
%description
ViceTune is a native Spotify client built in Rust with its own playback engine.
It supports browsing, search, library, playlists, queue/autoplay, lyrics,
equalizer with effects, local files and Discord Rich Presence.
%prep
%setup -q
%build
%install
mkdir -p %{buildroot}/usr/bin %{buildroot}/usr/share/applications %{buildroot}/usr/share/icons/hicolor/512x512/apps %{buildroot}/usr/share/doc/vicetune
install -m 0755 usr/bin/ViceTune %{buildroot}/usr/bin/ViceTune
install -m 0755 usr/bin/vicetune-cli %{buildroot}/usr/bin/vicetune-cli
install -m 0644 usr/share/applications/vicetune.desktop %{buildroot}/usr/share/applications/vicetune.desktop
install -m 0644 usr/share/icons/hicolor/512x512/apps/vicetune.png %{buildroot}/usr/share/icons/hicolor/512x512/apps/vicetune.png
cp -a usr/share/doc/vicetune/. %{buildroot}/usr/share/doc/vicetune/
%files
/usr/bin/ViceTune
/usr/bin/vicetune-cli
/usr/share/applications/vicetune.desktop
/usr/share/icons/hicolor/512x512/apps/vicetune.png
/usr/share/doc/vicetune
%changelog
* Sun Dec 20 2026 ViceTune <vicetune@localhost> - ${VERSION}-1
- ViceTune ${VERSION}
EOF
rpmbuild --define "_topdir $WORK/rpmbuild" -bb "$WORK/rpmbuild/SPECS/vicetune.spec" > "$WORK/rpmbuild.log" 2>&1 || { tail -60 "$WORK/rpmbuild.log"; exit 1; }
cp "$(find "$WORK/rpmbuild/RPMS" -name '*.rpm' | head -1)" "$OUT/vicetune-${VERSION}-1.x86_64.rpm"

# Portable tar.gz
mkdir -p "$WORK/tar/vicetune-${VERSION}-linux-x86_64"
cp "$COMMON/usr/bin/ViceTune" "$COMMON/usr/bin/vicetune-cli" "$ROOT/assets/vicetune_logo.png" \
   "$ROOT/README.md" "$ROOT/LINUX.md" "$ROOT/LICENSE" "$COMMON/usr/share/doc/vicetune/copyright" \
   "$WORK/tar/vicetune-${VERSION}-linux-x86_64/"
if [ -f "$COMMON/usr/share/doc/vicetune/PLAYPLAY_NOTICE.md" ]; then
    cp "$COMMON/usr/share/doc/vicetune/PLAYPLAY_NOTICE.md" "$WORK/tar/vicetune-${VERSION}-linux-x86_64/"
fi
cat > "$WORK/tar/vicetune-${VERSION}-linux-x86_64/install.sh" <<'EOF'
#!/bin/sh
set -eu
DIR="$(cd "$(dirname "$0")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin"
DATA="${XDG_DATA_HOME:-$PREFIX/share}"
mkdir -p "$BIN" "$DATA/applications" "$DATA/icons/hicolor/512x512/apps"
install -m 755 "$DIR/ViceTune" "$BIN/ViceTune"
install -m 755 "$DIR/vicetune-cli" "$BIN/vicetune-cli"
install -m 644 "$DIR/vicetune_logo.png" "$DATA/icons/hicolor/512x512/apps/vicetune.png"
cat > "$DATA/applications/vicetune.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=ViceTune
Comment=Independent Spotify client
Exec="$BIN/ViceTune"
Icon=vicetune
Terminal=false
Categories=AudioVideo;Audio;Player;
StartupNotify=true
DESKTOP
chmod 644 "$DATA/applications/vicetune.desktop"
echo "Installed: $BIN/ViceTune"
EOF
chmod 755 "$WORK/tar/vicetune-${VERSION}-linux-x86_64/ViceTune" "$WORK/tar/vicetune-${VERSION}-linux-x86_64/vicetune-cli" "$WORK/tar/vicetune-${VERSION}-linux-x86_64/install.sh"
tar -C "$WORK/tar" -czf "$OUT/vicetune-${VERSION}-linux-x86_64.tar.gz" "vicetune-${VERSION}-linux-x86_64"

# AppImage
APPDIR="$WORK/AppDir"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/icons/hicolor/512x512/apps" "$APPDIR/usr/share/doc/vicetune"
cp -a "$COMMON/." "$APPDIR/"
cp "$COMMON/usr/share/applications/vicetune.desktop" "$APPDIR/vicetune.desktop"
cp "$ROOT/assets/vicetune_logo.png" "$APPDIR/vicetune.png"
cp "$ROOT/assets/vicetune_logo.png" "$APPDIR/.DirIcon"
printf '#!/bin/sh\nset -e\nHERE="$(dirname "$(readlink -f "$0")")"\nexec "$HERE/usr/bin/ViceTune" "$@"\n' > "$APPDIR/AppRun"
chmod 755 "$APPDIR/AppRun"
TOOLS="${TOOLS:-$ROOT/dist/.cache-tools}"
mkdir -p "$TOOLS"
APPIMAGETOOL="${APPIMAGETOOL:-$TOOLS/appimagetool-x86_64.AppImage}"
if [ ! -x "$APPIMAGETOOL" ]; then
    curl -L --fail --retry 3 -m 180 -o "$APPIMAGETOOL" \
        "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
    chmod +x "$APPIMAGETOOL"
fi
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGETOOL" --no-appstream "$APPDIR" "$OUT/ViceTune-${VERSION}-x86_64.AppImage" > "$WORK/appimagetool.log" 2>&1 || { cat "$WORK/appimagetool.log"; exit 1; }

# Arch Linux
AROOT="$WORK/arch"
mkdir -p "$AROOT/usr/bin" "$AROOT/usr/share/applications" "$AROOT/usr/share/icons/hicolor/512x512/apps" "$AROOT/usr/share/doc/vicetune"
cp "$COMMON/usr/bin/ViceTune" "$COMMON/usr/bin/vicetune-cli" "$AROOT/usr/bin/"
cp "$COMMON/usr/share/applications/vicetune.desktop" "$AROOT/usr/share/applications/"
cp "$COMMON/usr/share/icons/hicolor/512x512/apps/vicetune.png" "$AROOT/usr/share/icons/hicolor/512x512/apps/"
cp -a "$COMMON/usr/share/doc/vicetune/." "$AROOT/usr/share/doc/vicetune/"
BUILDDATE=$(date +%s)
SIZE=$(du -sb "$AROOT" | cut -f1)
cat > "$AROOT/.PKGINFO" <<EOF
# Generated by package script
pkgname = vicetune
pkgbase = vicetune
pkgver = ${VERSION}-1
pkgdesc = Independent Spotify client with Liquid Glass UI
builddate = ${BUILDDATE}
packager = ViceTune <vicetune@localhost>
size = ${SIZE}
arch = x86_64
license = MIT
license = CC-BY-NC-SA-4.0
depend = glibc>=${GLIBC_MIN}
depend = alsa-lib
depend = openssl
depend = gcc-libs
depend = zstd
depend = zlib
depend = libxkbcommon
depend = libx11
depend = wayland
depend = vulkan-icd-loader
optdepend = xdg-utils: open links in browser
optdepend = zenity: folder picker
optdepend = kdialog: folder picker
optdepend = mesa: software Vulkan fallback
EOF
cat > "$AROOT/.BUILDINFO" <<EOF
format = 2
pkgname = vicetune
pkgbase = vicetune
pkgver = ${VERSION}-1
pkgarch = x86_64
packager = ViceTune <vicetune@localhost>
builddate = ${BUILDDATE}
builddir = /build
EOF
(cd "$AROOT" && LC_ALL=C.UTF-8 bsdtar --format=mtree --options='!all,use-set,type,uid,gid,mode,time,size,md5,sha256,link' --uid 0 --gid 0 -czf "$WORK/mtree" .)
mv "$WORK/mtree" "$AROOT/.MTREE"
tar --zstd --numeric-owner --owner=0 --group=0 -cf "$OUT/vicetune-${VERSION}-1-x86_64.pkg.tar.zst" -C "$AROOT" .PKGINFO .BUILDINFO .MTREE usr

(
  cd "$OUT"
  sha256sum "vicetune_${VERSION}_amd64.deb" \
            "vicetune-${VERSION}-1.x86_64.rpm" \
            "vicetune-${VERSION}-1-x86_64.pkg.tar.zst" \
            "vicetune-${VERSION}-linux-x86_64.tar.gz" \
            "ViceTune-${VERSION}-x86_64.AppImage" \
            "ViceTune-${VERSION}-linux-x86_64" > SHA256SUMS.txt
)
ls -lh "$OUT" | tail -12
