//! The bot's own code text: every string literal in the modules it uploaded, and every WebAssembly module it uploaded.
//!
//! A source that is exactly one of them was written by the bot's author, whoever decides to compile it, so it passes
//! without asking the twin. Another player may still choose which of the bot's own code runs, which is a decision, as
//! calling a function is; they cannot supply the code. A bot that compiles code of its own only in a fight, which its
//! twin in a world without other players never has, keeps it. Text put together at run time (`'return ' + x`) still
//! goes to the twin.

use engine::runner::{CodeBundle, Module};
use std::collections::HashSet;

/// The hashes (`twin::hash`) of the bot's own code text: each string literal, decoded, of each JS module (quoted, or a
/// template literal without substitutions), and the marker game.js evals for each binary module.
pub fn of(code: &CodeBundle, hash: fn(&str) -> u64) -> HashSet<u64> {
    let mut own = HashSet::new();
    for (_, module) in &code.modules {
        match module {
            Module::Text(src) => own.extend(string_literals(src).iter().map(|s| hash(s))),
            Module::Binary(bytes) => {
                own.insert(hash(&wasm_marker(bytes)));
            }
        }
    }
    own
}

/// The source game.js evals for a WebAssembly module of these bytes (`cleared`).
fn wasm_marker(bytes: &[u8]) -> String {
    let (mut a, mut b) = (0x811c9dc5u32, 0x9747b28cu32);
    for &x in bytes {
        a = (a ^ x as u32).wrapping_mul(0x01000193);
        b = (b ^ x as u32).wrapping_mul(0x5bd1e995);
    }
    format!("/* anti-eval: WebAssembly module {a:x}{b:x} of {} bytes */ 1", bytes.len())
}

/// The parameters and body of a source V8 built for `Function` or its async and generator kinds.
pub fn dynamic_function(source: &str) -> Option<(&str, &str)> {
    let rest = ["(function anonymous(", "(async function anonymous(", "(function* anonymous(", "(async function* anonymous("]
        .iter()
        .find_map(|p| source.strip_prefix(p))?;
    let (params, rest) = rest.split_once("\n) {\n")?;
    Some((params, rest.strip_suffix("\n})")?))
}

/// Whether parameters are plain names, which carry no code (a default value would).
pub fn plain_params(params: &str) -> bool {
    params.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '$' || c == ',' || c.is_whitespace())
}

/// Nesting past this in a data literal is left to the twin.
const MAX_DATA_DEPTH: usize = 64;

/// Whether a source is nothing but a literal value: a number (with a sign), a string, `true`, `false`, `null`,
/// `undefined`, `NaN`, `Infinity`, or an array or object of those, in parentheses or not, with a `;` after or not. Such
/// text runs nothing when evaluated, as `JSON.parse` runs nothing, so it passes from anyone: a bot may read values that way
/// (`eval('(' + data + ')')`). Names, calls, operators, functions, getters, spreads, computed keys and template literals
/// all leave it to the twin.
pub fn data_only(source: &str) -> bool {
    let s: Vec<char> = source.chars().collect();
    let mut p = Data { s: &s, i: 0 };
    p.space();
    let mut parens = 0;
    while p.eat('(') {
        parens += 1;
        p.space();
    }
    if !p.value(0) {
        return false;
    }
    for _ in 0..parens {
        p.space();
        if !p.eat(')') {
            return false;
        }
    }
    p.space();
    p.eat(';');
    p.space();
    p.i == s.len()
}

struct Data<'a> {
    s: &'a [char],
    i: usize,
}

impl Data<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn eat(&mut self, c: char) -> bool {
        let yes = self.peek() == Some(c);
        self.i += yes as usize;
        yes
    }

    fn space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.i += 1;
        }
    }

    fn word(&mut self) -> String {
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$') {
            self.i += 1;
        }
        self.s[start..self.i].iter().collect()
    }

    fn value(&mut self, depth: usize) -> bool {
        if depth > MAX_DATA_DEPTH {
            return false;
        }
        self.space();
        match self.peek() {
            Some('{') => self.object(depth),
            Some('[') => self.array(depth),
            Some('\'' | '"') => self.string(),
            Some('-' | '+') => {
                self.i += 1;
                self.space();
                self.number()
            }
            Some(c) if c.is_ascii_digit() || c == '.' => self.number(),
            Some(c) if c.is_alphabetic() => matches!(self.word().as_str(), "true" | "false" | "null" | "undefined" | "NaN" | "Infinity"),
            _ => false,
        }
    }

    fn string(&mut self) -> bool {
        let quote = self.s[self.i];
        let (text, end) = quoted(self.s, self.i, quote);
        self.i = end;
        text.is_some()
    }

    /// Decimal, hex, octal and binary, with a fraction, an exponent and `_` separators; `Infinity` after a sign.
    fn number(&mut self) -> bool {
        if self.peek().is_some_and(char::is_alphabetic) {
            return self.word() == "Infinity";
        }
        let start = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_') {
            // an exponent's sign
            let e = matches!(self.peek(), Some('e' | 'E')) && !self.s[start..self.i].iter().any(|&c| c == 'x' || c == 'X');
            self.i += 1;
            if e && matches!(self.peek(), Some('+' | '-')) {
                self.i += 1;
            }
        }
        let text: String = self.s[start..self.i].iter().filter(|&&c| c != '_').collect();
        let lower = text.to_ascii_lowercase();
        let radix = |p: &str, r: u32| lower.strip_prefix(p).is_some_and(|d| !d.is_empty() && u64::from_str_radix(d, r).is_ok());
        radix("0x", 16) || radix("0o", 8) || radix("0b", 2) || (!text.is_empty() && text.parse::<f64>().is_ok() && !lower.contains("inf") && !lower.contains("nan"))
    }

    fn array(&mut self, depth: usize) -> bool {
        self.i += 1;
        loop {
            self.space();
            if self.eat(']') {
                return true;
            }
            if !self.value(depth + 1) {
                return false;
            }
            self.space();
            if self.eat(']') {
                return true;
            }
            if !self.eat(',') {
                return false;
            }
        }
    }

    fn object(&mut self, depth: usize) -> bool {
        self.i += 1;
        loop {
            self.space();
            if self.eat('}') {
                return true;
            }
            // a plain key: a name, a string or a number, never computed, a getter or a spread, and never `__proto__`,
            // which in a literal sets the object's prototype where JSON.parse keeps an own key: without it, data read
            // through eval is exactly what JSON.parse could have read
            let key = match self.peek() {
                Some(q @ ('\'' | '"')) => {
                    let (text, end) = quoted(self.s, self.i, q);
                    self.i = end;
                    text.is_some_and(|t| t != "__proto__")
                }
                Some(c) if c.is_ascii_digit() => self.number(),
                Some(c) if c.is_alphabetic() || c == '_' || c == '$' => match self.word().as_str() {
                    "__proto__" => false,
                    "get" | "set" | "async" => self.peek_space_then(':'),
                    _ => true,
                },
                _ => false,
            };
            self.space();
            if !key || !self.eat(':') || !self.value(depth + 1) {
                return false;
            }
            self.space();
            if self.eat('}') {
                return true;
            }
            if !self.eat(',') {
                return false;
            }
        }
    }

    /// Whether the next non-space character is `c` (a key named `get` is still a key: `{get: 1}`).
    fn peek_space_then(&self, c: char) -> bool {
        self.s[self.i..].iter().find(|c| !c.is_whitespace()) == Some(&c)
    }
}

/// Words after which a `/` starts a regular expression rather than a division.
const BEFORE_REGEX: &[&str] = &["return", "typeof", "case", "do", "else", "in", "instanceof", "new", "delete", "void", "throw", "yield", "await", "of"];

/// The string literals of a JS source, decoded as JS decodes them: quoted ones, and template literals without
/// substitutions. Comments and regular expressions are skipped. A source it misreads only loses literals, which then go
/// to the twin.
pub fn string_literals(src: &str) -> Vec<String> {
    let s: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    // brace depth at which each open template substitution `${` started
    let (mut substitutions, mut depth) = (Vec::<usize>::new(), 0usize);
    let (mut i, mut regex_here) = (0, true);
    while i < s.len() {
        let c = s[i];
        let next = s.get(i + 1).copied();
        match c {
            '/' if next == Some('/') => {
                while i < s.len() && s[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            '/' if next == Some('*') => {
                i += 2;
                while i < s.len() && !(s[i] == '*' && s.get(i + 1) == Some(&'/')) {
                    i += 1;
                }
                i += 2;
                continue;
            }
            '\'' | '"' => {
                let (text, end) = quoted(&s, i, c);
                out.extend(text);
                i = end;
                regex_here = false;
                continue;
            }
            '`' => {
                let (end, text, opened) = template_part(&s, i + 1);
                if opened {
                    substitutions.push(depth);
                    depth += 1;
                } else {
                    out.push(text);
                }
                i = end;
                regex_here = false;
                continue;
            }
            '/' if regex_here => {
                i = skip_regex(&s, i);
                regex_here = false;
                continue;
            }
            '{' => {
                depth += 1;
                regex_here = true;
            }
            '}' => {
                depth = depth.saturating_sub(1);
                if substitutions.last() == Some(&depth) {
                    // the substitution ends and the template goes on, never a plain literal now
                    substitutions.pop();
                    let (end, _, opened) = template_part(&s, i + 1);
                    if opened {
                        substitutions.push(depth);
                        depth += 1;
                    }
                    i = end;
                    regex_here = false;
                    continue;
                }
                regex_here = true;
            }
            ')' | ']' => regex_here = false,
            c if c.is_alphanumeric() || c == '_' || c == '$' => {
                let start = i;
                while i < s.len() && (s[i].is_alphanumeric() || s[i] == '_' || s[i] == '$') {
                    i += 1;
                }
                let word: String = s[start..i].iter().collect();
                regex_here = BEFORE_REGEX.contains(&word.as_str());
                continue;
            }
            c if c.is_whitespace() => {}
            _ => regex_here = true,
        }
        i += 1;
    }
    out
}

/// A quoted literal from its opening quote at `i`: its text (None when unterminated) and the index past it.
fn quoted(s: &[char], i: usize, quote: char) -> (Option<String>, usize) {
    let (mut j, mut text) = (i + 1, String::new());
    while j < s.len() {
        match s[j] {
            c if c == quote => return (Some(text), j + 1),
            '\\' => {
                j = escape(s, j, &mut text);
                continue;
            }
            '\n' | '\r' => return (None, j),
            c => text.push(c),
        }
        j += 1;
    }
    (None, j)
}

/// A template's text from `i` (past its backtick, or past the `}` ending a substitution) to its closing backtick or the
/// next `${`: the index past that, the text cooked, and whether a `${` opened.
fn template_part(s: &[char], mut i: usize) -> (usize, String, bool) {
    let mut text = String::new();
    while i < s.len() {
        match s[i] {
            '`' => return (i + 1, text, false),
            '$' if s.get(i + 1) == Some(&'{') => return (i + 2, text, true),
            '\\' => {
                i = escape(s, i, &mut text);
                continue;
            }
            '\r' => {
                // CR and CRLF are LF in a template's text
                text.push('\n');
                i += if s.get(i + 1) == Some(&'\n') { 2 } else { 1 };
                continue;
            }
            c => text.push(c),
        }
        i += 1;
    }
    (i, text, false)
}

fn skip_regex(s: &[char], i: usize) -> usize {
    let (mut j, mut class) = (i + 1, false);
    while j < s.len() {
        match s[j] {
            '\\' => j += 1,
            '[' => class = true,
            ']' => class = false,
            '/' if !class => {
                j += 1;
                while j < s.len() && s[j].is_alphanumeric() {
                    j += 1;
                }
                return j;
            }
            '\n' => return j,
            _ => {}
        }
        j += 1;
    }
    j
}

fn hex(s: &[char], from: usize, len: usize) -> Option<u32> {
    let digits: String = s.get(from..from + len)?.iter().collect();
    u32::from_str_radix(&digits, 16).ok()
}

/// The escape at `i` (a backslash) decoded into `out`: the index past it. A lone surrogate becomes U+FFFD, as the source
/// a hook is handed loses them.
fn escape(s: &[char], i: usize, out: &mut String) -> usize {
    let Some(&c) = s.get(i + 1) else { return i + 1 };
    let unit = |from: usize| -> Option<(u32, usize)> {
        if s.get(from) == Some(&'{') {
            let close = (from..s.len()).find(|&k| s[k] == '}')?;
            Some((hex(s, from + 1, close - from - 1)?, close + 1))
        } else {
            Some((hex(s, from, 4)?, from + 4))
        }
    };
    match c {
        'n' => out.push('\n'),
        't' => out.push('\t'),
        'r' => out.push('\r'),
        'b' => out.push('\u{8}'),
        'f' => out.push('\u{c}'),
        'v' => out.push('\u{b}'),
        '0' if !s.get(i + 2).is_some_and(char::is_ascii_digit) => out.push('\0'),
        'x' => {
            if let Some(v) = hex(s, i + 2, 2) {
                out.push(char::from_u32(v).unwrap_or('\u{fffd}'));
                return i + 4;
            }
            out.push('x');
        }
        'u' => {
            let Some((first, end)) = unit(i + 2) else {
                out.push('u');
                return i + 2;
            };
            if (0xd800..0xdc00).contains(&first) && s.get(end) == Some(&'\\') && s.get(end + 1) == Some(&'u') {
                if let Some((second, end2)) = unit(end + 2).filter(|(v, _)| (0xdc00..0xe000).contains(v)) {
                    out.push(char::from_u32(0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00)).unwrap_or('\u{fffd}'));
                    return end2;
                }
            }
            out.push(char::from_u32(first).unwrap_or('\u{fffd}'));
            return end;
        }
        '\r' => return if s.get(i + 2) == Some(&'\n') { i + 3 } else { i + 2 },
        '\n' | '\u{2028}' | '\u{2029}' => {}
        c => out.push(c),
    }
    i + 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_are_found_and_decoded() {
        let src = r#"
            var a = 'one', b = "t\"wo\n", c = `three`, d = `no ${'four'} plain`; // 'comment'
            /* "block" */ var r = /it's a regex/g, e = x / 2 / 'five';
            if (y) return /"quoted"/.test(z);
            var f = 'A\x42\u{43}';
        "#;
        assert_eq!(string_literals(src), ["one", "t\"wo\n", "three", "four", "five", "ABC"]);
    }

    #[test]
    fn functions_split_into_parameters_and_body() {
        assert_eq!(dynamic_function("(function anonymous(a,b\n) {\nreturn a\n})"), Some(("a,b", "return a")));
        assert_eq!(dynamic_function("(async function anonymous(\n) {\n\n})"), Some(("", "")));
        assert!(plain_params("a, b,$c"));
        assert!(!plain_params("a = evil()"));
    }

    #[test]
    fn pure_data_is_told_from_code() {
        for data in [
            "({a: 6, b: 3.554})",
            "{a: 6, b: 3.554}",
            "[1, -2, .5, 1e-3, 0x1F, 1_000, 'x', \"y\", true, false, null, undefined, NaN, -Infinity]",
            "({\"k\": {\"nested\": [1, {get: 2, set: 3}]}, 3: 'three',});",
            "  42  ",
            "'just a string'",
        ] {
            assert!(data_only(data), "{data}");
        }
        for code in [
            "({a: f()})",
            "({a: x})",
            "({a})",
            "({get a() { return 1 }})",
            "({a() {}})",
            "({[k]: 1})",
            "({...x})",
            "({a: `t`})",
            "({a: 1 + 2})",
            "[1, 2].map(f)",
            "Memory.p = 1",
            "(1)(2)",
            "({a: 1}).b",
            "-x",
            "({__proto__: {a: 1}})",
            "({\"__proto__\": null})",
            "({'__\\u0070roto__': 1})",
        ] {
            assert!(!data_only(code), "{code}");
        }
        assert!(!data_only(&format!("{}1{}", "[".repeat(100), "]".repeat(100))), "too deep");
    }

    #[test]
    fn the_wasm_marker_is_game_js_own() {
        // game.js's `cleared` over the 8 bytes of an empty module, as node computes it
        assert_eq!(wasm_marker(&[0, 97, 115, 109, 1, 0, 0, 0]), "/* anti-eval: WebAssembly module 28bd3d43e37a1242 of 8 bytes */ 1");
    }
}
