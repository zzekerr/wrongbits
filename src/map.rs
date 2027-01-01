use crate::expr::{bits, g, leaf, step, unsure, Expr, Op, MAX};

pub const PRESETS: &[(&str, f64, f64, f64)] = &[
    ("sqrt(x*x + y*y) - 1", 0.0, 0.0, 4.0),
    ("x*x - y*y; (x + y) * (x - y)", 0.0, 0.0, 4.0),
    ("(1 - cos(x)) / (x*x)", 0.0, 0.0, 0.02),
    ("exp(x) - 1; expm1(x)", 0.0, 0.0, 0.002),
    ("sqrt(x + 1) - sqrt(x); 1 / (sqrt(x + 1) + sqrt(x))", 5e5, 0.0, 1e6),
    ("log(1 + x*y); log1p(x*y)", 0.0, 0.0, 0.01),
    ("sin(exp(x + 2)) - y", 0.0, 0.0, 4.0),
    ("sqrt(x*x + y*y); hypot(x, y)", 0.0, 0.0, 8e19),
];

pub const UNDEF: u32 = 0x0e0e11;
pub const NAN: [u32; 2] = [0x1a1a1a, 0x262626];
pub const SHAKY: [u32; 2] = [0x2a1f3a, 0x3a2c50];
pub const LIGHT: u32 = rgb(225, 225, 230);
pub const DARK: u32 = rgb(150, 152, 160);
pub const COLORS: [u32; 8] = [0xe8604c, 0x4c8ee8, 0xf0b840, 0x4cc08a, 0xc070d8, 0x50c8d8, 0xf08cb0, 0xa0b050];
pub const GRAY: u32 = 0x8a8c96;
pub const MIXED: usize = 31;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode { Error, Blame, Value }

#[derive(Clone, Copy, Default)]
pub struct Stats {
    pub sum: [f64; 2],
    pub n: [u32; 2],
    pub bad: [u32; 2],
    pub seen: u32,
    pub peak: (usize, i32, i32, i32),
    pub blame: [u32; MIXED + 1],
}

impl Stats {
    pub fn add(mut self, o: Stats) -> Stats {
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

type Vals = ([f64; MAX], [f32; MAX], [f64; MAX]);

pub struct View {
    pub w: usize,
    pub h: usize,
    pub cx: f64,
    pub cy: f64,
    pub scale: f64,
    pub cut: usize,
    pub mode: Mode,
    pub lut: [u32; 257],
    pub top: usize,
    pub end: usize,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

pub fn lut() -> [u32; 257] {
    std::array::from_fn(|i| heat(i as f32 / 8.0))
}

pub fn ops(exprs: &[Expr]) -> Vec<(Op, String)> {
    let mut out: Vec<(Op, String)> = Vec::new();
    for e in exprs {
        for (i, n) in e.nodes.iter().enumerate() {
            if !leaf(n.op) && out.iter().all(|o| o.0 != n.op) {
                out.push((n.op, e.name(i)));
            }
        }
    }
    out
}

pub fn pack(r: f32, g: f32, b: f32) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

pub fn lerp(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> u32 {
    pack(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

pub fn heat(t: f32) -> u32 {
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

pub fn value_color(v: f64) -> u32 {
    if v.is_nan() {
        return UNDEF;
    }
    let k = 1.0 - 1.0 / (1.0 + v.abs().min(1e30) as f32);
    let end = if v >= 0.0 { (240.0, 150.0, 60.0) } else { (70.0, 140.0, 240.0) };
    lerp((16.0, 18.0, 24.0), end, k)
}

pub fn shade(c: u32, t: usize) -> u32 {
    let k = 0.4 + 0.6 * (t as f32 / 128.0).min(1.0);
    let ch = |s: u32| (c >> s & 255) as f32 * k;
    pack(ch(16), ch(8), ch(0))
}

pub fn stripe(x: usize, y: usize, c: [u32; 2]) -> u32 {
    c[((x + y) >> 2) & 1]
}

pub fn tint(t: f32) -> u32 {
    if t <= 1.0 {
        return rgb(160, 162, 170);
    }
    let c = lerp((230.0, 200.0, 90.0), (255.0, 80.0, 60.0), ((t - 1.0) / 23.0).min(1.0));
    rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn short(e: &Expr, x: f32, y: f32) -> (String, u32) {
    let ((d, f, c), h) = (e.eval(x, y), e.half);
    let r = e.nodes.len() - 1;
    if d[r].is_nan() {
        return ("nan".into(), DARK);
    }
    if unsure(c[r], h) {
        return ("f64?".into(), DARK);
    }
    let b = bits(f[r], d[r], h);
    (format!("{b:.1} bits"), tint(b))
}

impl View {
    pub fn rows(&self, exprs: &[Expr], ops: &[(Op, String)], from: usize, rows: &mut [u32], st: &mut Stats) {
        let mut val: [Vals; 2] = [([0.0; MAX], [0.0; MAX], [0.0; MAX]); 2];
        let (w, hw, hh) = (self.w, self.w as f64 / 2.0, self.h as f64 / 2.0);
        let calc = |e: &Expr, i: usize, x: f32, y: f32, v: &mut Vals| {
            if self.mode == Mode::Value {
                v.0[i] = e.value(i, x, y, &v.0);
            } else {
                e.one(i, x, y, &mut v.0, &mut v.1, &mut v.2);
            }
        };
        let col = |px: usize| (self.cx + (px as f64 + 0.5 - hw) * self.scale) as f32;

        // pra não repetir conta
        let mut parts: Vec<[Vec<usize>; 4]> = Vec::new();
        for e in exprs {
            let mut p: [Vec<usize>; 4] = Default::default();
            for (i, u) in e.uses().into_iter().enumerate() {
                p[u].push(i);
            }
            parts.push(p);
        }
        for (k, e) in exprs.iter().enumerate() {
            for &i in &parts[k][0] {
                calc(e, i, 0.0, 0.0, &mut val[k]);
            }
        }
        let mut cols = Vec::new();
        for px in 0..w {
            let k = (px >= self.cut) as usize;
            for &i in &parts[k][1] {
                calc(&exprs[k], i, col(px), 0.0, &mut val[k]);
                cols.push((val[k].0[i], val[k].1[i], val[k].2[i]));
            }
        }

        let mut saved = cols.iter();
        for (j, p) in rows.iter_mut().enumerate() {
            let (px, py) = (j % w, from + j / w);
            let (fx, fy) = (col(px), (self.cy - (py as f64 + 0.5 - hh) * self.scale) as f32);
            if px == 0 {
                saved = cols.iter();
                for (k, e) in exprs.iter().enumerate() {
                    for &i in &parts[k][2] {
                        calc(e, i, 0.0, fy, &mut val[k]);
                    }
                }
            }
            let side = (px >= self.cut) as usize;
            let expr = &exprs[side];
            let r = expr.nodes.len() - 1;
            let v = &mut val[side];
            for (&i, s) in parts[side][1].iter().zip(&mut saved) {
                (v.0[i], v.1[i], v.2[i]) = *s;
            }
            if fx.is_infinite() || fy.is_infinite() {
                *p = UNDEF;
                continue;
            }
            for &i in &parts[side][3] {
                calc(expr, i, fx, fy, v);
            }
            let (d, f, c) = &*v;
            if d[r].is_nan() {
                *p = stripe(px, py, NAN);
                continue;
            }
            st.seen += 1;
            if self.mode == Mode::Value {
                *p = value_color(d[r]);
                continue;
            }
            if unsure(c[r], expr.half) {
                *p = stripe(px, py, SHAKY);
                continue;
            }
            let t = if f[r].is_nan() { 256 } else { step(f[r], d[r], expr.half) };
            st.sum[side] += t as f64 / 8.0;
            st.n[side] += 1;
            st.bad[side] += (t > 64) as u32;
            if t > 0 && t >= st.peak.0 && py > self.top && py < self.end {
                let far = (px as f64 - hw).hypot(py as f64 - hh) as i32;
                st.peak = st.peak.max((t, -far, px as i32, py as i32));
            }
            *p = self.lut[t];
            if self.mode == Mode::Blame && t > 8 {
                let k = expr.worst(d).and_then(|w| ops.iter().position(|o| o.0 == expr.nodes[w.0].op));
                st.blame[k.unwrap_or(MIXED)] += 1;
                *p = shade(k.map_or(GRAY, |k| COLORS[k % COLORS.len()]), t);
            } else if self.mode == Mode::Blame {
                *p = self.lut[0];
            }
        }
    }
}

pub fn hover(exprs: &[Expr], fix: Option<&(String, Expr)>, side: usize, fx: f32, fy: f32) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    let Some(e) = exprs.get(side) else {
        return out;
    };
    let ((d, f, c), h) = (e.eval(fx, fy), e.half);
    let kind = if h { "f16" } else { "f32" };
    let r = e.nodes.len() - 1;
    let b = bits(f[r], d[r], h);
    if b < 0.0 {
        out.push(("nan, even in f64".into(), LIGHT));
    } else if unsure(c[r], h) {
        out.push((format!("f64 unsure  ~{:.0} bits left", (52.0 - c[r].log2()).max(0.0)), DARK));
    } else {
        let ulps = (2f64.powf(b as f64) - 1.0).round();
        out.push((format!("err  {b:.1} bits  ({} ulps)", g(ulps, 6)), tint(b)));
    }
    if exprs.len() == 2 {
        let (s, c) = short(&exprs[1 - side], fx, fy);
        out.push((format!("{}  {s}", ["right", "left "][side]), c));
    }
    let worst = e.worst(&d);
    if let Some((w, t)) = worst {
        out.push((format!("worst {}  {t:.1} bits", e.name(w)), tint(t)));
    }
    if let Some((s, e)) = fix.filter(|_| !unsure(c[r], h)) {
        let (d, f, _) = e.eval(fx, fy);
        let r = e.nodes.len() - 1;
        if (0.0..b - 2.0).contains(&bits(f[r], d[r], h)) {
            let dots = if s.len() > 44 { "..." } else { "" };
            out.push((format!("fix  {s:.44}{dots}"), rgb(120, 200, 140)));
        }
    }
    out.push((format!("x    {}", g(e.fit(fx) as f64, 9)), LIGHT));
    out.push((format!("y    {}", g(e.fit(fy) as f64, 9)), LIGHT));
    out.push((format!("f64  {}", g(d[r], 17)), LIGHT));
    out.push((format!("{kind}  {}", g(f[r] as f64, 9)), LIGHT));
    let worst = worst.map(|w| w.0);
    out.push((String::new(), LIGHT));
    out.push((format!("{:<26}{:>5}  {}", "  op", "bits", kind), rgb(120, 122, 130)));
    let mut stack = vec![(r, 0)];
    while let Some((i, depth)) = stack.pop() {
        let n = e.nodes[i];
        let k = e.arity(i);
        let mark = if Some(i) == worst { "> " } else { "  " };
        let mut label = format!("{}{}{}", mark, "  ".repeat(depth.min(8)), e.name(i));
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
