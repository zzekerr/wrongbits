use std::fmt::Write;

use crate::expr::{fresh, g, Expr, Op};
use crate::fix::fix;
use crate::map::*;
use crate::png::png;
use crate::{js, split};

const MODES: [(&str, Mode); 3] = [("error", Mode::Error), ("blame", Mode::Blame), ("value", Mode::Value)];

const MAPS: [(&str, f64, f64, Mode, bool, &str); 9] = [
    ("sqrt(x*x + y*y) - 1", 0.0, 4.0, Mode::Error, false, "the ring is where the result is near 0"),
    ("sin(exp(x + 2)) - y", 0.0, 4.0, Mode::Blame, false, "colored by operation"),
    ("(1 - cos(x)) / (x*x)", 0.0, 0.02, Mode::Error, false, "should be about 0.5"),
    ("sqrt(x + 1) - sqrt(x); 1 / (sqrt(x + 1) + sqrt(x))", 5e5, 1e6, Mode::Error, false, "the right side is the fix"),
    ("x*x - y*y; (x + y) * (x - y)", 0.0, 4.0, Mode::Error, false, "no cross on the right side"),
    ("exp(x) - 1; expm1(x)", 0.0, 0.002, Mode::Error, false, "why <code>expm1</code> exists"),
    ("sqrt(x*x + y*y); hypot(x, y)", 0.0, 8e19, Mode::Error, false, "<code>x*x</code> is too big for <code>f32</code>"),
    ("mod(x*y, 1)", 1000.0, 40.0, Mode::Error, false, "gets worse away from 0"),
    ("sin(x*x + y*y)", 0.0, 24.0, Mode::Error, true, "<code>f16</code> runs out of digits fast"),
];

const STATS: usize = 43;

// canvas usa abgr
fn abgr(c: u32) -> u32 {
    0xff000000 | c.swap_bytes() >> 8
}

fn name(m: Mode) -> &'static str {
    MODES[m as usize].0
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| match b {
        b' ' => "+".into(),
        b'*' | b'-' | b'.' | b'_' => (b as char).into(),
        _ if b.is_ascii_alphanumeric() => (b as char).into(),
        _ => format!("%{b:02X}"),
    }).collect()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).filter(|h| b[i] == b'%' && h.iter().all(u8::is_ascii_hexdigit));
        if let Some(h) = hex {
            out.push(h.iter().fold(0, |a, &c| a << 4 | (c as char).to_digit(16).unwrap() as u8));
            i += 2;
        } else {
            out.push(if b[i] == b'+' { b' ' } else { b[i] });
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into()
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

fn rect(px: &mut [u32], w: usize, r: [i64; 4], c: u32, k: u32) {
    let h = px.len() / w;
    let cut = |v: i64, n: usize| v.clamp(0, n as i64) as usize;
    let (x0, x1) = (cut(r[0], w), cut(r[0] + r[2], w));
    for y in cut(r[1], h)..cut(r[1] + r[3], h) {
        for p in &mut px[y * w + x0..y * w + x1] {
            let mix = |s: u32| ((*p >> s & 255) * (255 - k) + (c >> s & 255) * k + 127) / 255 << s;
            *p = 0xff000000 | mix(16) | mix(8) | mix(0);
        }
    }
}

fn div(s: &str, c: &str) -> String {
    format!("<div style=\"color:{c}\">{}</div>", escape(s))
}

fn swatch(label: &str, back: &str) -> String {
    format!("<div><i style=\"background:{back}\"></i>{}</div>", escape(label))
}

fn hatch(c: [u32; 2]) -> String {
    format!("repeating-linear-gradient(135deg,#{:06x} 0 3px,#{:06x} 3px 6px)", c[0], c[1])
}

#[derive(Default)]
pub struct Job {
    text: String,
    half: bool,
    exprs: Vec<Expr>,
    ops: Vec<(Op, String)>,
}

impl Job {
    pub fn run(&mut self, job: &[u8]) -> Vec<u8> {
        let v: Vec<f64> = job[..96].chunks(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect();
        let text = String::from_utf8_lossy(&job[96..]);
        let half = v[11] != 0.0;
        if self.text != text || self.half != half {
            self.exprs = split(&text, half).unwrap_or_default();
            self.ops = ops(&self.exprs);
            self.text = text.into();
            self.half = half;
        }
        let view = View {
            w: v[0] as usize, h: v[1] as usize, cx: v[2], cy: v[3], scale: v[4], cut: v[5] as usize,
            mode: MODES[v[6] as usize].1, lut: lut(), top: v[7] as usize, end: v[8] as usize,
        };
        let mut st = Stats::default();
        let mut px = vec![0; view.w * v[10] as usize];
        view.rows(&self.exprs, &self.ops, v[9] as usize, &mut px, &mut st);
        let mut out = Vec::with_capacity(STATS * 8 + px.len() * 4);
        let peak = [st.peak.0 as f64, st.peak.1 as f64, st.peak.2 as f64, st.peak.3 as f64];
        let n = [st.n[0], st.n[1], st.bad[0], st.bad[1], st.seen];
        for v in st.sum.into_iter().chain(n.map(f64::from)).chain(peak).chain(st.blame.map(f64::from)) {
            out.extend(v.to_le_bytes());
        }
        let n = out.len();
        out.resize(n + px.len() * 4, 0);
        for (b, c) in out[n..].chunks_exact_mut(4).zip(px) {
            b.copy_from_slice(&abgr(c).to_le_bytes());
        }
        out
    }
}

fn stats(b: &[u8]) -> Stats {
    let v: Vec<f64> = b.chunks(8).map(|b| f64::from_le_bytes(b.try_into().unwrap())).collect();
    let n = |i: usize| v[i] as u32;
    Stats {
        sum: [v[0], v[1]],
        n: [n(2), n(3)],
        bad: [n(4), n(5)],
        seen: n(6),
        peak: (v[7] as usize, v[8] as i32, v[9] as i32, v[10] as i32),
        blame: std::array::from_fn(|i| n(11 + i)),
    }
}

fn world(v: &View, x: f64, y: f64) -> (f64, f64) {
    (v.cx + (x + 0.5 - v.w as f64 / 2.0) * v.scale, v.cy - (y + 0.5 - v.h as f64 / 2.0) * v.scale)
}

fn screen(v: &View, p: (f64, f64)) -> (f64, f64) {
    let x = v.w as f64 / 2.0 + (p.0 - v.cx) / v.scale - 0.5;
    let y = v.h as f64 / 2.0 - (p.1 - v.cy) / v.scale - 0.5;
    (x.round(), y.round())
}

pub struct Page {
    w: usize,
    h: usize,
    dpr: f64,
    cx: f64,
    cy: f64,
    scale: f64,
    mode: Mode,
    half: bool,
    cut: f64,
    typed: String,
    fresh: bool,
    text: String,
    exprs: Vec<Expr>,
    ops: Vec<(Op, String)>,
    fix: Option<(String, Expr)>,
    fail: Option<String>,
    mark: (usize, usize),
    at: usize,
    workers: usize,
    idle: Vec<usize>,
    bands: Vec<(usize, usize)>,
    busy: Vec<usize>,
    left: usize,
    job: Option<View>,
    next: Vec<u32>,
    sum: Stats,
    shown: Option<View>,
    back: Vec<u32>,
    px: Vec<u32>,
    stats: Stats,
    dirty: bool,
    want: bool,
    pin: Option<(f64, f64)>,
    mouse: Option<(f64, f64)>,
    press: Option<(f64, f64)>,
    grip: bool,
    pts: Vec<(i32, f64, f64)>,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            w: 1, h: 1, dpr: 1.0, cx: 0.0, cy: 0.0, scale: 1.0, mode: Mode::Error, half: false,
            cut: 0.5,
            typed: String::new(), fresh: false,
            text: String::new(), exprs: Vec::new(), ops: Vec::new(), fix: None, fail: None, mark: (0, 0),
            at: 0, workers: 0, idle: Vec::new(), bands: Vec::new(), busy: Vec::new(), left: 0,
            job: None, next: Vec::new(), sum: Stats::default(),
            shown: None, back: Vec::new(), px: Vec::new(), stats: Stats::default(),
            dirty: false, want: false, pin: None, mouse: None, press: None, grip: false, pts: Vec::new(),
        }
    }
}

impl Page {
    pub fn start(&mut self, workers: usize, dpr: f64, link: &str) {
        self.workers = workers;
        self.busy = vec![0; workers];
        self.size(dpr);
        js::set("formula", "disabled", "");
        self.open(link);
        self.gallery();
    }

    pub fn ready(&mut self, k: usize) {
        self.send(k);
    }

    fn size(&mut self, dpr: f64) {
        let fit = |k| (js::get("app", k) * dpr).round().max(1.0) as usize;
        self.dpr = dpr;
        self.w = fit("clientWidth");
        self.h = fit("clientHeight");
    }

    pub fn resize(&mut self, dpr: f64) {
        let (width, old) = (self.scale * self.w as f64, (self.w, self.h));
        self.size(dpr);
        if old != (self.w, self.h) {
            self.scale = width / self.w as f64;
            self.dirty = true;
        }
    }

    fn cut_x(&self) -> usize {
        if self.exprs.len() == 2 { (self.cut * self.w as f64) as usize } else { self.w }
    }

    fn view(&self) -> View {
        View {
            w: self.w, h: self.h, cx: self.cx, cy: self.cy, scale: self.scale, cut: self.cut_x(), mode: self.mode,
            lut: lut(), top: (75.0 * self.dpr).round() as usize,
            end: (self.h as f64 - 64.0 * self.dpr).round() as usize,
        }
    }

    pub fn flush(&mut self) {
        if !self.dirty || self.left > 0 || self.exprs.is_empty() || self.workers == 0 {
            return;
        }
        self.dirty = false;
        let v = self.view();
        let n = v.h.div_ceil(self.workers * 3);
        self.bands = (0..v.h).step_by(n).map(|y| (y, n.min(v.h - y))).collect();
        self.left = self.bands.len();
        self.next.resize(v.w * v.h, 0);
        self.sum = Stats::default();
        self.job = Some(v);
        while let Some(k) = self.idle.pop() {
            if !self.send(k) {
                break;
            }
        }
    }

    fn send(&mut self, k: usize) -> bool {
        let (Some((from, n)), Some(v)) = (self.bands.pop(), &self.job) else {
            self.idle.push(k);
            return false;
        };
        self.busy[k] = from;
        let mut b = Vec::new();
        for x in [v.w as f64, v.h as f64, v.cx, v.cy, v.scale, v.cut as f64, v.mode as i32 as f64,
                  v.top as f64, v.end as f64, from as f64, n as f64, self.half as i32 as f64] {
            b.extend(x.to_le_bytes());
        }
        b.extend(self.text.bytes());
        js::post(k, &b);
        true
    }

    pub fn done(&mut self, k: usize, b: &[u8]) {
        let from = self.busy[k];
        let (st, px) = b.split_at(STATS * 8);
        let Some(v) = &self.job else { return };
        for (p, c) in self.next[from * v.w..].iter_mut().zip(px.chunks_exact(4)) {
            *p = u32::from_le_bytes(c.try_into().unwrap());
        }
        self.sum = self.sum.add(stats(st));
        self.send(k);
        self.left -= 1;
        if self.left > 0 {
            return;
        }
        std::mem::swap(&mut self.next, &mut self.back);
        self.shown = self.job.take();
        self.stats = self.sum;
        if self.want && !self.dirty {
            self.worst();
        }
        self.paint();
        self.legend();
        self.info();
    }

    fn worst(&mut self) {
        self.want = self.left > 0 || self.dirty;
        let (t, _, x, y) = self.stats.peak;
        let Some(v) = self.shown.as_ref().filter(|_| !self.want && t > 0) else {
            return;
        };
        self.pin = Some(world(v, x as f64, y as f64));
        self.pinned();
    }

    fn pinned(&mut self) {
        self.paint();
        self.info();
        js::later(300);
    }

    pub fn unpin(&mut self) {
        self.pin = None;
        self.pinned();
    }

    fn paint(&mut self) {
        let Some(v) = &self.shown else { return };
        let px = &mut self.px;
        px.clone_from(&self.back);
        let (w, h) = (v.w as i64, v.h as i64);
        let (ax, ay) = screen(v, (0.0, 0.0));
        rect(px, v.w, [ax as i64, 0, 1, h], 0xa09696, 102);
        rect(px, v.w, [0, ay as i64, w, 1], 0xa09696, 102);
        let u = self.dpr.round().max(1.0) as i64;
        if v.cut < v.w {
            let x = v.cut as i64;
            rect(px, v.w, [x - u, 0, 2 * u, h], 0xd0c8c8, 255);
            rect(px, v.w, [x - 3 * u, h * 3 / 4 - 14 * u, 6 * u, 28 * u], 0xd0c8c8, 255);
        }
        if let Some(p) = self.pin {
            let (x, y) = screen(v, p);
            let (x, y) = (x as i64, y as i64);
            for (o, c) in [(u, 0), (0, 0xffffff)] {
                for d in [-9 * u, 3 * u] {
                    rect(px, v.w, [x + d - o, y - o, 6 * u + 2 * o + 1, u + 2 * o], c, 255);
                    rect(px, v.w, [x - o, y + d - o, u + 2 * o, 6 * u + 2 * o + 1], c, 255);
                }
            }
        }
        js::draw("map", px, v.w);
    }

    fn info(&self) {
        let mut out = String::new();
        let sparse = self.shown.as_ref().is_some_and(|v| (self.stats.seen as usize) < v.w * v.h / 100);
        if let Some(f) = &self.fail {
            out += &div(f, if self.typed.trim().is_empty() { "#9698a0" } else { "#ff6e64" });
        } else if sparse {
            out += &div("almost all nan here, reset the view (R)", "#ffc864");
        }
        if self.pin.is_some() {
            out += &div("pinned", "#9698a0");
        }
        if let Some(v) = &self.shown {
            let p = self.pin.or(self.mouse.map(|m| world(v, m.0.floor(), m.1.floor())));
            if let Some(p) = p {
                let side = (screen(v, p).0 >= v.cut as f64) as usize;
                for (s, c) in hover(&self.exprs, self.fix.as_ref(), side, p.0 as f32, p.1 as f32) {
                    out += &div(&s, &format!("#{:06x}", c.swap_bytes() >> 8));
                }
            }
        }
        js::set("info", "innerHTML", &out);
        js::set("info", "style", if self.pin.is_some() { "" } else { "pointer-events:none" });
        let (Some(p), Some(v)) = (self.pin, &self.shown) else { return };
        let (x, y) = screen(v, p);
        let get = |k| js::get("info", k);
        if x < (get("offsetWidth") + 20.0) * self.dpr
            && y < (get("offsetTop") + get("offsetHeight") + 20.0) * self.dpr {
            js::set("info", "style", "margin-left:auto");
        }
    }

    fn legend(&self) {
        let Some(v) = &self.shown else { return };
        let st = &self.stats;
        let mut out = String::new();
        if v.mode == Mode::Blame {
            let all: u32 = st.blame.iter().sum();
            let mut top: Vec<_> = st.blame.iter().enumerate().filter(|b| *b.1 > 0).collect();
            top.sort_by_key(|b| std::cmp::Reverse(b.1));
            for (k, &n) in top.into_iter().take(5) {
                let (op, c) = match self.ops.get(k) {
                    Some(o) => (o.1.as_str(), COLORS[k % COLORS.len()]),
                    None => ("mixed", GRAY),
                };
                out += &swatch(&format!("{op} {:.0}%", 100.0 * n as f64 / all as f64), &format!("#{c:06x}"));
            }
        } else {
            let marks: &[&str] =
                if v.mode == Mode::Value { &["-inf", "0", "inf"] } else { &["0", "8", "16", "24", "32 bits"] };
            out += "<div class=\"bar\"><canvas id=\"bar\"></canvas><span>";
            for m in marks {
                let _ = write!(out, "<div>{m}</div>");
            }
            out += "</span></div>";
        }
        out += &swatch("nan", &hatch(NAN));
        if v.mode != Mode::Value {
            out += &swatch("f64?", &hatch(SHAKY));
        }
        js::set("legend", "innerHTML", &out);
        if v.mode != Mode::Blame {
            let bar: Vec<u32> = (0..256).map(|i| {
                let t = i as f64 / 256.0;
                let k = 2.0 * t - 1.0;
                abgr(if v.mode == Mode::Value { value_color(k / (1.0 - k.abs())) } else { heat(32.0 * t as f32) })
            }).collect();
            js::draw("bar", &bar, 256);
        }

        let sides = if v.cut < v.w { 2 } else { 1 };
        let avg = |f: &dyn Fn(usize) -> String| {
            (0..sides).map(|i| if st.n[i] > 0 { f(i) } else { "-".into() }).collect::<Vec<_>>().join(" | ")
        };
        let mut s = String::new();
        if v.mode != Mode::Value && js::get("page", "clientWidth") > 900.0 {
            let mean = avg(&|i| format!("{:.1}", st.sum[i] / st.n[i] as f64));
            let bad = avg(&|i| format!("{:.0}", 100.0 * st.bad[i] as f64 / st.n[i] as f64));
            s = format!("mean {mean} bits   >8 bits {bad}%   ");
        }
        let _ = write!(s, "center {}, {}   width {}", g(v.cx, 7), g(v.cy, 7), g(v.scale * v.w as f64, 4));
        js::set("status", "textContent", &s);
    }

    pub fn save(&self) {
        if self.exprs.is_empty() {
            return;
        }
        let width = self.scale * self.w as f64;
        let mut s = format!("f={}&x={}&y={}&w={}&m={}", encode(&self.text), g(self.cx, 12), g(self.cy, 12), g(width, 6),
                            name(self.mode));
        if self.half {
            s += "&t=f16";
        }
        if let Some(p) = self.pin {
            let _ = write!(s, "&p={},{}", g(p.0, 12), g(p.1, 12));
        }
        js::link(&s);
    }

    fn change(&mut self) {
        self.dirty = true;
        js::later(300);
    }

    fn look(&mut self, x: f64, y: f64, width: f64) {
        self.cx = x;
        self.cy = y;
        self.scale = width / self.w as f64;
        self.change();
    }

    fn take(&mut self, s: &str) -> Result<(), crate::expr::Fail> {
        self.exprs = split(s, self.half)?;
        self.ops = ops(&self.exprs);
        self.text = s.into();
        self.find();
        self.change();
        Ok(())
    }

    pub fn parse(&mut self, s: String) {
        self.mark = (0, 0);
        self.fail = None;
        self.fresh |= fresh(&self.typed, &s);
        if let Err(f) = self.take(&s) {
            if s.trim().is_empty() {
                self.fail = Some("type a formula in x and y".into());
            } else {
                let at = |n: usize| s.chars().take(n).map(char::len_utf16).sum::<usize>();
                self.mark = (at(f.from), at(f.to).max(at(f.from) + 1));
                self.fail = Some(f.msg);
            }
        } else if std::mem::take(&mut self.fresh) {
            self.pin = None;
            self.reset();
        }
        js::set("map", "className", if self.fail.is_some() { "off" } else { "" });
        self.typed = s;
        self.slide();
        self.info();
    }

    pub fn slide(&self) {
        let (a, b) = self.mark;
        let x = js::get("formula", "scrollLeft");
        js::set("mark", "style", &format!("left:calc(10px + {a}ch);width:{}ch;transform:translateX({}px)", b - a, -x));
    }

    fn write(&mut self, s: &str) {
        js::set("formula", "value", s);
        self.parse(s.into());
    }

    fn example(&mut self, k: usize) {
        self.at = k % PRESETS.len();
        let (f, x, y, width) = PRESETS[self.at];
        self.pin = None;
        self.look(x, y, width);
        self.write(f);
    }

    fn reset(&mut self) {
        let bare = |s: &str| s.split_whitespace().collect::<String>();
        let e = PRESETS.iter().find(|e| bare(e.0) == bare(&self.text));
        let (x, y, width) = e.map_or((0.0, 0.0, 4.0), |e| (e.1, e.2, e.3));
        self.look(x, y, width);
    }

    fn set_mode(&mut self, m: Mode) {
        self.mode = m;
        js::set("b", "className", if m == Mode::Blame { "on" } else { "" });
        js::set("v", "className", if m == Mode::Value { "on" } else { "" });
        js::set("", "title", &format!("wrongbits | {}", name(m)));
        self.change();
    }

    fn find(&mut self) {
        self.fix = fix(&self.exprs);
        js::set("x", "hidden", if self.fix.is_some() { "" } else { "1" });
    }

    fn set_half(&mut self, on: bool) {
        self.half = on;
        self.exprs.iter_mut().for_each(|e| e.half = on);
        self.find();
        js::set("h", "className", if on { "on" } else { "" });
        self.change();
    }

    pub fn press(&mut self, k: &str, back: bool) {
        let full = js::get("", "fullscreenElement") != 0.0;
        match k {
            "Tab" => self.example(self.at + if back { PRESETS.len() - 1 } else { 1 }),
            "r" => self.reset(),
            "b" => self.set_mode(if self.mode == Mode::Blame { Mode::Error } else { Mode::Blame }),
            "v" => self.set_mode(if self.mode == Mode::Value { Mode::Error } else { Mode::Value }),
            "w" => {
                if self.mode == Mode::Value {
                    self.set_mode(Mode::Error);
                }
                self.worst();
            }
            "h" => self.set_half(!self.half),
            "x" => {
                if let Some(f) = self.fix.clone().filter(|_| self.fail.is_none()) {
                    self.write(&format!("{}; {}", self.typed, f.0));
                }
            }
            "s" => {
                if let Some(v) = &self.shown {
                    let px: Vec<u32> = self.back.iter().map(|c| c.swap_bytes() >> 8).collect();
                    js::file(&png(&px, v.w));
                }
            }
            "f" if full => js::call("", "exitFullscreen"),
            "f" => js::call("app", "requestFullscreen"),
            "?" if !full => js::call("about", "scrollIntoView"),
            "Escape" => self.unpin(),
            _ => {}
        }
    }

    pub fn key(&mut self, k: &str, shift: bool, hold: bool, free: bool) -> bool {
        let tab = k == "Tab";
        if js::get("page", "scrollTop") > js::get("page", "clientHeight") / 2.0 || if tab { !free } else { hold } {
            return false;
        }
        let low = k.to_lowercase();
        self.press(if k.chars().count() == 1 { &low } else { k }, shift);
        tab
    }

    fn zoom(&mut self, x: f64, y: f64, k: f64) {
        let mut v = self.view();
        let old = world(&v, x, y);
        let min = (f32::EPSILON as f64 * self.cx.abs().max(self.cy.abs()) / 8.0).max(1e-45);
        self.scale = (self.scale * k).max(min).min(1e34);
        v.scale = self.scale;
        let new = world(&v, x, y);
        self.cx += old.0 - new.0;
        self.cy += old.1 - new.1;
        self.change();
    }

    fn on_cut(&self, x: f64) -> bool {
        self.exprs.len() == 2 && (x - self.cut_x() as f64).abs() <= 6.0 * self.dpr
    }

    pub fn down(&mut self, id: i32, x: f64, y: f64) {
        let (x, y) = (x * self.dpr, y * self.dpr);
        self.pts.retain(|p| p.0 != id);
        self.pts.push((id, x, y));
        let one = self.pts.len() == 1;
        self.grip = one && self.on_cut(x);
        self.press = (one && !self.grip).then_some((x, y));
    }

    pub fn drag(&mut self, id: i32, x: f64, y: f64, mouse: bool) {
        let (x, y) = (x * self.dpr, y * self.dpr);
        if mouse {
            self.mouse = Some((x, y));
        }
        let n = self.pts.len();
        let Some(i) = self.pts.iter().position(|p| p.0 == id) else {
            js::set("map", "style", if self.on_cut(x) { "cursor:ew-resize" } else { "" });
            if self.pin.is_none() {
                self.info();
            }
            return;
        };
        let (_, ox, oy) = std::mem::replace(&mut self.pts[i], (id, x, y));
        if self.grip {
            self.cut = (x / self.w as f64).clamp(0.02, 0.98);
            self.dirty = true;
            return;
        }
        self.press = self.press.filter(|p| (x - p.0).hypot(y - p.1) <= 4.0 * self.dpr);
        self.cx -= (x - ox) * self.scale / n as f64;
        self.cy += (y - oy) * self.scale / n as f64;
        if n == 2 {
            let (_, a, b) = self.pts[1 - i];
            let k = (ox - a).hypot(oy - b).max(1.0) / (x - a).hypot(y - b).max(1.0);
            self.zoom((x + a) / 2.0, (y + b) / 2.0, k);
        }
        self.change();
    }

    pub fn up(&mut self, id: i32, tap: bool, touch: bool) {
        self.pts.retain(|p| p.0 != id);
        self.grip = false;
        let (Some((x, y)), Some(v)) = (self.press.take().filter(|_| tap), &self.shown) else {
            return;
        };
        let again = touch && self.pin.is_some_and(|p| {
            let (a, b) = screen(v, p);
            (a - x).hypot(b - y) < 20.0 * self.dpr
        });
        self.pin = (!again).then(|| world(v, x.floor(), y.floor()));
        self.pinned();
    }

    pub fn leave(&mut self) {
        self.mouse = None;
        self.info();
    }

    pub fn wheel(&mut self, x: f64, y: f64, d: f64, lines: bool, pinch: bool) -> bool {
        if js::get("page", "scrollTop") > 100.0 && js::get("", "fullscreenElement") == 0.0 {
            return false;
        }
        let d = d * if lines { 40.0 } else if pinch { 6.0 } else { 1.0 };
        self.zoom(x * self.dpr, y * self.dpr, 0.85f64.powf(-d / 100.0));
        true
    }

    fn open(&mut self, link: &str) {
        let q: Vec<_> = link.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k, decode(v))).collect();
        let find = |k: &str| q.iter().find(|p| p.0 == k).map_or("", |p| p.1.as_str());
        self.pin = None;
        if find("f").is_empty() {
            return self.example(0);
        }
        let m = MODES.iter().find(|m| m.0 == find("m")).map_or(Mode::Error, |m| m.1);
        if m != self.mode {
            self.set_mode(m);
        }
        if self.half != (find("t") == "f16") {
            self.set_half(!self.half);
        }
        self.write(find("f"));
        if self.exprs.is_empty() {
            let _ = self.take(PRESETS[0].0);
        }
        match num(find("w")).filter(|w| *w > 0.0) {
            Some(w) => self.look(num(find("x")).unwrap_or(0.0), num(find("y")).unwrap_or(0.0), w),
            None => self.reset(),
        }
        self.pin = find("p").split_once(',').and_then(|(x, y)| num(x).zip(num(y)));
    }

    pub fn hash(&mut self, link: &str) {
        self.open(link);
        js::set("page", "scrollTop", "0");
    }

    fn gallery(&self) {
        let cells: Vec<u32> = (0..640 * 20).map(|i| {
            let x = i % 640;
            if x % 20 < 18 { abgr(heat((x / 20) as f32 + 0.5)) } else { 0 }
        }).collect();
        js::draw("bits", &cells, 640);

        let mut out = String::new();
        for (i, (f, x, width, m, half, s)) in MAPS.iter().enumerate() {
            let _ = write!(out, "<a href=\"#f={}&amp;x={}&amp;w={}&amp;m={}{}\"><canvas id=\"map{i}\"></canvas>\
                                 <code>{f}</code><span>{s}</span></a>", encode(f), g(*x, 12), g(*width, 6),
                             name(*m), if *half { "&amp;t=f16" } else { "" });
        }
        js::set("maps", "innerHTML", &out);
    }

    pub fn thumb(&self, i: usize) {
        let (f, cx, width, mode, half, _) = MAPS[i];
        let id = format!("map{i}");
        let fit = |k| (js::get(&id, k) * self.dpr).round().max(1.0) as usize;
        let (w, h) = (fit("clientWidth"), fit("clientHeight"));
        let exprs = split(f, half).unwrap_or_default();
        let cut = if exprs.len() == 2 { w / 2 } else { w };
        let view = View { w, h, cx, cy: 0.0, scale: width / w as f64, cut, mode, lut: lut(), top: 0, end: h };
        let mut px = vec![0; w * h];
        view.rows(&exprs, &ops(&exprs), 0, &mut px, &mut Stats::default());
        px.iter_mut().for_each(|c| *c = abgr(*c));
        js::draw(&id, &px, w);
    }
}
