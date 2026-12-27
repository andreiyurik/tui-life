#!/usr/bin/env bash
set -euo pipefail

version=0.9.19
checksum=0605fc5730ecfbd6a115ae339e1a149c03f6f65df0e3b47304d502f3110d90f3
archive="opentui-native-v${version}-linux-x64.zip"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
destination="$root/vendor/opentui-native"
download="$(mktemp -d)"
trap 'rm -r "$download"' EXIT

curl --fail --location --silent --show-error \
  --output "$download/$archive" \
  "https://github.com/anomalyco/opentui/releases/download/v${version}/${archive}"
echo "$checksum  $download/$archive" | sha256sum --check --quiet
mkdir -p "$destination"
unzip -q -o "$download/$archive" -d "$destination"
echo "OpenTUI ${version} is ready in $destination"
