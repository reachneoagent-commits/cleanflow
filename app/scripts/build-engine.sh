#!/bin/sh
# Builds the engine's status reader from this repo's own source (cmd/status) as the app's sidecar.
set -eu
cd "$(dirname "$0")/../.."
out=app/src-tauri/binaries
mkdir -p "$out"
CGO_ENABLED=1 GOARCH=arm64 go build -trimpath -ldflags="-s -w" -o "$out/cleanflow-status-aarch64-apple-darwin" ./cmd/status
CGO_ENABLED=1 GOARCH=amd64 go build -trimpath -ldflags="-s -w" -o "$out/cleanflow-status-x86_64-apple-darwin" ./cmd/status
lipo -create -output "$out/cleanflow-status-universal-apple-darwin" "$out"/cleanflow-status-aarch64-apple-darwin "$out"/cleanflow-status-x86_64-apple-darwin
