# 栖图速览

`QituView.exe` 是可独立运行的 Windows x64 只读看图工具，使用 Rust、GPUI 和 Direct3D 11。双击启动后选择位置，或将图片、文件夹、`Qitu.library` 拖到窗口或程序图标上。也可以在命令行运行 `QituView.exe ".\图片"`。需要导入和整理图片时请用栖图桌面版的 `Qitu.exe`。

## 浏览与预览

| 操作                     | 作用                                    |
| ------------------------ | --------------------------------------- |
| Ctrl+O / Ctrl+L          | 选择目录 / 选择单张图片并打开所在目录   |
| 方向键、Home、End        | 移动选中项，跳到首张或末张              |
| 双击缩略图、空格或 Enter | 进入预览。空格或 Enter 可返回图库       |
| + / −                    | 调整网格大小或预览缩放                  |
| 滚轮、左键拖动           | 预览中围绕指针缩放，放大后平移          |
| 0 / 1 / 点击倍率         | 适应窗口 / 原图像素 / 在两者之间切换    |
| F / F5                   | 切换本次收藏 / 重新读取当前位置         |
| ? / Esc                  | 显示帮助 / 关闭帮助、取消读取或返回图库 |

普通目录只读取本层，按文件名排序。栖图库读取版本 1 的快照和增量索引，沿用标题和收藏，排除回收站项目。速览内的收藏变化仅本次有效，刷新、切换位置或退出后重置。不会写入图片、缩略图或索引。编辑和整理请用主程序。备份前先退出栖图，并复制整个素材库。

支持 JPEG、PNG、WebP、GIF、BMP、ICO 和 TIFF 静态预览。每个位置最多 20 万项。单文件上限 64 MiB，宽高各不超过 16,384 像素，总像素不超过 2,000 万，解码输出不超过 80 MiB。缩略图最长边 256 像素，预览最长边 4,096 像素。超过此上限时按 1 会显示实际比例和限制。损坏或超限的图片可能仅有原库缩略图。切换位置时取消未完成的读取，正在解码的图像可能需要短暂收尾。

快速点按方向键时先显示缩略图，停留后加载清晰预览。按住方向键连续翻页时，松开该键即可提前加载当前图片。较大的高分辨率预览在后台分块，仅绘制与窗口相交的部分。帮助与切图动效遵循启动时的 Windows 动画偏好。

## 从源码构建

在 Windows x64 上使用稳定版 Rust、[MSVC C++ 构建工具](https://rust-lang.github.io/rustup/installation/windows-msvc.html)和包含 `fxc.exe` 的 Windows SDK。在本目录执行以下命令。

```powershell
cargo test --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked --bin QituView
```

窗口和程序图标使用同一个线条标识，矢量源为 `src/logo.svg`，多尺寸图标 `src/QituView.ico` 随程序嵌入。默认输出为 `target\release\QituView.exe`。若找不到着色器编译器，将 `GPUI_FXC_PATH` 设为 SDK 内 `fxc.exe` 的完整路径。首次构建需取得锁文件中的依赖。缓存齐全后可加 `--offline`。

从非 Windows 主机交叉编译还需要对应目标的 Rust 标准库、链接器和已编译着色器。将同版本 `gpui_renderer_d3d11` Windows 构建输出目录 `target/release/build/gpui_renderer_d3d11-*/out` 中的 16 个 `.cso` 放在同一目录，用环境变量 `GPUI_SHADERS_DIR` 指向它。请使用相同的 `src/shaders.hlsl`，避免使用空的调试占位文件。

生成便携包时，在仓库根目录使用 Node.js 24 或更新版本，依次运行 `npm ci`、`npm run build:viewer`。使用已配置好的 GNU 交叉工具链时，运行 `npm run build:viewer -- --target x86_64-pc-windows-gnu --offline`。本次 Windows 实机验证使用 GNU 目标。

## 开源许可

本工具采用 AGPL-3.0-only。便携包内的 `Qitu-source.zip` 提供对应源码，`LICENSE` 为许可证全文，`QituView-THIRD-PARTY.txt` 包含第三方声明。
