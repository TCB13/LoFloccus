#!/bin/sh
# Builds target/release/LoFloccus.app and zips it, ready to attach to a release.
#
#   make-app.sh              for this Mac
#   UNIVERSAL=1 make-app.sh  one program for Apple silicon and Intel Macs
#                            (needs: rustup target add aarch64-apple-darwin x86_64-apple-darwin)
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"
if [ "${UNIVERSAL:-}" = 1 ]; then
    cargo build --release --target aarch64-apple-darwin
    cargo build --release --target x86_64-apple-darwin
    mkdir -p target/release
    lipo -create -output target/release/LoFloccus \
        target/aarch64-apple-darwin/release/LoFloccus \
        target/x86_64-apple-darwin/release/LoFloccus
else
    cargo build --release
fi

app=target/release/LoFloccus.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp packaging/macos/Info.plist "$app/Contents/"
cp target/release/LoFloccus "$app/Contents/MacOS/"
cp assets/icon.icns "$app/Contents/Resources/"
cp ../LICENSE "$app/Contents/Resources/"
# The Inter font is inside the program; its licence must travel with it.
cp assets/fonts/Inter-OFL.txt "$app/Contents/Resources/"

# Release names have dashes, no dots: LoFloccus-1-2-5-macOS.zip
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1 | tr . -)
zip=target/release/LoFloccus-$version-macOS.zip
rm -f "$zip"
# ditto keeps what a plain zip would lose from an app bundle.
ditto -c -k --keepParent "$app" "$zip"

echo "Built $root/$app"
echo "Packaged $root/$zip"
