#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# Smoke test a locally built, trusted release without touching the CI user's profile.
set -eu
dir=${1:?usage: sh scripts/install/test-linux.sh /absolute/dist}
case "$dir" in /*) ;; *) exit 2 ;; esac
archive="$dir/Qitu-Linux-x86_64.tar.gz"
setup="$dir/Qitu-Linux-x86_64-Setup.run"
sandbox=$(mktemp -d)
trap 'rm -rf -- "$sandbox"' EXIT
trap 'exit 1' HUP INT TERM
unset DISPLAY WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS QITU_DATA_DIR TAR_OPTIONS GZIP
export HOME="$sandbox/home"
export XDG_DATA_HOME="$HOME/用户数据 100%" XDG_CONFIG_HOME="$HOME/settings"
export XDG_CACHE_HOME="$HOME/cache" XDG_STATE_HOME="$HOME/state"
app="$XDG_DATA_HOME/qitu-desktop"
entry="$XDG_DATA_HOME/applications/io.github.LingYiCode.Qitu.desktop"
library="$XDG_DATA_HOME/Qitu/Qitu.library"
mkdir -p "$library"
echo original > "$library/keep"
echo preferences > "$XDG_DATA_HOME/Qitu/settings.json"
sh "$setup" --verify
tail -c "$(wc -c < "$archive")" -- "$setup" | cmp - "$archive"
for pass in install update; do
  sh "$setup" --yes
  test -x "$app/Qitu"
  test -x "$app/uninstall.sh"
  test -f "$entry"
  for f in Qitu Qitu.svg LICENSE README.md Qitu-source.zip Qitu-Linux-THIRD-PARTY.txt; do
    tar -xOzf "$archive" "Qitu/$f" | cmp - "$app/$f"
  done
done
echo unrelated > "$app/keep"
sh "$app/uninstall.sh" --yes
test ! -e "$entry"
test ! -L "$entry"
test ! -e "$app/Qitu"
test "$(cat "$app/keep")" = unrelated
test "$(cat "$library/keep")" = original
test "$(cat "$XDG_DATA_HOME/Qitu/settings.json")" = preferences
