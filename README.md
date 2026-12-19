<img src="crates/zed/resources/app-icon-inkstone.png" width="112" alt="Inkstone">

# Inkstone

[中文说明](README.zh-CN.md) · [Source changes](https://github.com/MrBolan/Inkstone/compare/08f48d4...main) · [Upstream Suzuri](https://github.com/harrywang/suzuri)

Write a paper, run a notebook and ask Codex about a selection in the same editor.

Inkstone is an independent fork of [Suzuri](https://github.com/harrywang/suzuri), built on [Zed](https://github.com/zed-industries/zed). This is a source release. The macOS build below produces a locally signed app. The project does not currently publish notarized installers.

## Three things to try

1. **Ask about a selection.** Open a project, start a thread in the Agent Panel and sign in to Codex when prompted. Select one range in a file or notebook cell. Check the context preview before sending. Dismiss the preview to leave the selection out of your message.
2. **Complete a live Python object.** Open an `.ipynb` and select a Python kernel with `ipykernel`. Run `items = {"paper": 1}` in one cell, then type `items.` in another. The editor queries the kernel for completions and function hints. The kernel determines what it can suggest. Restarting it clears variables.
3. **Preview LaTeX.** Open a `.tex` file, even a single file opened from Finder. Run `typeset preview: open live preview` from the command palette. The PDF opens alongside the source and updates on save. The default engine is `latexmk`. You can also use the managed TeX installation offered at first preview.

## Codex and local data

Codex is the only chat agent. The editor uses the [Codex ACP adapter](https://github.com/agentclientprotocol/codex-acp) from the ACP registry. First use requires network access to fetch the adapter and authenticate. Access to Codex is supplied by your own account. Editing files and running a local kernel require no Zed account.

Inkstone does not sign you into Zed, surface plan upgrades or offer Zed-hosted collaboration. Other agents' saved threads are left untouched and are never reopened with Codex. Terminal sessions, language servers and optional code-completion providers are separate from chat.

On macOS, Inkstone uses `~/.config/inkstone` for settings and `~/Library/Application Support/Inkstone` for app data. It does not import a personal keymap automatically. The Codex adapter can still use the machine's existing Codex configuration.

## Build on macOS

Install Git, Xcode with its command-line tools, Python 3 and Rust via rustup. See the [upstream macOS prerequisites](docs/src/development/macos.md). Rustup reads the pinned version from [rust-toolchain.toml](rust-toolchain.toml). The build downloads dependencies and generates the third-party license inventory.

```sh
git clone https://github.com/MrBolan/Inkstone.git
cd Inkstone
script/build-inkstone-mac
open target/Inkstone.app
```

The macOS build fetches Symbols Nerd Font Mono 3.4.0 from the official Nerd Fonts release for terminal icons. It verifies the archive and the extracted files with SHA-256, then reuses the verified files offline. For direct Cargo builds, run `python3 script/prepare-inkstone-font` first to include the icons. The font stays out of Git. See the [font notes](assets/fonts/nerd-symbols/SOURCE.md) before distributing a compiled app.

The script leaves existing apps untouched. For a rebuild, pass a new output path such as `script/build-inkstone-mac "$HOME/Applications/Inkstone-test.app"`. Set `INKSTONE_PROFILE=dev` for a debug build. Inkstone does not install upstream updates. Rebuild from a newer commit to update it.

## Development

Run the targeted checks from the repository root on macOS.

```sh
script/verify-macos-document-types
cargo test --locked -p gpui_platform -p agent_ui -p sidebar -p title_bar \
  -p settings_ui -p edit_prediction_ui -p repl -p typeset_preview \
  --features gpui_platform/runtime_shaders,title_bar/test-support \
  --lib -- inkstone_ test_codex_selection_ notebook::notebook_ui:: \
  kernels::queries:: single_file_latex_preview_
```

### App icon

Edit the [SVG master](crates/zed/resources/app-icon-inkstone.svg) and run `node script/generate-inkstone-icons.mjs` with `rsvg-convert` from librsvg installed. The welcome screen uses a monochrome version that follows the editor theme. The macOS script builds an ICNS and adds an icon catalog when Xcode supports it.

## Modification notice

On 2026-12-18, [MrBolan](https://github.com/MrBolan) modified Suzuri v0.8.2 and incorporated subsequent upstream changes through [08f48d4](https://github.com/harrywang/suzuri/commit/08f48d46da48afb1d56c9707b915239c31ff9f6d). Inkstone changes the chat agent, account controls, selection handling, notebook completion, single-file PDF preview, macOS file associations and application identity. It is independent of the Suzuri, Zed and OpenAI teams.

Inkstone is distributed under [GPL-3.0-or-later](LICENSE-GPL), with [Apache-2.0](LICENSE-APACHE) components where marked. The original notices and component licenses remain in effect.

## Credits and upstream history

Suzuri credits the following contributors for its additions to Zed.

- [Harry Wang](https://github.com/harrywang)
- [Silouan Wright](https://github.com/silouanwright) — live-preview concealment fixes
- [David Turnbull](https://github.com/dsturnbull) — the PDF viewer ([zed#51040](https://github.com/zed-industries/zed/pull/51040)) and the hayro text-extraction work it builds on
- [Junsen Wang](https://github.com/phyjswang) — live-preview display math fixes

The repository retains the Git history of Suzuri and [Zed](https://github.com/zed-industries/zed), including contributions made before this fork.

Projects used by Suzuri and Inkstone include

- [Zed](https://zed.dev) — the editor underneath everything
- [hayro](https://github.com/LaurenzV/hayro) by Laurenz Stampfl — pure-Rust PDF rendering
- [markdown-oxide](https://github.com/Feel-ix-343/markdown-oxide) by Felix Zeller — the PKM language server behind wikilinks, backlinks, and link diagnostics
- [Typst](https://github.com/typst/typst) — the compiler behind Typst live preview
- [TinyTeX](https://github.com/rstudio/tinytex) by Yihui Xie — the relocatable TeX Live behind LaTeX live preview

## Upstream notices

Suzuri is a modified version of [Zed](https://github.com/zed-industries/zed), the editor by Zed Industries, Inc. Neither Inkstone nor Suzuri is affiliated with, endorsed by or sponsored by Zed Industries, Inc. “Zed” is a trademark of Zed Industries, Inc. The name identifies the upstream editor.

Upstream copyright remains with Zed Industries, Inc. and the respective contributors. Per-file notices are preserved. The build generates the third-party license inventory with [cargo-about](https://github.com/EmbarkStudios/cargo-about) using the [project configuration](script/licenses/zed-licenses.toml).
