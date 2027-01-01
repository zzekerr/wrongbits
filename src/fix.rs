use crate::expr::{parse, Expr, Op};

type Part = (String, u8);

fn wrap(p: &Part, min: u8) -> String {
    if p.1 < min { format!("({})", p.0) } else { p.0.clone() }
}

fn two(a: &Part, op: char, b: &Part) -> Part {
    let n = if matches!(op, '+' | '-') { 1 } else { 2 };
    (format!("{} {op} {}", wrap(a, n), wrap(b, n + 1)), n)
}

fn func(name: &str, a: &Part) -> Part {
    (format!("{name}({})", a.0), 5)
}

fn neg(a: &Part) -> Part {
    (format!("-{}", wrap(a, 3)), 3)
}

fn num(k: f64) -> Part {
    let s = if k == std::f64::consts::PI {
        "pi".into()
    } else if k == std::f64::consts::E {
        "e".into()
    } else if k != 0.0 && !(1e-4..1e7).contains(&k) {
        format!("{k:e}")
    } else {
        format!("{k}")
    };
    (s, 5)
}

struct Fixer<'a> {
    e: &'a Expr,
    done: Vec<Part>,
}

impl Fixer<'_> {
    fn args(&self, i: usize, op: Op) -> Option<(usize, usize)> {
        let n = self.e.nodes[i];
        (n.op == op).then_some((n.a, n.b))
    }

    fn one(&self, i: usize) -> bool {
        self.e.nodes[i].op == Op::Num && self.e.nodes[i].k == 1.0
    }

    fn root(&self, i: usize) -> Option<Part> {
        if self.one(i) {
            return Some(num(1.0));
        }
        let n = self.e.nodes[i];
        let k = self.e.nodes[n.b];
        let same = n.op == Op::Mul && self.done[n.a] == self.done[n.b];
        (same || n.op == Op::Pow && k.op == Op::Num && k.k == 2.0).then(|| self.show(n.a))
    }

    // p - q
    fn rest(&self, p: usize, same: impl Fn(usize) -> bool) -> Option<Part> {
        if let Some((a, b)) = self.args(p, Op::Add) {
            return if same(a) { Some(self.show(b)) } else { same(b).then(|| self.show(a)) };
        }
        let (a, b) = self.args(p, Op::Sub)?;
        same(a).then(|| neg(&self.show(b)))
    }

    fn sub(&self, a: usize, b: usize) -> Option<Part> {
        let n = self.e.nodes[a];
        if self.one(b) && n.op == Op::Exp {
            return Some(func("expm1", &self.show(n.a)));
        }
        if self.one(b) && n.op == Op::Pow && self.show(n.a).0 == "e" {
            return Some(func("expm1", &self.show(n.b)));
        }
        if let (true, Some((u, _))) = (self.one(a), self.args(b, Op::Cos)) {
            let half = two(&self.show(u), '/', &num(2.0));
            return Some((format!("2 * sin({})^2", half.0), 2));
        }
        if let (Some(p), Some(q)) = (self.root(a), self.root(b)) {
            return Some(two(&two(&p, '+', &q), '*', &two(&p, '-', &q)));
        }
        let (p, _) = self.args(a, Op::Sqrt)?;
        let r = self.show(b);
        let top = match self.args(b, Op::Sqrt) {
            Some((q, _)) => {
                let s = self.show(q);
                self.rest(p, |i| self.show(i) == s).unwrap_or_else(|| two(&self.show(p), '-', &s))
            }
            None => self.rest(p, |i| self.root(i).is_some_and(|s| s == r))?,
        };
        Some(two(&top, '/', &two(&self.show(a), '+', &r)))
    }

    fn log(&self, a: usize) -> Option<Part> {
        if let Some((_, b)) = self.args(a, Op::Sub).filter(|n| self.one(n.0)) {
            return Some(func("log1p", &neg(&self.show(b))));
        }
        self.args(a, Op::Add)?;
        self.rest(a, |i| self.one(i)).map(|r| func("log1p", &r))
    }

    fn hypot(&self, a: usize) -> Option<Part> {
        let (p, q) = self.args(a, Op::Add)?;
        let (p, q) = (self.root(p)?, self.root(q)?);
        Some((format!("hypot({}, {})", p.0, q.0), 5))
    }

    fn show(&self, i: usize) -> Part {
        self.done[i].clone()
    }

    fn next(&self, i: usize) -> Part {
        let n = self.e.nodes[i];
        let new = match n.op {
            Op::Sub => self.sub(n.a, n.b),
            Op::Ln => self.log(n.a),
            Op::Sqrt => self.hypot(n.a),
            _ => None,
        };
        if let Some(p) = new.filter(|p| p.0.len() < 400) {
            return p;
        }
        let name = self.e.name(i);
        match n.op {
            Op::Num => num(n.k),
            Op::X | Op::Y => (name, 5),
            Op::Neg => neg(&self.done[n.a]),
            Op::Add | Op::Sub | Op::Mul | Op::Div => {
                two(&self.done[n.a], name.as_bytes()[0] as char, &self.done[n.b])
            }
            Op::Pow => (format!("{}^{}", wrap(&self.done[n.a], 5), wrap(&self.done[n.b], 3)), 4),
            _ if self.e.arity(i) == 2 => (format!("{name}({}, {})", self.done[n.a].0, self.done[n.b].0), 5),
            _ => func(&name, &self.done[n.a]),
        }
    }
}

pub fn fix(exprs: &[Expr]) -> Option<(String, Expr)> {
    let [e] = exprs else { return None };
    let mut f = Fixer { e, done: Vec::new() };
    for i in 0..e.nodes.len() {
        f.done.push(f.next(i));
    }
    let s = f.done.pop()?.0;
    let new = Expr { half: e.half, ..parse(&s).ok()? };
    (new != *e).then_some((s, new))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(s: &str) -> String {
        fix(&[parse(s).unwrap()]).map_or("-".into(), |f| f.0)
    }

    #[test]
    fn rules() {
        for (a, b) in [
            ("exp(x) - 1", "expm1(x)"),
            ("(e^(x*y) - 1) / x", "expm1(x * y) / x"),
            ("log(1 + x*y)", "log1p(x * y)"),
            ("log(x + 1) - log(1 - x)", "log1p(x) - log1p(-x)"),
            ("sqrt(x*x + y^2)", "hypot(x, y)"),
            ("(1 - cos(x)) / (x*x)", "2 * sin(x / 2)^2 / (x * x)"),
            ("x*x - y*y", "(x + y) * (x - y)"),
            ("1 - x*x", "(1 + x) * (1 - x)"),
            ("sqrt(x + 1) - sqrt(x)", "1 / (sqrt(x + 1) + sqrt(x))"),
            ("sqrt(x*x + y) - x", "y / (sqrt(x * x + y) + x)"),
            ("sqrt(1 - x) - 1", "-x / (sqrt(1 - x) + 1)"),
        ] {
            assert_eq!(to(a), b);
        }
        for s in ["x + 1", "-x^2 - (y - 1) - 2^-x", "(-x)^2 / (y / 3) * 1e-30", "max(x, pi) * 2xy", "(x^y)^2",
                  "x - -1e9"] {
            assert_eq!(to(s), "-", "{s}");
        }
        to(&("x".to_string() + &" - y*y".repeat(39)));
        to(&("sqrt(".repeat(20) + "x" + &" + y*y) - y".repeat(20)));
    }

    #[test]
    fn same_value() {
        for s in ["exp(x) - 1", "log(1 + x*y)", "sqrt(x*x + y*y)", "1 - cos(x + y)", "x*x - y*y", "sqrt(x*x + 1) - x",
                  "sqrt(x + y) - sqrt(x)", "log(1 - x)", "sqrt(y^2 - x) - y", "3 - (1 - cos(x)) * (exp(y) - 1)"] {
            let e = parse(s).unwrap();
            let new = fix(std::slice::from_ref(&e)).unwrap().1;
            let last = |e: &Expr| *e.eval(0.31, 0.72).0[..e.nodes.len()].last().unwrap();
            assert!((last(&e) - last(&new)).abs() < 1e-14, "{s}");
        }
    }
}
