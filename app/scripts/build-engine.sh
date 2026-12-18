#!/bin/sh
# Builds the engine's status reader and disk analyzer from this repo's source as the app's sidecars.
set -eu
cd "$(dirname "$0")/../.."
out=app/src-tauri/binaries
mkdir -p "$out"
for tool in status analyze; do
    CGO_ENABLED=1 GOARCH=arm64 go build -trimpath -ldflags="-s -w" -o "$out/cleanflow-$tool-aarch64-apple-darwin" ./cmd/$tool
    CGO_ENABLED=1 GOARCH=amd64 go build -trimpath -ldflags="-s -w" -o "$out/cleanflow-$tool-x86_64-apple-darwin" ./cmd/$tool
    lipo -create -output "$out/cleanflow-$tool-universal-apple-darwin" "$out/cleanflow-$tool-aarch64-apple-darwin" "$out/cleanflow-$tool-x86_64-apple-darwin"
done
