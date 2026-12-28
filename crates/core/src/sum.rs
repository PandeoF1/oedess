//! Sums, for whoever types one in the launcher.
//!
//! `12.5 * (3 + 4)`, `2^10`, `120 + 20%`, `15% of 80`. A comma is a decimal point, as on the keyboards that have one.

use crate::text::Lang;

/// What it comes to. `None` when it is not a sum, not finished, or has no answer: a number alone is a name to look for.
pub fn solve(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches('=');
    if s.len() > 200 || !s.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut p = Parser { s: s.chars().collect(), at: 0, steps: 0, depth: 0 };
    let v = p.sum()?;
    p.blank();
    (p.at == p.s.len() && p.steps > 0 && v.is_finite()).then_some(v)
}

/// Written for people, in groups of three. The space between them is a narrow one.
pub fn show(v: f64, l: Lang) -> String {
    let s = plain(v, l);
    let (sign, digits) = s.strip_prefix('-').map_or(("", s.as_str()), |r| ("−", r));
    let at = digits.find(['.', ',', 'e']).unwrap_or(digits.len());
    let (whole, rest) = digits.split_at(at);
    let gap = if l == Lang::Fr { '\u{202f}' } else { ',' };
    let mut out = sign.to_owned();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(gap);
        }
        out.push(c);
    }
    out + rest
}

/// The same to be pasted elsewhere: nothing between the digits.
pub fn plain(v: f64, l: Lang) -> String {
    // Ten decimals hide that 0.1 + 0.2 is not quite 0.3 to a computer.
    let v = if v == 0.0 { 0.0 } else { v };
    let s = if v != 0.0 && !(1e-6..1e15).contains(&v.abs()) {
        format!("{v:.6e}")
    } else {
        let places = 10usize.saturating_sub(v.abs().log10().max(0.0) as usize);
        let s = format!("{v:.places$}");
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_owned() } else { s }
    };
    if l == Lang::Fr { s.replace('.', ",") } else { s }
}

struct Parser {
    s: Vec<char>,
    at: usize,
    /// Operations done so far.
    steps: u32,
    depth: u32,
}

impl Parser {
    fn blank(&mut self) {
        while self.s.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn eat(&mut self, any: &[char]) -> Option<char> {
        self.blank();
        let c = *self.s.get(self.at).filter(|c| any.contains(c))?;
        self.at += 1;
        Some(c)
    }

    /// `of`, or `de` as one says in French.
    fn of(&mut self) -> bool {
        self.blank();
        let next: String = self.s[self.at..].iter().take(3).collect::<String>().to_lowercase();
        let is = next.starts_with("of ") || next.starts_with("de ");
        self.at += if is { 3 } else { 0 };
        is
    }

    fn sum(&mut self) -> Option<f64> {
        let mut v = self.product()?.0;
        while let Some(c) = self.eat(&['+', '-', '−']) {
            let (mut b, share) = self.product()?;
            // A share of what one adds it to: 120 + 20% is 144.
            if share {
                b *= v;
            }
            v = if c == '+' { v + b } else { v - b };
            self.steps += 1;
        }
        Some(v)
    }

    /// And whether it is a percentage, and nothing else.
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut v, mut share) = self.power()?;
        loop {
            let c = if share && self.of() { '*' } else { self.eat(&['*', '×', 'x', '/', '÷', ':']).unwrap_or(' ') };
            if c == ' ' {
                return Some((v, share));
            }
            let b = self.power()?.0;
            v = if matches!(c, '/' | '÷' | ':') { v / b } else { v * b };
            (self.steps, share) = (self.steps + 1, false);
        }
    }

    fn power(&mut self) -> Option<(f64, bool)> {
        if self.eat(&['-', '−']).is_some() {
            return self.power().map(|(v, share)| (-v, share));
        }
        let mut v = self.atom()?;
        if self.eat(&['^']).is_some() {
            v = v.powf(self.power()?.0);
            self.steps += 1;
        }
        let share = self.eat(&['%']).is_some();
        if share {
            self.steps += 1;
        }
        Some((if share { v / 100.0 } else { v }, share))
    }

    fn atom(&mut self) -> Option<f64> {
        if self.eat(&['(']).is_some() {
            self.depth += 1;
            let v = (self.depth < 40).then(|| self.sum())??;
            self.depth -= 1;
            self.eat(&[')'])?;
            return Some(v);
        }
        self.blank();
        let mut n = String::new();
        while let Some(c) = self.s.get(self.at) {
            match c {
                '0'..='9' => n.push(*c),
                '.' | ',' if !n.contains('.') => n.push('.'),
                // As one writes thousands, if three digits follow.
                ' ' | '\u{a0}' | '\u{202f}' if !n.is_empty() && !n.contains('.') && self.thousand() => {}
                _ => break,
            }
            self.at += 1;
        }
        n.parse().ok()
    }

    fn thousand(&self) -> bool {
        let next = |i: usize| self.s.get(self.at + i).is_some_and(char::is_ascii_digit);
        next(1) && next(2) && next(3) && !next(4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_come_out_right() {
        for (s, v) in [
            ("1+1", 2.0),
            ("12.5 * (3 + 4)", 87.5),
            ("2 + 3 * 4", 14.0),
            ("2^3^2", 512.0),
            ("-3^2 + 1", -8.0),
            ("10 / 4 =", 2.5),
            ("7 × 8 ÷ 2", 28.0),
            ("120 + 20%", 144.0),
            ("120 - 20 %", 96.0),
            ("15% of 80", 12.0),
            ("15% de 80", 12.0),
            ("3,5 + 1,25", 4.75),
            ("1 250 000 / 2", 625_000.0),
            ("50%", 0.5),
            ("((2))*3", 6.0),
        ] {
            let got = solve(s).unwrap_or(f64::NAN);
            assert!((got - v).abs() < 1e-9, "{s}: {got}");
        }
    }

    #[test]
    fn names_are_not_sums() {
        for s in ["", "7", "7-zip", "7-", "notepad++", "c++", "1+", "(1+2", "1+2)", "3 4 5", "x", "1/0", "2024", "3d", "%", "0/0", "1..2+3"]
        {
            assert_eq!(solve(s), None, "{s}");
        }
        assert_eq!(solve(&"(".repeat(150)), None);
        assert_eq!(solve(&format!("{}1+1", "(".repeat(150))), None);
    }

    #[test]
    fn answers_are_written_as_people_do() {
        assert_eq!(show(0.1 + 0.2, Lang::En), "0.3");
        assert_eq!((show(1234567.5, Lang::En), show(1234567.5, Lang::Fr)), ("1,234,567.5".into(), "1\u{202f}234\u{202f}567,5".into()));
        assert_eq!((show(-999.0, Lang::En), show(-1000.0, Lang::En), show(-0.0, Lang::En)), ("−999".into(), "−1,000".into(), "0".into()));
        assert_eq!((plain(1234567.5, Lang::Fr), plain(1.0 / 3.0, Lang::En)), ("1234567,5".into(), "0.3333333333".into()));
        assert_eq!((plain(100.0, Lang::En), plain(1e20, Lang::En)), ("100".into(), "1.000000e20".into()));
    }
}
