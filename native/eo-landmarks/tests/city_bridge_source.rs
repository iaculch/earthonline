//! No dimension is typed into the generators of a city's landmark set of
//! its own data (`src/city_set.rs`, `src/arch_bridge.rs`): a length has to
//! come from the landmarks file, from the street-standards table through
//! `eo_data::CaStandards`, or from the ground the caller hands in.
//!
//! Held here on the source's tokens, as `scripts/world-data/tests/
//! test_landmarks.py` holds the builder's Python:
//!
//! * no float literal at all;
//! * no integer literal but a structural one (none, one, a pair, three, and
//!   10 / 100 / 1000 for a unit);
//! * a hex literal only as the argument of `srgb_hex(`: a colour, which is
//!   typed and says so, never a length.
//!
//! Comments and string literals are not code and are skipped.
//!
//!   cargo test --release -p eo-landmarks --test city_bridge_source -- --nocapture

const FILES: [&str; 2] = ["src/city_set.rs", "src/arch_bridge.rs"];
/// The same structural integers the builder's Python is held to.
const STRUCTURAL: [&str; 7] = ["0", "1", "2", "3", "10", "100", "1000"];
const SUFFIXES: [&str; 14] = ["u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32", "f64"];

/// The source with its comments and its string and char literals blanked.
fn code_of(src: &str) -> String {
    let b: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            let mut depth = 1;
            i += 2;
            while i < b.len() && depth > 0 {
                if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                } else {
                    out.push(if b[i] == '\n' { '\n' } else { ' ' });
                    i += 1;
                }
            }
        } else if c == '"' {
            out.push(' ');
            i += 1;
            while i < b.len() && b[i] != '"' {
                if b[i] == '\\' {
                    i += 1;
                }
                out.push(if b[i] == '\n' { '\n' } else { ' ' });
                i += 1;
            }
            i += 1;
        } else if c == '\'' && (b.get(i + 2) == Some(&'\'') || (b.get(i + 1) == Some(&'\\') && b.get(i + 3) == Some(&'\''))) {
            let n = if b[i + 1] == '\\' { 4 } else { 3 };
            out.push_str(&" ".repeat(n));
            i += n;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Every number literal of the code: (line, text, what stands just before it).
fn numbers(code: &str) -> Vec<(usize, String, String)> {
    let b: Vec<char> = code.chars().collect();
    let mut out = vec![];
    let (mut i, mut line) = (0, 1);
    while i < b.len() {
        if b[i] == '\n' {
            line += 1;
        }
        let starts = b[i].is_ascii_digit() && (i == 0 || !(b[i - 1].is_alphanumeric() || b[i - 1] == '_'));
        if !starts {
            i += 1;
            continue;
        }
        let from = i;
        let tuple_field = i > 0 && b[i - 1] == '.' && i > 1 && (b[i - 2].is_alphanumeric() || b[i - 2] == '_' || b[i - 2] == ')' || b[i - 2] == ']');
        while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
            i += 1;
        }
        // a fraction: a dot followed by a digit (not a range `..`, not a method call), unless this is a tuple field.
        if !tuple_field && i + 1 < b.len() && b[i] == '.' && b[i + 1].is_ascii_digit() {
            i += 1;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_') {
                i += 1;
            }
        } else if !tuple_field && i < b.len() && b[i] == '.' && b.get(i + 1).is_none_or(|c| !(c.is_alphabetic() || *c == '_' || *c == '.')) {
            i += 1; // `1.` is a float too
        }
        let before: String = b[from.saturating_sub(9)..from].iter().collect();
        out.push((line, b[from..i].iter().collect(), before));
    }
    out
}

fn verdict(text: &str, before: &str) -> Result<(), &'static str> {
    if text.starts_with("0x") || text.starts_with("0X") {
        return if before.ends_with("srgb_hex(") { Ok(()) } else { Err("a hex literal that is not a colour") };
    }
    let mut digits = text.replace('_', "");
    for s in SUFFIXES {
        if let Some(d) = digits.strip_suffix(s) {
            if s.starts_with('f') {
                return Err("a float literal");
            }
            digits = d.to_string();
            break;
        }
    }
    if digits.contains('.') || digits.contains(['e', 'E']) {
        return Err("a float literal");
    }
    if !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err("a literal this test cannot read");
    }
    if STRUCTURAL.contains(&digits.as_str()) { Ok(()) } else { Err("an integer that is not structural") }
}

#[test]
fn the_scanner_reads_literals_as_rust_does() {
    let got = |src: &str| numbers(&code_of(src)).into_iter().map(|(_, t, b)| (t.clone(), verdict(&t, &b).is_ok())).collect::<Vec<_>>();
    let s = |v: &[(&str, bool)]| v.iter().map(|(t, ok)| (t.to_string(), *ok)).collect::<Vec<_>>();
    assert_eq!(got("let a = 0.5;"), s(&[("0.5", false)]));
    assert_eq!(got("let a = 2.0_f64 + 1e3 + 7 + 1.;"), s(&[("2.0_f64", false), ("1e3", false), ("7", false), ("1.", false)]));
    assert_eq!(got("let a = 1f64; let b = 3u8 as f64;"), s(&[("1f64", false), ("3u8", true)]));
    assert_eq!(got("x.0 + y.1.max(z[2]) + (a, b).1 + v[3].0"), s(&[("0", true), ("1", true), ("2", true), ("1", true), ("3", true), ("0", true)]));
    assert_eq!(got("for k in 0..3 { f64::from(1000u16); x2 + u32::MAX }"), s(&[("0", true), ("3", true), ("1000u16", true)]));
    assert_eq!(got("srgb_hex(0x7d8387) + mask(0xff)"), s(&[("0x7d8387", true), ("0xff", false)]));
    assert_eq!(got("// 8 m wide\n/* 4.5 */ let a = \"1.5 m\"; let c = '7';"), s(&[]));
    assert_eq!(got("let a = 12; let b = 0.61;"), s(&[("12", false), ("0.61", false)]));
}

#[test]
fn the_city_landmark_generators_hold_no_typed_dimension() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut bad = vec![];
    for file in FILES {
        let src = std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let found = numbers(&code_of(&src));
        let (mut hex, mut structural) = (0, 0);
        for (line, text, before) in &found {
            match verdict(text, before) {
                Ok(()) if text.starts_with("0x") => hex += 1,
                Ok(()) => structural += 1,
                Err(why) => bad.push(format!("{file}:{line}: {text}: {why}")),
            }
        }
        println!("{file}: {} number literals: {structural} structural integers, {hex} colours, {} refused", found.len(), found.len() - structural - hex);
        assert!(structural > 0, "{file}: the scanner found no literal at all");
    }
    assert!(bad.is_empty(), "typed numbers in a city landmark generator:\n{}", bad.join("\n"));
}
