// SPDX-License-Identifier: Apache-2.0

//! An assembler for the RCA CDP1802, for the keyboard ROM.
//!
//! ```text
//! asm1802 IN.asm SIZE OUT.bin [LISTING.lst]
//! ```
//!
//! The image has SIZE bytes from address 0; bytes that no statement gives
//! are FFh.
//!
//! A line is `label: MNEMONIC operands ; comment`. Mnemonics and register
//! names (`R0` to `RF`) are not case sensitive; labels are. A register may
//! also be an expression, such as a symbol.
//! Numbers are decimal, `0x1F`, `1Fh` or `'c'`. Expressions have `+ - * /
//! & | ^ << >>`, parentheses, `lo(x)`, `hi(x)` and `$`, the address of the
//! statement.
//!
//! Directives: `.org N`, `.align N` or `.align N, FILL`, `.assert A, B`
//! (A must equal B), `.db` and `.dw` with lists, `.fill N,
//! V`, `NAME = EXPR` or `.equ NAME, EXPR`, and macros:
//!
//! ```text
//! .macro NAME a, b
//!   ... \a ... \b ... \@ (a suffix unique to each use)
//! .endm
//! ```
//!
//! A short branch must land in the page of its address byte; the assembler
//! refuses one that does not. The listing gives the address, the bytes and
//! the machine cycles of each instruction.

use std::collections::HashMap;
use std::error::Error;
use std::fs;

/// How the operands of an instruction are encoded.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// No operand.
    None,
    /// A register in the low nibble.
    Reg,
    /// A register 1 to F, as LDN has it.
    RegNotZero,
    /// An output or input port, 1 to 7.
    Port,
    /// An immediate byte.
    Imm,
    /// A short branch: one address byte in the same page.
    Short,
    /// A long branch: two address bytes.
    Long,
}

/// Each instruction: its name, its opcode, its operand and its cycles.
const OPS: &[(&str, u8, Kind, u32)] = &[
    ("IDL", 0x00, Kind::None, 2),
    ("LDN", 0x00, Kind::RegNotZero, 2),
    ("INC", 0x10, Kind::Reg, 2),
    ("DEC", 0x20, Kind::Reg, 2),
    ("BR", 0x30, Kind::Short, 2),
    ("BQ", 0x31, Kind::Short, 2),
    ("BZ", 0x32, Kind::Short, 2),
    ("BDF", 0x33, Kind::Short, 2),
    ("BPZ", 0x33, Kind::Short, 2),
    ("BGE", 0x33, Kind::Short, 2),
    ("B1", 0x34, Kind::Short, 2),
    ("B2", 0x35, Kind::Short, 2),
    ("B3", 0x36, Kind::Short, 2),
    ("B4", 0x37, Kind::Short, 2),
    ("SKP", 0x38, Kind::None, 2),
    ("NBR", 0x38, Kind::None, 2),
    ("BNQ", 0x39, Kind::Short, 2),
    ("BNZ", 0x3a, Kind::Short, 2),
    ("BNF", 0x3b, Kind::Short, 2),
    ("BM", 0x3b, Kind::Short, 2),
    ("BL", 0x3b, Kind::Short, 2),
    ("BN1", 0x3c, Kind::Short, 2),
    ("BN2", 0x3d, Kind::Short, 2),
    ("BN3", 0x3e, Kind::Short, 2),
    ("BN4", 0x3f, Kind::Short, 2),
    ("LDA", 0x40, Kind::Reg, 2),
    ("STR", 0x50, Kind::Reg, 2),
    ("IRX", 0x60, Kind::None, 2),
    ("OUT", 0x60, Kind::Port, 2),
    ("INP", 0x68, Kind::Port, 2),
    ("RET", 0x70, Kind::None, 2),
    ("DIS", 0x71, Kind::None, 2),
    ("LDXA", 0x72, Kind::None, 2),
    ("STXD", 0x73, Kind::None, 2),
    ("ADC", 0x74, Kind::None, 2),
    ("SDB", 0x75, Kind::None, 2),
    ("SHRC", 0x76, Kind::None, 2),
    ("RSHR", 0x76, Kind::None, 2),
    ("SMB", 0x77, Kind::None, 2),
    ("SAV", 0x78, Kind::None, 2),
    ("MARK", 0x79, Kind::None, 2),
    ("REQ", 0x7a, Kind::None, 2),
    ("SEQ", 0x7b, Kind::None, 2),
    ("ADCI", 0x7c, Kind::Imm, 2),
    ("SDBI", 0x7d, Kind::Imm, 2),
    ("SHLC", 0x7e, Kind::None, 2),
    ("RSHL", 0x7e, Kind::None, 2),
    ("SMBI", 0x7f, Kind::Imm, 2),
    ("GLO", 0x80, Kind::Reg, 2),
    ("GHI", 0x90, Kind::Reg, 2),
    ("PLO", 0xa0, Kind::Reg, 2),
    ("PHI", 0xb0, Kind::Reg, 2),
    ("LBR", 0xc0, Kind::Long, 3),
    ("LBQ", 0xc1, Kind::Long, 3),
    ("LBZ", 0xc2, Kind::Long, 3),
    ("LBDF", 0xc3, Kind::Long, 3),
    ("NOP", 0xc4, Kind::None, 3),
    ("LSNQ", 0xc5, Kind::None, 3),
    ("LSNZ", 0xc6, Kind::None, 3),
    ("LSNF", 0xc7, Kind::None, 3),
    ("LSKP", 0xc8, Kind::None, 3),
    ("NLBR", 0xc8, Kind::None, 3),
    ("LBNQ", 0xc9, Kind::Long, 3),
    ("LBNZ", 0xca, Kind::Long, 3),
    ("LBNF", 0xcb, Kind::Long, 3),
    ("LSIE", 0xcc, Kind::None, 3),
    ("LSQ", 0xcd, Kind::None, 3),
    ("LSZ", 0xce, Kind::None, 3),
    ("LSDF", 0xcf, Kind::None, 3),
    ("SEP", 0xd0, Kind::Reg, 2),
    ("SEX", 0xe0, Kind::Reg, 2),
    ("LDX", 0xf0, Kind::None, 2),
    ("OR", 0xf1, Kind::None, 2),
    ("AND", 0xf2, Kind::None, 2),
    ("XOR", 0xf3, Kind::None, 2),
    ("ADD", 0xf4, Kind::None, 2),
    ("SD", 0xf5, Kind::None, 2),
    ("SHR", 0xf6, Kind::None, 2),
    ("SM", 0xf7, Kind::None, 2),
    ("LDI", 0xf8, Kind::Imm, 2),
    ("ORI", 0xf9, Kind::Imm, 2),
    ("ANI", 0xfa, Kind::Imm, 2),
    ("XRI", 0xfb, Kind::Imm, 2),
    ("ADI", 0xfc, Kind::Imm, 2),
    ("SDI", 0xfd, Kind::Imm, 2),
    ("SHL", 0xfe, Kind::None, 2),
    ("SMI", 0xff, Kind::Imm, 2),
];

/// A source line after the macros are expanded.
struct Line {
    number: usize,
    text: String,
}

fn err(line: &Line, msg: impl std::fmt::Display) -> String {
    format!("line {}: {msg}: {}", line.number, line.text.trim())
}

/// A macro: its parameters and its lines.
struct Macro {
    params: Vec<String>,
    body: Vec<String>,
}

/// Expands the macros, also those used inside macros.
fn expand(source: &str) -> Result<Vec<Line>, String> {
    let mut macros: HashMap<String, Macro> = HashMap::new();
    let mut plain = Vec::new();
    let lines: Vec<&str> = source.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let text = strip_comment(lines[i]);
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.first().map(|w| w.eq_ignore_ascii_case(".macro")) == Some(true) {
            let name = words
                .get(1)
                .ok_or(format!("line {}: a macro without a name", i + 1))?
                .to_ascii_uppercase();
            let rest = text.trim_start()[6..].trim_start()[words[1].len()..].to_string();
            let params = rest
                .split(',')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect();
            let mut body = Vec::new();
            i += 1;
            loop {
                let l = lines
                    .get(i)
                    .ok_or(format!("the macro {name} has no .endm"))?;
                if strip_comment(l).trim().eq_ignore_ascii_case(".endm") {
                    break;
                }
                body.push(l.to_string());
                i += 1;
            }
            macros.insert(name, Macro { params, body });
        } else {
            plain.push(Line {
                number: i + 1,
                text: lines[i].to_string(),
            });
        }
        i += 1;
    }
    let mut out = Vec::new();
    let mut uses = 0usize;
    for line in plain {
        expand_line(line, &macros, &mut uses, 0, &mut out)?;
    }
    Ok(out)
}

/// Adds a line to `out`, or the lines of the macro that it uses.
fn expand_line(
    line: Line,
    macros: &HashMap<String, Macro>,
    uses: &mut usize,
    depth: usize,
    out: &mut Vec<Line>,
) -> Result<(), String> {
    if depth > 16 {
        return Err(format!("line {}: macros nest too deep", line.number));
    }
    let text = strip_comment(&line.text);
    let (label, rest) = split_label(text);
    let mnemonic = rest.split_whitespace().next().unwrap_or("");
    let Some(m) = macros.get(&mnemonic.to_ascii_uppercase()) else {
        out.push(line);
        return Ok(());
    };
    let args = operands(&rest.trim_start()[mnemonic.len()..]);
    if args.len() != m.params.len() {
        return Err(format!(
            "line {}: {mnemonic} takes {} arguments",
            line.number,
            m.params.len()
        ));
    }
    *uses += 1;
    let this = *uses;
    if let Some(label) = label {
        out.push(Line {
            number: line.number,
            text: format!("{label}:"),
        });
    }
    // Longer names first, so that \ab is not taken for \a.
    let mut order: Vec<usize> = (0..m.params.len()).collect();
    order.sort_by_key(|&k| std::cmp::Reverse(m.params[k].len()));
    for b in &m.body {
        let mut t = b.replace("\\@", &format!("_{this}"));
        for &k in &order {
            t = t.replace(&format!("\\{}", m.params[k]), &args[k]);
        }
        expand_line(
            Line {
                number: line.number,
                text: t,
            },
            macros,
            uses,
            depth + 1,
            out,
        )?;
    }
    Ok(())
}

fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            ';' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// Splits `label: rest`.
fn split_label(text: &str) -> (Option<&str>, &str) {
    let t = text.trim_start();
    if let Some(p) = t.find(':') {
        let name = &t[..p];
        if !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        {
            return (Some(name), &t[p + 1..]);
        }
    }
    (None, t)
}

/// Evaluates an expression.
struct Eval<'a> {
    symbols: &'a HashMap<String, i64>,
    here: i64,
    /// Whether unknown symbols count as 0 (the first pass).
    lenient: bool,
}

impl Eval<'_> {
    fn eval(&self, text: &str) -> Result<i64, String> {
        let tokens = tokenize(text)?;
        let mut pos = 0;
        let v = self.binary(&tokens, &mut pos, 0)?;
        if pos != tokens.len() {
            return Err(format!("cannot read {text:?}"));
        }
        Ok(v)
    }

    fn binary(&self, t: &[String], pos: &mut usize, level: usize) -> Result<i64, String> {
        const LEVELS: &[&[&str]] = &[
            &["|"],
            &["^"],
            &["&"],
            &["<<", ">>"],
            &["+", "-"],
            &["*", "/"],
        ];
        if level == LEVELS.len() {
            return self.unary(t, pos);
        }
        let mut v = self.binary(t, pos, level + 1)?;
        while let Some(op) = t
            .get(*pos)
            .filter(|op| LEVELS[level].contains(&op.as_str()))
        {
            let op = op.clone();
            *pos += 1;
            let w = self.binary(t, pos, level + 1)?;
            v = match op.as_str() {
                "|" => v | w,
                "^" => v ^ w,
                "&" => v & w,
                "<<" => v << w,
                ">>" => v >> w,
                "+" => v + w,
                "-" => v - w,
                "*" => v * w,
                _ => {
                    if w == 0 {
                        return Err("division by 0".into());
                    }
                    v / w
                }
            };
        }
        Ok(v)
    }

    fn unary(&self, t: &[String], pos: &mut usize) -> Result<i64, String> {
        let tok = t.get(*pos).ok_or("an expression ends too early")?.clone();
        *pos += 1;
        match tok.as_str() {
            "-" => return Ok(-self.unary(t, pos)?),
            "~" => return Ok(!self.unary(t, pos)?),
            "(" => {
                let v = self.binary(t, pos, 0)?;
                if t.get(*pos).map(String::as_str) != Some(")") {
                    return Err("a ( without )".into());
                }
                *pos += 1;
                return Ok(v);
            }
            "$" => return Ok(self.here),
            _ => {}
        }
        let lower = tok.to_ascii_lowercase();
        if (lower == "lo" || lower == "hi") && t.get(*pos).map(String::as_str) == Some("(") {
            let v = self.unary(t, pos)?;
            return Ok(if lower == "lo" {
                v & 0xff
            } else {
                (v >> 8) & 0xff
            });
        }
        if let Some(c) = tok.strip_prefix('\'') {
            let c = c
                .strip_suffix('\'')
                .ok_or("a character without its closing quote")?;
            let mut chars = c.chars();
            return match (chars.next(), chars.next()) {
                (Some(ch), None) => Ok(ch as i64),
                _ => Err(format!("{tok} is not one character")),
            };
        }
        if tok.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return number(&tok);
        }
        match self.symbols.get(&tok) {
            Some(&v) => Ok(v),
            None if self.lenient => Ok(0),
            None => Err(format!("unknown symbol {tok}")),
        }
    }
}

fn number(tok: &str) -> Result<i64, String> {
    let lower = tok.to_ascii_lowercase();
    let r = if let Some(h) = lower.strip_prefix("0x") {
        i64::from_str_radix(h, 16)
    } else if let Some(h) = lower.strip_suffix('h') {
        i64::from_str_radix(h, 16)
    } else if let Some(b) = lower.strip_prefix("0b") {
        i64::from_str_radix(b, 2)
    } else {
        lower.parse()
    };
    r.map_err(|_| format!("{tok} is not a number"))
}

fn tokenize(text: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '\'' {
            let end = chars[i + 1..]
                .iter()
                .position(|&d| d == '\'')
                .ok_or("a character without its closing quote")?;
            out.push(chars[i..i + end + 2].iter().collect());
            i += end + 2;
        } else if c.is_alphanumeric() || c == '_' || c == '.' {
            let start = i;
            while i < chars.len()
                && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                i += 1;
            }
            out.push(chars[start..i].iter().collect());
        } else if (c == '<' || c == '>') && chars.get(i + 1) == Some(&c) {
            out.push(format!("{c}{c}"));
            i += 2;
        } else if "+-*/&|^~()$".contains(c) {
            out.push(c.to_string());
            i += 1;
        } else {
            return Err(format!("unexpected {c:?}"));
        }
    }
    Ok(out)
}

/// Reads a register: `R0` to `RF`, or an expression such as a symbol.
fn register(text: &str, ev: &Eval) -> Result<u8, String> {
    let t = text.trim().to_ascii_uppercase();
    let v = match t.strip_prefix('R').map(|r| u8::from_str_radix(r, 16)) {
        Some(Ok(v)) if t.len() == 2 => i64::from(v),
        _ => ev.eval(text)?,
    };
    if !(0..=15).contains(&v) {
        return Err(format!("{text} is not a register"));
    }
    Ok(v as u8)
}

/// Splits operands at commas outside quotes.
fn operands(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '\'' => {
                quoted = !quoted;
                cur.push(c);
            }
            ',' if !quoted => out.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// A value for one byte, -128 to 255.
fn byte(v: i64) -> Result<u8, String> {
    if (-128..=255).contains(&v) {
        Ok(v as u8)
    } else {
        Err(format!("{v} does not fit a byte"))
    }
}

/// Sets a symbol with `=` or `.equ`: in the first pass it must be new, and
/// in the second it must keep its value.
fn define(symbols: &mut HashMap<String, i64>, name: &str, v: i64, pass: u32) -> Result<(), String> {
    let old = symbols.insert(name.to_string(), v);
    if pass == 1 && old.is_some() {
        return Err(format!("{name} is defined twice"));
    }
    if pass == 2 && old != Some(v) {
        // A use before the definition read the value of the first pass.
        return Err(format!("{name} changed between the passes"));
    }
    Ok(())
}

/// The output of an assembly.
pub struct Output {
    /// The ROM image.
    pub image: Vec<u8>,
    /// The listing.
    pub listing: String,
    /// The symbols.
    pub symbols: HashMap<String, i64>,
}

/// Assembles `source` into an image of `size` bytes.
pub fn assemble(source: &str, size: usize) -> Result<Output, String> {
    let lines = expand(source)?;
    let mut symbols: HashMap<String, i64> = HashMap::new();
    // Pass 1 finds the labels; pass 2 makes the bytes.
    for pass in 1..=2 {
        let mut image = vec![0xffu8; size];
        let mut written = vec![false; size];
        let mut listing = String::new();
        let mut here: i64 = 0;
        for line in &lines {
            let text = strip_comment(&line.text);
            let (label, rest) = split_label(text);
            if let Some(label) = label {
                if pass == 1 && symbols.insert(label.to_string(), here).is_some() {
                    return Err(err(line, format!("{label} is defined twice")));
                }
                if pass == 2 && symbols.get(label) != Some(&here) {
                    // A forward symbol in .org, .align, .fill or = moved it.
                    return Err(err(line, format!("{label} moved between the passes")));
                }
            }
            let rest = rest.trim();
            if rest.is_empty() {
                continue;
            }
            let ev = Eval {
                symbols: &symbols,
                here,
                lenient: pass == 1,
            };
            // NAME = EXPR
            if let Some((name, expr)) = rest.split_once('=') {
                let name = name.trim();
                if name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    let v = ev.eval(expr).map_err(|e| err(line, e))?;
                    define(&mut symbols, name, v, pass).map_err(|e| err(line, e))?;
                    continue;
                }
            }
            let (word, args) = match rest.find(char::is_whitespace) {
                Some(p) => (&rest[..p], rest[p..].trim()),
                None => (rest, ""),
            };
            let word_up = word.to_ascii_uppercase();
            let ops = operands(args);
            let mut bytes: Vec<u8> = Vec::new();
            let mut cycles = 0;
            match word_up.as_str() {
                ".ORG" => {
                    here = ev.eval(args).map_err(|e| err(line, e))?;
                    continue;
                }
                ".ALIGN" => {
                    let n = ev
                        .eval(ops.first().map_or("", String::as_str))
                        .map_err(|e| err(line, e))?;
                    if n <= 0 || ops.len() > 2 {
                        return Err(err(line, "a bad alignment"));
                    }
                    let gap = (here + n - 1) / n * n - here;
                    match ops.get(1) {
                        // A fill byte, such as NOP, for code that runs into it.
                        Some(f) => {
                            let f = ev.eval(f).map_err(|e| err(line, e))?;
                            let f = if pass == 2 {
                                byte(f).map_err(|e| err(line, e))?
                            } else {
                                0
                            };
                            bytes = vec![f; gap as usize];
                        }
                        None => {
                            here += gap;
                            continue;
                        }
                    }
                }
                ".EQU" => {
                    if ops.len() != 2 {
                        return Err(err(line, ".equ takes a name and a value"));
                    }
                    let v = ev.eval(&ops[1]).map_err(|e| err(line, e))?;
                    define(&mut symbols, &ops[0], v, pass).map_err(|e| err(line, e))?;
                    continue;
                }
                ".ASSERT" => {
                    if ops.len() != 2 {
                        return Err(err(line, ".assert takes two values"));
                    }
                    if pass == 1 {
                        continue;
                    }
                    let a = ev.eval(&ops[0]).map_err(|e| err(line, e))?;
                    let b = ev.eval(&ops[1]).map_err(|e| err(line, e))?;
                    if a != b {
                        return Err(err(line, format!("{a:X}h is not {b:X}h")));
                    }
                    continue;
                }
                ".DB" => {
                    for o in &ops {
                        let v = ev.eval(o).map_err(|e| err(line, e))?;
                        if pass == 2 && !(-128..=255).contains(&v) {
                            return Err(err(line, format!("{v} does not fit a byte")));
                        }
                        bytes.push(v as u8);
                    }
                }
                ".DW" => {
                    for o in &ops {
                        let v = ev.eval(o).map_err(|e| err(line, e))?;
                        bytes.push((v >> 8) as u8);
                        bytes.push(v as u8);
                    }
                }
                ".FILL" => {
                    if ops.len() != 2 {
                        return Err(err(line, ".fill takes a count and a value"));
                    }
                    let n = ev.eval(&ops[0]).map_err(|e| err(line, e))?;
                    let v = ev.eval(&ops[1]).map_err(|e| err(line, e))?;
                    if n < 0 {
                        return Err(err(line, "a negative count"));
                    }
                    let v = if pass == 2 {
                        byte(v).map_err(|e| err(line, e))?
                    } else {
                        0
                    };
                    bytes = vec![v; n as usize];
                }
                _ => {
                    let &(_, op, kind, c) = OPS
                        .iter()
                        .find(|(n, _, k, _)| {
                            *n == word_up && (ops.is_empty() == (*k == Kind::None))
                        })
                        .or_else(|| OPS.iter().find(|(n, _, _, _)| *n == word_up))
                        .ok_or_else(|| err(line, format!("unknown instruction {word}")))?;
                    cycles = c;
                    let want = usize::from(kind != Kind::None);
                    if ops.len() != want {
                        return Err(err(line, format!("{word} takes {want} operands")));
                    }
                    match kind {
                        Kind::None => bytes.push(op),
                        Kind::Reg => {
                            bytes.push(op | register(&ops[0], &ev).map_err(|e| err(line, e))?)
                        }
                        Kind::RegNotZero => {
                            let r = register(&ops[0], &ev).map_err(|e| err(line, e))?;
                            if r == 0 {
                                return Err(err(line, "LDN R0 is IDL"));
                            }
                            bytes.push(op | r);
                        }
                        Kind::Port => {
                            let p = ev.eval(&ops[0]).map_err(|e| err(line, e))?;
                            if !(1..=7).contains(&p) {
                                return Err(err(line, "the port is 1 to 7"));
                            }
                            bytes.push(op | p as u8);
                        }
                        Kind::Imm => {
                            let v = ev.eval(&ops[0]).map_err(|e| err(line, e))?;
                            if pass == 2 && !(-128..=255).contains(&v) {
                                return Err(err(line, format!("{v} does not fit a byte")));
                            }
                            bytes.extend([op, v as u8]);
                        }
                        Kind::Short => {
                            let v = ev.eval(&ops[0]).map_err(|e| err(line, e))?;
                            if pass == 2 && (v >> 8) != ((here + 1) >> 8) {
                                return Err(err(
                                    line,
                                    format!("{v:04X}h is not in the page of the branch"),
                                ));
                            }
                            bytes.extend([op, v as u8]);
                        }
                        Kind::Long => {
                            let v = ev.eval(&ops[0]).map_err(|e| err(line, e))?;
                            bytes.extend([op, (v >> 8) as u8, v as u8]);
                        }
                    }
                }
            }
            if pass == 2 {
                let start = here as usize;
                if here < 0 || start + bytes.len() > size {
                    return Err(err(line, format!("{here:04X}h is outside the ROM")));
                }
                for (k, &b) in bytes.iter().enumerate() {
                    if written[start + k] {
                        return Err(err(line, format!("{:04X}h is written twice", start + k)));
                    }
                    written[start + k] = true;
                    image[start + k] = b;
                }
                let hex: Vec<String> = bytes.iter().take(4).map(|b| format!("{b:02X}")).collect();
                let cyc = if cycles > 0 {
                    cycles.to_string()
                } else {
                    String::new()
                };
                listing.push_str(&format!(
                    "{here:04X}  {:<12} {cyc:>2}  {}\n",
                    hex.join(" "),
                    line.text.trim_end()
                ));
            }
            here += bytes.len() as i64;
        }
        if pass == 2 {
            return Ok(Output {
                image,
                listing,
                symbols,
            });
        }
    }
    unreachable!()
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 3 || args.len() > 4 {
        return Err("usage: asm1802 IN.asm SIZE OUT.bin [LISTING.lst]".into());
    }
    let out = assemble(&fs::read_to_string(&args[0])?, args[1].parse()?)?;
    fs::write(&args[2], &out.image)?;
    if let Some(l) = args.get(3) {
        fs::write(l, &out.listing)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asm(s: &str) -> Vec<u8> {
        assemble(s, 16).unwrap().image
    }

    #[test]
    fn encodes_each_kind_of_operand() {
        let i = asm("start: LDI 12h\n GLO R3\n PHI 10\n OUT 2\n BR start\n LBR 0x0102\n NOP");
        assert_eq!(
            &i[..12],
            &[0xf8, 0x12, 0x83, 0xba, 0x62, 0x30, 0x00, 0xc0, 0x01, 0x02, 0xc4, 0xff]
        );
    }

    #[test]
    fn expands_macros_with_arguments_and_unique_labels() {
        let s = ".macro twice r, v\nl\\@: LDI \\v\n PLO \\r\n BR l\\@\n.endm\n twice R5, 7\n twice R6, 8";
        assert_eq!(
            &asm(s)[..10],
            &[0xf8, 7, 0xa5, 0x30, 0x00, 0xf8, 8, 0xa6, 0x30, 0x05]
        );
    }

    #[test]
    fn expands_a_macro_inside_a_macro() {
        let s =
            ".macro one v\n LDI \\v\n.endm\n.macro two a, b\n one \\a\n one \\b\n.endm\n two 1, 2";
        assert_eq!(&asm(s)[..4], &[0xf8, 1, 0xf8, 2]);
    }

    #[test]
    fn evaluates_expressions_and_symbols() {
        let i = asm("N = 3\n.db N * 2 + 1, hi(0x1234), lo(0x1234), 'A', 1 << 4 | 1\n.dw $");
        assert_eq!(&i[..7], &[7, 0x12, 0x34, 0x41, 0x11, 0x00, 0x05]);
    }

    #[test]
    fn refuses_a_short_branch_to_another_page() {
        let e = assemble(".org 0xfe\n BR 0x200", 1024).err().unwrap();
        assert!(e.contains("page"), "{e}");
    }

    #[test]
    fn refuses_bytes_written_twice() {
        assert!(assemble(".db 1\n.org 0\n.db 2", 16).is_err());
    }

    #[test]
    fn takes_a_symbol_for_a_register() {
        assert_eq!(&asm("PTR = 5\n GLO PTR\n PHI r6")[..2], &[0x85, 0xb6]);
    }

    #[test]
    fn aligns_with_or_without_a_fill() {
        assert_eq!(
            &asm(".db 1\n.align 4\n.db 2\n.align 4, 0C4h\n.db 3")[..9],
            &[1, 0xff, 0xff, 0xff, 2, 0xc4, 0xc4, 0xc4, 3]
        );
    }

    #[test]
    fn refuses_a_symbol_defined_twice() {
        assert!(assemble("N = 1\nN = 2", 16).is_err());
        assert!(assemble("x: .db 1\nx = 2", 16).is_err());
        assert!(assemble(".equ N, 1\n.equ N, 2", 16).is_err());
    }

    #[test]
    fn refuses_a_symbol_that_changes_between_the_passes() {
        assert!(assemble(".db N\nN = later\nlater: .db 1", 16).is_err());
    }

    #[test]
    fn takes_forward_symbols_in_fills_and_assertions() {
        let i = assemble(
            ".fill 2, later - 200\n.assert 10 / later, 0\n.org 250\nlater:",
            256,
        )
        .unwrap()
        .image;
        assert_eq!(&i[..2], &[50, 50]);
    }

    #[test]
    fn refuses_a_label_that_moves_between_the_passes() {
        assert!(assemble(".org later\nhere: .db 1\nlater = 4", 16).is_err());
    }

    #[test]
    fn refuses_a_fill_that_does_not_fit_a_byte() {
        assert!(assemble(".fill 2, 300", 16).is_err());
        assert!(assemble(".db 1\n.align 4, 300", 16).is_err());
    }

    #[test]
    fn checks_assertions() {
        assert!(assemble("a: .db 1\n.assert $, 1", 16).is_ok());
        assert!(assemble("a: .db 1\n.assert $, 2", 16).is_err());
    }

    #[test]
    fn passes_quoted_commas_to_macros() {
        let s = ".macro two a, b\n .db \\a, \\b\n.endm\n two ',', 3";
        assert_eq!(&asm(s)[..2], &[b',', 3]);
    }

    #[test]
    fn lists_the_cycles() {
        let l = assemble(" LDI 1\n LBR 0", 16).unwrap().listing;
        assert!(l.lines().next().unwrap().contains(" 2 "), "{l}");
        assert!(l.lines().nth(1).unwrap().contains(" 3 "), "{l}");
    }
}
