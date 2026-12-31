#!/bin/bash
# Compila el servidor para Linux desde Windows y deja el paquete en la carpeta indicada. Uso: bash compilar.sh CARPETA
# Hace falta CARGO_TARGET_DIR y, una vez: rustup target add x86_64-unknown-linux-musl --toolchain 1.77-x86_64-pc-windows-msvc
set -euo pipefail
: "${CARGO_TARGET_DIR:?Falta CARGO_TARGET_DIR (Trabajo/_build/motor)}"
SAL="$(mkdir -p "$1" && cd "$1" && pwd)"
L="$(cd "$(dirname "$0")" && pwd)"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_RUSTFLAGS="-C link-self-contained=yes -C linker-flavor=ld.lld"
cd "$L/../.."
cargo build --locked --release -p rp-online --bin servidor-online --target x86_64-unknown-linux-musl
cp "$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/release/servidor-online" "$L"/instalar.sh "$L"/reloaded-online.service "$L"/reloaded-online.socket "$SAL"/
tar -C "$SAL" --owner=0 --group=0 --mode=755 -czf "$SAL/servidor-linux.tar.gz" servidor-online instalar.sh reloaded-online.service reloaded-online.socket
sha256sum "$SAL/servidor-linux.tar.gz"
