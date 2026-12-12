//! Numbers: 256-bit binary floating point (about 77 decimal digits), far
//! more than is shown, so decimal input like 0.1 + 0.2 comes out right.

use astro_float::{BigFloat, Consts, Radix, RoundingMode, Sign};
use std::cell::RefCell;

const P: usize = 256;
const RM: RoundingMode = RoundingMode::ToEven;

thread_local! {
    static CONSTS: RefCell<Consts> = RefCell::new(Consts::new().expect("constants cache"));
}

fn cc<T>(f: impl FnOnce(&mut Consts) -> T) -> T {
    CONSTS.with(|c| f(&mut c.borrow_mut()))
}

#[derive(Clone, Debug)]
pub struct Num(BigFloat);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Format {
    #[default]
    Automatic,
    Fixed,
    Scientific,
    Engineering,
}

impl Num {
    pub fn int(v: i64) -> Num {
        Num(BigFloat::from_i64(v, P))
    }

    pub fn u64(v: u64) -> Num {
        Num(BigFloat::from_u64(v, P))
    }

    /// Digits with an optional point, in base 2, 8, 10 or 16.
    pub fn parse(text: &str, base: u32) -> Option<Num> {
        if base == 10 {
            let n = cc(|c| BigFloat::parse(text, Radix::Dec, P, RM, c));
            return (!n.is_nan()).then_some(Num(n));
        }
        // other bases: integer digits, then each fraction digit / base^k
        let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
        let b = Num::int(base as i64);
        let mut n = Num::int(0);
        for d in whole.chars() {
            n = n.mul(&b).add(&Num::int(d.to_digit(base)? as i64));
        }
        let mut scale = Num::int(1);
        for d in frac.chars() {
            scale = scale.mul(&b);
            n = n.add(&Num::int(d.to_digit(base)? as i64).div(&scale));
        }
        Some(n)
    }

    pub fn pi() -> Num {
        cc(|c| Num(c.pi(P, RM)))
    }

    pub fn e() -> Num {
        cc(|c| Num(c.e(P, RM)))
    }

    /// A finite number (not NaN or infinite).
    pub fn ok(&self) -> bool {
        !self.0.is_nan() && !self.0.is_inf()
    }

    pub fn is_zero(&self) -> bool {
        self.0.is_zero()
    }

    pub fn is_negative(&self) -> bool {
        self.0.is_negative() && !self.is_zero()
    }

    pub fn is_integer(&self) -> bool {
        self.ok() && self.0.fract().is_zero()
    }

    pub fn lt(&self, other: &Num) -> bool {
        self.0.cmp(&other.0).is_some_and(|c| c < 0)
    }

    pub fn eq(&self, other: &Num) -> bool {
        self.0.cmp(&other.0) == Some(0)
    }

    pub fn neg(&self) -> Num {
        Num(self.0.neg())
    }

    pub fn abs(&self) -> Num {
        Num(self.0.abs())
    }

    /// Sums that cancel to nothing but rounding noise are zero: without
    /// this 0.1 + 0.2 - 0.3 would show as 1e-78.
    pub fn add(&self, other: &Num) -> Num {
        let r = Num(self.0.add(&other.0, P, RM));
        match (r.0.exponent(), self.0.exponent(), other.0.exponent()) {
            (Some(re), Some(a), Some(b)) if !r.is_zero() && !self.is_zero() && !other.is_zero() && (re as i64) < a.max(b) as i64 - 240 => Num::int(0),
            _ => r,
        }
    }

    pub fn sub(&self, other: &Num) -> Num {
        self.add(&other.neg())
    }

    pub fn mul(&self, other: &Num) -> Num {
        Num(self.0.mul(&other.0, P, RM))
    }

    pub fn div(&self, other: &Num) -> Num {
        Num(self.0.div(&other.0, P, RM))
    }

    /// The nearest integer when only rounding noise away from it.
    fn snapped(&self) -> Num {
        let r = Num(self.0.round(0, RoundingMode::ToEven));
        if !r.ok() || r.eq(self) {
            return self.clone();
        }
        let d = Num(self.0.sub(&r.0, P, RM));
        match d.0.exponent() {
            Some(e) if (e as i64) < (self.0.exponent().unwrap_or(0) as i64).max(0) - 200 => r,
            _ => self.clone(),
        }
    }

    pub fn floor(&self) -> Num {
        Num(self.snapped().0.floor())
    }

    pub fn ceil(&self) -> Num {
        Num(self.snapped().0.ceil())
    }

    /// Towards zero.
    pub fn trunc(&self) -> Num {
        if self.is_negative() { self.ceil() } else { self.floor() }
    }

    /// Halves go away from zero, as taught in school.
    pub fn round(&self) -> Num {
        let half = Num::int(1).div(&Num::int(2));
        let r = self.abs().add(&half).floor();
        if self.is_negative() { r.neg() } else { r }
    }

    /// The remainder with the divisor's sign (-7 mod 3 = 2).
    pub fn modulo(&self, other: &Num) -> Num {
        self.sub(&other.mul(&self.div(other).floor()))
    }

    pub fn pow(&self, exp: &Num) -> Num {
        // integer powers exactly, negative bases included
        if exp.is_integer() {
            if let Some(n) = exp.to_i64() {
                if let Ok(k) = usize::try_from(n.unsigned_abs()) {
                    let r = Num(self.0.powi(k, P, RM));
                    return if n < 0 { Num::int(1).div(&r) } else { r };
                }
            }
        }
        cc(|c| Num(self.0.pow(&exp.0, P, RM, c)))
    }

    pub fn sqrt(&self) -> Num {
        Num(self.0.sqrt(P, RM))
    }

    pub fn cbrt(&self) -> Num {
        Num(self.0.cbrt(P, RM)).snapped()
    }

    pub fn ln(&self) -> Num {
        cc(|c| Num(self.0.ln(P, RM, c)))
    }

    pub fn log10(&self) -> Num {
        cc(|c| Num(self.0.log10(P, RM, c))).snapped()
    }

    pub fn log2(&self) -> Num {
        cc(|c| Num(self.0.log2(P, RM, c))).snapped()
    }

    pub fn exp(&self) -> Num {
        cc(|c| Num(self.0.exp(P, RM, c)))
    }

    pub fn sin(&self) -> Num {
        cc(|c| Num(self.0.sin(P, RM, c))).denoise()
    }

    pub fn cos(&self) -> Num {
        cc(|c| Num(self.0.cos(P, RM, c))).denoise()
    }

    pub fn asin(&self) -> Num {
        cc(|c| Num(self.0.asin(P, RM, c)))
    }

    pub fn acos(&self) -> Num {
        cc(|c| Num(self.0.acos(P, RM, c)))
    }

    pub fn atan(&self) -> Num {
        cc(|c| Num(self.0.atan(P, RM, c)))
    }

    pub fn sinh(&self) -> Num {
        cc(|c| Num(self.0.sinh(P, RM, c)))
    }

    pub fn cosh(&self) -> Num {
        cc(|c| Num(self.0.cosh(P, RM, c)))
    }

    pub fn tanh(&self) -> Num {
        cc(|c| Num(self.0.tanh(P, RM, c)))
    }

    pub fn asinh(&self) -> Num {
        cc(|c| Num(self.0.asinh(P, RM, c)))
    }

    pub fn acosh(&self) -> Num {
        cc(|c| Num(self.0.acosh(P, RM, c)))
    }

    pub fn atanh(&self) -> Num {
        cc(|c| Num(self.0.atanh(P, RM, c)))
    }

    /// sin(pi) is 1e-77 because pi is rounded: that is zero.
    fn denoise(self) -> Num {
        match self.0.exponent() {
            Some(e) if (e as i64) < -200 => Num::int(0),
            _ => self.snapped(),
        }
    }

    pub fn to_i64(&self) -> Option<i64> {
        let v = self.to_i128()?;
        i64::try_from(v).ok()
    }

    pub fn to_i128(&self) -> Option<i128> {
        let n = self.snapped();
        if !n.is_integer() {
            return None;
        }
        let (neg, digits, exp) = n.decimal()?;
        if exp > 38 {
            return None;
        }
        let mut v: i128 = 0;
        for i in 0..exp.max(0) as usize {
            v = v.checked_mul(10)?.checked_add(*digits.get(i).unwrap_or(&0) as i128)?;
        }
        Some(if neg { -v } else { v })
    }

    pub fn to_f64(&self) -> f64 {
        match self.decimal() {
            Some((neg, d, e)) => {
                let digits: String = d.iter().take(25).map(|x| (b'0' + x) as char).collect();
                let v: f64 = format!("0.{digits}e{e}").parse().unwrap_or(f64::NAN);
                if neg { -v } else { v }
            }
            None => f64::NAN,
        }
    }

    /// Sign, decimal digits and exponent: 0.d1d2d3... * 10^exp.
    fn decimal(&self) -> Option<(bool, Vec<u8>, i32)> {
        if self.is_zero() {
            return Some((false, vec![0], 0));
        }
        let (sign, digits, exp) = cc(|c| self.0.convert_to_radix(Radix::Dec, RM, c)).ok()?;
        // leading zeros would shift the point
        let lead = digits.iter().take_while(|d| **d == 0).count();
        Some((sign == Sign::Neg, digits[lead..].to_vec(), exp - lead as i32))
    }

    /// `n` significant digits, rounded half up; the exponent may grow
    /// (9.99 -> 10.0).
    fn significant(&self, n: usize) -> Option<(bool, Vec<u8>, i32)> {
        let (neg, mut d, mut exp) = self.decimal()?;
        if d.len() > n {
            let up = d[n] >= 5;
            d.truncate(n);
            if up {
                let mut i = n;
                loop {
                    if i == 0 {
                        d.insert(0, 1);
                        exp += 1;
                        break;
                    }
                    i -= 1;
                    if d[i] == 9 {
                        d[i] = 0;
                    } else {
                        d[i] += 1;
                        break;
                    }
                }
            }
        }
        while d.len() > 1 && d.last() == Some(&0) {
            d.pop();
        }
        Some((neg, d, exp))
    }

    /// For the display: U+2212 minus, ×10 with superscript exponents.
    pub fn show(&self, format: Format) -> String {
        if !self.ok() {
            return "undefined".into();
        }
        let Some((neg, d, exp)) = self.significant(if self.is_integer() { 21 } else { 15 }) else { return "undefined".into() };
        let sign = if neg { "−" } else { "" };
        let zero = d.iter().all(|x| *x == 0);
        let sci = match format {
            Format::Automatic => !zero && (exp > 21 || exp < -8),
            Format::Fixed => false,
            _ => !zero,
        };
        if !sci {
            return format!("{sign}{}", plain(&d, exp));
        }
        let (_, d, exp) = self.significant(12).expect("finite");
        // digits before the point: 1, or 1 to 3 so that the power is a multiple of 3
        let power = exp - 1;
        let lead = if format == Format::Engineering { power.rem_euclid(3) + 1 } else { 1 };
        let power = exp - lead;
        let m = plain(&d, lead);
        if power == 0 {
            return format!("{sign}{m}");
        }
        format!("{sign}{m}×10{}", superscript(power as i64))
    }
}

/// 0.d1d2d3... * 10^exp without an exponent.
fn plain(d: &[u8], exp: i32) -> String {
    let digit = |x: &u8| (b'0' + x) as char;
    if exp <= 0 {
        if d.iter().all(|x| *x == 0) {
            return "0".into();
        }
        return format!("0.{}{}", "0".repeat(-exp as usize), d.iter().map(digit).collect::<String>());
    }
    let exp = exp as usize;
    let mut s: String = d.iter().take(exp).map(digit).collect();
    s.push_str(&"0".repeat(exp.saturating_sub(d.len())));
    if d.len() > exp {
        s.push('.');
        s.extend(d[exp..].iter().map(digit));
    }
    s
}

pub fn superscript(n: i64) -> String {
    n.to_string()
        .chars()
        .map(|c| match c {
            '-' => '⁻',
            d => ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'][d.to_digit(10).unwrap() as usize],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Num {
        Num::parse(s, 10).unwrap()
    }

    #[test]
    fn shows_decimals_exactly() {
        assert_eq!(n("0.1").add(&n("0.2")).show(Format::Automatic), "0.3");
        assert_eq!(n("0.1").add(&n("0.2")).sub(&n("0.3")).show(Format::Automatic), "0");
        assert_eq!(n("1").div(&n("3")).show(Format::Automatic), "0.333333333333333");
        assert_eq!(n("2").div(&n("3")).show(Format::Automatic), "0.666666666666667");
        assert_eq!(n("-1234.5").show(Format::Automatic), "−1234.5");
        assert_eq!(n("1000").show(Format::Automatic), "1000");
        assert_eq!(n("999999999999999999999").show(Format::Automatic), "999999999999999999999");
        assert_eq!(n("0.00001").show(Format::Automatic), "0.00001");
    }

    #[test]
    fn exponents() {
        assert_eq!(n("1e30").show(Format::Automatic), "1×10³⁰");
        assert_eq!(n("1.5e-12").show(Format::Automatic), "1.5×10⁻¹²");
        assert_eq!(n("12345").show(Format::Scientific), "1.2345×10⁴");
        assert_eq!(n("12345").show(Format::Engineering), "12.345×10³");
        assert_eq!(n("0.0012").show(Format::Engineering), "1.2×10⁻³");
        assert_eq!(n("5").show(Format::Scientific), "5");
        assert_eq!(n("1e25").show(Format::Fixed), "10000000000000000000000000");
    }

    #[test]
    fn rounding_and_integers() {
        assert_eq!(n("2.5").round().to_i64(), Some(3));
        assert_eq!(n("-2.5").round().to_i64(), Some(-3));
        assert_eq!(n("-2.5").floor().to_i64(), Some(-3));
        assert_eq!(n("-2.5").trunc().to_i64(), Some(-2));
        assert_eq!(n("-7").modulo(&n("3")).to_i64(), Some(2));
        assert_eq!(n("7.5").to_i64(), None);
        assert_eq!(n("18446744073709551615").to_i128(), Some(u64::MAX as i128));
        assert_eq!(n("1e60").to_i128(), None);
        assert_eq!(n("0.25").to_f64(), 0.25);
    }

    #[test]
    fn other_bases() {
        assert_eq!(Num::parse("ff", 16).unwrap().to_i64(), Some(255));
        assert_eq!(Num::parse("101.1", 2).unwrap().show(Format::Automatic), "5.5");
        assert!(Num::parse("9", 8).is_none());
    }
}
