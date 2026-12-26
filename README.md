# 栖图 Qitu

栖图是 Windows x64 上的离线图片素材管理器，支持标签、智能文件夹、色彩筛选、逐对查重、区域标注和从 Eagle 迁入。主程序和只读速览均由 Rust、GPUI 和 Direct3D 11 驱动，无需账号、浏览器、Node.js 或命令行即可运行。

**解压 `Qitu-portable.zip`，双击 `Qitu.exe`。** 本地构建的主程序位于 `dist\Qitu.exe`。如只想浏览磁盘上的图片，可单独使用 `QituView-portable.zip` 中的 `QituView.exe`。

[桌面操作指南](viewer/desktop.md) · [整理、迁移和性能实测](docs/eagle-workflows.md) · [只读速览指南](viewer/README.md)

## 第一次使用

1. 首次启动显示 16 张示例插画。搜索「山谷」，双击查看大图，按 `Esc` 返回。点「添加时间」可更改排序。退出或切换素材库后，示例编辑会丢弃。
2. 点「返回我的素材库」使用个人库，或点左上角库名新建、打开文件夹库。拖入图片或目录会复制原件并按内容去重。从示例库导入时，程序会先切换到个人库。
3. 按 `F1` 查看快捷键。下次启动会重新打开上次使用的个人库，并沿用主题、布局和缩略图大小。

默认个人库位于 `%LOCALAPPDATA%\Qitu\Qitu.library`。退出栖图后复制整个库即可备份。旧版文件夹库可直接拖入窗口。仅存于浏览器的数据需要先从原环境导出，详见[旧库迁移](docs/eagle-workflows.md#旧库迁移)。

## 原生程序与界面资源

- `viewer/src/manager/` 实现窗口、布局、输入、动效和标注。`viewer/src/organizer/` 负责文件夹库的读写、导入和检索。`rust/` 提供原生视觉比较和相似图扫描算法。
- 修改线条图标用 `src/ui/Icons.tsx`，修改深浅主题色用 `src/ui/theme.css`，修改示例插画用 `src/art.ts`。运行 `npm run ui` 后一并提交源文件和生成的 `viewer/src/ui.generated.rs`、`viewer/src/manager/art.json`。
- 构建阶段的 JavaScript 脚本使用 TypeScript 和 React 生成静态 SVG，读取 CSS 变量并生成 Rust 色表。Cargo 将资源编入程序。交互和渲染在 GPUI 中完成，运行时无需 JavaScript 引擎、浏览器 DOM 或外部样式表。

## 在 Windows 上构建

安装稳定版 Rust、MSVC C++ 构建工具和提供 `fxc.exe` 的 Windows SDK。生成资源随源码提供。只编译主程序时，在项目根目录执行以下命令即可。

```powershell
cargo build --release --locked --manifest-path viewer/Cargo.toml --bin Qitu
```

默认输出为 `viewer\target\release\Qitu.exe`。缺少着色器编译器时，可设置 `GPUI_FXC_PATH` 指向 `fxc.exe`。可选的 `QITU_FONT_DIR` 指向含 Arial 或 Segoe UI 的字体目录，用于绘制示例海报标题。

### 生成资源、测试和打包

以下命令在项目根目录运行，需要 Node.js 24 或更新版本。仓库保留了早期的 `AGENTS.md`，当前目录结构与开发命令以本页为准。

| 命令                   | 用途                                                          |
| ---------------------- | ------------------------------------------------------------- |
| `npm ci`               | 安装锁定的构建和测试依赖                                      |
| `npm run ui`           | 重新生成图标、主题和示例资源                                  |
| `npm run verify`       | 检查 TypeScript、生成物和格式，执行 Node 与 Rust 测试         |
| `npm run build`        | 生成主程序及便携包到 `dist/`，与 `npm run build:desktop` 等效 |
| `npm start`            | 在 Windows 启动已构建的主程序                                 |
| `npm run build:viewer` | 单独生成只读速览及其便携包                                    |

打包默认使用 Windows MSVC 目标，实机测试使用 Windows x64 GNU 目标。准备好[交叉工具链和着色器](viewer/README.md#从源码构建)并缓存依赖后，可执行 `npm run build -- --target x86_64-pc-windows-gnu --offline`。

## 开源许可

项目采用 [AGPL-3.0-only](LICENSE)。每个便携包均附 `Qitu-source.zip`、`LICENSE` 和对应的第三方声明。详见[依赖和运行库许可](viewer/licenses/README.md)。
