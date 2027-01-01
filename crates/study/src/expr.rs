//! PHY-27: expressions between parameters, such as `flap = 2 * trim`.
//!
//! The grammar is ordinary arithmetic: numbers (`1`, `2.5`, `1e-3`), parameter names, `+ - * /`,
//! `^` (power, right-associative), unary minus, parentheses, and the functions `sin cos tan`
//! (argument in degrees, as every angle parameter is), `asin acos atan` (result in degrees),
//! `sqrt abs min max`, and the constant `pi`.

use std::collections::BTreeSet;

/// A parsed expression.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Number(f64),
    Name(String),
    Neg(Box<Expr>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Call(Func, Vec<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sqrt,
    Abs,
    Min,
    Max,
}

impl Func {
    /// Every function name, for name checks (a parameter may not be called `sin`).
    pub const NAMES: [&'static str; 10] = [
        "sin", "cos", "tan", "asin", "acos", "atan", "sqrt", "abs", "min", "max",
    ];

    fn from_name(name: &str) -> Option<Func> {
        Some(match name {
            "sin" => Func::Sin,
            "cos" => Func::Cos,
            "tan" => Func::Tan,
            "asin" => Func::Asin,
            "acos" => Func::Acos,
            "atan" => Func::Atan,
            "sqrt" => Func::Sqrt,
            "abs" => Func::Abs,
            "min" => Func::Min,
            "max" => Func::Max,
            _ => return None,
        })
    }

    fn arity(self) -> usize {
        match self {
            Func::Min | Func::Max => 2,
            _ => 1,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Func::Sin => "sin",
            Func::Cos => "cos",
            Func::Tan => "tan",
            Func::Asin => "asin",
            Func::Acos => "acos",
            Func::Atan => "atan",
            Func::Sqrt => "sqrt",
            Func::Abs => "abs",
            Func::Min => "min",
            Func::Max => "max",
        }
    }
}

/// Reserved words a parameter may not be named.
pub fn is_reserved(name: &str) -> bool {
    name == "pi" || Func::NAMES.contains(&name)
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Name(String),
    Op(char),
    Open,
    Close,
    Comma,
}

fn tokenize(text: &str) -> Result<Vec<Token>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            // An exponent: e or E, an optional sign, then digits.
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    i = j;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let text: String = chars[start..i].iter().collect();
            let value: f64 = text
                .parse()
                .map_err(|_| ui_text::tr!("study.expr.is_not_a_number", text = text))?;
            tokens.push(Token::Number(value));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            tokens.push(Token::Name(chars[start..i].iter().collect()));
        } else {
            tokens.push(match c {
                '+' | '-' | '*' | '/' | '^' => Token::Op(c),
                '(' => Token::Open,
                ')' => Token::Close,
                ',' => Token::Comma,
                _ => {
                    return Err(ui_text::tr!(
                        "study.expr.cannot_be_used_in_an_expression",
                        c = c
                    ))
                }
            });
            i += 1;
        }
    }
    Ok(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.at)
    }

    fn next(&mut self) -> Option<Token> {
        let t = self.tokens.get(self.at).cloned();
        self.at += 1;
        t
    }

    // sum := product (('+' | '-') product)*
    fn sum(&mut self) -> Result<Expr, String> {
        let mut left = self.product()?;
        while let Some(Token::Op(c @ ('+' | '-'))) = self.peek().cloned() {
            self.at += 1;
            let right = self.product()?;
            let op = if c == '+' { Op::Add } else { Op::Sub };
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    // product := unary (('*' | '/') unary)*
    fn product(&mut self) -> Result<Expr, String> {
        let mut left = self.unary()?;
        while let Some(Token::Op(c @ ('*' | '/'))) = self.peek().cloned() {
            self.at += 1;
            let right = self.unary()?;
            let op = if c == '*' { Op::Mul } else { Op::Div };
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    // unary := ('-' | '+') unary | power
    fn unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Token::Op('-')) => {
                self.at += 1;
                Ok(Expr::Neg(Box::new(self.unary()?)))
            }
            Some(Token::Op('+')) => {
                self.at += 1;
                self.unary()
            }
            _ => self.power(),
        }
    }

    // power := atom ('^' unary)?   (right-associative; -2^2 = -(2^2))
    fn power(&mut self) -> Result<Expr, String> {
        let base = self.atom()?;
        if let Some(Token::Op('^')) = self.peek() {
            self.at += 1;
            let exponent = self.unary()?;
            return Ok(Expr::Binary(Op::Pow, Box::new(base), Box::new(exponent)));
        }
        Ok(base)
    }

    fn atom(&mut self) -> Result<Expr, String> {
        match self.next() {
            Some(Token::Number(v)) => Ok(Expr::Number(v)),
            Some(Token::Name(name)) => {
                if let Some(Token::Open) = self.peek() {
                    let Some(func) = Func::from_name(&name) else {
                        return Err(ui_text::tr!(
                            "study.expr.is_not_a_known_function",
                            name = name
                        ));
                    };
                    self.at += 1;
                    let mut args = vec![self.sum()?];
                    while let Some(Token::Comma) = self.peek() {
                        self.at += 1;
                        args.push(self.sum()?);
                    }
                    match self.next() {
                        Some(Token::Close) => {}
                        _ => return Err(ui_text::tr!("study.expr.is_missing_its", name = name)),
                    }
                    if args.len() != func.arity() {
                        return Err(ui_text::tr!(
                            "study.expr.takes_value_not",
                            func = func.name(),
                            arity = func.arity(),
                            else_value = if func.arity() == 1 { "" } else { "s" },
                            args = args.len()
                        ));
                    }
                    Ok(Expr::Call(func, args))
                } else if name == "pi" {
                    Ok(Expr::Number(std::f64::consts::PI))
                } else if Func::from_name(&name).is_some() {
                    Err(ui_text::tr!(
                        "study.expr.needs_a_value_in_brackets_as",
                        name = name
                    ))
                } else {
                    Ok(Expr::Name(name))
                }
            }
            Some(Token::Open) => {
                let inner = self.sum()?;
                match self.next() {
                    Some(Token::Close) => Ok(inner),
                    _ => Err(ui_text::tr!("study.expr.a_is_missing_its").to_string()),
                }
            }
            Some(Token::Close) => {
                Err(ui_text::tr!("study.expr.there_is_a_with_no_before").to_string())
            }
            Some(Token::Comma) => {
                Err(ui_text::tr!("study.expr.a_can_only_separate_the_values").to_string())
            }
            Some(Token::Op(c)) => Err(ui_text::tr!("study.expr.needs_a_value_before_it", c = c)),
            None => Err(ui_text::tr!("study.expr.the_expression_ends_too_early").to_string()),
        }
    }
}

impl Expr {
    /// Parses `text`. The error names the problem in words (BAS-06).
    pub fn parse(text: &str) -> Result<Expr, String> {
        let tokens = tokenize(text)?;
        if tokens.is_empty() {
            return Err(ui_text::tr!("study.expr.the_expression_is_empty").to_string());
        }
        let mut parser = Parser { tokens, at: 0 };
        let expr = parser.sum()?;
        match parser.peek() {
            None => Ok(expr),
            Some(Token::Close) => {
                Err(ui_text::tr!("study.expr.there_is_a_with_no_before").to_string())
            }
            Some(_) => {
                Err(ui_text::tr!("study.expr.two_values_follow_each_other_with").to_string())
            }
        }
    }

    /// Every parameter name the expression reads.
    pub fn names(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        self.collect(&mut out);
        out
    }

    fn collect(&self, out: &mut BTreeSet<String>) {
        match self {
            Expr::Number(_) => {}
            Expr::Name(n) => {
                out.insert(n.clone());
            }
            Expr::Neg(e) => e.collect(out),
            Expr::Binary(_, a, b) => {
                a.collect(out);
                b.collect(out);
            }
            Expr::Call(_, args) => args.iter().for_each(|a| a.collect(out)),
        }
    }

    /// The value, with each name read through `lookup`. Errors for an unknown name, a division
    /// by zero, or a result that is not a finite number.
    pub fn eval(&self, lookup: &dyn Fn(&str) -> Option<f64>) -> Result<f64, String> {
        let v = match self {
            Expr::Number(v) => *v,
            Expr::Name(n) => lookup(n)
                .ok_or_else(|| ui_text::tr!("study.expr.there_is_no_parameter_named", n = n))?,
            Expr::Neg(e) => -e.eval(lookup)?,
            Expr::Binary(op, a, b) => {
                let (a, b) = (a.eval(lookup)?, b.eval(lookup)?);
                match op {
                    Op::Add => a + b,
                    Op::Sub => a - b,
                    Op::Mul => a * b,
                    Op::Div => {
                        if b == 0.0 {
                            return Err(ui_text::tr!("study.expr.the_expression_divides_by_zero")
                                .to_string());
                        }
                        a / b
                    }
                    Op::Pow => a.powf(b),
                }
            }
            Expr::Call(f, args) => {
                let x = args[0].eval(lookup)?;
                match f {
                    Func::Sin => x.to_radians().sin(),
                    Func::Cos => x.to_radians().cos(),
                    Func::Tan => x.to_radians().tan(),
                    Func::Asin => x.asin().to_degrees(),
                    Func::Acos => x.acos().to_degrees(),
                    Func::Atan => x.atan().to_degrees(),
                    Func::Sqrt => x.sqrt(),
                    Func::Abs => x.abs(),
                    Func::Min => x.min(args[1].eval(lookup)?),
                    Func::Max => x.max(args[1].eval(lookup)?),
                }
            }
        };
        if v.is_finite() {
            Ok(v)
        } else {
            Err(ui_text::tr!("study.expr.the_expression_does_not_give_a").to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(text: &str, vars: &[(&str, f64)]) -> Result<f64, String> {
        Expr::parse(text)?.eval(&|n| vars.iter().find(|(k, _)| *k == n).map(|(_, v)| *v))
    }

    /// PHY-27: an expression gives the correct value for 20 test inputs (the spec's example,
    /// `flap = 2 * trim`, plus precedence, powers, functions in degrees and constants), each
    /// checked against the same sum done by hand in Rust.
    #[test]
    fn test_phy_27_expressions_give_the_correct_value_for_20_inputs() {
        let cases: [(&str, f64, f64); 20] = [
            ("2 * trim", 3.0, 6.0),
            ("2 * trim", -7.5, -15.0),
            ("2*trim + 1", 4.0, 9.0),
            ("1 + 2 * trim", 4.0, 9.0),
            ("(1 + 2) * trim", 4.0, 12.0),
            ("trim / 4", 10.0, 2.5),
            ("-trim", 3.0, -3.0),
            ("--trim", 3.0, 3.0),
            ("trim ^ 2", 3.0, 9.0),
            ("-trim ^ 2", 3.0, -9.0),
            ("2 ^ 3 ^ 2", 0.0, 512.0),
            ("trim - 2 - 3", 10.0, 5.0),
            ("trim / 2 / 5", 100.0, 10.0),
            ("sin(trim)", 30.0, 0.5),
            ("cos(trim)", 60.0, 0.5),
            ("atan(trim)", 1.0, 45.0),
            ("sqrt(trim) + abs(-2)", 16.0, 6.0),
            ("min(trim, 5) + max(trim, 5)", 2.0, 7.0),
            ("1.5e1 * trim", 2.0, 30.0),
            ("trim * pi / 180", 180.0, std::f64::consts::PI),
        ];
        for (text, trim, expected) in cases {
            let got = eval(text, &[("trim", trim)]).unwrap();
            assert!(
                (got - expected).abs() <= 1e-12 * expected.abs().max(1.0),
                "{text} with trim = {trim}: {got} != {expected}"
            );
        }
    }

    /// Bad expressions are refused with the problem in words.
    #[test]
    fn test_phy_27_bad_expressions_name_the_problem() {
        for (text, problem) in [
            ("", "empty"),
            ("2 *", "ends too early"),
            ("(2 + 3", "missing its ')'"),
            ("2 + 3)", "no '('"),
            ("2 3", "no operator"),
            ("2 # 3", "'#' cannot be used"),
            ("foo(2)", "not a known function"),
            ("sin", "needs a value in brackets"),
            ("min(1)", "takes 2 values"),
            ("trim / 0", "divides by zero"),
            ("unknown + 1", "no parameter named 'unknown'"),
            ("sqrt(-1)", "finite"),
        ] {
            let err = eval(text, &[("trim", 1.0)]).unwrap_err();
            assert!(err.contains(problem), "{text:?}: {err}");
        }
    }

    #[test]
    fn names_lists_every_parameter_read() {
        let e = Expr::parse("2 * trim + max(alpha, beta) - pi").unwrap();
        let names: Vec<String> = e.names().into_iter().collect();
        assert_eq!(names, ["alpha", "beta", "trim"]);
    }
}
