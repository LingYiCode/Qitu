# 栖图速览

栖图速览是独立的只读看图工具，需单独构建。Windows 上运行 `QituView.exe`，macOS 和 Linux 上运行 `QituView`。打开后选择位置，或将图片、文件夹、`Qitu.library` 拖到窗口中。需要导入和整理图片时请用[栖图桌面版](desktop.md)。主程序的安装包和便携包均不包含速览。

## 浏览与预览

| 操作                     | 作用                                     |
| ------------------------ | ---------------------------------------- |
| Ctrl+O / Ctrl+L          | 选择目录 / 选择单张图片并打开所在目录    |
| 方向键、Home、End        | 移动选中项，跳到首张或末张               |
| 双击缩略图、空格或 Enter | 进入预览。空格或 Enter 可返回图库        |
| + 或 = / −               | 调整网格大小或预览缩放                   |
| 滚轮、左键拖动           | 在大图上围绕指针缩放，放大后拖动查看细节 |
| 双击大图                 | 从适应窗口放大至两倍，再次双击还原       |
| 0 / 1 / 点击倍率         | 适应窗口 / 原图像素 / 在两者之间切换     |
| F / F5                   | 切换本次收藏 / 重新读取当前位置          |
| F1 或 ? / Esc            | 显示帮助 / 关闭帮助、取消读取或返回图库  |

普通目录只读取本层，按文件名排序。栖图库读取版本 1 的快照和增量索引，沿用标题和收藏，排除回收站项目。速览内的收藏变化仅本次有效，刷新、切换位置或退出后重置。不会写入图片、缩略图或索引。编辑和整理请用主程序。备份前先退出栖图，并复制整个素材库。

支持 JPEG、PNG、WebP、GIF、BMP、ICO 和 TIFF 静态预览。每个位置最多 20 万项。单文件上限 64 MiB，宽高各不超过 16,384 像素，总像素不超过 2,000 万，解码输出不超过 80 MiB。

网格的目标大小可在 140 至 320 像素之间调整。速览的缩略图解码长边上限为 256 像素，大图预览为 4,096 像素。超过此上限时按 1 会显示实际比例和限制。损坏或超限的图片可能仅有原库缩略图。切换位置时取消未完成的读取，正在解码的图像可能需要短暂收尾。

快速点按方向键时先显示缩略图，停留后加载清晰预览。按住方向键连续翻页时，松开该键即可提前加载当前图片。较大的高分辨率预览在后台分块，仅绘制与窗口相交的部分。

速览启动时会从栖图的偏好设置读取动画开关，缺少配置时默认开启。两个程序使用[同一数据目录](desktop.md#存储与迁移)时，在主程序的「偏好设置」→「外观」→「动效」里选择「开启动画」或「关闭动画」，重启速览后生效。速览不会写入设置或自动打开上次使用的素材库。

## 从源码构建

如果使用发布包中的 `Qitu-source.zip`，请先解压，再进入源码中的 `Qitu/viewer` 目录。本文中的相对链接以该目录为准。

请使用稳定版 Rust。Windows x64 需要 [MSVC C++ 构建工具](https://rust-lang.github.io/rustup/installation/windows-msvc.html)和包含 `fxc.exe` 的 Windows SDK。macOS 需要 Xcode 与 Metal 工具链，Linux x86_64 的依赖见[主程序构建说明](../README.md#linux)。三个平台均可在本目录执行以下命令。

```powershell
cargo test --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --bin QituView
```

首次构建需取得锁文件中的依赖。缓存齐全后可加 `--offline`。macOS 和 Linux 默认输出为 `target/release/QituView`。Linux 请在 [X11 或 Wayland 桌面](desktop.md#linux-x86_64)中运行。

Windows 默认输出为 `target\release\QituView.exe`。窗口和程序图标使用同一个线条标识，矢量源为 `src/logo.svg`，多尺寸图标 `src/QituView.ico` 随程序嵌入。若找不到着色器编译器，将 `GPUI_FXC_PATH` 设为 SDK 内 `fxc.exe` 的完整路径。

从非 Windows 主机交叉编译还需要对应目标的 Rust 标准库、链接器和已编译着色器。将同版本 `gpui_renderer_d3d11` Windows 构建输出目录 `target/release/build/gpui_renderer_d3d11-*/out` 中的 16 个 `.cso` 放在同一目录，用环境变量 `GPUI_SHADERS_DIR` 指向它。请使用相同的 `src/shaders.hlsl`，避免使用空的调试占位文件。

生成 Windows 便携包时，在仓库根目录使用 Node.js 24 或更新版本，依次运行 `npm ci`、`npm run build:viewer`。使用已配置好的 GNU 交叉工具链时，运行 `npm run build:viewer -- --target x86_64-pc-windows-gnu --offline`。

## 开源许可

本工具采用 AGPL-3.0-only。便携包内的 `Qitu-source.zip` 提供对应源码，`LICENSE` 为许可证全文，`QituView-THIRD-PARTY.txt` 包含第三方声明。
