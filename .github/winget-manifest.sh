#!/usr/bin/env bash
# Writes the winget-pkgs manifests of one release from the templates in winget/.
# Komac cannot read the setups of Inno Setup 7.1, so the release workflow and
# docs/winget.md submit these files with `komac submit` instead of analysing the setup.
set -euo pipefail

if [ "$#" -ne 3 ]; then
  echo "usage: winget-manifest.sh <version> <SHA256SUMS> <output folder>" >&2
  exit 2
fi
version=$1
sums=$2
output=$3
templates="$(cd "$(dirname "$0")/.." && pwd)/winget"
setup="Dongleless-Setup-$version.exe"

hash=$(awk -v setup="$setup" '$2 == setup { print toupper($1) }' "$sums")
if ! [[ $hash =~ ^[0-9A-F]{64}$ ]]; then
  echo "::error::$sums has no SHA-256 line for $setup" >&2
  exit 1
fi
template_version=$(sed -n 's/^PackageVersion: //p' "$templates/Aeternus.Dongleless.yaml")

mkdir -p "$output"
for template in "$templates"/*.yaml; do
  sed -e '/^# Template of/d' -e '/^# InstallerSha256/d' \
    -e "s/${template_version//./\\.}/$version/g" \
    -e "s/^\( *InstallerSha256:\) .*/\1 $hash/" \
    "$template" > "$output/$(basename "$template")"
done
