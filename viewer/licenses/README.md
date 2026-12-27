# 栖图原生程序的第三方声明

`npm run build`、`npm run build:viewer` 和 `npm run build:linux` 按目标平台读取 Cargo 的锁定依赖图，从各个 crate 收集许可和版权声明。以下文件用于补全发布包中缺失的正文或列出运行库许可。构建时无需另行下载这些文本。

- [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0.txt) 适用于提供该许可选项、未附正文的包。正文来自 Debian 的 `common-licenses/Apache-2.0`。
- [Taffy 0.16.1](https://raw.githubusercontent.com/DioxusLabs/taffy/d0ab9cf7344d702d2d24774d31e5237bde989c14/LICENSE) 和 [SeaHash 4.1.0](https://gitlab.redox-os.org/redox-os/seahash/-/raw/master/LICENSE) 采用各自上游的 MIT 正文。SeaHash 的作者信息取自 crate 清单。
- Linux 目标中的 [HarfRust 0.5.2](https://raw.githubusercontent.com/harfbuzz/harfrust/efdae3142ab76a2f1524d72cff9e3dfdc5afd7ca/LICENSE) 采用该版本仓库根目录的 MIT 正文。`zed-xim-ctext` 和 `zed-xim-parser` 0.3.0 使用同一提交 `79288e8e39c58620da46eb2be632b304e81b05bb` 的 [zed-xim 0.3.0](https://crates.io/crates/zed-xim/0.3.0) 工作区根目录附带的 MIT 正文。
- macOS 的 objc2 系列包沿用上游的 [MIT 许可](https://github.com/madsmtm/objc2/blob/e282618be4c3a3b9542957e0c8540e9588472ce8/LICENSE.txt)及[许可说明](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md)。同时提供 Zlib、Apache-2.0 和 MIT 的包选用 Apache-2.0。
- Windows GNU 目标另附 [MinGW-w64 13.0 的声明](https://raw.githubusercontent.com/mingw-w64/mingw-w64/v13.0.0/COPYING)、[GPLv3](https://www.gnu.org/licenses/gpl-3.0.txt) 和 [GCC 运行库例外 3.1](https://www.gnu.org/licenses/gcc-exception-3.1.txt)。GPLv3 正文来自 Debian 的 `common-licenses/GPL-3`。

Rust 标准库沿用仓库的 `rust/RUNTIME-LICENSE`。栖图和只读速览均按根目录 `LICENSE` 中的 AGPL-3.0-only 发布。
