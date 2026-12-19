# Terminal icons in local Inkstone builds

The repository contains no Nerd Fonts binary. The macOS build runs
`python3 script/prepare-inkstone-font` before Cargo. It downloads
[NerdFontsSymbolsOnly.zip from v3.4.0](https://github.com/ryanoasis/nerd-fonts/releases/download/v3.4.0/NerdFontsSymbolsOnly.zip)
and verifies the archive against the pinned [upstream SHA-256](https://github.com/ryanoasis/nerd-fonts/releases/download/v3.4.0/SHA-256.txt).
Only the unmodified `SymbolsNerdFontMono-Regular.ttf` and the upstream
`LICENSE` and `README.md` are extracted. All three are checked before reuse.
For an offline build, copy these exact files here from a verified download.
Keep them out of Git.

## Redistribution

The locally built app embeds the font. Before sharing a binary, review the
[glyph sources](https://github.com/ryanoasis/nerd-fonts/blob/master/src/glyphs/README.md)
and the [v3.4.0 license inventory](https://github.com/ryanoasis/nerd-fonts/blob/v3.4.0/license-audit.md).
The [maintainer explains](https://github.com/ryanoasis/nerd-fonts/discussions/1908)
that the MIT license in the archive covers the base font. The icon sets have
separate terms and notices. In particular, Pomicons and Weather Icons use
SIL OFL 1.1. See [OFL FAQ 3.2](https://openfontlicense.org/ofl-faq/) for the
conditions on distributing a font that incorporates those glyphs.

Font Logos 1.3.0, copyright 2014–2024 Lukas W, uses
[The Unlicense](https://github.com/lukas-w/font-logos/blob/v1.3.0/LICENSE).
The [project's trademark notice](https://github.com/lukas-w/font-logos/blob/v1.3.0/README.md)
reserves brand icons for representing their respective products or companies.
