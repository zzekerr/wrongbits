#![windows_subsystem = "windows"]

mod expr;
mod win;

use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;
use std::thread;

use expr::{bits, g, leaf, step, unsure, Expr, Op, MAX};
use win::*;

const PRESETS: &[(&str, f64, f64, f64)] = &[
    ("sqrt(x*x + y*y) - 1", 0.0, 0.0, 4.0),
    ("x*x - y*y; (x + y) * (x - y)", 0.0, 0.0, 4.0),
    ("(1 - cos(x)) / (x*x)", 0.0, 0.0, 0.02),
    ("exp(x) - 1; expm1(x)", 0.0, 0.0, 0.002),
    ("sqrt(x + 1) - sqrt(x); 1 / (sqrt(x + 1) + sqrt(x))", 5e5, 0.0, 1e6),
    ("log(1 + x*y); log1p(x*y)", 0.0, 0.0, 0.01),
    ("sin(exp(x + 2)) - y", 0.0, 0.0, 4.0),
];

const KEYS: [&str; 49] = [
    "7", "8", "9", "/", "(", ")", "del",
    "4", "5", "6", "*", "^", ",", "clear",
    "1", "2", "3", "-", "x", "y", "pi",
    "0", ".", "e", "+", "abs", "floor", "min",
    "sqrt", "cbrt", "pow", "hypot", "max", "atan2", "exp",
    "sin", "cos", "tan", "asin", "acos", "atan", "expm1",
    "sinh", "cosh", "tanh", "log", "log1p", "log2", "log10",
];
const COLS: i32 = 7;

const UNDEF: u32 = 0x0e0e11;
const PANEL: u32 = 0x202126;
const NAN: [u32; 2] = [0x1a1a1a, 0x262626];
const SHAKY: [u32; 2] = [0x2a1f3a, 0x3a2c50];
const LIGHT: u32 = rgb(225, 225, 230);
const DARK: u32 = rgb(150, 152, 160);
const BOX: u32 = rgb(32, 33, 38);
const COLORS: [u32; 8] = [0xe8604c, 0x4c8ee8, 0xf0b840, 0x4cc08a, 0xc070d8, 0x50c8d8, 0xf08cb0, 0xa0b050];
const GRAY: u32 = 0x8a8c96;
const MIXED: usize = 31;
const HINT: &str = "type a formula in x and y";

static MAIN: AtomicIsize = AtomicIsize::new(0);
static EDIT_PROC: AtomicIsize = AtomicIsize::new(0);
static BRUSH: AtomicIsize = AtomicIsize::new(0);
static FOCUS: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq)]
enum Mode { Error, Blame, Value }

#[derive(Clone, Copy, Default)]
struct Stats {
    sum: [f64; 2],
    n: [u32; 2],
    bad: [u32; 2],
    seen: u32,
    peak: (usize, i32, i32, i32),
    blame: [u32; MIXED + 1],
}

struct App {
    hwnd: H,
    edit: H,
    mem: H,
    bitmap: H,
    bits: *mut u32,
    w: i32,
    h: i32,
    u: f32,
    cw: i32,
    line: i32,
    map: Vec<u32>,
    exprs: Vec<Expr>,
    ops: Vec<(Op, String)>,
    cut: f64,
    grip: bool,
    error: String,
    span: Option<(usize, usize)>,
    preset: usize,
    cx: f64,
    cy: f64,
    scale: f64,
    mouse: Option<(i32, i32)>,
    drag: Option<(i32, i32)>,
    tracking: bool,
    dirty: bool,
    mode: Mode,
    press: Option<(i32, i32)>,
    typing: bool,
    pin: Option<(f64, f64)>,
    stats: Stats,
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn pack(r: f32, g: f32, b: f32) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn lerp(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> u32 {
    pack(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn heat(t: f32) -> u32 {
    const STOPS: [(f32, (f32, f32, f32)); 8] = [
        (0.0, (16.0, 20.0, 32.0)),
        (1.0, (16.0, 20.0, 32.0)),
        (3.0, (30.0, 70.0, 150.0)),
        (8.0, (70.0, 140.0, 220.0)),
        (14.0, (170.0, 70.0, 170.0)),
        (20.0, (240.0, 80.0, 50.0)),
        (24.0, (255.0, 220.0, 90.0)),
        (32.0, (255.0, 255.0, 255.0)),
    ];
    if t < 0.0 {
        return UNDEF;
    }
    for k in 1..STOPS.len() {
        let (t1, c1) = STOPS[k];
        if t <= t1 {
            let (t0, c0) = STOPS[k - 1];
            return lerp(c0, c1, (t - t0) / (t1 - t0));
        }
    }
    0xffffff
}

fn value_color(v: f64) -> u32 {
    if v.is_nan() {
        return UNDEF;
    }
    let k = 1.0 - 1.0 / (1.0 + v.abs().min(1e30) as f32);
    let end = if v >= 0.0 { (240.0, 150.0, 60.0) } else { (70.0, 140.0, 240.0) };
    lerp((16.0, 18.0, 24.0), end, k)
}

fn shade(c: u32, t: usize) -> u32 {
    let k = 0.4 + 0.6 * (t as f32 / 128.0).min(1.0);
    let ch = |s: u32| (c >> s & 255) as f32 * k;
    pack(ch(16), ch(8), ch(0))
}

fn stripe(x: usize, y: usize, c: [u32; 2]) -> u32 {
    c[((x + y) >> 2) & 1]
}

fn tint(t: f32) -> u32 {
    if t <= 1.0 {
        return rgb(160, 162, 170);
    }
    let c = lerp((230.0, 200.0, 90.0), (255.0, 80.0, 60.0), ((t - 1.0) / 23.0).min(1.0));
    rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
    RECT { left, top, right, bottom }
}

fn short(e: &Expr, x: f32, y: f32) -> (String, u32) {
    let (d, f, c) = e.eval(x, y);
    let r = e.nodes.len() - 1;
    if d[r].is_nan() {
        return ("nan".into(), DARK);
    }
    if unsure(c[r]) {
        return ("f64?".into(), DARK);
    }
    let b = bits(f[r], d[r]);
    (format!("{b:.1} bits"), tint(b))
}

fn avg(sum: f64, n: u32, d: usize) -> String {
    if n == 0 { "-".into() } else { format!("{:.d$}", sum / n as f64) }
}

fn inside(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn overlap(a: RECT, b: RECT) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

impl Stats {
    fn add(mut self, o: Stats) -> Stats {
        for i in 0..2 {
            self.sum[i] += o.sum[i];
            self.n[i] += o.n[i];
            self.bad[i] += o.bad[i];
        }
        for (a, b) in self.blame.iter_mut().zip(o.blame) {
            *a += b;
        }
        self.seen += o.seen;
        self.peak = self.peak.max(o.peak);
        self
    }
}

impl App {
    fn px(&self, n: i32) -> i32 {
        (n as f32 * self.u).round() as i32
    }

    fn world(&self, px: i32, py: i32) -> (f64, f64) {
        let x = self.cx + (px as f64 + 0.5 - self.w as f64 / 2.0) * self.scale;
        let y = self.cy - (py as f64 + 0.5 - self.h as f64 / 2.0) * self.scale;
        (x, y)
    }

    fn screen(&self, x: f64, y: f64) -> (i32, i32) {
        let px = self.w as f64 / 2.0 + (x - self.cx) / self.scale - 0.5;
        let py = self.h as f64 / 2.0 - (y - self.cy) / self.scale - 0.5;
        (px.clamp(-1e6, 1e6).round() as i32, py.clamp(-1e6, 1e6).round() as i32)
    }

    fn mark(&mut self, x: i32, y: i32) {
        let (r, s) = (self.px(9), self.px(2));
        for (o, c) in [(1, 0), (0, 0xffffff)] {
            for (a, b) in [(-r, -s - 1), (s + 1, r)] {
                self.fill(rect(x + a, y - o, x + b + 1, y + o + 1), c);
                self.fill(rect(x - o, y + a, x + o + 1, y + b + 1), c);
            }
        }
    }

    fn click(&mut self, x: i32, y: i32) {
        if let Some((px, py)) = self.press.take() {
            if (x - px).abs() + (y - py).abs() < 4 {
                self.pin = Some(self.world(x, y));
                self.redraw();
            }
        }
    }

    fn reset(&mut self) {
        let (_, cx, cy, width) = PRESETS[self.preset];
        self.look(cx, cy, width);
    }

    fn look(&mut self, cx: f64, cy: f64, width: f64) {
        self.cx = cx;
        self.cy = cy;
        self.scale = width / self.w.max(1) as f64;
        self.dirty = true;
    }

    fn redraw(&self) {
        unsafe { InvalidateRect(self.hwnd, null(), 0) };
    }

    fn keypad(&self) -> RECT {
        let e = self.edit_box();
        let rows = KEYS.len() as i32 / COLS;
        let top = e.bottom + self.px(4);
        rect(e.left, top, e.right, top + rows * (self.line + self.px(14)))
    }

    fn key_rect(&self, k: usize) -> RECT {
        let r = self.keypad();
        let ch = self.line + self.px(14);
        let (col, row) = (k as i32 % COLS, k as i32 / COLS);
        RECT {
            left: r.left + (r.right - r.left) * col / COLS,
            top: r.top + row * ch,
            right: r.left + (r.right - r.left) * (col + 1) / COLS,
            bottom: r.top + (row + 1) * ch,
        }
    }

    fn key_at(&self, x: i32, y: i32) -> Option<usize> {
        if !self.typing {
            return None;
        }
        (0..KEYS.len()).find(|&k| inside(self.key_rect(k), x, y))
    }

    fn draw_keys(&mut self) {
        self.fill(self.keypad(), PANEL);
        let hot = self.mouse.and_then(|(x, y)| self.key_at(x, y));
        let gap = self.px(2);
        for (k, label) in KEYS.iter().enumerate() {
            let b = self.key_rect(k);
            let b = rect(b.left + gap, b.top + gap, b.right - gap, b.bottom - gap);
            let c = match *label {
                "del" | "clear" => 0x46282c,
                _ if label.as_bytes()[0].is_ascii_digit() || *label == "." => 0x2c2e36,
                _ if label.len() == 1 || *label == "pi" => 0x383c4a,
                _ => 0x24304a,
            };
            self.fill(b, if hot == Some(k) { c + 0x161616 } else { c });
        }
    }

    fn label_keys(&self) {
        for (k, label) in KEYS.iter().enumerate() {
            let b = self.key_rect(k);
            let x = (b.left + b.right) / 2 - self.cw * label.len() as i32 / 2;
            self.text(x, (b.top + b.bottom - self.line) / 2 + 1, label, LIGHT);
        }
    }

    fn edit_box(&self) -> RECT {
        let pad = self.px(12);
        rect(pad, pad, pad + self.px(560).min(self.w - 2 * pad), pad + self.line + self.px(16))
    }

    fn resize(&mut self, w: i32, h: i32) {
        if w == self.w && h == self.h {
            return;
        }
        let mut bmi = BITMAPINFO::default();
        bmi.header.size = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.header.width = w;
        bmi.header.height = -h;
        bmi.header.planes = 1;
        bmi.header.bit_count = 32;
        let mut p = null_mut();
        let new = unsafe { CreateDIBSection(self.mem, &bmi, 0, &mut p, 0, 0) };
        if new == 0 {
            return;
        }
        let first = self.w == 0;
        self.w = w;
        self.h = h;
        if first {
            self.reset();
        }
        self.map = vec![0; (w * h) as usize];
        self.dirty = true;
        self.bits = p as *mut u32;
        let r = self.edit_box();
        unsafe {
            SelectObject(self.mem, new);
            DeleteObject(self.bitmap);
            MoveWindow(self.edit, r.left + self.px(10), r.top + self.px(8), r.right - r.left - self.px(20),
                       self.line + 2, 1);
        }
        self.bitmap = new;
    }

    fn compute(&mut self) {
        let w = self.w as usize;
        self.stats = Stats::default();
        if self.exprs.is_empty() {
            self.map.fill(UNDEF);
            return;
        }
        let threads = thread::available_parallelism().map_or(4, |n| n.get()).min(32);
        let lut: [u32; 257] = std::array::from_fn(|i| heat(i as f32 / 8.0));
        let mut map = std::mem::take(&mut self.map);
        {
            let chunks = Mutex::new(map.chunks_mut(w * 4).enumerate());
            let (chunks, exprs, ops, mode, lut) = (&chunks, &self.exprs, &self.ops, self.mode, &lut);
            let (cx, cy, scale, hw, hh) = (self.cx, self.cy, self.scale, self.w as f64 / 2.0, self.h as f64 / 2.0);
            let cut = self.cut_x() as usize;
            let (top, end) = (self.edit_box().bottom as usize, (self.h - self.px(64)) as usize);
            self.stats = thread::scope(|s| {
                let hs: Vec<_> = (0..threads).map(|_| s.spawn(move || {
                    let mut d = [0.0f64; MAX];
                    let mut f = [0.0f32; MAX];
                    let mut c = [0.0f64; MAX];
                    let mut st = Stats::default();
                    loop {
                        let Some((k, rows)) = chunks.lock().unwrap().next() else { break };
                        for (j, p) in rows.iter_mut().enumerate() {
                            let (px, py) = (j % w, k * 4 + j / w);
                            let x = cx + (px as f64 + 0.5 - hw) * scale;
                            let y = cy - (py as f64 + 0.5 - hh) * scale;
                            let (fx, fy) = (x as f32, y as f32);
                            if fx.is_infinite() || fy.is_infinite() {
                                *p = UNDEF;
                                continue;
                            }
                            let side = (px >= cut) as usize;
                            let expr = &exprs[side];
                            let r = expr.nodes.len() - 1;
                            if mode == Mode::Value {
                                expr.value(fx, fy, &mut d);
                            } else {
                                expr.run(fx, fy, &mut d, &mut f, &mut c);
                            }
                            if d[r].is_nan() {
                                *p = stripe(px, py, NAN);
                                continue;
                            }
                            st.seen += 1;
                            if mode == Mode::Value {
                                *p = value_color(d[r]);
                                continue;
                            }
                            if unsure(c[r]) {
                                *p = stripe(px, py, SHAKY);
                                continue;
                            }
                            let t = if f[r].is_nan() { 256 } else { step(f[r], d[r]) };
                            st.sum[side] += t as f64 / 8.0;
                            st.n[side] += 1;
                            st.bad[side] += (t > 64) as u32;
                            let far = (px as f64 - hw).hypot(py as f64 - hh) as i32;
                            if py > top && py < end {
                                st.peak = st.peak.max((t, -far, px as i32, py as i32));
                            }
                            *p = lut[t];
                            if mode == Mode::Blame && t > 8 {
                                let k = expr.worst(&d).and_then(|w| ops.iter().position(|o| o.0 == expr.nodes[w.0].op));
                                st.blame[k.unwrap_or(MIXED)] += 1;
                                *p = shade(k.map_or(GRAY, |k| COLORS[k % COLORS.len()]), t);
                            } else if mode == Mode::Blame {
                                *p = lut[0];
                            }
                        }
                    }
                    st
                })).collect();
                hs.into_iter().map(|h| h.join().unwrap()).fold(Stats::default(), Stats::add)
            });
        }
        self.map = map;
    }

    fn cut_x(&self) -> i32 {
        if self.exprs.len() < 2 { self.w } else { (self.cut * self.w as f64) as i32 }
    }

    fn on_cut(&self, x: i32) -> bool {
        self.exprs.len() == 2 && (x - self.cut_x()).abs() <= self.px(5)
    }

    fn draw_cut(&mut self) {
        let (x, h) = (self.cut_x(), self.h);
        let (a, b) = (self.px(3), self.px(14));
        self.fill(rect(x - 1, 0, x + 1, h), 0xc8c8d0);
        self.fill(rect(x - a, h * 3 / 4 - b, x + a, h * 3 / 4 + b), 0xc8c8d0);
    }

    fn worst(&mut self) {
        if self.dirty {
            self.compute();
            self.dirty = false;
        }
        let (t, _, x, y) = self.stats.peak;
        if t > 0 {
            self.pin = Some(self.world(x, y));
            self.redraw();
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }

    fn each(&mut self, r: RECT, f: impl Fn(usize, usize, &mut u32)) {
        let (w, h) = (self.w, self.h);
        let px = self.pixels();
        for y in r.top.max(0)..r.bottom.min(h) {
            for x in r.left.max(0)..r.right.min(w) {
                f(x as usize, y as usize, &mut px[(y * w + x) as usize]);
            }
        }
    }

    fn fill(&mut self, r: RECT, color: u32) {
        self.each(r, |_, _, p| *p = color);
    }

    fn dim(&mut self, r: RECT) {
        self.each(r, |_, _, p| *p = (*p >> 2) & 0x3f3f3f);
    }

    fn swatch(&mut self, r: RECT, c: [u32; 2]) {
        self.each(r, |x, y, p| *p = stripe(x, y, c));
    }

    fn text(&self, x: i32, y: i32, s: &str, color: u32) {
        let t: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            SetTextColor(self.mem, color);
            TextOutW(self.mem, x, y, t.as_ptr(), t.len() as i32);
        }
    }

    fn axes(&mut self) {
        let (w, h) = (self.w, self.h);
        let col = (w as f64 / 2.0 - self.cx / self.scale - 0.5).round();
        let row = (h as f64 / 2.0 + self.cy / self.scale - 0.5).round();
        let px = self.pixels();
        let mix = |p: &mut u32| *p = ((*p >> 1) & 0x7f7f7f) + 0x303034;
        if col >= 0.0 && col < w as f64 {
            for y in 0..h {
                mix(&mut px[(y * w) as usize + col as usize]);
            }
        }
        if row >= 0.0 && row < h as f64 {
            for x in 0..w {
                mix(&mut px[(row as i32 * w + x) as usize]);
            }
        }
    }

    fn side(&self, px: i32) -> usize {
        (px >= self.cut_x()) as usize
    }

    fn hover(&self, side: usize, fx: f32, fy: f32) -> Vec<(String, u32)> {
        let mut out = Vec::new();
        let Some(e) = self.exprs.get(side) else {
            return out;
        };
        let (d, f, c) = e.eval(fx, fy);
        let r = e.nodes.len() - 1;
        let b = bits(f[r], d[r]);
        if b < 0.0 {
            out.push(("nan, even in f64".into(), LIGHT));
        } else if unsure(c[r]) {
            out.push((format!("f64 unsure  ~{:.0} bits left", (52.0 - c[r].log2()).max(0.0)), DARK));
        } else {
            let ulps = (2f64.powf(b as f64) - 1.0).round();
            out.push((format!("err  {b:.1} bits  ({} ulps)", g(ulps, 6)), tint(b)));
        }
        if self.exprs.len() == 2 {
            let (s, c) = short(&self.exprs[1 - side], fx, fy);
            out.push((format!("{}  {s}", ["right", "left "][side]), c));
        }
        let worst = e.worst(&d);
        if let Some((w, t)) = worst {
            out.push((format!("worst {}  {t:.1} bits", e.name(w)), tint(t)));
        }
        out.push((format!("x    {}", g(fx as f64, 9)), LIGHT));
        out.push((format!("y    {}", g(fy as f64, 9)), LIGHT));
        out.push((format!("f64  {}", g(d[r], 17)), LIGHT));
        out.push((format!("f32  {}", g(f[r] as f64, 9)), LIGHT));
        let worst = worst.map(|w| w.0);
        out.push((String::new(), LIGHT));
        out.push((format!("{:<26}{:>5}  {}", "  op", "bits", "f32"), rgb(120, 122, 130)));
        let mut stack = vec![(r, 0)];
        while let Some((i, depth)) = stack.pop() {
            let n = e.nodes[i];
            let k = e.arity(i);
            let mark = if Some(i) == worst { "> " } else { "  " };
            let mut label = format!("{}{}{}", mark, "  ".repeat(depth), e.name(i));
            label.truncate(25);
            let t = e.local(i, &d);
            let col = if k == 0 { String::new() } else if t < 0.0 { "nan".into() } else { format!("{t:.1}") };
            out.push((format!("{label:<26}{col:>5}  {}", g(f[i] as f64, 7)), if k == 0 { LIGHT } else { tint(t) }));
            if k == 2 {
                stack.push((n.b, depth + 1));
            }
            if k > 0 {
                stack.push((n.a, depth + 1));
            }
        }
        out
    }

    fn info(&self, near: Option<(i32, i32)>, room: usize) -> Vec<(String, u32)> {
        let mut out = Vec::new();
        if !self.error.is_empty() {
            out.push((self.error.clone(), if self.error == HINT { DARK } else { rgb(255, 110, 100) }));
        }
        if self.pin.is_some() {
            out.push(("pinned".into(), DARK));
        }
        if self.error.is_empty() && self.stats.seen < (self.w * self.h / 100) as u32 {
            out.push(("almost all nan here, R resets the view".into(), rgb(255, 200, 100)));
        }
        if let Some((x, y)) = self.pin.or(near.map(|(x, y)| self.world(x, y))) {
            out.extend(self.hover(self.side(self.screen(x, y).0), x as f32, y as f32));
        }
        if out.len() > room {
            out.truncate(room);
            if let Some(l) = out.last_mut() {
                *l = ("...".into(), DARK);
            }
        }
        out
    }

    fn paint(&mut self, dc: H) {
        if self.bits.is_null() {
            return;
        }
        if self.dirty {
            self.compute();
            self.dirty = false;
        }
        unsafe { GdiFlush() };
        let map = std::mem::take(&mut self.map);
        self.pixels().copy_from_slice(&map);
        self.map = map;
        self.axes();
        if self.exprs.len() == 2 {
            self.draw_cut();
        }
        if !self.error.is_empty() {
            let (w, h) = (self.w, self.h);
            self.dim(rect(0, 0, w, h));
        }

        let (w, h, line, cw) = (self.w, self.h, self.line, self.cw);
        let pad = self.px(12);
        let gap = self.px(8);
        let hint = self.error == HINT;

        if let Some((x, y)) = self.pin {
            let (x, y) = self.screen(x, y);
            self.mark(x, y);
        }
        let edit = self.edit_box();
        self.fill(edit, PANEL);
        if !self.error.is_empty() && !hint {
            self.mark_error(edit);
        }
        let mut top = edit.bottom + gap;
        if self.typing {
            self.draw_keys();
            top = self.keypad().bottom + gap;
        }

        let near = self.mouse.filter(|&(x, y)| {
            self.drag.is_none() && !self.grip && !inside(edit, x, y) && !(self.typing && inside(self.keypad(), x, y))
        });
        let mut tag = near.filter(|_| self.pin.is_some()).map(|(x, y)| self.tag(x, y));
        let room = ((h - top - pad * 2 - line * 3) / line).max(0) as usize;
        let lines = self.info(near, room);
        if !lines.is_empty() {
            let width = lines.iter().map(|l| l.0.chars().count() as i32).max().unwrap_or(0) * cw;
            let panel = rect(pad, top, pad + width + gap * 2, top + lines.len() as i32 * line + gap * 2);
            self.dim(panel);
            top += gap;
            if tag.as_ref().is_some_and(|t| overlap(panel, self.tag_rect(t))) {
                tag = None;
            }
        }

        let bar = rect(pad + gap, h - pad - gap - line - self.px(10), pad + gap + self.px(256), h - pad - gap - line);
        let blame = self.mode == Mode::Blame;
        let mut keys = if blame { self.culprits() } else { Vec::new() };
        keys.push(("nan".into(), NAN));
        if self.mode != Mode::Value {
            keys.push(("f64?".into(), SHAKY));
        }
        let mut sx = if blame { bar.left } else { bar.right + cw * 6 + gap * 2 };
        let mut marks = Vec::new();
        for (label, c) in keys {
            let next = sx + self.px(16).max(cw * label.len() as i32) + gap * 2;
            marks.push((sx, label, c));
            sx = next;
        }
        let mut status = format!("center {}, {}   width {}", g(self.cx, 7), g(self.cy, 7), g(self.scale * w as f64, 4));
        let st = &self.stats;
        let mut mean = avg(st.sum[0], st.n[0], 1);
        let mut bad = avg(100.0 * st.bad[0] as f64, st.n[0], 0);
        if self.exprs.len() == 2 {
            mean = format!("{mean} | {}", avg(st.sum[1], st.n[1], 1));
            bad = format!("{bad} | {}", avg(100.0 * st.bad[1] as f64, st.n[1], 0));
        }
        let long = format!("mean {mean} bits   >8 bits {bad}%   {status}");
        if st.n != [0, 0] && w - pad - gap - long.len() as i32 * cw >= sx {
            status = long;
        }
        let status_x = w - pad - gap - status.chars().count() as i32 * cw;
        self.dim(rect(pad, bar.top - gap, sx - gap, h - pad));
        for &(x, _, c) in &marks {
            self.swatch(RECT { left: x, right: x + self.px(16), ..bar }, c);
        }
        if let Some(t) = &tag {
            let r = self.tag_rect(t);
            if overlap(edit, r) || self.typing && overlap(self.keypad(), r) {
                tag = None;
            } else {
                self.dim(r);
            }
        }
        let room = status_x >= sx;
        if room {
            self.dim(rect(status_x - gap, h - pad - line - gap * 2, w - pad, h - pad));
        }
        let span = (bar.right - bar.left).max(1);
        for x in bar.left..if blame { bar.left } else { bar.right } {
            let t = (x - bar.left) as f64 / span as f64;
            let c = if self.mode == Mode::Value {
                let v = 2.0 * t - 1.0;
                value_color(v / (1.0 - v.abs()))
            } else {
                heat(32.0 * t as f32)
            };
            self.fill(rect(x, bar.top, x + 1, bar.bottom), c);
        }

        unsafe { SetBkMode(self.mem, 1) };
        if self.typing {
            self.label_keys();
        }
        for (k, (s, c)) in lines.iter().enumerate() {
            self.text(pad + gap, top + k as i32 * line, s, *c);
        }
        let below = bar.bottom + self.px(2);
        if self.mode == Mode::Value {
            for (k, label) in ["-inf", "0", "inf"].iter().enumerate() {
                let x = bar.left + (bar.right - bar.left) * k as i32 / 2 - cw * label.len() as i32 / 2;
                self.text(x.max(bar.left), below, label, DARK);
            }
        } else if !blame {
            let span = bar.right - bar.left;
            for (k, label) in ["0", "8", "16", "24", "32 bits"].iter().enumerate() {
                let x = bar.left + span * k as i32 / 4 - if k == 4 { cw } else { cw * label.len() as i32 / 2 };
                self.text(x.max(bar.left), below, label, DARK);
            }
        }
        for (x, label, _) in &marks {
            self.text(*x, below, label, DARK);
        }
        if let Some((x, y, s, c)) = &tag {
            self.text(*x, *y, s, *c);
        }
        if room {
            self.text(status_x, h - pad - gap - line, &status, LIGHT);
        }
        unsafe { BitBlt(dc, 0, 0, w, h, self.mem, 0, 0, SRCCOPY) };
    }

    fn culprits(&self) -> Vec<(String, [u32; 2])> {
        let blame = &self.stats.blame;
        let all = blame.iter().sum::<u32>() as f64;
        let mut v: Vec<usize> = (0..=MIXED).filter(|&k| blame[k] > 0).collect();
        v.sort_by_key(|&k| std::cmp::Reverse(blame[k]));
        v.truncate(5);
        v.iter().map(|&k| {
            let (name, c) = self.ops.get(k).map_or(("mixed", GRAY), |o| (o.1.as_str(), COLORS[k % COLORS.len()]));
            (format!("{name} {:.0}%", 100.0 * blame[k] as f64 / all), [c, c])
        }).collect()
    }

    fn tag_rect(&self, t: &(i32, i32, String, u32)) -> RECT {
        let (x, y) = (t.0, t.1);
        rect(x - self.px(4), y - self.px(2), x + self.cw * t.2.len() as i32 + self.px(4), y + self.line + self.px(2))
    }

    fn tag(&self, x: i32, y: i32) -> (i32, i32, String, u32) {
        let (wx, wy) = self.world(x, y);
        let (s, col) = match self.exprs.get(self.side(x)) {
            Some(e) => short(e, wx as f32, wy as f32),
            None => ("nan".into(), DARK),
        };
        let mut tx = x + self.px(14);
        if tx + self.cw * s.len() as i32 + self.px(4) > self.w {
            tx = x - self.px(14) - self.cw * s.len() as i32;
        }
        let mut ty = y + self.px(14);
        if ty + self.line > self.h - self.px(40) - self.line {
            ty = y - self.px(14) - self.line;
        }
        (tx, ty, s, col)
    }

    fn moved(&mut self, x: i32, y: i32, held: bool) -> bool {
        if self.grip && held {
            self.cut = (x as f64 / self.w as f64).clamp(0.02, 0.98);
            self.dirty = true;
        } else {
            self.grip = false;
        }
        match self.drag {
            Some((lx, ly)) if held => {
                self.cx -= (x - lx) as f64 * self.scale;
                self.cy += (y - ly) as f64 * self.scale;
                self.drag = Some((x, y));
                self.dirty = true;
            }
            _ => self.drag = None,
        }
        self.mouse = Some((x, y));
        self.redraw();
        !std::mem::replace(&mut self.tracking, true)
    }

    fn zoom(&mut self, x: i32, y: i32, delta: f64) {
        let (wx, wy) = self.world(x, y);
        let min = f64::from(f32::EPSILON) * self.cx.abs().max(self.cy.abs()) / 8.0;
        self.scale = (self.scale * 0.85f64.powf(delta / 120.0)).clamp(min.max(1e-45), 1e34);
        let (nx, ny) = self.world(x, y);
        self.cx += wx - nx;
        self.cy += wy - ny;
        self.dirty = true;
        self.redraw();
    }

    fn char_x(&self, i: usize, len: usize) -> i32 {
        let left = self.edit_box().left + self.px(10);
        let at = |i: usize| unsafe { SendMessageW(self.edit, EM_POSFROMCHAR, i, 0) };
        if i < len {
            return left + lo(at(i));
        }
        if len == 0 {
            return left + 3;
        }
        left + lo(at(len - 1)) + self.cw
    }

    fn mark_error(&mut self, edit: RECT) {
        let len = unsafe { GetWindowTextLengthW(self.edit) }.max(0) as usize;
        let y = edit.top + self.px(8) + self.line + 2;
        let (a, b) = match self.span {
            Some((from, to)) => {
                let a = self.char_x(from.min(len), len);
                let b = if to > from { self.char_x(to.min(len), len) } else { a + self.cw };
                let (lo, hi) = (edit.left + self.px(4), edit.right - self.px(4));
                (a.clamp(lo, hi), b.clamp(lo, hi))
            }
            None => (edit.left, edit.right),
        };
        self.fill(rect(a, y, b.max(a + 2), y + self.px(2)), 0xff6e64);
    }

    fn set_formula(&mut self, s: &str) {
        match expr::split(s) {
            Ok(e) => {
                if e != self.exprs {
                    self.ops.clear();
                    for e in &e {
                        for (i, n) in e.nodes.iter().enumerate() {
                            if !leaf(n.op) && self.ops.iter().all(|o| o.0 != n.op) {
                                self.ops.push((n.op, e.name(i)));
                            }
                        }
                    }
                    self.exprs = e;
                    self.dirty = true;
                }
                self.error.clear();
                self.span = None;
            }
            Err(_) if s.trim().is_empty() => {
                self.error = HINT.into();
                self.span = None;
            }
            Err(f) => {
                self.error = f.msg;
                self.span = Some((f.from, f.to));
            }
        }
        self.redraw();
    }

    fn title(&self) {
        let mode = match self.mode {
            Mode::Error => "error",
            Mode::Blame => "blame",
            Mode::Value => "value",
        };
        unsafe { SetWindowTextW(self.hwnd, wide(&format!("wrongbits  |  {mode}")).as_ptr()) };
    }
}

fn fullscreen(hwnd: H) {
    static mut PLACE: WINDOWPLACEMENT =
        WINDOWPLACEMENT { length: 44, flags: 0, show: 0, min: POINT { x: 0, y: 0 }, max: POINT { x: 0, y: 0 },
                          normal: rect(0, 0, 0, 0) };
    unsafe {
        let place = &raw mut PLACE;
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        if style & WS_OVERLAPPEDWINDOW != 0 {
            let mut info = MONITORINFO { size: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetWindowPlacement(hwnd, place) != 0 && GetMonitorInfoW(MonitorFromWindow(hwnd, 1), &mut info) != 0 {
                let m = info.monitor;
                SetWindowLongW(hwnd, GWL_STYLE, (style & !WS_OVERLAPPEDWINDOW) as i32);
                SetWindowPos(hwnd, 0, m.left, m.top, m.right - m.left, m.bottom - m.top,
                             SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
            }
        } else {
            SetWindowLongW(hwnd, GWL_STYLE, (style | WS_OVERLAPPEDWINDOW) as i32);
            SetWindowPlacement(hwnd, place);
            SetWindowPos(hwnd, 0, 0, 0, 0, 0,
                         SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        }
    }
}

fn key(hwnd: H, code: usize) {
    match code {
        VK_ESCAPE => {
            if with(|a| a.pin.take().is_some()) == Some(true) {
                with(|a| a.redraw());
            } else if unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_OVERLAPPEDWINDOW == 0 {
                fullscreen(hwnd);
            }
        }
        VK_F11 => fullscreen(hwnd),
        VK_TAB => {
            let back = unsafe { GetKeyState(VK_SHIFT) } < 0;
            if let Some((edit, text)) = with(|a| {
                let n = PRESETS.len();
                a.preset = if back { (a.preset + n - 1) % n } else { (a.preset + 1) % n };
                a.reset();
                a.pin = None;
                (a.edit, PRESETS[a.preset].0)
            }) {
                unsafe { SetWindowTextW(edit, wide(text).as_ptr()) };
            }
        }
        _ if unsafe { GetKeyState(VK_CONTROL) } < 0 => {}
        _ => match code as u8 {
            b'F' => fullscreen(hwnd),
            b'R' => {
                with(|a| {
                    if expr::split(PRESETS[a.preset].0).is_ok_and(|e| e == a.exprs) {
                        a.reset();
                    } else {
                        a.look(0.0, 0.0, 4.0);
                    }
                    a.redraw();
                });
            }
            b'W' => {
                with(|a| a.worst());
            }
            b'V' | b'B' => {
                with(|a| {
                    let m = if code as u8 == b'V' { Mode::Value } else { Mode::Blame };
                    a.mode = if a.mode == m { Mode::Error } else { m };
                    a.dirty = true;
                    a.title();
                    a.redraw();
                });
            }
            _ => {}
        },
    }
}

fn press(edit: H, key: &str) {
    unsafe {
        if key == "clear" {
            SendMessageW(edit, EM_SETSEL, 0, -1);
            SendMessageW(edit, EM_REPLACESEL, 1, wide("").as_ptr() as isize);
            return;
        }
        if key == "del" {
            SendMessageW(edit, WM_CHAR, 8, 0);
            return;
        }
        let buf = read(edit);
        let n = buf.len();
        let (mut a, mut b) = (0u32, 0u32);
        SendMessageW(edit, EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize);
        let a = (a as usize).min(n);
        let b = (b as usize).clamp(a, n);
        let picked: Vec<u16> = buf[a..b].to_vec();
        let func = key.len() > 2;
        let mut ins: Vec<u16> = key.encode_utf16().collect();
        if func {
            ins.push(b'(' as u16);
            ins.extend(&picked);
            ins.push(b')' as u16);
        }
        ins.push(0);
        SendMessageW(edit, EM_REPLACESEL, 1, ins.as_ptr() as isize);
        if func && picked.is_empty() {
            let at = a + key.len() + 1;
            SendMessageW(edit, EM_SETSEL, at, at as isize);
        }
    }
}

fn read(h: H) -> Vec<u16> {
    unsafe {
        let mut buf = vec![0u16; GetWindowTextLengthW(h).max(0) as usize + 1];
        let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
        buf.truncate(n);
        buf
    }
}

fn lo(v: isize) -> i32 {
    v as u16 as i16 as i32
}

fn hi(v: isize) -> i32 {
    (v >> 16) as u16 as i16 as i32
}

unsafe extern "system" fn edit_proc(hwnd: H, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_KEYDOWN if wp == VK_RETURN || wp == VK_ESCAPE || wp == VK_TAB => {
            SetFocus(MAIN.load(Ordering::Relaxed));
            return 0;
        }
        WM_KEYDOWN if wp == VK_F11 => {
            if lp & (1 << 30) == 0 {
                key(MAIN.load(Ordering::Relaxed), wp);
            }
            return 0;
        }
        WM_CHAR if wp == 1 => {
            SendMessageW(hwnd, EM_SETSEL, 0, -1);
            return 0;
        }
        // ctrl+tecla, alt+tecla e f10 fazem bipe ou viram lixo no edit
        WM_SYSCHAR if wp != 32 => return 0,
        WM_SYSKEYDOWN if wp == VK_F10 => return 0,
        WM_CHAR if (wp < 32 && !matches!(wp, 3 | 8 | 22 | 24 | 26)) || wp == 127 => return 0,
        _ => {}
    }
    let r = CallWindowProcW(EDIT_PROC.load(Ordering::Relaxed), hwnd, msg, wp, lp);
    let moved = matches!(msg, WM_KEYDOWN | WM_LBUTTONDOWN | WM_LBUTTONUP | EM_SETSEL)
        || msg == WM_MOUSEMOVE && wp & MK_LBUTTON != 0;
    if moved && with(|a| a.span.is_some()) == Some(true) {
        InvalidateRect(MAIN.load(Ordering::Relaxed), null(), 0);
    }
    r
}

unsafe extern "system" fn proc(hwnd: H, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_DESTROY => PostQuitMessage(0),
        WM_SIZE if wp != 1 && lo(lp) > 0 && hi(lp) > 0 => {
            with(|a| a.resize(lo(lp), hi(lp)));
        }
        WM_SYSCHAR if wp != 32 => return 0,
        WM_SYSKEYDOWN if wp == VK_F10 => return 0,
        WM_MENUCHAR => return 1 << 16,
        // alt sozinho entra no menu e come a próxima tecla
        WM_SYSCOMMAND if wp & 0xfff0 == SC_KEYMENU && lp == 0 => return 0,
        WM_GETMINMAXINFO => {
            let u = with(|a| a.u).unwrap_or(1.0);
            (*(lp as *mut MINMAXINFO)).min_track = POINT { x: (640.0 * u) as i32, y: (480.0 * u) as i32 };
        }
        WM_ACTIVATE => {
            let f = FOCUS.load(Ordering::Relaxed);
            if lo(wp as isize) == 0 {
                FOCUS.store(GetFocus(), Ordering::Relaxed);
            } else if matches!(lo(wp as isize), 1 | 2) && hi(wp as isize) == 0
                && f != 0 && Some(f) == with(|a| a.edit)
            {
                SetFocus(f);
                return 0;
            }
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        WM_SETCURSOR if lo(lp) == 1 && wp as H == hwnd
            && with(|a| a.mouse.is_some_and(|(x, y)| a.on_cut(x) && a.key_at(x, y).is_none())) == Some(true) =>
        {
            SetCursor(LoadCursorW(0, 32644));
            return 1;
        }
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            with(|a| a.paint(dc));
            EndPaint(hwnd, &ps);
        }
        WM_COMMAND if wp >> 16 == EN_SETFOCUS || wp >> 16 == EN_KILLFOCUS => {
            with(|a| {
                a.typing = wp >> 16 == EN_SETFOCUS;
                a.redraw();
            });
        }
        WM_COMMAND if wp >> 16 == EN_CHANGE => {
            let s = String::from_utf16_lossy(&read(lp));
            with(|a| a.set_formula(&s));
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(wp as H, LIGHT);
            SetBkColor(wp as H, BOX);
            return BRUSH.load(Ordering::Relaxed);
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (lo(lp), hi(lp));
            if let Some((edit, key, over)) = with(|a| (a.edit, a.key_at(x, y), inside(a.edit_box(), x, y))) {
                if let Some(k) = key {
                    press(edit, KEYS[k]);
                    return 0;
                }
                if over {
                    SetFocus(edit);
                    return 0;
                }
            }
            SetFocus(hwnd);
            SetCapture(hwnd);
            with(|a| {
                a.grip = a.on_cut(x);
                if !a.grip {
                    a.drag = Some((x, y));
                    a.press = a.drag;
                }
            });
        }
        WM_LBUTTONUP => {
            ReleaseCapture();
            with(|a| {
                a.drag = None;
                a.grip = false;
                a.click(lo(lp), hi(lp));
            });
        }
        WM_RBUTTONDOWN => {
            with(|a| {
                a.pin = None;
                a.redraw();
            });
        }
        WM_MOUSEMOVE => {
            if with(|a| a.moved(lo(lp), hi(lp), wp & MK_LBUTTON != 0)) == Some(true) {
                let size = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
                let mut t = TRACKMOUSEEVENT { size, flags: 2, hwnd, hover: 0 };
                TrackMouseEvent(&mut t);
            }
        }
        WM_MOUSELEAVE => {
            with(|a| {
                a.mouse = None;
                a.tracking = false;
                a.redraw();
            });
        }
        WM_MOUSEWHEEL => {
            let mut p = POINT { x: lo(lp), y: hi(lp) };
            ScreenToClient(hwnd, &mut p);
            with(|a| a.zoom(p.x, p.y, (wp >> 16) as u16 as i16 as f64));
        }
        WM_KEYDOWN if lp & (1 << 30) == 0 || wp == VK_TAB => key(hwnd, wp),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}

fn main() {
    unsafe {
        SetProcessDPIAware();
        let instance = GetModuleHandleW(null());
        let class = wide("wrongbits");
        let wc = WNDCLASSW {
            style: 0,
            proc,
            cls_extra: 0,
            wnd_extra: 0,
            instance,
            icon: 0,
            cursor: LoadCursorW(0, 32512),
            background: 0,
            menu: null(),
            class: class.as_ptr(),
        };
        RegisterClassW(&wc);
        BRUSH.store(CreateSolidBrush(BOX), Ordering::Relaxed);

        let screen = GetDC(0);
        let dpi = GetDeviceCaps(screen, 90);
        ReleaseDC(0, screen);
        let u = dpi as f32 / 96.0;
        let mut r = rect(0, 0, (1280.0 * u) as i32, (800.0 * u) as i32);
        AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, 0);
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("wrongbits").as_ptr(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                                   i32::MIN, i32::MIN, r.right - r.left, r.bottom - r.top, 0, 0,
                                   instance, null_mut());
        MAIN.store(hwnd, Ordering::Relaxed);
        let on: i32 = 1;
        DwmSetWindowAttribute(hwnd, 20, &on as *const i32 as *const _, 4);

        let font = CreateFontW(-(10 * dpi / 72), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wide("Consolas").as_ptr());
        let dc = GetDC(hwnd);
        let mem = CreateCompatibleDC(dc);
        ReleaseDC(hwnd, dc);
        SelectObject(mem, font);
        let mut size = SIZE::default();
        GetTextExtentPoint32W(mem, wide("M").as_ptr(), 1, &mut size);

        let edit = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL,
                                   0, 0, 100, 20, hwnd, 0, instance, null_mut());
        SendMessageW(edit, WM_SETFONT, font as usize, 0);
        SendMessageW(edit, EM_SETMARGINS, 3, 0);
        EDIT_PROC.store(SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as Proc as usize as isize), Ordering::Relaxed);

        APP.with(|a| {
            *a.borrow_mut() = Some(App {
                hwnd, edit, mem, bitmap: 0, bits: null_mut(),
                w: 0, h: 0, u, cw: size.cx, line: size.cy + (2.0 * u) as i32, map: Vec::new(),
                exprs: Vec::new(), ops: Vec::new(), cut: 0.5, grip: false,
                error: String::new(), span: None, preset: 0, cx: 0.0, cy: 0.0, scale: 1.0,
                mouse: None, drag: None, tracking: false, dirty: true, mode: Mode::Error,
                press: None, pin: None, typing: false, stats: Stats::default(),
            })
        });
        let first = std::env::args().nth(1).unwrap_or_else(|| PRESETS[0].0.into());
        SetWindowTextW(edit, wide(&first).as_ptr());
        with(|a| a.title());
        ShowWindow(hwnd, 10);
        SetFocus(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
