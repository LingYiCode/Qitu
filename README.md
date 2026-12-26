# 栖图 Qitu

栖图是 Windows 和 Linux 上的离线图片素材管理器。你可以从磁盘或 Eagle 资源库导入图片，按文件夹、标签、颜色和评分检索，保存智能文件夹，逐对检查相似图片，给原图的局部添加说明。素材和索引保存在本机。

![栖图示例库，Linux 原生窗口实机截图](docs/workspace.png)

## 下载与启动

在 [GitHub Releases](https://github.com/LingYiCode/Qitu/releases) 选择对应平台的版本。栖图使用 Rust 和 GPUI 原生窗口，无需账号、浏览器、WebView 或 Node.js。

| 平台               | 下载文件                                                                                                           | 启动方式                                                                                     |
| ------------------ | ------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------- |
| Windows x64 单文件 | [`Qitu.exe`](https://github.com/LingYiCode/Qitu/releases/latest/download/Qitu.exe)                                 | 双击运行。默认库与设置保存在 `%LOCALAPPDATA%\Qitu`                                           |
| Windows x64 便携版 | [`Qitu-portable.zip`](https://github.com/LingYiCode/Qitu/releases/latest/download/Qitu-portable.zip)               | 完整解压到可写目录，保留 `Qitu.portable`，双击 `Qitu.exe`。默认库与设置保存在程序旁的 `Data` |
| Linux x86_64       | [`Qitu-Linux-x86_64.tar.gz`](https://github.com/LingYiCode/Qitu/releases/latest/download/Qitu-Linux-x86_64.tar.gz) | 解压，打开 `Qitu` 文件夹中的可执行文件 `Qitu`。需要 X11 或 Wayland 桌面和可用的 Vulkan 驱动  |

Windows 需要支持 Direct3D 11 的显卡与驱动。要携带默认库和偏好设置，请退出便携版后移动整个 `Qitu` 文件夹。手动选择的外部素材库仍保留原路径，需要单独备份。

[安装及桌面操作指南](viewer/desktop.md) · [整理、迁移和性能实测](docs/eagle-workflows.md) · [只读速览指南](viewer/README.md)

## 第一次使用

1. 首次启动显示 16 张示例插画。按住 `Z` 滑过缩略图速览，双击看大图，按 `Esc` 返回。切换素材库或退出时，示例编辑会丢弃。
2. 选一张图按 `Ctrl+R` 打开独立参考窗，回到图库换图，参考图仍保留。要并排查看，在图库点一张图，按住 `Ctrl` 点另一张，再按 `C`。用滚轮同步缩放，按住 `Shift` 拖动可单独对齐一张，按 `Esc` 返回。
3. 点底部「返回我的素材库」，或点左上角库名新建、打开素材库。拖入图片或文件夹会复制原件并按内容去重。在示例库导入时，程序会先切到个人库。
4. 点侧栏「文件夹」旁的加号新建文件夹，把选中的图拖进去。按 `J` 切换目录，按 `Ctrl+Shift+F` 选「无标签」，再按 `Esc` 收起面板。在结果中选图，按 `T` 输入 `风景/山川`，按 `Enter` 保存。按 `Ctrl+Shift+J` 可按层级浏览标签。
5. 回到「全部素材」，双击透明图片，按 `B` 切换浅色底、深色底或透明网格。打开 GIF 后按 `P` 播放或暂停，按 `N` 逐帧查看。

在图库按 `F10` 打开主菜单，`F1` 查看快捷键，`Ctrl+,` 修改偏好设置。小窗口中按 `I` 切换右侧详情，按 `Tab` 隐藏或还原面板。

下次启动会打开上次使用的个人库。备份时先退出栖图，再复制整个 `Qitu.library` 目录。默认位置及旧版浏览器数据的迁移方法见[保存与备份](viewer/desktop.md#存储与迁移)。

## 从源码构建

源码包含生成好的图标、主题和示例插画。请安装稳定版 Rust 和相应平台的构建工具，再在仓库根目录执行命令。持续集成采用 Rust 1.101.0。

### Windows

安装 MSVC C++ 构建工具和包含 `fxc.exe` 的 Windows SDK。

```powershell
cargo build --release --locked --manifest-path viewer/Cargo.toml --bin Qitu
```

默认输出为 `viewer\target\release\Qitu.exe`。若无法找到着色器编译器，将 `GPUI_FXC_PATH` 设为 `fxc.exe` 的完整路径。可选的 `QITU_FONT_DIR` 指向包含 Arial 或 Segoe UI 的字体目录，用于绘制示例海报标题。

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

| 命令                             | 用途                                                                         |
| -------------------------------- | ---------------------------------------------------------------------------- |
| `npm ci`                         | 安装锁定的构建和测试依赖                                                     |
| `npm run ui`                     | 重新生成图标、主题和示例资源                                                 |
| `npm run check` / `npm run lint` | 检查 TypeScript、生成物和格式                                                |
| `npm test` / `npm run test:rust` | 分别运行 Node.js 测试及两个 Rust 项目的测试                                  |
| `npm run verify`                 | 依次执行上述检查和测试                                                       |
| `npm run build`                  | 生成 Windows 主程序和便携包，与 `npm run build:desktop` 等效                 |
| `npm run build:linux`            | 在 Linux 生成可执行文件 `dist/Qitu` 和分发包 `dist/Qitu-Linux-x86_64.tar.gz` |
| `npm start`                      | 根据系统启动已构建的 Windows `dist\Qitu.exe` 或 Linux `dist/Qitu`            |
| `npm run build:viewer`           | 单独生成 Windows 只读速览程序及其便携包                                      |

先运行对应平台的构建命令，再用 `npm start` 打开主程序。可通过 `npm start -- --demo` 直接打开示例库。Linux 启动脚本会保留终端中的诊断信息，并返回程序的退出码。Windows 版独立打开图形窗口。

两个平台的主程序压缩包都包含对应源码和许可文件。准备好 Rust 工具链及缓存后可使用 `npm run build:linux -- --offline` 或 `npm run build -- --offline`。Windows 打包默认使用 MSVC。已配好[交叉工具链和着色器](viewer/README.md#从源码构建)时可用 `npm run build -- --target x86_64-pc-windows-gnu --offline`。

## 开发与协作

- `viewer/src/manager/` 负责工作区、输入、偏好设置和标注。`viewer/src/organizer/` 负责读取、写入、导入和检索素材库。`rust/` 实现视觉比较和相似图扫描。
- 界面资源在构建时生成。线条图标、主题和示例插画分别位于 `src/ui/Icons.tsx`、`src/ui/theme.css` 和 `src/art.ts`。JavaScript 脚本通过 TypeScript、React 和 CSS 变量生成 Rust 色表及静态图形。修改后执行 `npm run ui`，一并提交相关源文件和生成的 `viewer/src/ui.generated.rs`、`viewer/src/manager/art.json`。
- 多代理协作限于本项目。主代理向两名子代理分派任务，一名负责原生界面与交互，另一名负责 Rust 性能优化与数据处理。两名子代理完成修改和自测后，向主代理报告改动及验证结果。主代理验收后统一提交和推送。请勿提交个人素材库、原件、缩略图或 `dist/` 产物。

## 持续集成与发布

[桌面版构建与发布](.github/workflows/desktop.yml) 在向 `main` 推送、提交拉取请求、手动运行或推送 `v*` 标签时执行。Windows 和 Linux 分别构建、测试，再校验压缩包、许可、SHA-256 和对应源码。可在运行记录中下载 `Qitu-Windows-x86_64`、`Qitu-Linux-x86_64` 两份构建产物。

只有推送合法版本标签并通过双平台检查后才会创建 GitHub Release。标签去掉开头的 `v` 后，必须与 `viewer/Cargo.toml` 和 `package.json` 的版本号完全一致，这样程序内的源码链接才能指向对应版本。例如 `v1.2.3` 对应正式版，`v1.2.3-rc.1` 对应预发布版。普通提交与手动运行仅生成构建产物。下载后可用随附的 `SHA256SUMS` 核对文件。

## 开源许可

项目采用 [AGPL-3.0-only](LICENSE)。每个分发包均附 `Qitu-source.zip`、`LICENSE` 和对应的第三方声明。详见[依赖和运行库许可](viewer/licenses/README.md)。
