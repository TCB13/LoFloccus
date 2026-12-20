#!/bin/sh
# Builds target/release/LoFloccus-<version>-Linux-<x64|arm64>.tar.gz, ready to
# attach to a release. Unpack it and run install.sh to install for one user.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
cargo build --release

case $(uname -m) in
    x86_64) arch=x64 ;;
    aarch64) arch=arm64 ;;
    *) echo "Unsupported processor: $(uname -m)" >&2; exit 1 ;;
esac

# Release names have dashes, no dots: LoFloccus-1-2-5-Linux-x64.tar.gz
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1 | tr . -)
name=LoFloccus-$version-Linux-$arch
stage=target/release/$name

rm -rf "$stage"
mkdir -p "$stage"
cp target/release/LoFloccus packaging/linux/install.sh packaging/linux/lofloccus.desktop "$stage/"
cp -R packaging/linux/icons "$stage/"
cp ../LICENSE assets/fonts/Inter-OFL.txt "$stage/"
chmod +x "$stage/LoFloccus" "$stage/install.sh"

tar -C target/release -czf "target/release/$name.tar.gz" "$name"
rm -rf "$stage"

echo "Packaged $root/target/release/$name.tar.gz"
