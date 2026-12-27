# 栖图 Qitu

栖图是 Windows、macOS 和 Linux 上的离线图片素材管理器。你可以从磁盘或 Eagle 资源库导入图片，按文件夹、标签、颜色和评分检索，保存智能文件夹，逐对检查相似图片，给原图的局部添加说明。素材和索引保存在本机。

![栖图示例库，Linux 原生窗口实机截图](docs/workspace.png)

## 下载与启动

从 [GitHub Releases](https://github.com/LingYiCode/Qitu/releases) 选择平台。三个安装包都只为当前用户安装，无需管理员权限。栖图使用 Rust 和 GPUI 原生窗口，无需账号、浏览器、WebView 或 Node.js。

| 平台                                | 安装包                                                                                                                   | 安装与启动                                                                    |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- |
| Windows x64                         | [`Qitu.exe`](https://github.com/LingYiCode/Qitu/releases/latest/download/Qitu.exe)                                       | 双击打开安装向导，装好后从开始菜单打开「栖图」                                |
| macOS 13 及以上，Apple 芯片或 Intel | [`Qitu-macOS-Universal.pkg`](https://github.com/LingYiCode/Qitu/releases/latest/download/Qitu-macOS-Universal.pkg)       | 双击按提示安装，从访达打开 `~/Applications/Qitu.app`                          |
| Linux x86_64                        | [`Qitu-Linux-x86_64-Setup.run`](https://github.com/LingYiCode/Qitu/releases/latest/download/Qitu-Linux-x86_64-Setup.run) | 在下载目录运行 `sh Qitu-Linux-x86_64-Setup.run`，装好后在应用菜单搜索「栖图」 |

Windows 原下载链接保留，`Qitu.exe` 现在会打开安装向导。Windows 安装包没有发布者证书签名，macOS 安装包未经 Apple 开发者 ID 签名或公证。请核对下载来源和对应版本的 `SHA256SUMS`。系统可能提示确认或限制安装，请遵循设备的安全策略。

升级前先退出栖图，再运行新版安装包。卸载应用会保留个人素材库和偏好设置。Windows 需要 Direct3D 11，Linux 需要 X11 或 Wayland 桌面和可用的 Vulkan 驱动。

**便携版**可选 Windows [`Qitu-portable.zip`](https://github.com/LingYiCode/Qitu/releases/latest/download/Qitu-portable.zip) 或 Linux [`Qitu-Linux-x86_64-portable.tar.gz`](https://github.com/LingYiCode/Qitu/releases/latest/download/Qitu-Linux-x86_64-portable.tar.gz)。完整解压到可写目录，运行其中的 `Qitu.exe` 或 `Qitu`。保留 `Qitu.portable` 标记，默认库和偏好设置随程序存放在 `Data` 中。迁移时请退出并复制整个 `Qitu` 文件夹，外部库单独备份。

[安装及桌面操作指南](viewer/desktop.md) · [整理、迁移和性能实测](docs/eagle-workflows.md) · [只读速览指南](viewer/README.md)

## 第一次使用

1. 首次启动显示 16 张示例插画。按住 `Z` 滑过缩略图速览，双击看大图，按 `Esc` 返回。切换素材库或退出时，示例编辑会丢弃。
2. 换电脑后，点底部「打开已有库」，选完整的 `.library` 文件夹。如果库名是 `Qitu.library`，也可选它的上一级目录。选到 Eagle 库时，先核对来源和目标，再决定是否迁入。
3. 从头整理可点「使用个人库」，按需创建默认库。已有记录时，这里显示「返回我的素材库」。也可点左上角库名，在其他磁盘新建库。拖入普通图片或文件夹会复制原件并按内容去重，在示例库导入时会先切到个人库。
4. 点侧栏「文件夹」旁的加号新建文件夹，把选中的图拖进去。按 `J` 切换目录，按 `Ctrl+Shift+F` 选「无标签」，再按 `Esc` 收起面板。在结果中选图，按 `T` 输入 `风景/山川`，按 `Enter` 保存。按 `Ctrl+Shift+J` 可按层级浏览标签。
5. 回到「全部素材」，双击透明图片，按 `B` 切换浅色底、深色底或透明网格。打开 GIF 后按 `P` 播放或暂停，按 `N` 逐帧查看。

单图预览按 `F5` 切换全屏。按 `Ctrl+R` 打开独立参考窗，回到图库换图，参考图仍保留。在图库点一张图，按住 `Ctrl` 点另一张，再按 `C` 并排查看。滚轮同步缩放，按住 `Shift` 拖动可单独对齐一张。

点左上角的三横线或按 `F10` 打开[主菜单](viewer/desktop.md#主菜单)。展开「视图」可切换布局，选「帮助」→「关于栖图」可查看版本。按 `F1` 查看快捷键，按 `Ctrl+,` 打开偏好设置。在「外观」→「动效」选择「开启动画」或「关闭动画」。小窗口中按 `I` 切换右侧详情，按 `Tab` 隐藏或还原面板。

下次启动会打开上次使用的个人库。备份前可通过「素材库」→「显示素材库位置」找到当前库。退出栖图后再复制整个目录。默认位置及旧版浏览器数据的迁移方法见[存储与迁移](viewer/desktop.md#存储与迁移)。

## 从源码构建

源码包含生成好的图标、主题和示例插画。请安装稳定版 Rust 和相应平台的构建工具，再在仓库根目录执行命令。持续集成采用 Rust 1.101.0。

### Windows

安装 MSVC C++ 构建工具和包含 `fxc.exe` 的 Windows SDK。制作安装向导还需要 NSIS 3。请将 `makensis.exe` 加入 `PATH`，或将环境变量 `MAKENSIS` 设为它的完整路径。

```powershell
cargo build --release --locked --manifest-path viewer/Cargo.toml --bin Qitu
```

默认输出为 `viewer\target\release\Qitu.exe`。若无法找到着色器编译器，将 `GPUI_FXC_PATH` 设为 `fxc.exe` 的完整路径。可选的 `QITU_FONT_DIR` 指向包含 Arial 或 Segoe UI 的字体目录，用于绘制示例海报标题。

### macOS

在 macOS 上安装 Xcode 和 Metal 工具链。`xcrun metal -v` 可检查编译器是否可用。制作通用安装包需同时准备 Apple 芯片和 Intel 的 Rust 目标。

```bash
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

`npm run build:macos` 会编译两个架构并合并为通用程序，最低系统版本为 macOS 13。

### Linux

以 Ubuntu 24.04 x86_64 为例，准备 Rust 和以下构建依赖。运行程序所需的显卡驱动、字体及文件选择器见 [Linux 启动说明](viewer/desktop.md#linux-x86_64)。

```bash
sudo apt-get install build-essential pkg-config libfontconfig1-dev libfreetype-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libx11-xcb-dev libwayland-dev \
  fonts-liberation tar gzip
cargo build --release --locked --manifest-path viewer/Cargo.toml --bin Qitu
```

默认输出为 `viewer/target/release/Qitu`。若只想浏览图片，可将上述命令中的 `--bin Qitu` 换成 `--bin QituView`，生成独立的只读速览程序。

### 生成资源、测试与打包

以下命令在仓库根目录运行，需要 Node.js 24 或更新版本。仓库保留早期的 `AGENTS.md`，当前开发命令见下表。

| 命令                             | 用途                                                           |
| -------------------------------- | -------------------------------------------------------------- |
| `npm ci`                         | 安装锁定的构建和测试依赖                                       |
| `npm run ui`                     | 重新生成图标、主题和示例资源                                   |
| `npm run check` / `npm run lint` | 检查 TypeScript、生成物和格式                                  |
| `npm test` / `npm run test:rust` | 分别运行 Node.js 测试及两个 Rust 项目的测试                    |
| `npm run verify`                 | 依次执行上述检查和测试                                         |
| `npm run build`                  | 生成 Windows 安装向导和便携包，与 `npm run build:desktop` 等效 |
| `npm run build:linux`            | 生成 Linux 当前用户安装包和便携包                              |
| `npm run build:macos`            | 生成 macOS 通用安装包                                          |
| `npm start`                      | 启动本机平台已构建的主程序                                     |
| `npm run build:viewer`           | 单独生成 Windows 只读速览程序及其便携包                        |

运行对应平台的打包命令后，发布文件位于 `dist/` 根目录。`npm start` 直接启动 `dist/.build/windows/Qitu.exe`、`dist/.build/linux/Qitu` 或 `dist/.build/macos/Qitu`。可通过 `npm start -- --demo` 打开示例库。Linux 和 macOS 保留终端诊断信息并返回程序退出码，Windows 独立打开图形窗口。

准备好工具链和依赖缓存后，三条打包命令均可追加 `-- --offline`。Windows 默认使用 MSVC。已配好[交叉工具链和着色器](viewer/README.md#从源码构建)时可用 `npm run build -- --target x86_64-pc-windows-gnu --offline`。

## 开发与协作

- `viewer/src/manager/` 负责工作区、输入、偏好设置和标注。`viewer/src/organizer/` 负责读取、写入、导入和检索素材库。`rust/` 实现视觉比较和相似图扫描。
- 界面资源在构建时生成。线条图标、主题和示例插画分别位于 `src/ui/Icons.tsx`、`src/ui/theme.css` 和 `src/art.ts`。JavaScript 脚本通过 TypeScript、React 和 CSS 变量生成 Rust 色表及静态图形。修改后执行 `npm run ui`，一并提交相关源文件和生成的 `viewer/src/ui.generated.rs`、`viewer/src/manager/art.json`。
- 多代理协作限于本项目。主代理向两名子代理分派任务，一名负责原生界面与交互，另一名负责 Rust 性能优化与数据处理。两名子代理完成修改和自测后，向主代理报告改动及验证结果。主代理验收后统一提交和推送。请勿提交个人素材库、原件、缩略图或 `dist/` 产物。

## 持续集成与发布

[桌面版构建与发布](.github/workflows/desktop.yml) 在向 `main` 推送、提交拉取请求、手动运行或推送 `v*` 标签时执行。Windows、macOS 和 Linux 分别构建和测试，再校验分发文件、许可、SHA-256 和对应源码。运行记录提供 `Qitu-Windows-x86_64`、`Qitu-macOS-Universal` 和 `Qitu-Linux-x86_64` 三份构建产物。

只有推送合法版本标签并通过三平台检查后才会创建 GitHub Release。标签去掉开头的 `v` 后，必须与 `viewer/Cargo.toml` 和 `package.json` 的版本号完全一致，这样程序内的源码链接才能指向对应版本。例如 `v1.2.3` 对应正式版，`v1.2.3-rc.1` 对应预发布版。普通提交与手动运行仅生成构建产物。下载后可用随附的 `SHA256SUMS` 核对文件。

## 开源许可

项目采用 [AGPL-3.0-only](LICENSE)。每个分发包均附 `Qitu-source.zip`、`LICENSE` 和对应的第三方声明。详见[依赖和运行库许可](viewer/licenses/README.md)。
