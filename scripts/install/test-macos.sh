#!/bin/bash
# SPDX-License-Identifier: AGPL-3.0-only
# Only run on a disposable GitHub-hosted Mac. Never touch an existing installation.
set -euo pipefail
[[ ${GITHUB_ACTIONS:-} == true && ${RUNNER_ENVIRONMENT:-} == github-hosted && $(uname -s) == Darwin && $EUID -ne 0 ]] || exit 2
app="$HOME/Applications/Qitu.app"
data="$HOME/Library/Application Support/Qitu"
pkg="$PWD/dist/Qitu-macOS-Universal.pkg"
[[ ! -e "$app" && ! -L "$app" && ! -e /Applications/Qitu.app && ! -L /Applications/Qitu.app ]]
[[ ! -e "$data" && ! -L "$data" ]]
test -f "$pkg"
sandbox=$(mktemp -d "$RUNNER_TEMP/qitu.XXXXXXXX")
sandbox=$(cd "$sandbox" && pwd -P)
pid=''
cleanup() {
  [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || :
  rm -rf "$sandbox"
}
trap cleanup EXIT
if [[ $# == 0 ]]; then
  expected=dist/.build/macos/Qitu
  pkgutil --expand "$pkg" "$sandbox/expanded"
elif [[ $# == 1 && $1 == --artifact && $(uname -m) == arm64 ]]; then
  # Recompute the exact release allowlist before unpacking the downloaded package.
  (
    cd dist
    shasum -a 256 LICENSE Qitu-source.zip Qitu-macOS-Universal.pkg Qitu-macOS-THIRD-PARTY.txt |
      cmp SHA256SUMS -
  )
  pkgutil --expand-full "$pkg" "$sandbox/expanded"
  expected="$sandbox/expanded/Qitu.pkg/Payload/Qitu.app/Contents/MacOS/Qitu"
else
  exit 2
fi
[[ -f "$expected" && ! -L "$expected" ]]
xml="$sandbox/expanded/Distribution"
test "$(xmllint --xpath 'string(//domains/@enable_currentUserHome)' "$xml")" = true
test "$(xmllint --xpath 'string(//domains/@enable_localSystem)' "$xml")" = false
test "$(xmllint --xpath 'string(//domains/@enable_anywhere)' "$xml")" = false
uuidgen > "$sandbox/sentinel"
mkdir "$data"
cp "$sandbox/sentinel" "$data/keep.txt"
for pass in install update; do
  /usr/sbin/installer -pkg "$pkg" -target CurrentUserHomeDirectory
  test -d "$app" && test ! -L "$app"
  test ! -e /Applications/Qitu.app
  test "$(stat -f %u "$app")" = "$(id -u)"
  codesign --verify --strict --all-architectures "$app"
  bin="$app/Contents/MacOS/Qitu"
  lipo "$bin" -verify_arch arm64 x86_64
  cmp "$expected" "$bin"
  for f in LICENSE Qitu-source.zip Qitu-macOS-THIRD-PARTY.txt; do
    cmp "dist/$f" "$app/Contents/Resources/$f"
  done
  cmp "$sandbox/sentinel" "$data/keep.txt"
done

# Check the window for this exact PID without taking a screenshot.
clang -x objective-c -fobjc-arc -framework Cocoa -o "$sandbox/check-window" - <<'CHECK'
#import <Cocoa/Cocoa.h>
int main(int argc, char **argv) {
  @autoreleasepool {
    if (argc != 2) return 2;
    int pid = atoi(argv[1]);
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID));
    for (NSDictionary *window in windows) {
      if ([window[@"kCGWindowOwnerPID"] intValue] != pid || [window[@"kCGWindowLayer"] intValue] != 0) continue;
      NSDictionary *bounds = window[@"kCGWindowBounds"];
      if ([bounds[@"Width"] intValue] >= 320 && [bounds[@"Height"] intValue] >= 200) return 0;
    }
    return 1;
  }
}
CHECK
export TMPDIR="$sandbox/tmp"
mkdir "$TMPDIR"
export QITU_DATA_DIR="$sandbox/profile"
"$bin" --demo >"$sandbox/startup.log" 2>&1 &
pid=$!
visible=no
for ((i=0; i<120; i++)); do
  kill -0 "$pid" 2>/dev/null || { cat "$sandbox/startup.log"; exit 1; }
  if compgen -G "$TMPDIR/Qitu-demo-*/Qitu.library/qitu.json" >/dev/null && "$sandbox/check-window" "$pid"; then
    visible=yes
    break
  fi
  sleep 0.25
done
[[ "$visible" == yes ]] || { cat "$sandbox/startup.log"; exit 1; }
sleep 1
kill -0 "$pid"
"$sandbox/check-window" "$pid"
compgen -G "$TMPDIR/Qitu-demo-*/Qitu.library/qitu.json" >/dev/null
echo "已在 $(uname -m) 上打开示例库并确认栖图窗口可见。"
kill "$pid"
wait "$pid" || :
pid=''
[[ -d "$app" && ! -L "$app" ]] && rm -rf "$app"
test ! -e "$app"
cmp "$sandbox/sentinel" "$data/keep.txt"
rm "$data/keep.txt"
rmdir "$data"
echo '通过当前用户安装、重复安装、双架构校验、卸载与数据保留测试。'
