//! The expression language: what GNOME Calculator accepts, with one
//! precedence-climbing parser that evaluates as it goes.
//!
//! From loose to tight: + −, then × ÷ mod and implicit products (2π,
//! 3(4+5)), shifts and and/or/xor, unary minus, powers (right to left,
//! -2^2 = -4), then ! % and superscripts. `a + b%` is a plus b percent of a.

use crate::number::Num;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Angle {
    Radians,
    #[default]
    Degrees,
    Gradians,
}

#[derive(Clone, Debug)]
pub struct Context {
    pub angle: Angle,
    /// base of numbers without a prefix (programming mode)
    pub base: u32,
    /// word size for not, and/or/xor, shifts
    pub bits: u32,
    pub vars: HashMap<String, Num>,
    pub ans: Option<Num>,
}

impl Default for Context {
    fn default() -> Self {
        Context { angle: Angle::default(), base: 10, bits: 64, vars: HashMap::new(), ans: None }
    }
}

/// What the display says when there is no result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// ends too early: `2 +` while typing
    Incomplete,
    Malformed,
    Unknown(String),
    DivideByZero,
    Domain(&'static str),
    Overflow,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Error::Incomplete | Error::Malformed => f.write_str("Malformed expression"),
            Error::Unknown(n) => write!(f, "Unknown variable or function “{n}”"),
            Error::DivideByZero => f.write_str("Division by zero is undefined"),
            Error::Domain(m) => f.write_str(m),
            Error::Overflow => f.write_str("The result is too large"),
        }
    }
}

type Res<T> = Result<T, Error>;

#[derive(Clone, Debug)]
enum Tok {
    Num(Num),
    Name(String),
    /// a superscript integer: 2³, sin⁻¹
    Sup(i64),
    Op(char),
}

const WORDS: &[(&str, char)] = &[("mod", 'm'), ("and", '&'), ("or", '|'), ("xor", '⊻'), ("not", '~')];

const FUNCTIONS: &[&str] = &[
    "sqrt", "cbrt", "sin", "cos", "tan", "asin", "acos", "atan", "sinh", "cosh", "tanh", "asinh", "acosh", "atanh", "ln", "log", "log2",
    "exp", "abs", "int", "frac", "round", "floor", "ceil", "fact", "sgn",
];

fn tokenize(text: &str, ctx: &Context) -> Res<Vec<Tok>> {
    let c: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        let starts_number = ch.is_digit(ctx.base) && (ch.is_ascii_digit() || !word_at(&c, i, ctx)) || matches!(ch, '.' | ',') && c.get(i + 1).is_some_and(|d| d.is_digit(ctx.base));
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || starts_number {
            // 0x1f, 0b101, 0o17
            let prefix = match (ch, c.get(i + 1)) {
                ('0', Some('x' | 'X')) => Some(16),
                ('0', Some('o' | 'O')) => Some(8),
                ('0', Some('b' | 'B')) if ctx.base != 16 => Some(2),
                _ => None,
            };
            if prefix.is_some() {
                i += 2;
            }
            let base = prefix.unwrap_or(ctx.base);
            let mut s = String::new();
            while let Some(&d) = c.get(i) {
                if d.is_digit(base) {
                    s.push(d);
                } else if matches!(d, '.' | ',') && !s.contains('.') {
                    s.push('.');
                } else {
                    break;
                }
                i += 1;
            }
            // 1.5e-3, but not the constant in 2e, nor hexadecimal
            if base == 10 && matches!(c.get(i), Some('E' | 'e')) {
                let sign = matches!(c.get(i + 1), Some('-' | '+' | '−')) as usize;
                if c.get(i + 1 + sign).is_some_and(char::is_ascii_digit) {
                    s.push('e');
                    if sign == 1 && c[i + 1] != '+' {
                        s.push('-');
                    }
                    i += 1 + sign;
                    let from = s.len();
                    while let Some(d) = c.get(i).filter(|d| d.is_ascii_digit()) {
                        s.push(*d);
                        i += 1;
                    }
                    if s.len() - from > 6 {
                        return Err(Error::Overflow);
                    }
                }
            }
            if s == "." || s.is_empty() {
                return Err(Error::Incomplete);
            }
            out.push(Tok::Num(Num::parse(&s, base).ok_or(Error::Malformed)?));
        } else if ch.is_alphabetic() || ch == '_' {
            if matches!(ch, 'π' | 'τ' | 'φ') {
                out.push(Tok::Name(ch.to_string()));
                i += 1;
                continue;
            }
            let from = i;
            while c.get(i).is_some_and(|x| (x.is_alphanumeric() || *x == '_') && sup(*x).is_none() && !matches!(x, 'π' | 'τ' | 'φ')) {
                i += 1;
            }
            let word: String = c[from..i].iter().collect();
            match WORDS.iter().find(|(w, _)| *w == word.to_lowercase()) {
                Some((_, op)) => out.push(Tok::Op(*op)),
                None => out.push(Tok::Name(word)),
            }
        } else if sup(ch).is_some() || ch == '⁻' {
            let neg = ch == '⁻';
            i += neg as usize;
            let mut n: i64 = 0;
            let from = i;
            while let Some(d) = c.get(i).and_then(|x| sup(*x)) {
                n = n.checked_mul(10).and_then(|n| n.checked_add(d)).ok_or(Error::Overflow)?;
                i += 1;
            }
            if i == from {
                return Err(Error::Incomplete);
            }
            out.push(Tok::Sup(if neg { -n } else { n }));
        } else {
            let (op, len) = match ch {
                '*' if c.get(i + 1) == Some(&'*') => ('^', 2),
                '<' if c.get(i + 1) == Some(&'<') => ('≪', 2),
                '>' if c.get(i + 1) == Some(&'>') => ('≫', 2),
                '*' | '×' | '·' | '∙' => ('×', 1),
                '/' | '÷' | '∕' => ('÷', 1),
                '-' | '−' | '–' => ('-', 1),
                '∧' => ('&', 1),
                '∨' => ('|', 1),
                '¬' => ('~', 1),
                '+' | '^' | '!' | '%' | '(' | ')' | '|' | '&' | '~' | '√' | '∛' | '≪' | '≫' | '⊻' | '=' => (ch, 1),
                _ => return Err(Error::Malformed),
            };
            out.push(Tok::Op(op));
            i += len;
        }
    }
    Ok(out)
}

/// In base 16 letters are digits: `and` must still be the operator.
fn word_at(c: &[char], i: usize, ctx: &Context) -> bool {
    let word: String = c[i..].iter().take_while(|x| x.is_alphanumeric()).collect::<String>().to_lowercase();
    WORDS.iter().any(|(w, _)| *w == word) || FUNCTIONS.contains(&word.as_str()) || ctx.vars.contains_key(&word) && ctx.base == 10
}

fn sup(c: char) -> Option<i64> {
    "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|x| x == c).map(|p| p as i64)
}

/// A value and whether it was written as a percentage.
struct Val(Num, bool);

struct Parser<'a> {
    toks: Vec<Tok>,
    pos: usize,
    ctx: &'a Context,
    /// inside |...|: the next bar closes it
    bars: u32,
    depth: u32,
}

/// Evaluate `text`; `x = 5` also stores the variable.
pub fn evaluate(text: &str, ctx: &mut Context) -> Res<Num> {
    let toks = tokenize(text, ctx)?;
    if let [Tok::Name(name), Tok::Op('='), rest @ ..] = toks.as_slice() {
        if FUNCTIONS.contains(&name.as_str()) || constant(name).is_some() || name == "ans" {
            return Err(Error::Domain("This name is already taken"));
        }
        let v = run(rest.to_vec(), ctx)?;
        ctx.vars.insert(name.clone(), v.clone());
        return Ok(v);
    }
    run(toks, ctx)
}

fn run(toks: Vec<Tok>, ctx: &Context) -> Res<Num> {
    let mut p = Parser { toks, pos: 0, ctx, bars: 0, depth: 0 };
    let Val(v, percent) = p.sum()?;
    if p.pos < p.toks.len() {
        return Err(Error::Malformed);
    }
    let v = if percent { v.div(&Num::int(100)) } else { v };
    check(v)
}

fn check(v: Num) -> Res<Num> {
    if v.ok() { Ok(v) } else { Err(Error::Overflow) }
}

fn constant(name: &str) -> Option<Num> {
    Some(match name {
        "π" | "pi" => Num::pi(),
        "τ" | "tau" => Num::pi().mul(&Num::int(2)),
        "e" => Num::e(),
        "φ" | "phi" => Num::int(5).sqrt().add(&Num::int(1)).div(&Num::int(2)),
        _ => return None,
    })
}

impl Parser<'_> {
    fn op(&self) -> Option<char> {
        match self.toks.get(self.pos) {
            Some(Tok::Op(c)) => Some(*c),
            _ => None,
        }
    }

    fn eat(&mut self, c: char) -> bool {
        let hit = self.op() == Some(c);
        self.pos += hit as usize;
        hit
    }

    fn sum(&mut self) -> Res<Val> {
        self.depth += 1;
        if self.depth > 200 {
            return Err(Error::Malformed);
        }
        let mut acc = self.product()?;
        while let Some(op @ ('+' | '-')) = self.op() {
            self.pos += 1;
            let Val(mut r, percent) = self.product()?;
            let l = plain(acc);
            if percent {
                r = l.mul(&r).div(&Num::int(100));
            }
            acc = Val(if op == '+' { l.add(&r) } else { l.sub(&r) }, false);
        }
        self.depth -= 1;
        Ok(acc)
    }

    fn product(&mut self) -> Res<Val> {
        let mut acc = self.bitwise()?;
        loop {
            let op = match self.op() {
                Some(c @ ('×' | '÷' | 'm')) => {
                    self.pos += 1;
                    c
                }
                _ if self.starts_value() => '×',
                _ => return Ok(acc),
            };
            let r = plain(self.bitwise()?);
            let l = plain(acc);
            if matches!(op, '÷' | 'm') && r.is_zero() {
                return Err(Error::DivideByZero);
            }
            acc = Val(
                match op {
                    '×' => l.mul(&r),
                    '÷' => l.div(&r),
                    _ => l.modulo(&r),
                },
                false,
            );
        }
    }

    /// An implicit product starts here: 2π, 2(3), 2√4 (but 2 3 is a typo).
    fn starts_value(&self) -> bool {
        match self.toks.get(self.pos) {
            Some(Tok::Num(_)) => !matches!(self.toks[self.pos - 1], Tok::Num(_)),
            Some(Tok::Name(_)) => true,
            Some(Tok::Op('(' | '√' | '∛')) => true,
            _ => false,
        }
    }

    fn bitwise(&mut self) -> Res<Val> {
        let mut acc = self.unary()?;
        loop {
            let op = match self.op() {
                Some('|') if self.bars > 0 => return Ok(acc),
                Some(c @ ('&' | '|' | '⊻' | '≪' | '≫')) => c,
                _ => return Ok(acc),
            };
            self.pos += 1;
            let l = self.word(&plain(acc))?;
            let r = plain(self.unary()?);
            let v = if matches!(op, '≪' | '≫') {
                let n = r.to_i64().filter(|n| (0..=64).contains(n)).ok_or(Error::Domain("Shifts go from 0 to 64 bits"))? as u32;
                match op {
                    '≪' => l.checked_shl(n).unwrap_or(0),
                    _ => l.checked_shr(n).unwrap_or(0),
                }
            } else {
                let r = self.word(&r)?;
                match op {
                    '&' => l & r,
                    '|' => l | r,
                    _ => l ^ r,
                }
            };
            acc = Val(Num::u64(v & mask(self.ctx.bits)), false);
        }
    }

    /// The two's complement bits of an integer in the word size.
    fn word(&self, n: &Num) -> Res<u64> {
        to_word(n, self.ctx.bits).ok_or(Error::Domain("Bitwise operators need integers that fit the word size"))
    }

    fn unary(&mut self) -> Res<Val> {
        if self.eat('-') {
            let Val(v, p) = self.unary_deeper()?;
            return Ok(Val(v.neg(), p));
        }
        if self.eat('+') {
            return self.unary_deeper();
        }
        if self.eat('~') {
            let v = plain(self.unary_deeper()?);
            return Ok(Val(Num::u64(!self.word(&v)? & mask(self.ctx.bits)), false));
        }
        self.power()
    }

    fn unary_deeper(&mut self) -> Res<Val> {
        self.depth += 1;
        if self.depth > 200 {
            return Err(Error::Malformed);
        }
        let v = self.unary();
        self.depth -= 1;
        v
    }

    fn power(&mut self) -> Res<Val> {
        let base = self.postfix()?;
        if !self.eat('^') {
            return Ok(base);
        }
        let exp = plain(self.unary_deeper()?);
        Ok(Val(power(&plain(base), &exp)?, false))
    }

    fn postfix(&mut self) -> Res<Val> {
        let mut v = Val(self.atom()?, false);
        loop {
            match self.toks.get(self.pos) {
                Some(Tok::Op('!')) => {
                    self.pos += 1;
                    v = Val(factorial(&plain(v))?, false);
                }
                Some(Tok::Op('%')) => {
                    self.pos += 1;
                    v = Val(plain(v), true);
                }
                Some(Tok::Sup(n)) => {
                    let n = Num::int(*n);
                    self.pos += 1;
                    v = Val(power(&plain(v), &n)?, false);
                }
                _ => return Ok(v),
            }
        }
    }

    fn atom(&mut self) -> Res<Num> {
        let tok = self.toks.get(self.pos).cloned().ok_or(Error::Incomplete)?;
        self.pos += 1;
        match tok {
            Tok::Num(n) => Ok(n),
            Tok::Sup(_) => Err(Error::Malformed),
            Tok::Name(name) => self.name(&name),
            Tok::Op('(') => {
                let bars = std::mem::take(&mut self.bars);
                let v = plain(self.sum()?);
                self.bars = bars;
                // a missing ) at the end is fine, as while typing
                if !self.eat(')') && self.pos < self.toks.len() {
                    return Err(Error::Malformed);
                }
                Ok(v)
            }
            Tok::Op('|') => {
                self.bars += 1;
                let v = plain(self.sum()?);
                self.bars -= 1;
                if !self.eat('|') {
                    return Err(Error::Incomplete);
                }
                Ok(v.abs())
            }
            Tok::Op('√') => {
                let v = self.argument()?;
                function("sqrt", &v, self.ctx.angle)
            }
            Tok::Op('∛') => {
                let v = self.argument()?;
                function("cbrt", &v, self.ctx.angle)
            }
            Tok::Op(_) => Err(Error::Malformed),
        }
    }

    /// What a function applies to: (…) exactly, otherwise the next power
    /// (sin 2π is sin(2)·π, sin x² is sin(x²)).
    fn argument(&mut self) -> Res<Num> {
        self.depth += 1;
        if self.depth > 200 {
            return Err(Error::Malformed);
        }
        let v = match self.op() {
            Some('(') => self.atom(),
            Some('-') => self.unary().map(plain),
            _ => self.power().map(plain),
        };
        self.depth -= 1;
        v
    }

    fn name(&mut self, name: &str) -> Res<Num> {
        if FUNCTIONS.contains(&name) {
            // sin⁻¹ x, sin² x
            let mut f = name.to_string();
            let mut exp = None;
            if let Some(Tok::Sup(n)) = self.toks.get(self.pos) {
                let inverse = format!("a{name}");
                if *n == -1 && FUNCTIONS.contains(&inverse.as_str()) {
                    f = inverse;
                } else {
                    exp = Some(Num::int(*n));
                }
                self.pos += 1;
            }
            let x = self.argument()?;
            let v = function(&f, &x, self.ctx.angle)?;
            return match exp {
                Some(e) => power(&v, &e),
                None => Ok(v),
            };
        }
        if name == "ans" || name == "_" {
            return self.ctx.ans.clone().ok_or(Error::Domain("There is no previous result yet"));
        }
        self.ctx.vars.get(name).cloned().or_else(|| constant(name)).ok_or_else(|| Error::Unknown(name.to_string()))
    }
}

/// Outside a sum 20% is 0.2.
fn plain(v: Val) -> Num {
    if v.1 { v.0.div(&Num::int(100)) } else { v.0 }
}

const TOO_SMALL: Error = Error::Domain("The result is too small");

fn power(b: &Num, e: &Num) -> Res<Num> {
    if b.is_zero() && e.is_negative() {
        return Err(Error::DivideByZero);
    }
    // 10^(10^9) would take forever; 1.0000001^(10^9) is only 2.7×10⁴³
    if !b.is_zero() {
        let bits = e.to_f64() * b.abs().log2().to_f64();
        if bits.abs() > 1e7 {
            return Err(if bits > 0.0 { Error::Overflow } else { TOO_SMALL });
        }
    }
    if b.is_negative() && !e.is_integer() {
        return Err(Error::Domain("The result is not a real number"));
    }
    check(b.pow(e))
}

fn factorial(n: &Num) -> Res<Num> {
    let k = n.to_i64().filter(|k| *k >= 0).ok_or(Error::Domain("Factorials need a whole number of 0 or more"))?;
    if k > 20_000 {
        return Err(Error::Overflow);
    }
    Ok((2..=k).fold(Num::int(1), |a, i| a.mul(&Num::int(i))))
}

fn function(name: &str, x: &Num, angle: Angle) -> Res<Num> {
    let half_turn = Num::int(match angle {
        Angle::Degrees => 180,
        Angle::Gradians => 200,
        Angle::Radians => 0,
    });
    let to_rad = |x: &Num| if angle == Angle::Radians { x.clone() } else { x.mul(&Num::pi()).div(&half_turn) };
    let from_rad = |x: Num| if angle == Angle::Radians { x } else { x.mul(&half_turn).div(&Num::pi()) };
    let one = Num::int(1);
    let real = Error::Domain("The result is not a real number");
    let v = match name {
        "sqrt" if x.is_negative() => return Err(real),
        "sqrt" => x.sqrt(),
        "cbrt" => x.cbrt(),
        "sin" => to_rad(x).sin(),
        "cos" => to_rad(x).cos(),
        "tan" => {
            let r = to_rad(x);
            let c = r.cos();
            if c.is_zero() {
                return Err(Error::Domain("Tangent is undefined here"));
            }
            r.sin().div(&c)
        }
        "asin" | "acos" if one.lt(&x.abs()) => return Err(real),
        "asin" => from_rad(x.asin()),
        "acos" => from_rad(x.acos()),
        "atan" => from_rad(x.atan()),
        "sinh" => x.sinh(),
        "cosh" => x.cosh(),
        "tanh" => x.tanh(),
        "asinh" => x.asinh(),
        "acosh" if x.lt(&one) => return Err(real),
        "acosh" => x.acosh(),
        "atanh" if !x.abs().lt(&one) => return Err(real),
        "atanh" => x.atanh(),
        "ln" | "log" | "log2" if x.is_zero() || x.is_negative() => return Err(Error::Domain("Logarithms need a number above zero")),
        "ln" => x.ln(),
        "log" => x.log10(),
        "log2" => x.log2(),
        "exp" if x.abs().to_f64() > 1e6 => return Err(if x.is_negative() { TOO_SMALL } else { Error::Overflow }),
        "exp" => x.exp(),
        "abs" => x.abs(),
        "int" => x.trunc(),
        "frac" => x.sub(&x.trunc()),
        "round" => x.round(),
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        "fact" => return factorial(x),
        "sgn" => Num::int(if x.is_zero() { 0 } else if x.is_negative() { -1 } else { 1 }),
        _ => return Err(Error::Unknown(name.into())),
    };
    check(v)
}

pub fn mask(bits: u32) -> u64 {
    if bits >= 64 { u64::MAX } else { (1 << bits) - 1 }
}

/// An integer as two's complement in `bits`; None when it does not fit.
pub fn to_word(n: &Num, bits: u32) -> Option<u64> {
    let v = n.to_i128()?;
    let max = mask(bits) as i128;
    (-(max / 2 + 1)..=max).contains(&v).then(|| v as u64 & mask(bits))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::number::Format;

    fn with(text: &str, ctx: &mut Context) -> String {
        match evaluate(text, ctx) {
            Ok(v) => v.show(Format::Automatic),
            Err(e) => format!("{e}"),
        }
    }

    fn calc(text: &str) -> String {
        with(text, &mut Context::default())
    }

    #[test]
    fn arithmetic() {
        for (e, r) in [
            ("1+2*3", "7"),
            ("(1+2)×3", "9"),
            ("10÷4", "2.5"),
            ("2−5", "−3"),
            ("--2", "2"),
            ("-2^2", "−4"),
            ("2^-1", "0.5"),
            ("2^3^2", "512"),
            ("2**10", "1024"),
            ("7 mod 3", "1"),
            ("-7 mod 3", "2"),
            ("1,5+1.5", "3"),
            (".5*4", "2"),
            ("1.5e3", "1500"),
            ("2E-2", "0.02"),
            ("5!", "120"),
            ("3!!", "720"),
            ("30!", "2.65252859812×10³²"),
            ("|−3|+|2−5|", "6"),
            ("2²+3³", "31"),
            ("10⁻²", "0.01"),
            ("(2+3", "5"),
            ("0.1+0.2−0.3", "0"),
        ] {
            assert_eq!(calc(e), r, "{e}");
        }
    }

    #[test]
    fn implicit_products() {
        assert_eq!(calc("2(3+4)"), "14");
        assert_eq!(calc("(1+1)(2+2)"), "8");
        assert_eq!(calc("2√9"), "6");
        assert_eq!(calc("2π÷π"), "2");
        assert_eq!(calc("6÷2(1+2)"), "9");
        assert_eq!(calc("2e"), "5.43656365691809");
    }

    #[test]
    fn percentages() {
        assert_eq!(calc("200+10%"), "220");
        assert_eq!(calc("200−25%"), "150");
        assert_eq!(calc("200×10%"), "20");
        assert_eq!(calc("10%"), "0.1");
        assert_eq!(calc("(50+50)+(10%)"), "100.1");
    }

    #[test]
    fn functions_and_angles() {
        assert_eq!(calc("sin 30"), "0.5");
        assert_eq!(calc("sin(180)"), "0");
        assert_eq!(calc("cos 60 + 1"), "1.5");
        assert_eq!(calc("tan 45"), "1");
        assert_eq!(calc("sin⁻¹ 1"), "90");
        assert_eq!(calc("sin² 30"), "0.25");
        assert_eq!(calc("tan 90"), "Tangent is undefined here");
        assert_eq!(calc("log 1000"), "3");
        assert_eq!(calc("log2 8"), "3");
        assert_eq!(calc("ln e"), "1");
        assert_eq!(calc("∛27"), "3");
        assert_eq!(calc("sqrt(2)^2"), "2");
        assert_eq!(calc("round 2.5 + floor(-1.5)"), "1");
        let mut rad = Context { angle: Angle::Radians, ..Default::default() };
        assert_eq!(with("sin π", &mut rad), "0");
        assert_eq!(with("cos(2π)", &mut rad), "1");
        assert_eq!(with("atan 1 × 4 ÷ π", &mut rad), "1");
        let mut grad = Context { angle: Angle::Gradians, ..Default::default() };
        assert_eq!(with("sin 100", &mut grad), "1");
    }

    #[test]
    fn variables() {
        let mut c = Context::default();
        assert_eq!(with("x = 4", &mut c), "4");
        assert_eq!(with("2x + x^2", &mut c), "24");
        assert_eq!(with("y = x/2", &mut c), "2");
        assert_eq!(with("pi = 3", &mut c), "This name is already taken");
        assert_eq!(with("ans", &mut c), "There is no previous result yet");
        c.ans = Some(Num::int(9));
        assert_eq!(with("√ans", &mut c), "3");
        assert_eq!(with("zz", &mut c), "Unknown variable or function “zz”");
    }

    #[test]
    fn programming() {
        let mut c = Context { base: 16, bits: 32, ..Default::default() };
        assert_eq!(with("ff and 0f", &mut c), "15");
        assert_eq!(with("a + b", &mut c), "21");
        assert_eq!(with("not 0", &mut c), "4294967295");
        assert_eq!(with("1 << 1f", &mut c), "2147483648");
        assert_eq!(with("f0 >> 4", &mut c), "15");
        let mut c = Context { bits: 8, ..Default::default() };
        assert_eq!(with("0b101 xor 0x3", &mut c), "6");
        assert_eq!(with("5 or 8", &mut c), "13");
        assert_eq!(with("-1 and 255", &mut c), "255");
        assert_eq!(with("256 and 1", &mut c), "Bitwise operators need integers that fit the word size");
        assert_eq!(with("2.5 and 1", &mut c), "Bitwise operators need integers that fit the word size");
        assert_eq!(to_word(&Num::int(-128), 8), Some(128));
        assert_eq!(to_word(&Num::int(-129), 8), None);
    }

    #[test]
    fn powers_near_one() {
        // the size of the result counts, not that of the exponent
        assert_eq!(calc("(1+1÷10^8)^(10^8)"), "2.71828181486764");
        assert_eq!(calc("1.0000001^(10^8)"), "22026.4547815773");
        assert_eq!(calc("10^(10^9)"), "The result is too large");
        assert_eq!(calc("0.5^(10^9)"), "The result is too small");
        assert_eq!(calc("0.1^(-(10^9))"), "The result is too large");
        assert_eq!(calc("exp(-(10^7))"), "The result is too small");
    }

    #[test]
    fn errors_do_not_panic() {
        assert_eq!(calc("1÷0"), "Division by zero is undefined");
        assert_eq!(calc("0^-1"), "Division by zero is undefined");
        assert_eq!(calc("√(-4)"), "The result is not a real number");
        assert_eq!(calc("(-8)^0.5"), "The result is not a real number");
        assert_eq!(calc("ln 0"), "Logarithms need a number above zero");
        assert_eq!(calc("9^9^9^9"), "The result is too large");
        assert_eq!(calc("1e9999999999"), "The result is too large");
        assert_eq!(calc("2.5!"), "Factorials need a whole number of 0 or more");
        for e in ["", "2 3", "+", "2+", ")", "()", "2 3 )", "|2", "=", "x=", "⁻", "²", "1..2", "#", "0x", "∛", "sin", "sin²", "%", "!"] {
            assert!(evaluate(e, &mut Context::default()).is_err(), "{e:?}");
        }
        assert!(evaluate(&"(".repeat(5000), &mut Context::default()).is_err());
        assert!(evaluate(&"-".repeat(5000), &mut Context::default()).is_err());
        assert!(evaluate(&"√".repeat(5000), &mut Context::default()).is_err());
    }
}
