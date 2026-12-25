# 栖图 Qitu

**解压 `dist/Qitu-portable.zip`，双击 `Qitu.exe` 打开 Windows 原生素材管理器。** 也可以直接运行构建后的 `dist/Qitu.exe`。窗口由 Rust、GPUI 和 Direct3D 11 绘制，无需浏览器、命令行或 Node.js。

栖图 0.2.0 在本地保存和整理素材，无需账号或云服务。项目借鉴 Eagle 的工作流，独立实现，采用 [AGPL-3.0-only](LICENSE) 许可。

[桌面版指南](viewer/desktop.md) · [速览指南](viewer/README.md) · [网页版整理与检索](docs/eagle-workflows.md) · [贡献指南](AGENTS.md)

## Windows 上选哪个入口

| 想做什么 | 便携包和启动方式 |
| --- | --- |
| 用原生窗口管理图片、框选标注，从 Eagle 迁入或逐对查重 | `Qitu-portable.zip` 中的 **`Qitu.exe`** |
| 只读浏览磁盘上的图片 | `QituView-portable.zip` 中的 **`QituView.exe`**，本次收藏在刷新、切换位置或退出后重置 |
| 通过网页版处理视频、记录时间点或分组合并相似图 | 解压 `Qitu-web.zip`，用 Edge 或 Chrome 打开 `Qitu.html` |

## 第一次打开桌面版

1. 首次启动默认显示深色瀑布流和 16 张内置插画。搜索「山谷」，双击素材查看大图，按 `Esc` 返回。示例修改只在本次体验中生效。
2. 点击「返回我的素材库」使用默认个人库，或通过左上角库名选择自己的文件夹。将图片或目录拖入窗口即可复制原件并去重。从示例库导入个人图片时会先切换到个人库。
3. 下次启动会重新打开上次的个人库，并沿用主题、布局和缩略图大小。默认库在 `%LOCALAPPDATA%\Qitu\Qitu.library`。备份前先退出程序，再复制整个目录。

**从网页版迁移**时，请在原浏览器点左上角库名 →「复制素材库到文件夹」。复制完成后关闭网页，把生成的 `Qitu.library` 拖到桌面窗口。已有文件夹库可直接打开。原生程序无法直接访问浏览器的内部存储。

**从 Eagle 迁入**时，先打开目标个人库，再点「导入」旁的箭头 →「从 Eagle 资源库迁入…」，选择包含 `metadata.json` 和 `images/` 的源库根目录。桌面版会复制支持的图片，保留源库。重复导入可补充标签和文件夹归属。

**标注图片**时，在单图预览里按 `C`，拖动框选区域，输入说明后按 `Enter` 保存。点击图片上的编号查看标注，按 `Esc` 关闭说明。

桌面版也能导入不超过 128 KiB 的基础静态 SVG。请先查看[格式和大小限制](viewer/desktop.md#支持的图片)，含文字、渐变或外部引用等复杂内容会跳过。

**查找近似图片**时，右键单张图片选「查找相似素材」。也可从左侧「相似图查重」检查全库，按左右键逐对复核，按 `C` 对比。手动移入回收站后可按 `Ctrl+Z` 撤销。详情见[桌面版指南](viewer/desktop.md)。

## 使用网页版

1. 点「先逛逛示例库」，在 16 张插画中搜索 `(山谷 OR 森林) -海报`。选中两项按 `C` 对比。点「返回我的素材库」退出，示例编辑随之丢弃。
2. **正式导入前先选择存储位置。** 点「使用本地文件夹存储」，或点左侧库名 →「新建或打开本地库」。选独立可写目录并授权，栖图会在其中创建 `Qitu.library/`。
3. 拖入文件或目录、按 `Ctrl+O` 选文件，或按 `Ctrl+V` 粘贴图片。拖到左侧文件夹或标签可直接归类。导入复制原件，按文件内容去重。中途停止会保留已完成的批次。

网页版支持 JPG、JPEG、PNG、WebP、AVIF、GIF、BMP、SVG、ICO 和浏览器能解码的 MP4、WebM、MOV、M4V。单文件上限 256 MiB。原生应用的格式和大小限制见[桌面版指南](viewer/desktop.md)和[速览指南](viewer/README.md)。

### 网页版常用操作

| 任务 | 操作 |
| --- | --- |
| 找素材 | `Ctrl+K` 或 `/` 聚焦搜索。点放大镜限定字段。按 `Enter` 预览首项，按 `↓` 选中首项 |
| 跳转和归类 | 按 `J` 搜分类。示例中 `/pmsj` 找「平面设计」，`#hb` 找「海报」。选中素材按 `Shift+J` 添加归属 |
| 整理多项 | 空白处框选，或按住 `Ctrl` 多选、`Shift` 连选。按 `T` 添加标签，`F2` 预览批量命名 |
| 浏览 | 切换网格、自适应、瀑布流或列表。前三种可用 `Alt+滚轮` 调大小。按住 `Z` 滑过图片速览，选图后按空格进入预览 |
| 全屏展示 | 在预览里按 `F5`，用左右键翻页，按 `Esc` 回到预览。普通图库保留浏览器的 `F5` 刷新快捷键 |
| 审阅 | 预览按 `C` 框选图片区域或记下视频时间点，`Ctrl+Enter` 保存。按 `A` 切换连续评分 |
| 找相似图 | 右键单项 →「查找相似素材」查看最多 100 项。点侧栏「相似图查重」可分组复查、勾选、确认合并 |
| 日常编辑 | `I` 打开详情，`F` 收藏，`1` 至 `5` 评分，`Delete` 移入回收站或恢复，`Ctrl+Z` 撤销。按 `?` 查看快捷键 |

双击图片进入预览。连续翻页时先显示缩略图，停下后载入当前大图。开启系统的「减少动态效果」可跳过布局、预览和控件动效。

### 网页版从 Eagle 迁入

先打开目标栖图库。点「导入」旁的箭头 →「从 Eagle 资源库迁入」，选择包含 `metadata.json` 和 `images/*.info/` 的源库根目录。栖图只读取源文件，复制支持的原件和部分元数据。迁入后请抽查原件、标签、评分与文件夹归属，并保留源库。

当前只验证了合成迁移样本。请先了解[迁入字段与限制](docs/eagle-workflows.md#从-eagle-迁入前后)，尤其是重复项和未迁移的标注。

### 网页版保存和备份

- **浏览器库**跟随浏览器配置和页面来源。直接打开文件、使用本地服务或换浏览器可能看到不同的库。清除站点数据可能丢失素材。若提示「临时库」，关闭页面前请先复制。
- 点左侧库名 →「**复制素材库到文件夹**」，选择空目录。复制期间暂停编辑和导入，成功后切到副本，取消或失败时留在原库。「新建或打开本地库」只切换位置。
- 写入较慢时，底栏会显示「正在保存…」。**手动备份前请等保存完成并关闭栖图。** 完整复制 `Qitu.library/`，包括 `qitu.json`、`index/`、`originals/` 和 `thumbnails/`。如提示配置或索引缺失，请保留原目录，参阅[备份与恢复说明](docs/eagle-workflows.md#保管个人素材)。
- **导出原文件**只导出素材文件。批量导出需授权目标目录，同名文件会自动编号。要保留标签、标注和智能文件夹，请复制整库。

## 本地开发

### 原生 Windows 应用

在 Windows x64 安装稳定版 Rust、MSVC C++ 构建工具和含 `fxc.exe` 的 Windows SDK。只构建程序时，在仓库根目录执行 `cargo build --release --locked --manifest-path viewer/Cargo.toml --bin Qitu`，默认输出 `viewer/target/release/Qitu.exe`。

打包脚本需要 Node.js 24 及以上版本。下列命令分别构建桌面版和只读速览，输出可执行文件、许可声明和便携包到 `dist/`。

```sh
npm run build:desktop
npm run build:viewer
```

默认目标为 MSVC。本次 Windows x64 实机验证使用 GNU 目标及 Direct3D 11，MSVC 仅提供构建方法。已配置[交叉工具链和着色器](viewer/README.md#从源码构建)并缓存依赖时，可执行 `npm run build:desktop -- --target x86_64-pc-windows-gnu --offline`。

示例插画来源为 `src/art.ts`。修改后运行 `node scripts/demo-art.mjs` 同步内置清单。Cargo 构建时逐张绘制并生成示例索引和缩略图。交叉编译时可将 `QITU_FONT_DIR` 指向含 Arial 或 Segoe UI 的字体目录，用于绘制英文海报标题。

### 网页版

使用 Node.js 24 或更高版本。首次获取依赖和缺少的工具链需要网络。已安装依赖和工具链时，可在本机离线构建。

```sh
npm ci
npm run setup:rust
npm start
```

`npm start` 重新构建，在 [127.0.0.1:4173](http://127.0.0.1:4173/) 提供页面。修改源码后重启。运行 `npm run build:rust` 生成 `dist/Qitu.html` 和 `dist/Qitu-web.zip`。

- Rust 编译成 WebAssembly，负责相似素材排序和相似图分组。TypeScript 与 React 处理检索、存储和界面，CSS 控制布局与动效，JavaScript 脚本负责构建、测试和基准。
- `npm run setup:rust -- --check` 探测 RsProxy、清华、中科大及 Rust 官方源。安装脚本优先使用现有工具链，缺少时在 `.qitu-rust/` 安装最小工具链和 `wasm32-unknown-unknown` 目标。也可自行运行 `rustup target add wasm32-unknown-unknown`。
- `npm run build:rust` 要求成功嵌入 Wasm。标准 `npm run build` 在缺少 Rust 工具链时使用 TypeScript 实现，编译失败会报错。点「关于栖图」查看实际引擎。项目仅配置本地 Git，未设置远程仓库。

## 验证与性能

- [Windows 原生桌面版实测](docs/eagle-workflows.md#原生桌面版导入与预览)记录了 `Qitu.exe` 批量导入和大图翻页时的耗时与进程工作集。其他网页版和速览数据分开列出。
- 在 `viewer/` 目录执行 `cargo test --locked` 检查原生功能。Windows 目标还会检查示例库原件、分类和临时目录清理。
- `npm run verify` 检查类型、格式、Node 测试、网页构建和离线包内容。`npm run verify:all` 还要求 Rust、Wasm 目标、原生链接器和 Chromium 系浏览器，依次执行 Rust 检索测试和完整浏览器回归。
- `npm run test:browser` 检查离线导入、合成 Eagle 目录迁入、检索、预览、对比、查重和源码下载，截图在 `dist/checks/`。`npm run test:persistence` 检查跨进程重开与异常恢复。可用 `QITU_BROWSER` 指定浏览器，或先运行 `npx playwright install chromium`。
- `npm run bench:library` 单独测量 32 张大图导入和 10 万条合成元数据重开。快速试跑可用 `npm run bench:library -- 2 8192`。
- `npm run bench:media` 在离线 Chromium 中测量连续翻页、滚动和切库时的原件读取、对象 URL 释放和内存占用。

在 i5-11400H、WSL 2、Node.js 24.24.0 上，10 万条各含 6 个主色的合成记录完成空闲预热后，首次色彩检索实测 11.72 ms。跳过预热的一次测试为 82.91 ms。该测试只计内存查询。尚未与 Eagle 本体同机对测。详见[实测范围和复现命令](docs/eagle-workflows.md#性能与验证)。

## 开源许可

项目按 [GNU AGPL 第 3 版](LICENSE)（[AGPL-3.0-only](https://spdx.org/licenses/AGPL-3.0-only.html)）发布。各便携包均附对应源码 `Qitu-source.zip` 和 `LICENSE`。第三方声明见桌面版的 `Qitu-THIRD-PARTY.txt`、速览的 `QituView-THIRD-PARTY.txt` 和网页版的 `THIRD-PARTY.txt`。网页「关于栖图」中也可下载当前构建的源码和许可。
