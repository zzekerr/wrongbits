# wrongbits

Float error map in Rust. Win32 only, no crates.

Type a formula with `x` and `y` and see where `f32` loses precision, pixel by pixel. Hover a pixel to see which operation broke it.

![screenshot](images/print.png)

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

**Keys**

| | |
| --- | --- |
| Tab / Shift+Tab | next / previous example |
| R | reset the view |
| V | error / value |
| F11 / F | fullscreen |
| Esc | unpin / leave fullscreen / leave the box |

You can also pass a formula: `wrongbits.exe "sqrt(x*x + 1) - x"`

## Formulas

`+ - * / ^`, `x`, `y`, `pi`, `e`, numbers like `1e-3` and `sqrt cbrt sin cos tan asin acos atan sinh cosh tanh exp expm1 log ln log1p log2 log10 abs floor hypot atan2 min max pow`.

`2x`, `xy`, `3sin(x)` and `(x+1)(x-1)` work too.

## Build

Needs Rust 1.88+.

```bat
cargo build --release
target\release\wrongbits.exe
```

## How it works

Every pixel runs the formula in `f32` and in `f64`. Error is `log2(ulps + 1)`, where ulps is the distance between `f32` and `f64` rounded to `f32`. In the tree each operation runs in `f32` on the exact inputs rounded to `f32`, so it shows only its own error: in `1 - cos(x)` it's the `-`, not the `cos`. Where `f64` breaks too the map has purple stripes (`f64?`). Gray stripes are `nan`.

## License

MIT
