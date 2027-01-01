#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
root="$PWD"
target=$(rustc -vV | sed -n 's/^host: //p')

case "$target" in
    x86_64-unknown-linux-gnu|aarch64-unknown-linux-gnu) ;;
    *) echo "Unsupported target: $target" >&2; exit 1 ;;
esac

cargo build --release --locked --workspace \
    --target "$target" --target-dir "$root/target"

bin="$root/target/$target/release"
out="$root/target/release-artifacts/$target"
archive="xpm-$target.tar.gz"

"$bin/xpm" --version
"$bin/xpm" --help >/dev/null

mkdir -p "$out"

tar -czf "$out/$archive" \
    -C "$bin" xpm \
    -C "$root" LICENSE README.md etc/xpm.conf.example

cd "$out"
sha256sum "$archive" > "$archive.sha256"
sha256sum -c "$archive.sha256"
tar -tzf "$archive"
