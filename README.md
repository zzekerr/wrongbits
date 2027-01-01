# wrongbits

Float error map in Rust. Win32 and web, no crates.

Runs in the browser: https://zzekerr.github.io/wrongbits/

Type a formula with `x` and `y` and see where `f32` loses precision, pixel by pixel. Hover a pixel to see which operation broke it.

![screenshot](images/print.png)

Press B to color each pixel by the operation to blame:

![blame](images/blame.png)

## Controls

**Mouse**

| | |
| --- | --- |
| Left drag | move the map |
| Wheel | zoom |
| Hover a pixel | shows the error, the values and each operation |
| Click | pin a point |
| Right click | unpin |
| Click the formula | type, or use the keypad |
| Drag the divider | compare two formulas |

**Keys**

| | |
| --- | --- |
| Tab / Shift+Tab | next / previous example |
| R | reset the view |
| W | pin the worst point on screen |
| B | error / blame |
| V | error / value |
| X | compare with the fix |
| H | f32 / f16 |
| S | save the map as png |
| F11 / F | fullscreen |
| Esc | unpin / leave fullscreen / leave the box |

You can also pass a formula: `wrongbits.exe "sqrt(x*x + 1) - x"`

## Formulas

`+ - * / ^`, `x`, `y`, `pi`, `e`, numbers like `1e-3` and `sqrt cbrt sin cos tan asin acos atan sinh cosh tanh exp expm1 log ln log1p log2 log10 abs floor ceil round hypot atan2 min max pow mod`.

`2x`, `xy`, `3sin(x)` and `(x+1)(x-1)` work too.

Two formulas with `;` split the screen: `exp(x) - 1; expm1(x)`.

## Build

Needs Rust 1.88+.

```bat
cargo build --release
target\release\wrongbits.exe
```

Web version, in `docs`:

```powershell
rustup target add wasm32-unknown-unknown
rustc --edition 2021 --crate-type cdylib --target wasm32-unknown-unknown -C opt-level=s -C codegen-units=1 -C panic=abort -C lto -C strip=symbols --remap-path-prefix "$HOME=~" -o docs/wrongbits.wasm src/web.rs
```

## How it works

Every pixel runs the formula in `f32` and in `f64`. Error is `log2(ulps + 1)`, where ulps is the distance between `f32` and `f64` rounded to `f32`. In the tree each operation runs in `f32` on the exact inputs rounded to `f32`, so it shows only its own error: in `1 - cos(x)` it's the `-`, not the `cos`. Blame picks the worst one. Where `f64` breaks too the map has purple stripes (`f64?`). Gray stripes are `nan`. In `f16` mode every result is rounded to 16 bits.

The green line is a better way to write it. X puts it on the other side.

## License

MIT
