#!/usr/bin/env sh
set -e
cd "$(dirname "$0")"

if [ ! -x ./yt-dz ]; then
    if command -v cargo >/dev/null 2>&1; then
        echo "Сборка yt-dz..."
        cargo build --release --manifest-path app/Cargo.toml
        cp app/target/release/yt-dz ./yt-dz
        chmod +x ./yt-dz
    else
        echo "Нет ./yt-dz и cargo. Установите Rust: https://rustup.rs" >&2
        exit 1
    fi
fi

exec ./yt-dz "$@"
