#!/usr/bin/env bash
set -euo pipefail
version=2.0.16
cache=${XDG_CACHE_HOME:-$HOME/.cache}/magic-world
target=${FORGE_HOME:-$cache/forge-$version}
jar="forge-gui-desktop-$version-jar-with-dependencies.jar"
if [[ -f "$target/$jar" && -f "$target/res/cardsfolder/cardsfolder.zip" ]]; then
  echo "Forge is installed at $target"
  exit 0
fi
mkdir -p "$(dirname "$target")"
stage=$(mktemp -d "$(dirname "$target")/.forge-install.XXXXXXXX")
trap 'rm -r -- "$stage"' EXIT
curl -fLsS --retry 3 --max-time 900 \
  "https://github.com/Card-Forge/forge/releases/download/forge-$version/forge-installer-$version.tar.bz2" -o "$stage/archive"
echo "feb1338c2f4a8c62e9289b6270caa7fcc38f2441d5ec4d7cff237c2c1a3b15d0  $stage/archive" | sha256sum -c -
mkdir "$stage/app"
tar -xjf "$stage/archive" -C "$stage/app" "$jar" res LICENSE.txt
mv -T "$stage/app" "$target"
