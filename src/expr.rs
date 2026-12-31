pub const MAX: usize = 160;

#[derive(Clone, Copy, PartialEq)]
pub enum Op {
    X, Y, Num, Neg, Add, Sub, Mul, Div, Pow,
    Sqrt, Cbrt, Sin, Cos, Tan, Asin, Acos, Atan, Sinh, Cosh, Tanh,
    Exp, Expm1, Ln, Ln1p, Log2, Log10, Abs, Floor, Ceil, Round, Hypot, Atan2, Min, Max, Mod,
}

const FUNCS: &[(&str, Op, usize)] = &[
    ("sqrt", Op::Sqrt, 1), ("cbrt", Op::Cbrt, 1), ("sin", Op::Sin, 1), ("cos", Op::Cos, 1),
    ("tan", Op::Tan, 1), ("asin", Op::Asin, 1), ("acos", Op::Acos, 1), ("atan", Op::Atan, 1),
    ("sinh", Op::Sinh, 1), ("cosh", Op::Cosh, 1), ("tanh", Op::Tanh, 1), ("exp", Op::Exp, 1),
    ("expm1", Op::Expm1, 1), ("log", Op::Ln, 1), ("ln", Op::Ln, 1), ("log1p", Op::Ln1p, 1),
    ("log2", Op::Log2, 1), ("log10", Op::Log10, 1), ("abs", Op::Abs, 1), ("floor", Op::Floor, 1),
    ("ceil", Op::Ceil, 1), ("round", Op::Round, 1),
    ("hypot", Op::Hypot, 2), ("atan2", Op::Atan2, 2), ("min", Op::Min, 2), ("max", Op::Max, 2),
    ("pow", Op::Pow, 2), ("mod", Op::Mod, 2),
];

#[derive(Clone, Copy, PartialEq)]
pub struct Node {
    pub op: Op,
    pub a: usize,
    pub b: usize,
    pub k: f64,
}

#[derive(Clone, PartialEq)]
pub struct Expr {
    pub nodes: Vec<Node>,
    pub half: bool,
}

#[derive(Debug)]
pub struct Fail {
    pub msg: String,
    pub from: usize,
    pub to: usize,
}

type R<T> = Result<T, Fail>;

const VARS: [&str; 4] = ["x", "y", "pi", "e"];

const ALIASES: &[(&str, &str)] = &[
    ("sen", "sin"), ("senh", "sinh"), ("tg", "tan"), ("tgh", "tanh"), ("arcsin", "asin"), ("arcsen", "asin"),
    ("arccos", "acos"), ("arctan", "atan"), ("arctg", "atan"), ("sqr", "sqrt"), ("raiz", "sqrt"),
    ("root", "sqrt"), ("power", "pow"), ("lg", "log10"),
];

const OTHER: [&str; 5] = ["sign", "cot", "sec", "csc", "sgn"];

fn dist(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let cur = row[j + 1];
            row[j + 1] = (prev + (ca != b[j]) as usize).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

fn near(word: &str) -> Option<&'static str> {
    if OTHER.contains(&word) {
        return None;
    }
    if let Some(a) = ALIASES.iter().find(|a| word == a.0) {
        return Some(a.1);
    }
    let sorted = |w: &str| {
        let mut v: Vec<char> = w.chars().collect();
        v.sort();
        v
    };
    FUNCS.iter().map(|f| f.0).chain(["pi"])
        .map(|n| (if sorted(n) == sorted(word) { 1 } else { dist(word, n) }, n))
        .filter(|&(d, _)| d <= if word.len() >= 5 { 2 } else { 1 })
        .min_by_key(|p| p.0)
        .map(|p| p.1)
}

struct Parser<'a> {
    s: &'a [u8],
    src: Vec<char>,
    map: Vec<usize>,
    at: usize,
    depth: u32,
    nodes: Vec<Node>,
}

impl Parser<'_> {
    fn skip(&mut self) {
        while self.at < self.s.len() && self.s[self.at].is_ascii_whitespace() {
            self.at += 1;
        }
    }

    fn peek(&mut self) -> u8 {
        self.skip();
        self.s.get(self.at).copied().unwrap_or(0)
    }

    fn fail<T>(&self, msg: impl Into<String>, a: usize, b: usize) -> R<T> {
        let from = self.map[a];
        let to = if b > a { self.map[b - 1] + 1 } else { from };
        Err(Fail { msg: msg.into(), from, to })
    }

    fn ch(&self, i: usize) -> char {
        self.src[self.map[i]]
    }

    fn text(&self, a: usize, b: usize) -> String {
        self.src[self.map[a]..self.map[b - 1] + 1].iter().collect()
    }

    fn back(&self, at: usize) -> Option<(usize, u8)> {
        self.s[..at].iter().rposition(|c| !c.is_ascii_whitespace()).map(|i| (i, self.s[i]))
    }

    fn end<T>(&self) -> R<T> {
        match self.back(self.s.len()) {
            None => self.fail("empty formula", 0, 0),
            Some((i, c)) if b"+-*/^(,".contains(&c) => self.fail(format!("nothing after '{}'", self.ch(i)), i, i + 1),
            Some((i, _)) => self.fail("formula ends too soon", i, i + 1),
        }
    }

    fn bad<T>(&self) -> R<T> {
        let at = self.at;
        let Some(c) = std::str::from_utf8(&self.s[at..]).ok().and_then(|t| t.chars().next()) else {
            return self.end();
        };
        let prev = self.back(at);
        let digit = |i: usize| self.s.get(i).is_some_and(|c| c.is_ascii_digit());
        match (c, prev) {
            (')', Some((i, b'('))) => self.fail("empty ()", i, at + 1),
            (')' | ',', Some((i, p))) if b"+-*/^(,".contains(&p) => {
                self.fail(format!("nothing after '{}'", self.ch(i)), i, i + 1)
            }
            (')', _) => self.fail("')' without '('", at, at + 1),
            (',', Some((_, p))) if p.is_ascii_digit() && digit(at + 1) => {
                self.fail("decimals use '.'", at, at + 1)
            }
            (',', _) => self.fail("',' outside a function", at, at + 1),
            ('*', Some((i, b'*'))) if self.ch(i) == '*' && self.ch(at) == '*' => self.fail("power is ^", i, at + 1),
            ('*' | '/' | '^', _) => self.fail(format!("nothing before '{}'", self.ch(at)), at, at + 1),
            (c, _) if c.is_ascii_alphanumeric() || c == '(' || c == '.' => match prev {
                Some((i, _)) => self.fail("missing operator", i + 1, at),
                None => self.fail(format!("unexpected '{c}'"), at, at + 1),
            },
            (c, _) => self.fail(format!("unexpected '{c}'"), at, at + c.len_utf8()),
        }
    }

    fn unknown<T>(&self, word: &str, a: usize, b: usize) -> R<T> {
        let s = self.text(a, b);
        match near(word) {
            Some(n) => self.fail(format!("unknown '{s}' ({n}?)"), a, b),
            None => self.fail(format!("unknown '{s}'"), a, b),
        }
    }

    fn close(&mut self, open: usize) -> R<()> {
        if self.peek() == b')' {
            self.at += 1;
            return Ok(());
        }
        if self.at >= self.s.len() {
            return self.fail("'(' not closed", open, open + 1);
        }
        self.bad()
    }

    fn push(&mut self, op: Op, a: usize, b: usize, k: f64) -> R<usize> {
        if self.nodes.len() == MAX {
            return self.fail("formula too long", 0, self.s.len());
        }
        self.nodes.push(Node { op, a, b, k });
        Ok(self.nodes.len() - 1)
    }

    fn sum(&mut self) -> R<usize> {
        let mut a = self.product()?;
        loop {
            let op = match self.peek() {
                b'+' => Op::Add,
                b'-' => Op::Sub,
                _ => return Ok(a),
            };
            self.at += 1;
            let b = self.product()?;
            a = self.push(op, a, b, 0.0)?;
        }
    }

    fn product(&mut self) -> R<usize> {
        let mut a = self.unary()?;
        loop {
            let at = self.at;
            let op = match self.peek() {
                b'*' => Op::Mul,
                b'/' => Op::Div,
                c if self.at == at && (c.is_ascii_alphanumeric() || c == b'(') => {
                    let b = self.power()?;
                    a = self.push(Op::Mul, a, b, 0.0)?;
                    continue;
                }
                _ => return Ok(a),
            };
            self.at += 1;
            let b = self.unary()?;
            a = self.push(op, a, b, 0.0)?;
        }
    }

    fn unary(&mut self) -> R<usize> {
        self.depth += 1;
        if self.depth > 200 {
            return self.fail("too deep", self.at, self.at + 1);
        }
        let r = self.neg();
        self.depth -= 1;
        r
    }

    fn neg(&mut self) -> R<usize> {
        match self.peek() {
            b'-' => {
                self.at += 1;
                let a = self.unary()?;
                self.push(Op::Neg, a, a, 0.0)
            }
            b'+' => {
                self.at += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> R<usize> {
        let a = self.atom()?;
        let at = self.at;
        if self.peek() != b'^' {
            self.at = at;
            return Ok(a);
        }
        self.at += 1;
        let b = self.unary()?;
        self.push(Op::Pow, a, b, 0.0)
    }

    fn number(&mut self) -> R<usize> {
        let start = self.at;
        while self.at < self.s.len() && (self.s[self.at].is_ascii_digit() || self.s[self.at] == b'.') {
            self.at += 1;
        }
        if self.at < self.s.len() && (self.s[self.at] | 32) == b'e' {
            let mut end = self.at + 1;
            if end < self.s.len() && (self.s[end] == b'-' || self.s[end] == b'+') {
                end += 1;
            }
            if end < self.s.len() && self.s[end].is_ascii_digit() {
                self.at = end;
                while self.at < self.s.len() && (self.s[self.at].is_ascii_digit() || self.s[self.at] == b'.') {
                    self.at += 1;
                }
            }
        }
        let text = std::str::from_utf8(&self.s[start..self.at]).unwrap();
        let Ok(k) = text.parse::<f64>() else {
            return self.fail(format!("bad number '{text}'"), start, self.at);
        };
        if !k.is_finite() {
            return self.fail("number too big", start, self.at);
        }
        if k == 0.0 && text.split(['e', 'E']).next().unwrap().bytes().any(|c| (b'1'..=b'9').contains(&c)) {
            return self.fail("number too small", start, self.at);
        }
        let ok = k.abs() <= 9007199254740992.0 && (k * 65536.0).fract() == 0.0;
        self.push(Op::Num, 0, !ok as usize, k)
    }

    fn word(&mut self) -> R<usize> {
        let start = self.at;
        while self.at < self.s.len() && self.s[self.at].is_ascii_alphanumeric() {
            self.at += 1;
        }
        let end = self.at;
        let word = std::str::from_utf8(&self.s[start..end]).unwrap().to_ascii_lowercase();
        let head = |w: &str| VARS.into_iter().chain(FUNCS.iter().map(|f| f.0))
            .filter(|n| w.starts_with(n)).max_by_key(|n| n.len());
        if start == 0 || !self.s[start - 1].is_ascii_alphabetic() {
            let mut w = word.as_str();
            while !w.is_empty() {
                let Some(n) = head(w) else {
                    return self.unknown(&word, start, end);
                };
                let d: String = w[n.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
                if !d.is_empty() {
                    if VARS.contains(&n) {
                        return self.fail(format!("write {d}{n} or {n}^{d}"), start, end);
                    }
                    return self.unknown(&word, start, end);
                }
                w = &w[n.len()..];
            }
        }
        let name = head(&word).unwrap_or(&word).to_string();
        self.at = start + name.len();
        match name.as_str() {
            "x" => return self.push(Op::X, 0, 0, 0.0),
            "y" => return self.push(Op::Y, 0, 0, 0.0),
            "pi" => return self.push(Op::Num, 0, 1, std::f64::consts::PI),
            "e" => return self.push(Op::Num, 0, 1, std::f64::consts::E),
            _ => {}
        }
        let Some(&(_, op, args)) = FUNCS.iter().find(|f| f.0 == name) else {
            return self.unknown(&word, start, end);
        };
        let named = self.at;
        if self.peek() == b'^' {
            return self.fail(format!("write {name}(x)^2"), start, self.at + 1);
        }
        if self.peek() != b'(' {
            return self.fail(format!("{name} needs ()"), start, named);
        }
        let open = self.at;
        self.at += 1;
        let a = self.sum()?;
        let mut b = a;
        if args == 1 && self.peek() == b',' {
            return self.fail(format!("{name} takes 1 argument"), start, named);
        }
        if args == 2 {
            match self.peek() {
                b',' => self.at += 1,
                b')' => return self.fail(format!("{name} takes 2 arguments"), start, named),
                0 => return self.fail("'(' not closed", open, open + 1),
                _ => return self.bad(),
            }
            b = self.sum()?;
            if self.peek() == b',' {
                return self.fail(format!("{name} takes 2 arguments"), start, named);
            }
        }
        self.close(open)?;
        self.push(op, a, b, 0.0)
    }

    fn atom(&mut self) -> R<usize> {
        let c = self.peek();
        if c.is_ascii_digit() || c == b'.' {
            return self.number();
        }
        if c.is_ascii_alphabetic() {
            return self.word();
        }
        if c == b'(' {
            let open = self.at;
            self.at += 1;
            let a = self.sum()?;
            self.close(open)?;
            return Ok(a);
        }
        self.bad()
    }
}

pub fn parse(s: &str) -> R<Expr> {
    let (mut t, mut map) = (String::new(), Vec::new());
    for (i, ch) in s.chars().enumerate() {
        let n = t.len();
        match ch {
            '²' => t.push_str("^(2)"),
            '³' => t.push_str("^(3)"),
            'π' => t.push_str("pi"),
            '×' | '·' => t.push('*'),
            '÷' => t.push('/'),
            ch => t.push(ch),
        }
        map.resize(map.len() + t.len() - n, i);
    }
    map.push(s.chars().count());
    let mut p = Parser { s: t.as_bytes(), src: s.chars().collect(), map, at: 0, depth: 0, nodes: Vec::new() };
    p.sum()?;
    if p.peek() != 0 {
        return p.bad();
    }
    Ok(Expr { nodes: p.nodes, half: false })
}

pub fn split(s: &str, half: bool) -> R<Vec<Expr>> {
    let mut out = Vec::new();
    let mut at = 0;
    for part in s.split(';') {
        let n = part.chars().count();
        if out.len() == 2 {
            return Err(Fail { msg: "only 2 formulas".into(), from: at - 1, to: at + n });
        }
        let e = parse(part).map_err(|f| Fail { from: f.from + at, to: f.to + at, ..f })?;
        out.push(Expr { half, ..e });
        at += n + 1;
    }
    Ok(out)
}

// formula nova
pub fn fresh(old: &str, new: &str) -> bool {
    let same = old.chars().zip(new.chars()).take_while(|c| c.0 == c.1).count()
        + old.chars().rev().zip(new.chars().rev()).take_while(|c| c.0 == c.1).count();
    let (a, b) = (old.chars().count(), new.chars().count());
    b < 2 || same * 2 < a.min(b)
}

fn double(op: Op, a: f64, b: f64) -> f64 {
    match op {
        Op::Neg => -a,
        Op::Add => a + b,
        Op::Sub => a - b,
        Op::Mul => a * b,
        Op::Div => a / b,
        Op::Pow => a.powf(b),
        Op::Sqrt => a.sqrt(),
        Op::Cbrt => a.cbrt(),
        Op::Sin => a.sin(),
        Op::Cos => a.cos(),
        Op::Tan => a.tan(),
        Op::Asin => a.asin(),
        Op::Acos => a.acos(),
        Op::Atan => a.atan(),
        Op::Sinh => a.sinh(),
        Op::Cosh => a.cosh(),
        Op::Tanh => a.tanh(),
        Op::Exp => a.exp(),
        Op::Expm1 => a.exp_m1(),
        Op::Ln => a.ln(),
        Op::Ln1p => a.ln_1p(),
        Op::Log2 => a.log2(),
        Op::Log10 => a.log10(),
        Op::Abs => a.abs(),
        Op::Floor => a.floor(),
        Op::Ceil => a.ceil(),
        Op::Round => a.round(),
        Op::Hypot => a.hypot(b),
        Op::Atan2 => a.atan2(b),
        Op::Mod => {
            let r = a % b;
            if r != 0.0 && (r < 0.0) != (b < 0.0) { r + b } else { r }
        }
        Op::Min | Op::Max if a.is_nan() || b.is_nan() => f64::NAN,
        Op::Min => a.min(b),
        Op::Max => a.max(b),
        Op::X | Op::Y | Op::Num => 0.0,
    }
}

fn single(op: Op, a: f32, b: f32) -> f32 {
    match op {
        Op::Neg => -a,
        Op::Add => a + b,
        Op::Sub => a - b,
        Op::Mul => a * b,
        Op::Div => a / b,
        Op::Pow => a.powf(b),
        Op::Sqrt => a.sqrt(),
        Op::Cbrt => a.cbrt(),
        Op::Sin => a.sin(),
        Op::Cos => a.cos(),
        Op::Tan => a.tan(),
        Op::Asin => a.asin(),
        Op::Acos => a.acos(),
        Op::Atan => a.atan(),
        Op::Sinh => a.sinh(),
        Op::Cosh => a.cosh(),
        Op::Tanh => a.tanh(),
        Op::Exp => a.exp(),
        Op::Expm1 => a.exp_m1(),
        Op::Ln => a.ln(),
        Op::Ln1p => a.ln_1p(),
        Op::Log2 => a.log2(),
        Op::Log10 => a.log10(),
        Op::Abs => a.abs(),
        Op::Floor => a.floor(),
        Op::Ceil => a.ceil(),
        Op::Round => a.round(),
        Op::Hypot => a.hypot(b),
        Op::Atan2 => a.atan2(b),
        Op::Mod => {
            let r = a % b;
            if r != 0.0 && (r < 0.0) != (b < 0.0) { r + b } else { r }
        }
        Op::Min | Op::Max if a.is_nan() || b.is_nan() => f32::NAN,
        Op::Min => a.min(b),
        Op::Max => a.max(b),
        Op::X | Op::Y | Op::Num => 0.0,
    }
}

impl Expr {
    pub fn fit(&self, v: f32) -> f32 {
        if self.half { round16(v as f64) } else { v }
    }

    pub fn one(&self, i: usize, x: f32, y: f32, d: &mut [f64], f: &mut [f32], c: &mut [f64]) {
        let n = &self.nodes[i];
        (d[i], f[i]) = match n.op {
            Op::X => (self.fit(x) as f64, self.fit(x)),
            Op::Y => (self.fit(y) as f64, self.fit(y)),
            Op::Num => (n.k, fit(n.k, self.half)),
            op => (double(op, d[n.a], d[n.b]), self.fit(single(op, f[n.a], f[n.b]))),
        };
        c[i] = match n.op {
            Op::X | Op::Y => 0.0,
            Op::Num => n.b as f64,
            _ if c[n.a] == 0.0 && c[n.b] == 0.0 && exact(n.op, d[n.a], d[n.b], d[i]) => 0.0,
            Op::Sub if d[i] == 0.0 && self.same(n.a, n.b, d) => 1.0,
            Op::Mul | Op::Div if d[i] == 0.0 && d[n.a] != 0.0 && d[n.b].is_finite()
                && (n.op == Op::Div || d[n.b] != 0.0) =>
            {
                f64::INFINITY
            }
            Op::Floor | Op::Ceil | Op::Round if c[n.a] > 0.0
                && jump(n.op, d[n.a]) <= c[n.a] * f64::EPSILON * d[n.a].abs().max(1.0) =>
            {
                f64::INFINITY
            }
            _ if c[n.a] == 0.0 && c[n.b] == 0.0 => 1.0,
            op => {
                let (ka, kb) = gain(op, d[n.a], d[n.b], d[i]);
                let t = |k: f64, e: f64| if e == 0.0 || (k * e).is_nan() { 0.0 } else { k * e };
                1.0 + t(ka, c[n.a]) + if n.a == n.b { 0.0 } else { t(kb, c[n.b]) }
            }
        };
    }

    pub fn eval(&self, x: f32, y: f32) -> ([f64; MAX], [f32; MAX], [f64; MAX]) {
        let (mut d, mut f, mut c) = ([0.0; MAX], [0.0; MAX], [0.0; MAX]);
        for i in 0..self.nodes.len() {
            self.one(i, x, y, &mut d, &mut f, &mut c);
        }
        (d, f, c)
    }

    pub fn value(&self, i: usize, x: f32, y: f32, d: &[f64]) -> f64 {
        let n = &self.nodes[i];
        match n.op {
            Op::X => self.fit(x) as f64,
            Op::Y => self.fit(y) as f64,
            Op::Num => n.k,
            op => double(op, d[n.a], d[n.b]),
        }
    }

    // 1 = x, 2 = y, 3 tem os dois
    pub fn uses(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for (i, n) in self.nodes.iter().enumerate() {
            out.push(match n.op {
                Op::X => 1,
                Op::Y => 2,
                Op::Num => 0,
                _ => out[n.a] | if self.arity(i) == 2 { out[n.b] } else { 0 },
            });
        }
        out
    }

    fn same(&self, i: usize, j: usize, d: &[f64]) -> bool {
        if i == j {
            return true;
        }
        let (p, q) = (self.nodes[i], self.nodes[j]);
        if d[i] != d[j] || p.op != q.op && !(leaf(p.op) && leaf(q.op)) {
            return false;
        }
        if leaf(p.op) {
            return true;
        }
        let swap = matches!(p.op, Op::Add | Op::Mul | Op::Min | Op::Max | Op::Hypot);
        self.same(p.a, q.a, d) && self.same(p.b, q.b, d) || swap && self.same(p.a, q.b, d) && self.same(p.b, q.a, d)
    }

    // erro só da operação: entradas certas, arredondadas pra f32
    pub fn local(&self, i: usize, d: &[f64]) -> f32 {
        let (n, h) = (self.nodes[i], self.half);
        if leaf(n.op) {
            return 0.0;
        }
        let (a, b) = (fit(d[n.a], h), fit(d[n.b], h));
        let want = if out(d[n.a], h) || out(d[n.b], h) { double(n.op, a as f64, b as f64) } else { d[i] };
        bits(self.fit(single(n.op, a, b)), want, h)
    }

    pub fn worst(&self, d: &[f64]) -> Option<(usize, f32)> {
        (0..self.nodes.len())
            .filter(|&i| !leaf(self.nodes[i].op))
            .map(|i| (i, self.local(i, d)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|w| w.1 > 1.0)
    }

    pub fn name(&self, i: usize) -> String {
        let n = self.nodes[i];
        let s = match n.op {
            Op::X => "x",
            Op::Y => "y",
            Op::Num => return g(n.k, 9),
            Op::Neg => "neg",
            Op::Add => "+",
            Op::Sub => "-",
            Op::Mul => "*",
            Op::Div => "/",
            op => FUNCS.iter().find(|f| f.1 == op).map_or("?", |f| f.0),
        };
        s.into()
    }

    pub fn arity(&self, i: usize) -> usize {
        match self.nodes[i].op {
            op if leaf(op) => 0,
            Op::Add | Op::Sub | Op::Mul | Op::Div => 2,
            op => FUNCS.iter().find(|f| f.1 == op).map_or(1, |f| f.2),
        }
    }
}

pub fn leaf(op: Op) -> bool {
    matches!(op, Op::X | Op::Y | Op::Num)
}

fn jump(op: Op, a: f64) -> f64 {
    let a = if op == Op::Round { a - 0.5 } else { a };
    (a - a.round()).abs()
}

// mul_add ficava lento na web
fn times(a: f64, b: f64, r: f64) -> bool {
    let cut = |v: f64| {
        let t = v * 134217729.0;
        let hi = t - (t - v);
        (hi, v - hi)
    };
    let ((ah, al), (bh, bl)) = (cut(a), cut(b));
    let p = a * b;
    (p - r) + (((ah * bh - p) + ah * bl + al * bh) + al * bl) == 0.0
}

// f64 sem arredondar nada
fn exact(op: Op, a: f64, b: f64, r: f64) -> bool {
    if !r.is_finite() {
        return false;
    }
    match op {
        _ if r != 0.0 && r.abs() < 1e-290 => false,
        Op::Neg | Op::Abs | Op::Floor | Op::Ceil | Op::Round | Op::Min | Op::Max => true,
        Op::Add | Op::Sub => {
            let b = if op == Op::Sub { -b } else { b };
            let v = r - a;
            (a - (r - v)) + (b - v) == 0.0
        }
        Op::Mul => (r != 0.0 || a == 0.0 || b == 0.0) && times(a, b, r),
        Op::Div => times(r, b, a),
        Op::Sqrt => times(r, r, a),
        Op::Pow if b == 2.0 => times(a, a, r),
        Op::Hypot => a == 0.0 || b == 0.0,
        Op::Mod => r == a % b,
        _ => false,
    }
}

// quanto o erro relativo de cada entrada cresce na saída
fn gain(op: Op, a: f64, b: f64, r: f64) -> (f64, f64) {
    match op {
        Op::Add | Op::Sub => ((a / r).abs(), (b / r).abs()),
        Op::Sqrt => (0.5, 0.0),
        Op::Cbrt => (1.0 / 3.0, 0.0),
        Op::Exp => (a.abs(), 0.0),
        Op::Ln => (1.0 / r.abs(), 0.0),
        Op::Log2 | Op::Log10 => (1.0 / a.ln().abs(), 0.0),
        Op::Ln1p => ((a / ((1.0 + a) * r)).abs(), 0.0),
        Op::Sin => ((a * a.cos() / r).abs(), 0.0),
        Op::Cos => ((a * a.sin() / r).abs(), 0.0),
        Op::Tan => ((a * (1.0 + r * r) / r).abs(), 0.0),
        Op::Pow => (b.abs(), (b * a.ln()).abs()),
        Op::Asin | Op::Acos => ((a / ((1.0 - a) * (1.0 + a)).sqrt() / r).abs(), 0.0),
        Op::Sinh => ((a * a.cosh() / r).abs(), 0.0),
        Op::Cosh => ((a * a.tanh()).abs(), 0.0),
        Op::Expm1 => ((a * a.exp() / r).abs(), 0.0),
        Op::Mod => {
            let k = (a / r.abs().min((b - r).abs())).abs();
            (k, k)
        }
        _ => (1.0, 1.0),
    }
}

// f64 já perdeu bits demais pra servir de referência pro f32
pub fn unsure(c: f64, half: bool) -> bool {
    c > if half { 2199023255552.0 } else { 268435456.0 }
}

fn round16(v: f64) -> f32 {
    if v == 0.0 || !v.is_finite() {
        return v as f32;
    }
    let e = (v.to_bits() >> 52 & 2047) as i32 - 1023;
    let ulp = 2f64.powi(e.max(-14) - 10);
    let r = (v / ulp).round_ties_even() * ulp;
    if r.abs() > 65504.0 { f32::INFINITY.copysign(v as f32) } else { r as f32 }
}

fn fit(v: f64, half: bool) -> f32 {
    if half { round16(v) } else { v as f32 }
}

// f64 finito que não cabe em f32 normal
fn out(v: f64, half: bool) -> bool {
    let f = fit(v, half);
    let min = if half { 6.103515625e-5 } else { f32::MIN_POSITIVE };
    v != 0.0 && v.is_finite() && (f.is_infinite() || f.abs() < min)
}

fn order(v: f32, half: bool) -> i64 {
    let mut i = (v.to_bits() & 0x7fffffff) as i64;
    if half {
        let e = (i as i32 >> 23) - 127;
        i = if v.is_infinite() {
            31744
        } else if e < -14 {
            (v.abs() * 16777216.0) as i64
        } else {
            (i >> 13) - (112 << 10)
        };
    }
    if v.is_sign_negative() { -i } else { i }
}

// bits errados: log2 da distância em ulps. -1 quando nem o f64 tem resposta
pub fn bits(got: f32, want: f64, half: bool) -> f32 {
    if want.is_nan() {
        return -1.0;
    }
    if got.is_nan() {
        return 32.0;
    }
    if out(want, half) {
        let r = ((got as f64 - want) / want).abs();
        let ulps = r as f32 * if half { 1024.0 } else { 8388608.0 };
        return if got == 0.0 || got.is_infinite() { 32.0 } else { (ulps + 1.0).log2().min(32.0) };
    }
    ((order(got, half) - order(fit(want, half), half)).unsigned_abs() as f32 + 1.0).log2()
}

// bits errados em passos de 1/8, sem log2
pub fn step(got: f32, want: f64, half: bool) -> usize {
    if out(want, half) {
        return (bits(got, want, half) * 8.0) as usize;
    }
    let u = (order(got, half) - order(fit(want, half), half)).unsigned_abs() as f32 + 1.0;
    (((u.to_bits() >> 20) - (127 << 3)) as usize).min(256)
}

pub fn g(v: f64, digits: usize) -> String {
    if v.is_nan() {
        return "nan".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    if v == 0.0 {
        return "0".into();
    }
    let e = v.abs().log10().floor() as i32;
    if (-4..digits as i32).contains(&e) {
        let s = format!("{:.*}", (digits as i32 - 1 - e).max(0) as usize, v);
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').into() } else { s }
    } else {
        let s = format!("{:.*e}", digits - 1, v);
        let (m, e) = s.split_once('e').unwrap();
        let m = if m.contains('.') { m.trim_end_matches('0').trim_end_matches('.') } else { m };
        format!("{m}e{e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str, x: f32, y: f32) -> (f64, f32, f64) {
        let e = parse(s).unwrap();
        let (d, f, c) = e.eval(x, y);
        let r = e.nodes.len() - 1;
        (d[r], f[r], c[r])
    }

    #[test]
    fn precedence() {
        assert_eq!(at("1 + 2 * 3", 0.0, 0.0).0, 7.0);
        assert_eq!(at("-2^2", 0.0, 0.0).0, -4.0);
        assert_eq!(at("2^-1", 0.0, 0.0).0, 0.5);
        assert_eq!(at("(x + 1) * y", 2.0, 3.0).0, 9.0);
        assert_eq!(at("max(x, y) - 1e2", 2.0, 3.0).0, -97.0);
    }

    fn err(s: &str) -> (String, usize, usize) {
        let f = parse(s).err().unwrap();
        (f.msg, f.from, f.to)
    }

    #[test]
    fn errors() {
        assert_eq!(err("sqrt(x"), ("'(' not closed".into(), 4, 5));
        assert_eq!(err("(x+1"), ("'(' not closed".into(), 0, 1));
        assert_eq!(err("x +"), ("nothing after '+'".into(), 2, 3));
        assert_eq!(err("2 +* x").0, "nothing before '*'");
        assert_eq!(err("x)").0, "')' without '('");
        assert_eq!(err("2*()").0, "empty ()");
        assert_eq!(err("sin(").0, "nothing after '('");
        assert_eq!(err("1,5 + x").0, "decimals use '.'");
        assert_eq!(err("x, y").0, "',' outside a function");
        assert_eq!(err("1.2.3").0, "bad number '1.2.3'");
        assert!(parse(&"(".repeat(5000)).is_err());
        assert!(parse(&("-".repeat(5000) + "x")).is_err());
        assert_eq!(err("x @ ü"), ("unexpected '@'".into(), 2, 3));
        assert_eq!(err("x ü"), ("unexpected 'ü'".into(), 2, 3));
        assert_eq!(err("x² @").1, 3);
        assert_eq!(err("π² @").1, 3);
        assert_eq!(err("1 000"), ("missing operator".into(), 1, 2));
        assert!(parse("2 3").is_err());
        assert!(parse("x y").is_err());
        assert_eq!(err("sinx"), ("sin needs ()".into(), 0, 3));
        assert_eq!(err("foo").0, "unknown 'foo'");
        assert_eq!(err("x2").0, "write 2x or x^2");
        assert_eq!(err("y2-x2"), ("write 2y or y^2".into(), 0, 2));
        assert!(parse("2x2").is_err());
        assert_eq!(err("erf(x)").0, "unknown 'erf'");
        assert_eq!(err("xor").0, "unknown 'xor'");
        assert_eq!(err("sen(x)").0, "unknown 'sen' (sin?)");
        assert_eq!(err("sni(x)").0, "unknown 'sni' (sin?)");
        assert_eq!(err("sqrtt(x)").0, "unknown 'sqrtt' (sqrt?)");
        assert_eq!(err("raiz(x)").0, "unknown 'raiz' (sqrt?)");
        assert!(parse("2xy").is_ok());
        assert_eq!(err("sin(x,y)"), ("sin takes 1 argument".into(), 0, 3));
        assert_eq!(err("min(x)").0, "min takes 2 arguments");
        assert_eq!(err("pow(x").0, "'(' not closed");
        assert_eq!(err("").0, "empty formula");
        assert_eq!(err("(x+)"), ("nothing after '+'".into(), 2, 3));
        assert_eq!(err("sin(x*)").0, "nothing after '*'");
        assert_eq!(err("min(x,)"), ("nothing after ','".into(), 5, 6));
        assert_eq!(err("min(x,y,z)").0, "min takes 2 arguments");
        assert_eq!(err("max(1,2,3)").0, "max takes 2 arguments");
        assert_eq!(err("min(1,5, x)").0, "min takes 2 arguments");
        assert_eq!(err("min(,y)").0, "nothing after '('");
        assert_eq!(err("atan2(y)").0, "atan2 takes 2 arguments");
        assert_eq!(err("x**2"), ("power is ^".into(), 1, 3));
        assert_eq!(err("1e400").0, "number too big");
        assert_eq!(err("1e-400").0, "number too small");
        assert!(parse("0e-400").is_ok());
        assert_eq!(err("1e5.5").0, "bad number '1e5.5'");
        assert!(parse("x.5").is_err());
        assert!(parse("(x).5").is_err());
        assert_eq!(err("sin²(x)").0, "write sin(x)^2");
        assert_eq!(err("x+²").0, "nothing before '²'");
        assert_eq!(err("x ÷÷ 2").0, "nothing before '÷'");
        assert_eq!(err("πr").0, "unknown 'πr' (pi?)");
        assert_eq!(err("sign(x)").0, "unknown 'sign'");
        assert_eq!(err("cot(x)").0, "unknown 'cot'");
        assert_eq!(err("sgn(x)").0, "unknown 'sgn'");
        assert_eq!(err("mod(x)").0, "mod takes 2 arguments");
        assert!(!err("lgamma(x)").0.contains("log10"));
    }

    #[test]
    fn two() {
        assert_eq!(split("x + 1", false).unwrap().len(), 1);
        let v = split("exp(x) - 1; expm1(x)", false).unwrap();
        assert!(v.len() == 2 && v[1] == parse("expm1(x)").unwrap());
        let f = |s: &str| split(s, false).err().map(|f| (f.msg, f.from, f.to)).unwrap();
        assert_eq!(f("x²; 2 @"), ("unexpected '@'".into(), 6, 7));
        assert_eq!(f("x;"), ("empty formula".into(), 2, 2));
        assert_eq!(f("x; y; 1"), ("only 2 formulas".into(), 4, 7));
    }

    #[test]
    fn new_formula() {
        assert!(fresh("sqrt(x) - 1", "exp(x) + y"));
        assert!(fresh("sq", "s"));
        assert!(!fresh("sqrt(x) - 1", "sqrt(x) - 2"));
        assert!(!fresh("exp(x) - 1", "exp(x) - 1; expm1(x)"));
        assert!(!fresh("", "exp(x)"));
    }

    #[test]
    fn blame() {
        let e = parse("sqrt(x*x + 1) - x").unwrap();
        let (d, _, _) = e.eval(3000.0, 0.0);
        assert_eq!(e.name(e.worst(&d).unwrap().0), "-");
        let e = parse("x + 1").unwrap();
        assert!(e.worst(&e.eval(2.0, 0.0).0).is_none());
    }

    #[test]
    fn names() {
        assert!(parse("Sin(PI)").is_ok());
        assert_eq!(at("E", 0.0, 0.0).0, std::f64::consts::E);
        assert!(parse("x²").unwrap().nodes == parse("x^2").unwrap().nodes);
        assert_eq!(at("x²3", 2.0, 0.0).0, 12.0);
        assert_eq!(at("2²3", 0.0, 0.0).0, 12.0);
        assert_eq!(at("2π × x ÷ 2", 1.0, 0.0).0, std::f64::consts::PI);
        assert_eq!(parse("1e300").unwrap().name(0), "1e300");
        assert_eq!(parse("1e-30").unwrap().name(0), "1e-30");
    }

    #[test]
    fn implicit() {
        assert_eq!(at("2x", 2.0, 0.0).0, 4.0);
        assert_eq!(at("2x^2", 2.0, 0.0).0, 8.0);
        assert_eq!(at("(x+1)(x-1)", 2.0, 0.0).0, 3.0);
        assert_eq!(at("2e3", 0.0, 0.0).0, 2000.0);
        assert_eq!(at("2e", 0.0, 0.0).0, 2.0 * std::f64::consts::E);
        assert_eq!(at("3sin(x)", 0.7, 0.0), at("3*sin(x)", 0.7, 0.0));
        assert_eq!(at("2 - x", 5.0, 0.0).0, -3.0);
        assert_eq!(at("xy", 2.0, 3.0).0, 6.0);
        assert_eq!(at("2xy", 2.0, 3.0).0, 12.0);
        assert_eq!(at("2pix", 1.0, 0.0).0, 2.0 * std::f64::consts::PI);
        assert_eq!(at("xsin(y)", 2.0, 0.5), at("x*sin(y)", 2.0, 0.5));
        assert_eq!(at("exp(x)", 1.0, 0.0).0, at("e^x", 1.0, 0.0).0);
        assert_eq!(at("exp(x)", 1.0, 0.0).1, at("e^x", 1.0, 0.0).1);
        assert_eq!(at("log10(x)", 100.0, 0.0).0, 2.0);
        assert_eq!(at("expm1(x)", 1.0, 0.0).0, std::f64::consts::E - 1.0);
    }

    #[test]
    fn steps() {
        assert_eq!(step(1.0, 1.0, false), 0);
        for (got, want) in [(1.0001f32, 1.0), (3.0, 2.0), (1e-3, 1.1e-3), (-1.0, 1.0)] {
            let s = step(got, want, false) as f32;
            assert!((s - bits(got, want, false) * 8.0).abs() < 2.0);
        }
    }

    #[test]
    fn reference() {
        assert!(unsure(at("(x+1)-x", 2f32.powi(60), 0.0).2, false));
        assert!(unsure(at("sqrt(x*x+1)-x", 1e9, 0.0).2, false));
        assert!(unsure(at("exp(x)-1", 1e-17, 0.0).2, false));
        assert!(unsure(at("1-cos(x)", 1e-9, 0.0).2, false));
        assert!(!unsure(at("x-x", 3.0, 0.0).2, false));
        assert!(!unsure(at("x*y - y*x", 3.1, 1.7).2, false));
        assert!(!unsure(at("(x+y)-(y+x)", 3.1, 1.7).2, false));
        assert!(!unsure(at("sin(x)-sin(y)", 0.7, 0.7).2, false));
        assert!(!unsure(at("y*y-x*x", 0.7, 0.7).2, false));
        assert!(!unsure(at("exp(x)-exp(y)", 0.7, 0.7).2, false));
        assert!(!unsure(at("sqrt(x*x+1)-x", 3000.0, 0.0).2, false));
        for s in ["x/2 - x*0.5", "sqrt(x*x)-abs(x)", "x^2-x*x", "x*x/x-x", "hypot(x,0)-abs(x)", "x/4-x*0.25"] {
            assert!(!unsure(at(s, 3.3, 0.0).2, false), "{s}");
        }
        assert!(unsure(at("acos(cos(x))", 1e-9, 0.0).2, false));
        assert!(unsure(at("acos(1-x*x)", 1e-9, 0.0).2, false));
        assert!(unsure(at("(x*1e-200)*1e-200*1e300*1e300", 1.0, 0.0).2, false));
        assert!(unsure(at("sin(x*1e30)", 1.0, 0.0).2, false));
        assert!(!unsure(at("x - 0.1", 0.1, 0.0).2, false));
    }

    #[test]
    fn exact_times() {
        let mut s = 1u64;
        let mut next = || {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let v = f64::from_bits(s >> 12 | 1023 << 52) * 2f64.powi((s >> 58) as i32 - 32);
            if s & 4096 == 0 { v as f32 as f64 } else { v }
        };
        for _ in 0..200000 {
            let (a, b) = (next(), next());
            assert_eq!(times(a, b, a * b), a.mul_add(b, -(a * b)) == 0.0);
            assert_eq!(times(a / b, b, a), (a / b).mul_add(b, -a) == 0.0);
        }
    }

    #[test]
    fn modulo() {
        assert_eq!(at("mod(x, 3)", 7.0, 0.0).0, 1.0);
        assert_eq!(at("mod(x, 3)", -7.0, 0.0).0, 2.0);
        assert_eq!(at("mod(x, -3)", 7.0, 0.0).0, -2.0);
        assert_eq!(at("mod(x, y)", 6.0, 3.0).0, 0.0);
        assert!(at("mod(x, 0)", 1.0, 0.0).0.is_nan());
        assert!(!unsure(at("mod(x, y)", 1e20, 0.3).2, false));
        assert!(unsure(at("mod(x*pi, 1)", 1e20, 0.0).2, false));
        assert!(unsure(at("mod(x*0.7/0.7, 3)", 3.0, 0.0).2, false));
        let (d, f, _) = at("mod(x*0.1, 1)", 1e5 + 1.0, 0.0);
        assert!(bits(f, d, false) > 8.0);
    }

    #[test]
    fn cancel() {
        let (d, f, _) = at("sqrt(x*x + 1) - x", 3000.0, 0.0);
        assert!(bits(f, d, false) > 10.0);
        let (d, f, _) = at("1 / (sqrt(x*x + 1) + x)", 3000.0, 0.0);
        assert!(bits(f, d, false) < 2.0);
        assert_eq!(bits(1.0, 1.0, false), 0.0);
        assert_eq!(bits(f32::NAN, f64::NAN, false), -1.0);
    }

    #[test]
    fn small_float() {
        for (v, r) in [(0.1, 0.0999755859375), (-0.1, -0.0999755859375), (1.0 / 3.0, 0.333251953125),
                       (65519.0, 65504.0), (65520.0, f32::INFINITY), (2049.0, 2048.0), (2051.0, 2052.0),
                       (1e-7, 1.1920929e-7), (2e-8, 0.0)] {
            assert_eq!(round16(v), r);
        }
        let n = |v: f64| order(round16(v), true);
        assert_eq!((n(6e-8), n(6.103515625e-5), n(1.0), n(65504.0), n(1e9)), (1, 1024, 15360, 31743, 31744));
        assert_eq!(n(-1.0), -15360);
        let e = split("x*x - 1", true).unwrap().remove(0);
        let (d, f, _) = e.eval(1.1, 0.0);
        assert_eq!(d[0], 1.099609375);
        assert!(bits(f[4], d[4], true) > 0.5 && bits(f[4], d[4], true) < 4.0);
        let (d, f, _) = e.eval(300.0, 0.0);
        assert!(f[4].is_infinite() && bits(f[4], d[4], true) == 32.0);
    }

    #[test]
    fn range() {
        for (s, x) in [("exp(x)", 100.0), ("x*x", 1e-25), ("exp(-x)", 100.0)] {
            let (d, f, _) = at(s, x, 0.0);
            assert!(bits(f, d, false) > 4.0, "{s}");
            assert!(step(f, d, false) > 32, "{s}");
        }
        let e = parse("sqrt(x*x+y*y)").unwrap();
        let (d, _, _) = e.eval(1e20, 1e20);
        let worst = (0..e.nodes.len()).max_by(|&a, &b| e.local(a, &d).total_cmp(&e.local(b, &d))).unwrap();
        assert!(e.name(worst) == "*");
        let e = parse("x*x/x").unwrap();
        let (d, _, _) = e.eval(1e20, 0.0);
        assert!(e.local(2, &d) > 20.0 && e.local(3, &d) < 1.0);
    }

    #[test]
    fn edges() {
        let (d, f, _) = at("min(sqrt(x), 1)", -1.0, 0.0);
        assert!(d.is_nan() && f.is_nan());
        assert!(at("max(1, sqrt(x))", -1.0, 0.0).0.is_nan());
        assert!(unsure(at("floor(x*0.7/0.7)", 3.0, 0.0).2, false));
        assert!(unsure(at("floor(sqrt(x)^2)", 3.0, 0.0).2, false));
        assert!(!unsure(at("floor(x*0.7)", 3.0, 0.0).2, false));
        assert!(unsure(at("ceil(x*0.7/0.7)", 3.0, 0.0).2, false));
        assert!(!unsure(at("round(x*0.7/0.7)", 3.0, 0.0).2, false));
        assert!(unsure(at("round(x*0.7/0.7 + 0.5)", 3.0, 0.0).2, false));
        assert_eq!(at("ceil(x) + round(y)", 1.2, 2.5).0, 5.0);
        assert_eq!(at("round(x)", -2.5, 0.0).0, -3.0);
    }
}
