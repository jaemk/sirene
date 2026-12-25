#!/usr/bin/env bash
# Build the GNU editor binary in an Ubuntu 22.04 container and copy it to OUT (LINUXP-6). A binary
# needs the glibc it was linked with, so the image sets the oldest glibc the release runs on (2.35,
# LINUXP-4), whatever the host has. Needs Docker and a host toolchain, which the container uses.
#
#   bin/linux-build.sh ARCH OUT
set -euo pipefail

if [ "$#" -ne 2 ]; then
    echo "usage: $0 ARCH OUT" >&2
    exit 2
fi
arch="$1"
out="$2"
case "$arch" in
    x86_64|aarch64) ;;
    *)
        echo "unsupported Linux package architecture: $arch" >&2
        exit 1
        ;;
esac
if [ "$(uname -sm)" != "Linux $arch" ]; then
    echo "build the $arch binary on $arch Linux, not $(uname -sm)" >&2
    exit 1
fi

root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
# The toolchain rust-toolchain.toml or RUSTUP_TOOLCHAIN selects. Rust's own binaries run on older
# glibcs than the image's.
toolchain="$(cd -- "$root" && rustc --print sysroot)"
registry="${CARGO_HOME:-$HOME/.cargo}/registry"
# Not the host's target directory: build scripts and proc macros linked with a newer glibc would
# not load in the container.
target=target/linux-build
mkdir -p "$registry" "$root/$target"

# The multi-architecture digest of ubuntu:22.04.
base=ubuntu:22.04@sha256:f8094bc50f643efc04935a4bc01e4050c7e117cfaefc6653c8215aa876f7762f
image=sirene-linux-build
docker build --tag "$image" - <<DOCKERFILE
FROM $base
RUN apt-get -o Acquire::Retries=3 update \
    && DEBIAN_FRONTEND=noninteractive apt-get -o Acquire::Retries=3 install -y \
        --no-install-recommends build-essential ca-certificates pkg-config \
        libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
        libfontconfig1-dev libfreetype-dev libvulkan-dev \
    && install -dm777 /cargo
DOCKERFILE

# cargo-auditable embeds the dependency list in the binary (WORKSP-8). It is built here too, for the
# image's glibc. The last command proves that the binary starts on that glibc.
docker run --rm --user "$(id -u):$(id -g)" \
    --volume "$root:/work" --workdir /work \
    --volume "$toolchain:/rust:ro" --volume "$registry:/cargo/registry" \
    --env HOME=/tmp --env CARGO_HOME=/cargo --env "CARGO_TARGET_DIR=/work/$target" \
    --env "PATH=/tmp/tools/bin:/rust/bin:/usr/bin:/bin" \
    --env CARGO_TERM_COLOR --env CARGO_BUILD_JOBS \
    "$image" bash -euc '
        cargo install cargo-auditable --version 0.7.8 --locked --root /tmp/tools
        cargo auditable build --release --locked --package sirene
        "$CARGO_TARGET_DIR/release/sirene" --version'

mkdir -p "$(dirname -- "$out")"
cp -- "$root/$target/release/sirene" "$out"
