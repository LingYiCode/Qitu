#!/bin/sh
# SPDX-License-Identifier: AGPL-3.0-only
# linux.mjs appends the original release archive immediately after this script.
set -eu
umask 077
unset CDPATH TAR_OPTIONS GZIP
version='@VERSION@'
files='@FILES@'
checksum='@SHA256@'
payload=@PAYLOAD_LINE@
mode=install
action="$mode"
yes=no
console=no
for arg do
  case "$arg" in
    --yes) yes=yes ;;
    --uninstall) action=uninstall ;;
    --verify) action=verify ;;
    --console) console=yes ;;
    -h|--help)
      echo "栖图 Qitu $version · Linux x86_64"
      echo "安装或更新    sh Qitu-Linux-x86_64-Setup.run"
      echo "卸载程序      加 --uninstall，保留素材库和偏好设置"
      echo "校验内置包    加 --verify"
      echo "终端交互      加 --console，明确同意可用 --yes 跳过确认"
      exit 0 ;;
    *) echo "未知选项 $arg，请使用 --help。" >&2; exit 2 ;;
  esac
done

gui=
if [ "$yes" = no ] && [ "$console" = no ] && [ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
  if command -v zenity >/dev/null 2>&1; then gui=zenity
  elif command -v kdialog >/dev/null 2>&1; then gui=kdialog
  elif [ ! -t 0 ] && command -v xdg-terminal-exec >/dev/null 2>&1; then
    exec xdg-terminal-exec /bin/sh "$0" "$@" --console
  elif [ ! -t 0 ] && command -v x-terminal-emulator >/dev/null 2>&1; then
    exec x-terminal-emulator -e /bin/sh "$0" "$@" --console
  fi
fi

message() {
  case "$gui" in
    zenity) zenity "--$1" --no-markup --width=420 --title="栖图 Qitu" --text="$2" --ok-label="确定" || : ;;
    kdialog)
      kind=--msgbox
      if [ "$1" = error ]; then kind=--error; fi
      kdialog --title "栖图 Qitu" "$kind" "$2" || : ;;
  esac
  printf '%s\n' "$2"
}
fail() { message error "$1" >&2; exit 1; }

confirm() {
  [ "$yes" = no ] || return 0
  case "$gui" in
    zenity)
      zenity --question --no-markup --default-cancel --width=440 \
        --title="栖图 Qitu" --text="$2" --ok-label="$1" --cancel-label="取消" || exit 0 ;;
    kdialog)
      kdialog --title "栖图 Qitu" --yesno "$2" --yes-label "$1" --no-label "取消" || exit 0 ;;
    *)
      printf '%s\n确认%s？[y/N] ' "$2" "$1"
      IFS= read -r reply || fail "请在终端运行，或使用 --yes 明确确认。"
      case "$reply" in y|Y|[Yy][Ee][Ss]|是) ;; *) echo "已取消。"; exit 0 ;; esac ;;
  esac
}

verify() {
  actual=$(sha256sum)
  [ "${actual%% *}" = "$checksum" ] || fail "内置的栖图发布包校验失败，请重新下载安装文件。"
}
if [ "$action" = verify ]; then
  tail -n +"$payload" -- "$0" | verify
  message info "栖图 $version 内置发布包校验通过。"
  exit 0
fi

[ "$(uname -sm)" = 'Linux x86_64' ] || fail "该安装包需要 Linux x86_64 系统。"
data=${XDG_DATA_HOME:-${HOME:?}/.local/share}
case "$data" in
  /|*/../*|*/..|*[[:cntrl:]]*) fail "用户数据目录需要有效的绝对路径。" ;;
  /*) ;;
  *) fail "用户数据目录需要绝对路径。" ;;
esac
app="$data/qitu-desktop"
menu="$data/applications/io.github.LingYiCode.Qitu.desktop"
owned="$files launch.sh uninstall.sh VERSION"
marker=.qitu-setup-v1
if [ "$mode" = uninstall ] && [ ! "$0" -ef "$app/uninstall.sh" ]; then
  fail "应用目录已变，请在需要卸载的栖图程序目录里运行 uninstall.sh。"
fi
# The installer never uses the personal profile ($data/Qitu) as an app directory.
case "${QITU_DATA_DIR:-}/" in "$app/"*) fail "程序目录与个人资料位置冲突，请检查 QITU_DATA_DIR。" ;; esac
parent="$data"
while [ -n "$parent" ] && [ "$parent" != / ]; do
  if [ -L "$parent" ] || [ -e "$parent/qitu.json" ] ||
     { [ -e "$parent/metadata.json" ] && [ -d "$parent/images" ]; }; then
    fail "请使用独立的本地用户数据目录，避免链接或素材库内部路径。"
  fi
  parent=${parent%/*}
done
[ ! -L "$data/applications" ] && [ ! -L "$app" ] || fail "安装位置是链接，未更改任何文件。"

exists() { [ -e "$1" ] || [ -L "$1" ]; }
our_menu() { [ -L "$menu" ] && [ "$(readlink -- "$menu")" = "$app/Qitu.desktop" ]; }
check_mode() {
  if [ "$action" = install ] && exists "$app/Qitu.portable"; then
    fail "安装目录中有便携版标记，已停止更新。请先备份并分开存放便携版及其 Data 目录。
$app/Qitu.portable"
  fi
}
# Hash only the fixed set of installed files. Never interpret paths supplied
# by the old manifest and never recurse into an existing user directory.
managed() (
  [ -d "$app" ] && [ ! -L "$app" ] && cd "$app" || exit 1
  for f in $owned "$marker"; do
    [ -f "$f" ] && [ ! -L "$f" ] || exit 1
  done
  sha256sum -- $owned | cmp -s - "$marker"
)

existing=no
if exists "$app"; then
  check_mode
  managed || fail "目录中有非栖图文件，或已安装文件发生变化。为保护现有内容，操作已停止。
$app"
  existing=yes
fi
if [ "$action" = uninstall ]; then
  [ "$existing" = yes ] || fail "没有找到由安装器管理的栖图程序。"
  confirm 卸载 "卸载栖图 $(cat "$app/VERSION")？
$app

只移除程序及其应用菜单入口，保留偏好设置、个人素材库和全部原件。"
else
  verb=安装
  [ "$existing" = no ] || verb=更新
  if exists "$menu" && { [ "$existing" = no ] || ! our_menu; }; then
    fail "菜单入口已被其他文件占用，未覆盖它。
$menu"
  fi
  confirm "$verb" "${verb}栖图 $version
$app

仅为当前用户安装，可在应用菜单搜索「栖图」。请先退出正在运行的栖图，现有偏好设置和素材库会保留。"
fi

mkdir -p -- "$data" || fail "无法创建用户数据目录。"
exec 9< "$data"
flock -n 9 || fail "无法取得安装锁，请等待其他安装操作完成后重试。"
work=$(mktemp -d -- "$data/.qitu-setup.XXXXXXXX") || fail "无法创建临时安装目录。"
stage="$work/Qitu"
previous="$work/previous"
added_menu=no
rollback=no
cleanup() {
  if [ "$rollback" = yes ]; then
    for f in $owned "$marker"; do
      if [ -f "$previous/$f" ]; then
        mv -fT -- "$previous/$f" "$app/$f" || { echo "请保留备份 $previous" >&2; return 1; }
      fi
    done
    if [ "$added_menu" = yes ] && our_menu; then rm -- "$menu"; fi
  fi
  rm -rf -- "$work"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

if [ "$action" = install ]; then
  tail -n +"$payload" -- "$0" > "$work/package.tar.gz"
  verify < "$work/package.tar.gz"
  (cd "$work" && tar -xzf package.tar.gz --no-same-owner --no-same-permissions) ||
    fail "无法解压栖图，请检查磁盘空间。"
  for f in $files; do
    [ -f "$stage/$f" ] && [ ! -L "$stage/$f" ] || fail "发布包不完整。"
  done
  printf '%s\n' "$version" > "$stage/VERSION"
  head -n "$((payload - 1))" -- "$0" | sed 's/^mode=install$/mode=uninstall/' > "$stage/uninstall.sh"
  # GIO looks up the executable before expanding %% field codes. A fixed
  # executable plus a quoted script argument also handles data paths with %.
  cat > "$stage/launch.sh" <<'LAUNCH'
#!/bin/sh
exec "${0%/*}/Qitu" "$@"
LAUNCH
  chmod 755 "$stage/Qitu" "$stage/launch.sh" "$stage/uninstall.sh"
  # Desktop entries decode backslashes once, then Exec interprets quotes
  # and percent field codes. Never interpolate paths into shell commands.
  exe=$(printf '%s' "$app" | sed 's/[\\$"`]/\\&/g;s/\\/\\\\/g;s/%/%%/g')
  icon=$(printf '%s' "$app" | sed 's/\\/\\\\/g')
  cat > "$stage/Qitu.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=栖图 Qitu
GenericName=离线图片素材管理器
Comment=浏览、标注和整理本地图片
Exec=/bin/sh "$exe/launch.sh"
Icon=$icon/Qitu.svg
Terminal=false
Categories=Graphics;Photography;
StartupWMClass=Qitu
Actions=Uninstall;

[Desktop Action Uninstall]
Name=卸载栖图
Exec=/bin/sh "$exe/uninstall.sh"
DESKTOP
  (cd "$stage" && sha256sum -- $owned > "$marker")
  mkdir -p -- "$data/applications"
fi

# Revalidate after the consent dialog and lock. Only move known files. On
# failure, restore them and leave unrelated files in place, even inside app.
if [ "$existing" = yes ]; then
  managed || fail "已安装的程序发生变化，请重试。"
  check_mode
  mkdir -- "$previous"
elif exists "$app"; then
  fail "安装位置已被占用，请检查后重试。"
fi
rollback=yes
if [ "$action" = install ] && ! our_menu; then
  ln -sT -- "$app/Qitu.desktop" "$menu" || fail "无法添加应用菜单入口。"
  added_menu=yes
fi
if [ "$existing" = no ]; then
  mv -T -- "$stage" "$app"
else
  for f in $owned "$marker"; do
    mv -T -- "$app/$f" "$previous/$f"
    if [ "$action" = install ]; then mv -T -- "$stage/$f" "$app/$f"; fi
  done
fi
if [ "$action" = uninstall ] && our_menu; then rm -- "$menu"; fi
rollback=no
exec 9<&-
if [ "$action" = uninstall ]; then
  rmdir -- "$app" 2>/dev/null || :
  message info "已卸载栖图。偏好设置和素材库已保留。"
else
  message info "栖图 $version 已安装。在应用菜单搜索「栖图」即可启动。

卸载时可右键应用图标选择「卸载栖图」，或运行
$app/uninstall.sh"
fi
exit 0
