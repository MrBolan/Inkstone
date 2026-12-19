<img src="crates/zed/resources/app-icon-inkstone.png" width="112" alt="Inkstone">

# Inkstone

[English](README.md) · [查看源码改动](https://github.com/MrBolan/Inkstone/compare/08f48d4...main) · [上游 Suzuri](https://github.com/harrywang/suzuri)

在同一个编辑器里写 LaTeX、预览 PDF、运行 Jupyter Notebook，也可以选中一段代码或正文，直接问 Codex。

Inkstone 是从 [Suzuri](https://github.com/harrywang/suzuri) 独立开发的开源编辑器，底层使用 [Zed](https://github.com/zed-industries/zed)。当前提供源码和 macOS 本地构建脚本，暂未提供经过 Apple 公证的安装包。

## 上手试试

1. **让 Codex 读选区。** 打开项目，在助手面板新建对话，按提示登录 Codex。在文件或 Notebook 单元格里选中一段内容，发送前检查输入框里的选区预览。如果这次不想带上选区，关闭预览即可。
2. **补全正在运行的 Python 对象。** 打开 `.ipynb`，选择装有 `ipykernel` 的 Python 内核。在一个单元格里执行 `items = {"paper": 1}`，再到另一个单元格输入 `items.`，候选会自动弹出。补全和函数提示来自当前内核，重启内核后需要重新运行定义变量的单元格。
3. **并排预览 LaTeX 和 PDF。** 从 Finder 打开单个 `.tex` 文件，或在项目中打开文件。在命令面板执行 `typeset preview: open live preview`，保存源码即可更新旁边的 PDF。默认使用 `latexmk`，首次预览时也可以按提示安装托管的 TeX 环境。

## 账号与本地数据

Codex 是唯一的对话助手。首次使用时，Inkstone 需要联网从 ACP 注册表获取 [Codex 适配器](https://github.com/agentclientprotocol/codex-acp) 并完成授权。使用 Codex 需要自己的账号，编辑文件和运行本地内核无需登录 Zed。

Inkstone 移除了 Zed 账号登录和订阅升级入口，也不提供 Zed 托管的协作功能。原有其他助手的对话会保留在原处，不会自动交给 Codex。终端、语言服务器和可选的代码补全服务独立于对话助手。

在 macOS 上，设置目录是 `~/.config/inkstone`，应用数据位于 `~/Library/Application Support/Inkstone`。Inkstone 不会自动导入其他编辑器的个人快捷键。Codex 适配器可以沿用本机已有的 Codex 配置。

## 在 macOS 上构建

准备好 Git、Xcode 及其命令行工具、Python 3，并用 rustup 安装 Rust。可参考[上游构建说明](docs/src/development/macos.md)。rustup 会读取[项目指定的工具链版本](rust-toolchain.toml)。首次构建需要联网下载依赖并生成第三方许可清单。

```sh
git clone https://github.com/MrBolan/Inkstone.git
cd Inkstone
script/build-inkstone-mac
open target/Inkstone.app
```

macOS 构建脚本会从 Nerd Fonts 官方发行页下载终端图标字体 Symbols Nerd Font Mono 3.4.0，校验压缩包和提取文件的 SHA-256，之后可离线复用校验通过的文件。直接使用 Cargo 构建时，可先运行 `python3 script/prepare-inkstone-font` 加入图标。字体文件不会提交到 Git。公开分发编译好的应用前，请先核对[字体授权说明](assets/fonts/nerd-symbols/SOURCE.md)。

构建脚本会在本地签名，遇到同名应用时会停止。再次构建可指定新路径，例如 `script/build-inkstone-mac "$HOME/Applications/Inkstone-test.app"`。需要调试版时设置 `INKSTONE_PROFILE=dev`。如需更新，请拉取最新源码并重新构建。

## 开发与图标

可按[开发说明](README.md#development)运行针对性测试。图标以深色砚台为底，用一笔米白色的笔画和一枚朱红印记组成小写字母 **i**。修改 [SVG 源文件](crates/zed/resources/app-icon-inkstone.svg) 后，安装 Node.js 和提供 `rsvg-convert` 的 librsvg，再运行 `node script/generate-inkstone-icons.mjs` 生成各尺寸图标及欢迎页标志。

## 来源和许可

2026 年 12 月 18 日，[MrBolan](https://github.com/MrBolan) 在 Suzuri v0.8.2 基础上完成上述改动，并合入上游截至 [08f48d4](https://github.com/harrywang/suzuri/commit/08f48d46da48afb1d56c9707b915239c31ff9f6d) 的变更。Inkstone 独立于 Suzuri、Zed 和 OpenAI 团队。

本项目主要采用 [GPL-3.0-or-later](LICENSE-GPL)，部分组件按各自标注采用 [Apache-2.0](LICENSE-APACHE)。上游版权声明和组件许可继续有效。感谢 [Suzuri、Zed 及各依赖项目的贡献者](README.md#credits-and-upstream-history)。
