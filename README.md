# Calculator

The SplashOS calculator, written in Rust with GTK 4 and libadwaita. It
follows GNOME Calculator's modes and expression language; the code is new.

- **Basic, Advanced, Programming, Conversion** from the title menu or
  `Alt+1` to `Alt+4`.
- **Expressions as you would write them**: `2π`, `3(4+5)`, `sin² 30`,
  `sin⁻¹ 1`, `√2`, `|−3|`, `5!`, `x = 5`, and `200 + 10%` is 220. The result
  shows while you type.
- **Exact where it counts**: numbers carry 256 bits, so `0.1 + 0.2 − 0.3` is
  0 and a result typed on (`÷3`, then `×3`) keeps its full precision.
- **Programming**: hexadecimal, decimal, octal and binary at once, 8 to 64
  bit words, AND/OR/XOR/NOT and shifts, and bits you can click.
- **Conversion**: ten categories, with expressions as the amount.

Not there (GNOME Calculator has them): financial mode, currencies, complex
numbers.

| File | What |
|------|------|
| `src/number.rs` | the 256-bit number, rounding and how results are written |
| `src/eval.rs` | tokenizer and parser |
| `src/units.rs` | unit tables |
| `src/gui.rs` | the window |

## Building

```sh
cargo build --release
```

Needs GTK 4.12+ and libadwaita 1.5+. On SplashOS that libadwaita is
[SplashAdwaita](https://github.com/MVDW-SplashOS/SplashAdwaita), a drop-in
replacement: the app gets the SplashOS look from it without any code of its
own. To see that look on another distribution, build against SplashShell's
`.devdeps` (see its README).

`packaging/` is the SplashBuilder recipe. `.github/workflows/package.yml`
publishes the source tarball with the vendored crates as
`v<version>`. For `configuration/upstream-sources.yml`:

```yaml
splash_calculator:
  url: "https://github.com/MVDW-SplashOS/SplashCalculator/releases/download/v{VERSION}/splash_calculator-{VERSION}.tar.xz"
  subdir: true
```

## Tests

```sh
cargo test --lib
env -u WAYLAND_DISPLAY GDK_BACKEND=x11 xvfb-run -a cargo test --test gui
```

The GUI test opens the real window; without unsetting `WAYLAND_DISPLAY` it
would open on your own desktop. `SPLASH_SHOTS=<dir>` saves pictures of it.

## License

GPL-3.0-or-later.
