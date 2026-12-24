//! The setup language, Level 1 (RFC 0004). It builds the same value tree and line map as the TOML reader, so one
//! checker and one compiler serve both. It checks shapes only; names and ranges are the shared checker's.
use super::{Doc, Error, Part, Result, line};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// A character a reader cannot see, or one that reorders the text.
fn hidden(c: char) -> bool {
    matches!(c, '\0'..='\x1f' | '\u{7f}'..='\u{9f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Text from a setup file as a message may show it: at most 40 characters, with hidden characters escaped.
pub fn shown(text: &str) -> String {
    let mut out = String::new();
    let mut len = 0;
    for c in text.chars() {
        let part = if hidden(c) || c == '\u{feff}' {
            format!("\\u{:04x}", u32::from(c))
        } else {
            c.into()
        };
        len += part.chars().count();
        if len > 40 {
            break;
        }
        out += &part;
    }
    out
}

/// A code and its message, before the line is known.
type Fail = (&'static str, String);
type Step<T> = std::result::Result<T, Fail>;

enum Token<'a> {
    Word(&'a str),
    Int(&'a str),
    Dec(&'a str),
    Str(String),
}
use Token::{Dec, Int, Str, Word};

impl Token<'_> {
    fn text(&self) -> &str {
        match self {
            Word(s) | Int(s) | Dec(s) => s,
            Str(s) => s,
        }
    }
    fn is(&self, keyword: &str) -> bool {
        matches!(self, Word(s) if *s == keyword)
    }
}

fn is_word(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// `Some(true)` for a decimal, `Some(false)` for an integer.
fn number(s: &str) -> Option<bool> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let body = s.strip_prefix('-').unwrap_or(s);
    let (mantissa, exponent) = match body.split_once('e') {
        Some((m, e)) => (m, Some(e)),
        None => (body, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (mantissa, None),
    };
    if !digits(whole)
        || (whole.len() > 1 && whole.starts_with('0'))
        || fraction.is_some_and(|f| !digits(f))
        || exponent.is_some_and(|e| !digits(e.strip_prefix('-').unwrap_or(e)))
    {
        return None;
    }
    let decimal = fraction.is_some() || exponent.is_some();
    (decimal || s != "-0").then_some(decimal)
}

fn bad_text(message: impl Into<String>) -> Fail {
    ("SP0102", message.into())
}
fn bad_line(message: impl Into<String>) -> Fail {
    ("SP0103", message.into())
}
fn unknown(message: impl Into<String>) -> Fail {
    ("SP0002", message.into())
}

fn bare(s: &str) -> Step<Token<'_>> {
    if is_word(s) {
        return Ok(Word(s));
    }
    if let Some(decimal) = number(s) {
        return Ok(if decimal { Dec(s) } else { Int(s) });
    }
    let text = shown(s);
    if !s.starts_with(|c: char| c.is_ascii_digit() || "-+.".contains(c)) {
        return Err(bad_text(format!("{text} is not a word.")));
    }
    Err(bad_text(match meant(s) {
        Some(plain) => format!("{text} is not a number. Write {plain}."),
        None => format!("{text} is not a number."),
    }))
}

/// The number a mistyped one means, only where it has one reading and a message can show all of it.
fn meant(s: &str) -> Option<String> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (sign, body) = s.split_at(usize::from(s.starts_with('-')));
    let plain = if let Some(rest) = s.strip_prefix('+') {
        rest.into()
    } else if s.contains(',') {
        // Only groups of three digits after one to three: `0,9` and `1,23` may be decimals.
        let mut groups = body.split_once('.').map_or(body, |(w, _)| w).split(',');
        let lead = groups.next()?;
        let grouped = lead.len() <= 3
            && digits(lead)
            && !lead.starts_with('0')
            && groups.all(|g| g.len() == 3 && digits(g));
        grouped.then(|| s.replace(',', ""))?
    } else if s.contains('_') {
        let between = s.split('_').all(|g| {
            g.starts_with(|c: char| c.is_ascii_digit()) && g.ends_with(|c: char| c.is_ascii_digit())
        });
        between.then(|| s.replace('_', ""))?
    } else if digits(body) && body.starts_with('0') {
        let trimmed = body.trim_start_matches('0');
        format!("{sign}{}", if trimmed.is_empty() { "0" } else { trimmed })
    } else {
        return None;
    };
    (plain.len() <= 40 && number(&plain).is_some()).then_some(plain)
}

/// Reads the string that starts after its opening quote; returns it and the number of bytes read.
fn string(s: &str) -> Step<(String, usize)> {
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Ok((out, at + 1)),
            '\\' => match chars.next() {
                Some((_, c @ ('"' | '\\'))) => out.push(c),
                Some((_, 'u')) => {
                    let mut code = 0;
                    for _ in 0..4 {
                        let digit = chars
                            .next()
                            .and_then(|(_, c)| c.to_digit(16).filter(|_| !c.is_ascii_uppercase()))
                            .ok_or_else(|| bad_text("\\u needs four lowercase hex digits."))?;
                        code = code * 16 + digit;
                    }
                    out.push(
                        char::from_u32(code)
                            .filter(|&c| hidden(c))
                            .ok_or_else(|| bad_text("\\u is only for hidden characters."))?,
                    );
                }
                _ => return Err(bad_text("Unknown escape in a string.")),
            },
            c if hidden(c) => return Err(bad_text("A hidden character needs a \\u escape.")),
            c => out.push(c),
        }
    }
    Err(bad_text("A string has no closing quote."))
}

fn tokens(line: &str) -> Step<Vec<Token<'_>>> {
    let hidden_text = || bad_text("The line has a hidden character.");
    let mut out = Vec::new();
    let mut rest = line;
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        if rest.is_empty() {
            return Ok(out);
        }
        if let Some(comment) = rest.strip_prefix('#') {
            if comment.chars().any(|c| c != '\t' && hidden(c)) {
                return Err(hidden_text());
            }
            return Ok(out);
        }
        let used = if let Some(body) = rest.strip_prefix('"') {
            let (text, used) = string(body)?;
            out.push(Str(text));
            used + 1
        } else {
            let end = rest.find([' ', '\t', '#', '"']).unwrap_or(rest.len());
            if rest[..end].chars().any(hidden) {
                return Err(hidden_text());
            }
            out.push(bare(&rest[..end])?);
            end
        };
        let quoted = matches!(out.last(), Some(Str(_)));
        rest = &rest[used..];
        if !(rest.is_empty() || rest.starts_with([' ', '\t', '#']))
            && (quoted || rest.starts_with('"'))
        {
            return Err(bad_line("Put a space between two words."));
        }
    }
}

/// A word, or a quoted name that could not be a word.
fn unquoted(t: &Token) -> Step<()> {
    match t {
        Str(s) if is_word(s) => {
            let name = shown(s);
            Err(bad_line(format!("{name} needs no quotes. Write {name}.")))
        }
        _ => Ok(()),
    }
}

/// The name of an option or a parameter.
fn key<'t>(t: &'t Token) -> Step<&'t str> {
    unquoted(t)?;
    match t {
        Int(s) | Dec(s) => Err(bad_line(format!("{} is not a name.", shown(s)))),
        _ => Ok(t.text()),
    }
}

/// A number, string or boolean, for the shared checker to type.
fn value(t: &Token) -> Step<Value> {
    Ok(match t {
        Str(s) => json!(s),
        Word("true") => json!(true),
        Word("false") => json!(false),
        Word(s) => return Err(bad_line(format!("{} is not a value.", shown(s)))),
        Int(s) => s
            .parse::<i64>()
            .map(Value::from)
            .or_else(|_| s.parse::<u64>().map(Value::from))
            .map_err(|_| ("SP0030", format!("{} is out of range.", shown(s))))?,
        Dec(s) => s
            .parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .map(Value::from)
            .ok_or_else(|| ("SP0047", format!("{} is not finite.", shown(s))))?,
    })
}

/// A value in a place for a signed integer.
fn integer(t: &Token) -> Step<Value> {
    let v = value(t)?;
    if v.is_u64() && !v.is_i64() {
        return Err(("SP0030", format!("{} is out of range.", shown(t.text()))));
    }
    Ok(v)
}

/// A name. A number stays a number, so the shared checker refuses its type.
fn name(t: &Token) -> Step<Value> {
    unquoted(t)?;
    match t {
        Word(s) => Ok(json!(s)),
        _ => value(t),
    }
}

fn insert(map: &mut Map<String, Value>, k: &str, v: Value) -> Step<()> {
    if map.contains_key(k) {
        return Err(("SP0104", format!("{} appears twice.", shown(k))));
    }
    map.insert(k.into(), v);
    Ok(())
}

/// The part that a line belongs to.
fn part_of(word: &str) -> Option<&'static str> {
    Some(match word {
        "input" | "simulate" | "matches_per_season" | "cases_per_season" => "habitat",
        "gene" => "seed",
        "must" | "less" | "more" | "population" | "baseline" => "thrive",
        "parents_top_pct" | "mutate_pct" | "mutate_step_pct" | "mix_from_parents" => "breed",
        "project_seed" | "seasons" | "mode" => "run",
        _ => return None,
    })
}

fn example(part: &str) -> &'static str {
    match part {
        "habitat" => "input my_cases",
        "seed" => "gene size of each item from 0 to 9",
        "thrive" => "baseline \"examples/baseline_cards.toml\"",
        "breed" => "mutate_pct 1",
        "run" => "seasons 100",
        _ => "habitat my_game",
    }
}

#[derive(Default)]
struct Parser {
    data: Map<String, Value>,
    lines: BTreeMap<Vec<Part>, usize>,
    part: &'static str,
    number: usize,
    must_none: bool,
}

impl Parser {
    fn mark(&mut self, path: &[&str]) {
        let path = path.iter().map(|k| Part::Key((*k).into())).collect();
        self.lines.entry(path).or_insert(self.number);
    }

    fn open(&mut self, part: &'static str, table: Value) -> Step<()> {
        insert(&mut self.data, part, table)?;
        self.part = part;
        self.mark(&[part]);
        Ok(())
    }

    /// Appends one `gene`, `must`, `less` or `more` line to its list.
    fn push(&mut self, part: &str, list: &str, entry: Map<String, Value>) {
        self.mark(&[part, list]);
        let array = &mut self.data[part][list];
        if array.is_null() {
            *array = json!([]);
        }
        let array = array.as_array_mut().expect("a list the parser made");
        let path = vec![
            Part::Key(part.into()),
            Part::Key(list.into()),
            Part::Index(array.len()),
        ];
        array.push(entry.into());
        self.lines.insert(path, self.number);
    }

    fn line(&mut self, t: &[Token]) -> Step<()> {
        let Some((first, rest)) = t.split_first() else {
            return Ok(());
        };
        if let Str(_) = first {
            return Err(bad_line("A line starts with a bare word."));
        }
        let word = first.text();
        let shape = |form: &str| bad_line(format!("Write this line as: {form}."));
        match word {
            "habitat" | "seed" => {
                let [n] = rest else {
                    return Err(shape(&format!("{word} my_name")));
                };
                let (part, table) = if word == "seed" {
                    ("seed", json!({"name": name(n)?, "genes": []}))
                } else {
                    ("habitat", json!({"name": name(n)?}))
                };
                self.open(part, table)
            }
            "thrive" | "breed" | "run" => {
                if !rest.is_empty() {
                    return Err(bad_line(format!("{word} stands alone on its line.")));
                }
                let part = match word {
                    "thrive" => "thrive",
                    "breed" => "breed",
                    _ => "run",
                };
                self.open(part, json!({}))
            }
            "niches" => match rest {
                [by, n] if by.is("by") => self.open("niches", json!({"by": name(n)?})),
                _ => Err(shape("niches by my_tag")),
            },
            "fossil" => match rest {
                [every, n] if every.is("every") => self.open("fossil", json!({"every": name(n)?})),
                _ => Err(shape("fossil every patch")),
            },
            _ => {
                let Some(part) = part_of(word).filter(|p| *p == self.part) else {
                    let ended = matches!(self.part, "niches" | "fossil");
                    let what = if part_of(word).is_some() && ended {
                        format!("{word} does not fit.")
                    } else if part_of(word).is_some() {
                        format!("{word} is in the wrong part.")
                    } else {
                        format!("unknown word {}.", shown(word))
                    };
                    let hint = match self.part {
                        "niches" | "fossil" => format!("{} takes no more lines.", self.part),
                        open => format!("Example: {}.", example(open)),
                    };
                    return Err(unknown(format!("{what} {hint}")));
                };
                match word {
                    "gene" => self.gene(rest),
                    "must" => self.must(rest),
                    "less" | "more" => self.score(word, rest),
                    _ => self.setting(part, word, rest),
                }
            }
        }
    }

    /// A line with one key and one value.
    fn setting(&mut self, part: &str, word: &str, rest: &[Token]) -> Step<()> {
        let [t] = rest else {
            return Err(bad_line(format!("{word} takes one value.")));
        };
        let v = match word {
            "input" | "simulate" | "mode" => name(t)?,
            "baseline" => match t {
                Word(_) => return Err(bad_line("baseline needs a quoted path.")),
                _ => value(t)?,
            },
            "project_seed" => match t {
                Str(_) => return Err(("SP0011", "project_seed: write it without quotes.".into())),
                _ => value(t)?,
            },
            _ => integer(t)?,
        };
        let table = self.data[part].as_object_mut().expect("an open part");
        insert(table, word, v)?;
        self.mark(&[part, word]);
        Ok(())
    }

    fn gene(&mut self, rest: &[Token]) -> Step<()> {
        match rest {
            [n, of, each, kind, from, min, to, max]
                if of.is("of") && each.is("each") && from.is("from") && to.is("to") =>
            {
                let entry = [
                    ("name", name(n)?),
                    ("each", name(kind)?),
                    ("min", integer(min)?),
                    ("max", integer(max)?),
                ];
                let entry = entry.into_iter().map(|(k, v)| (k.into(), v)).collect();
                self.push("seed", "genes", entry);
                Ok(())
            }
            _ => Err(bad_line("Write: gene NAME of each KIND from 0 to 9.")),
        }
    }

    fn must(&mut self, rest: &[Token]) -> Step<()> {
        let alone = || bad_line("must none stands alone.");
        let listed = !self.data["thrive"]["must"].is_null();
        if self.must_none {
            return Err(alone());
        }
        let (form, rest) = match rest {
            [none] if none.is("none") => {
                if listed {
                    return Err(alone());
                }
                self.must_none = true;
                self.mark(&["thrive", "must"]);
                self.data["thrive"]["must"] = json!([]);
                return Ok(());
            }
            [form, rest @ ..] if form.is("check") || form.is("measure") => (form.text(), rest),
            [other, ..] if !other.is("none") => {
                return Err(bad_line(format!(
                    "{} is not a must form. Example: must check my_check.",
                    shown(other.text())
                )));
            }
            _ => return Err(bad_line("Write: must check my_check.")),
        };
        let Some((selected, pairs)) = rest.split_first() else {
            return Err(bad_line(format!("must {form} needs a name.")));
        };
        let mut entry = Map::new();
        entry.insert(form.into(), name(selected)?);
        for pair in pairs.chunks(2) {
            let k = key(&pair[0])?;
            if form == "measure" && !matches!(k, "at_least" | "at_most") {
                return Err(unknown(format!("unknown word {}.", shown(k))));
            }
            let [_, v] = pair else {
                return Err(bad_line(format!("{} needs a value.", shown(k))));
            };
            // A parameter named `measure` reaches the checker, which knows no such parameter.
            let v = match v {
                Word(s) if k == "measure" => json!(s),
                _ => value(v)?,
            };
            insert(&mut entry, k, v)?;
        }
        self.push("thrive", "must", entry);
        Ok(())
    }

    fn score(&mut self, list: &str, rest: &[Token]) -> Step<()> {
        let Some((measure, pairs)) = rest.split_first() else {
            return Err(bad_line(format!("{list} needs a name.")));
        };
        let mut entry = Map::new();
        entry.insert("measure".into(), name(measure)?);
        for pair in pairs.chunks(2) {
            let k = key(&pair[0])?;
            if !matches!(k, "weight" | "scale" | "scope") {
                return Err(unknown(format!("unknown word {}.", shown(k))));
            }
            let [_, v] = pair else {
                return Err(bad_line(format!("{k} needs a value.")));
            };
            let v = if k == "scope" { name(v)? } else { value(v)? };
            insert(&mut entry, k, v)?;
        }
        self.push("thrive", list, entry);
        Ok(())
    }
}

/// One pass over the file. It stops at the first error.
pub(super) fn parse(bytes: &[u8]) -> Result<Doc> {
    let text = std::str::from_utf8(bytes).map_err(|e| Error {
        line: line(bytes, e.valid_up_to()),
        code: "SP0008",
        message: "The file is not UTF-8.".into(),
    })?;
    let mut parser = Parser::default();
    let mut content = false;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (i, raw) in text.split_inclusive('\n').enumerate() {
        let body = raw
            .strip_suffix('\n')
            .map_or(raw, |l| l.strip_suffix('\r').unwrap_or(l));
        parser.number = i + 1;
        let start = body.trim_start_matches([' ', '\t']);
        let toml = !content && start.starts_with('[');
        content |= !start.is_empty() && !start.starts_with('#');
        let step = if toml {
            Err(("SP0105", "this is TOML. Name the file .toml.".into()))
        } else {
            tokens(body).and_then(|t| parser.line(&t))
        };
        step.map_err(|(code, message)| Error {
            line: i + 1,
            code,
            message,
        })?;
    }
    Ok(Doc {
        data: parser.data.into(),
        lines: parser.lines,
        language: true,
    })
}

/// The shared checker names a TOML path. For a language file, say the same with the words on the line.
pub(super) fn words(data: &Value, loc: &[Part], code: &str, msg: &str) -> String {
    let keys: Vec<&str> = loc
        .iter()
        .map(|p| match p {
            Part::Key(k) => k.as_str(),
            Part::Index(_) => "",
        })
        .collect();
    let subject = |n: usize| -> String {
        match keys[..n] {
            [] => "file".into(),
            ["niches", "by"] => "niches by".into(),
            ["fossil", "every"] => "fossil every".into(),
            [part] | [part @ ("habitat" | "seed"), "name"] => part.into(),
            ["seed", "genes"] => "seed".into(),
            ["seed", "genes", _] | ["seed", "genes", _, "name"] => "gene".into(),
            ["seed", "genes", _, "min"] => "from".into(),
            ["seed", "genes", _, "max"] => "to".into(),
            ["seed", "genes", _, "each"] => "of each".into(),
            ["thrive", list @ ("less" | "more"), _] => list.into(),
            ["thrive", list @ ("less" | "more"), _, "measure"] => list.into(),
            ["thrive", "must", _] | ["thrive", "must", _, "check" | "measure"] => {
                let Part::Index(i) = loc[2] else {
                    return "must".into();
                };
                let check = data["thrive"]["must"][i].get("check").is_some();
                match keys[..n] {
                    // A parameter named `measure`.
                    [.., "measure"] if check => "measure".into(),
                    _ if check => "must check".into(),
                    _ => "must measure".into(),
                }
            }
            _ => shown(keys[n - 1]),
        }
    };
    let here = subject(keys.len());
    match code {
        "SP0012" if keys.len() == 1 => format!("there is no {here} line"),
        "SP0012" => format!("{} has no {here}", subject(keys.len() - 1)),
        "SP0028" => "habitat has no matches_per_season or cases_per_season".into(),
        "SP0034" => "seed has no gene".into(),
        "SP0035" => "thrive has no less or more".into(),
        "SP0040" => format!("{here} lacks a parameter"),
        "SP0044" => format!("{here} needs one of at_least and at_most"),
        "SP0066" => {
            let Part::Index(i) = loc[2] else {
                return format!("{here}: {msg}");
            };
            let gene = &data["seed"]["genes"][i];
            let path = format!(
                "{}.{}",
                gene["each"].as_str().unwrap_or_default(),
                gene["name"].as_str().unwrap_or_default()
            );
            format!("unsupported number-tuning gene or range: {}", shown(&path))
        }
        _ => {
            let msg = match msg {
                "expected int" | "expected seed" => "expected a whole number",
                "expected float" | "expected float?" => "expected a number",
                "expected str" | "expected str?" => "expected a name or quoted text",
                "expected int?" => "expected a whole number",
                other => other,
            };
            format!("{here}: {msg}")
        }
    }
}
