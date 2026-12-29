# What Oxbow needs to build, test and bundle on Linux. Ubuntu 22.04, because an AppImage only runs on systems with
# a glibc at least as new as the one it was built on. Used through scripts/linux/run.sh.
FROM ubuntu:22.04

# Installing tzdata would otherwise wait for an answer to which time zone this is.
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
  build-essential ca-certificates curl file git patchelf pkg-config xz-utils \
  libayatana-appindicator3-dev libgtk-3-dev librsvg2-dev libssl-dev libwebkit2gtk-4.1-dev libxdo-dev \
  dbus-x11 gnome-keyring imagemagick libsecret-tools socat tzdata xauth xvfb

ENV NODE_VERSION=24.15.0
RUN arch="$(dpkg --print-architecture | sed 's/amd64/x64/')" && \
  curl -fsSL "https://nodejs.org/dist/v$NODE_VERSION/node-v$NODE_VERSION-linux-$arch.tar.xz" | \
  tar -xJ --strip-components=1 -C /usr/local

ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --component clippy,rustfmt --default-toolchain 1.99.1

# linuxdeploy, which Tauri downloads to bundle the AppImage, is itself an AppImage, and containers have no FUSE.
ENV APPIMAGE_EXTRACT_AND_RUN=1

# Tauri uses this plugin if it is already here. The AppImage magic bytes in the ELF header stop it from running under
# emulation (x64 on an Apple silicon Mac), and clearing them changes nothing else.
RUN plugin=/root/.cache/tauri/linuxdeploy-plugin-appimage.AppImage && mkdir -p "$(dirname "$plugin")" && \
  curl -fsSL -o "$plugin" "https://github.com/linuxdeploy/linuxdeploy-plugin-appimage/releases/download/continuous/linuxdeploy-plugin-appimage-$(uname -m).AppImage" && \
  printf '\0\0\0' | dd of="$plugin" bs=1 seek=8 conv=notrunc 2>/dev/null && chmod +x "$plugin"
