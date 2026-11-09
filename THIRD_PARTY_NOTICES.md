# Third-party notices

## Adwaita Mono

- Project: Adwaita Fonts, https://gitlab.gnome.org/GNOME/adwaita-fonts
- Release: 51.0, `adwaita-fonts-51.0.tar.xz`, SHA-256
  `fa104ae2c1b96580d322f563ffe8b2dfca5296b0eca4971efd2d8011405123d2`
- Files: `mono/AdwaitaMono-Regular.ttf`, copied unchanged to
  `crates/rappel-text/fixtures/fonts/`, where it serves tests only
- License: SIL Open Font License 1.1, full text in
  `crates/rappel-text/fixtures/fonts/AdwaitaMono-LICENSE.txt`
- Copyright:

  ```text
  Copyright (c) 2016, The Inter Project Authors (https://github.com/rsms/inter)
  Copyright (c) 2015-2025, Renzhi Li (aka. Belleve Invis, belleve@typeof.net)
  Copyright (c) 2025, Jamie Gravendeel (https://jamie.garden)
  Copyright (c) 2025, Florian Müllner
  ```

## foot

- Project: foot, https://codeberg.org/dnkl/foot
- Commit: `ab33c9a19d626f8d0ac0bd1adfdba21946ada948`, tag 1.28.0
- Files: `slave.c`. Its list of the variables of other terminals, which it
  removes from the environment of its shell, is copied to
  `crates/rappel-pty/src/env.rs`.
- License: MIT
- Copyright and license:

  ```text
  MIT License

  Copyright (c) 2019 Daniel Eklöf

  Permission is hereby granted, free of charge, to any person obtaining a copy
  of this software and associated documentation files (the "Software"), to deal
  in the Software without restriction, including without limitation the rights
  to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
  copies of the Software, and to permit persons to whom the Software is
  furnished to do so, subject to the following conditions:

  The above copyright notice and this permission notice shall be included in all
  copies or substantial portions of the Software.

  THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
  FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
  AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
  LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
  OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
  SOFTWARE.
  ```

## Ghostty

- Project: Ghostty, https://github.com/ghostty-org/ghostty
- Commit: `83fb95624b0439ee660c2679b43b38c8b63769cd`, tag v1.4.0
- Files:
  - `src/font/Metrics.zig` and `src/font/face/freetype.zig`. Their
    estimates of the underline and strikeout that a font does not state,
    and their handling of a zero thickness, are adapted in
    `crates/rappel-text/src/metrics.rs`.
  - `src/terminal/color.zig`. Its 6x6x6 cube and gray ramp are copied to
    `crates/rappel-ui/src/palette.rs`.
  - `src/renderer/generic.zig`. Its rules for the colors of cells and of
    the cursor are adapted in `crates/rappel-ui/src/terminal.rs`.
  - `src/font/sprite/draw/special.zig`. Its placement of underlines,
    strikeouts, overlines and cursor shapes in a cell is adapted in
    `crates/rappel-ui/src/terminal.rs`.
  - `src/renderer/cursor.zig`. Its hollow cursor for a terminal without
    the focus is adapted in `crates/rappel-ui/src/terminal.rs`.
- License: MIT
- Copyright and license:

  ```text
  MIT License

  Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors

  Permission is hereby granted, free of charge, to any person obtaining a copy
  of this software and associated documentation files (the "Software"), to deal
  in the Software without restriction, including without limitation the rights
  to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
  copies of the Software, and to permit persons to whom the Software is
  furnished to do so, subject to the following conditions:

  The above copyright notice and this permission notice shall be included in all
  copies or substantial portions of the Software.

  THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
  FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
  AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
  LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
  OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
  SOFTWARE.
  ```

## GitHub Theme

- Project: GitHub Theme for VS Code, https://github.com/primer/github-vscode-theme
- Commit: `ad3f17519f2f7d7060afffac2b557c69c4534610`, tag v6.3.5
- Files: `src/colors.js` and `src/theme.js`. The foreground of the
  terminal and the background of the editor in its GitHub Dark Default
  theme are copied to `crates/rappel-ui/src/palette.rs`.
- License: MIT
- Copyright and license:

  ```text
  MIT License

  Copyright (c) 2020 Primer

  Permission is hereby granted, free of charge, to any person obtaining a copy
  of this software and associated documentation files (the "Software"), to deal
  in the Software without restriction, including without limitation the rights
  to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
  copies of the Software, and to permit persons to whom the Software is
  furnished to do so, subject to the following conditions:

  The above copyright notice and this permission notice shall be included in all
  copies or substantial portions of the Software.

  THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
  FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
  AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
  LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
  OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
  SOFTWARE.
  ```

## Primer Primitives

- Project: Primer Primitives, https://github.com/primer/primitives
- Release: 7.10.0, `primitives-7.10.0.tgz` on npm, SHA-256
  `cf376ee958b9e4640dec2a671158d9984ae4d9e7351fe367f1dbec1b15468df9`
- Files: `dist/json/colors/dark.json`. Its 16 ANSI colors, which the
  GitHub Dark Default theme gives the terminal, are copied to
  `crates/rappel-ui/src/palette.rs`.
- License: MIT
- Copyright and license:

  ```text
  The MIT License (MIT)

  Copyright (c) 2018 GitHub Inc.

  Permission is hereby granted, free of charge, to any person obtaining a copy
  of this software and associated documentation files (the "Software"), to deal
  in the Software without restriction, including without limitation the rights
  to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
  copies of the Software, and to permit persons to whom the Software is
  furnished to do so, subject to the following conditions:

  The above copyright notice and this permission notice shall be included in all
  copies or substantial portions of the Software.

  THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
  FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
  AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
  LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
  OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
  SOFTWARE.
  ```

## Windows Terminal

- Project: Windows Terminal, https://github.com/microsoft/terminal
- Commit: `703ef7f969d90d3f7e132b9a5f51a8815e77d586`
- Files: `src/renderer/atlas/dwrite_helpers.hlsl` and
  `src/renderer/atlas/dwrite_helpers.cpp`. Their contrast and gamma
  formulas are adapted to WGSL in `crates/rappel-render/src/shaders/`, and
  to Rust in the CPU reference of `crates/rappel-render/tests/offscreen.rs`.
  Their table of gamma ratios is copied to
  `crates/rappel-render/src/correction.rs`.
- License: MIT
- Copyright and license:

  ```text
  Copyright (c) Microsoft Corporation. All rights reserved.

  MIT License

  Permission is hereby granted, free of charge, to any person obtaining a copy
  of this software and associated documentation files (the "Software"), to deal
  in the Software without restriction, including without limitation the rights
  to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
  copies of the Software, and to permit persons to whom the Software is
  furnished to do so, subject to the following conditions:

  The above copyright notice and this permission notice shall be included in all
  copies or substantial portions of the Software.

  THE SOFTWARE IS PROVIDED *AS IS*, WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
  IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
  FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
  AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
  LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
  OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
  SOFTWARE.
  ```
