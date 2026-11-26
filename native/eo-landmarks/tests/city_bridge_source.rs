//! What is typed into the generators of a city's landmark set of its own
//! data (`src/city_set.rs`, `src/arch_bridge.rs`, `src/shells.rs`, `src/quay.rs`), held on the source's
//! tokens. A figure of a landmark (a level, a width, a position) has to
//! come from the landmarks file, from the street-standards table through
//! `eo_data::CaStandards`, or from the ground the caller hands in. So:
//!
//! * no float literal at all;
//! * no integer literal but none, one, a pair or three (a triangle, three
//!   points of a parabola, x y z), except in the initialiser of a named
//!   constant listed in `CONSTANTS` below;
//! * every `const` of the files is listed in `CONSTANTS`, as
//!   structural or as a TYPED RULE (a figure of the files' author, from no
//!   source: a tolerance, a lift, a step). The typed rules are printed and
//!   their set is asserted, so a new one cannot arrive unlisted;
//! * a hex literal only as the argument of `srgb_hex(`: a colour, which is
//!   typed and says so, never a length.
//!
//! What this cannot see: a ratio written in an expression out of
//! structural integers (`TWO * TWO * width`). The files' rule is that such
//! a ratio is a named constant; this test holds the constants, not the
//! expressions. It is not a proof that nothing is typed: the typed rules
//! exist, and are these.
//!
//! Comments and string literals are not code and are skipped.
//!
//!   cargo test --release -p eo-landmarks --test city_bridge_source -- --nocapture

const FILES: [&str; 4] = ["src/city_set.rs", "src/arch_bridge.rs", "src/shells.rs", "src/quay.rs"];
/// None, one, a pair, three.
const STRUCTURAL: [&str; 4] = ["0", "1", "2", "3"];
/// Every constant of the files: (file, name, whether it is a typed rule, what it is).
const CONSTANTS: [(&str, &str, bool, &str); 27] = [
    ("src/city_set.rs", "VERSION", false, "the file version read"),
    ("src/city_set.rs", "CM_A_METRE", true, "the file's ground samples agree with the ground to a centimetre"),
    ("src/city_set.rs", "MS_A_SECOND", false, "a unit"),
    ("src/city_set.rs", "QUAY_POINT", false, "the figures of a quay edge point: x, z, crest, foot"),
    ("src/arch_bridge.rs", "ZERO", false, "none"),
    ("src/arch_bridge.rs", "ONE", false, "one"),
    ("src/arch_bridge.rs", "TWO", false, "a pair"),
    ("src/arch_bridge.rs", "HALF", false, "one of a pair"),
    ("src/arch_bridge.rs", "CM", true, "a centimetre: the precision of the file's plan figures, used as a tolerance"),
    ("src/arch_bridge.rs", "PAINT_LIFT", true, "the lines lie two centimetres over the deck top"),
    ("src/arch_bridge.rs", "FAR_STEPS", true, "the far model's sections are ten lanes apart"),
    ("src/arch_bridge.rs", "MIN_DECK_BARRIERS", true, "no barrier on a section narrower than four barrier widths"),
    ("src/arch_bridge.rs", "MS_A_SECOND", false, "a unit"),
    ("src/arch_bridge.rs", "UP", false, "a direction"),
    ("src/arch_bridge.rs", "DOWN", false, "a direction"),
    ("src/shells.rs", "ZERO", false, "none"),
    ("src/shells.rs", "ONE", false, "one"),
    ("src/shells.rs", "TWO", false, "a pair"),
    ("src/shells.rs", "CM", true, "a centimetre: the precision of the file's plan figures; a ring's earcut fills its area to a square centimetre"),
    ("src/shells.rs", "FAR_STEPS", true, "the far model's facets are at most ten lanes wide"),
    ("src/shells.rs", "MS_A_SECOND", false, "a unit"),
    ("src/quay.rs", "ZERO", false, "none"),
    ("src/quay.rs", "ONE", false, "one"),
    ("src/quay.rs", "TWO", false, "a pair"),
    ("src/quay.rs", "CM", true, "a centimetre: the precision of the file's plan figures; a pier outline's earcut fills its area to a square centimetre"),
    ("src/quay.rs", "MS_A_SECOND", false, "a unit"),
    ("src/quay.rs", "WALL_HELD", true, "the wall held out, none built (fix round of step s6): words, no number"),
];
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
    if STRUCTURAL.contains(&digits.as_str()) { Ok(()) } else { Err(NOT_STRUCTURAL) }
}

const NOT_STRUCTURAL: &str = "an integer that is not structural, outside a listed constant";

/// The constants of the code: (name, first line, last line of the item).
fn constants(code: &str) -> Vec<(String, usize, usize)> {
    let lines: Vec<&str> = code.lines().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim_start();
        let t = t.strip_prefix("pub(crate) ").or_else(|| t.strip_prefix("pub ")).unwrap_or(t);
        if let Some(rest) = t.strip_prefix("const ").filter(|r| !r.starts_with("fn ")) {
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            // the item ends at the first semicolon outside every bracket (`[f64; 2]` holds one inside).
            let from = i;
            let mut depth = 0i32;
            'item: while i < lines.len() {
                for ch in lines[i].chars() {
                    match ch {
                        '(' | '[' | '{' => depth += 1,
                        ')' | ']' | '}' => depth -= 1,
                        ';' if depth == 0 => break 'item,
                        _ => {}
                    }
                }
                i += 1;
            }
            out.push((name, from + 1, i + 1));
        }
        i += 1;
    }
    out
}

#[test]
fn the_scanner_reads_literals_as_rust_does() {
    let got = |src: &str| numbers(&code_of(src)).into_iter().map(|(_, t, b)| (t.clone(), verdict(&t, &b).is_ok())).collect::<Vec<_>>();
    let s = |v: &[(&str, bool)]| v.iter().map(|(t, ok)| (t.to_string(), *ok)).collect::<Vec<_>>();
    assert_eq!(got("let a = 0.5;"), s(&[("0.5", false)]));
    assert_eq!(got("let a = 2.0_f64 + 1e3 + 7 + 1.;"), s(&[("2.0_f64", false), ("1e3", false), ("7", false), ("1.", false)]));
    assert_eq!(got("let a = 1f64; let b = 3u8 as f64;"), s(&[("1f64", false), ("3u8", true)]));
    assert_eq!(got("x.0 + y.1.max(z[2]) + (a, b).1 + v[3].0"), s(&[("0", true), ("1", true), ("2", true), ("1", true), ("3", true), ("0", true)]));
    assert_eq!(got("for k in 0..3 { f64::from(1000u16); x2 + u32::MAX }"), s(&[("0", true), ("3", true), ("1000u16", false)]));
    assert_eq!(got("let a = 10; let b = 100 as f64;"), s(&[("10", false), ("100", false)]));
    assert_eq!(constants("const A: f64 = 1 as f64;\nfn f() {}\npub const B: [f64; 2] = [\n    1,\n];\nconst fn g() {}\n"), vec![("A".to_string(), 1, 1), ("B".to_string(), 3, 5)]);
    assert_eq!(got("srgb_hex(0x7d8387) + mask(0xff)"), s(&[("0x7d8387", true), ("0xff", false)]));
    assert_eq!(got("// 8 m wide\n/* 4.5 */ let a = \"1.5 m\"; let c = '7';"), s(&[]));
    assert_eq!(got("let a = 12; let b = 0.61;"), s(&[("12", false), ("0.61", false)]));
}

#[test]
fn the_city_landmark_generators_type_no_number_but_their_listed_rules() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut bad = vec![];
    let mut seen: Vec<(&str, String)> = vec![];
    for file in FILES {
        let src = std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let code = code_of(&src);
        let consts = constants(&code);
        for (name, line, _) in &consts {
            if !CONSTANTS.iter().any(|c| c.0 == file && c.1 == name) {
                bad.push(format!("{file}:{line}: the constant {name} is not listed in this test"));
            }
            seen.push((file, name.clone()));
        }
        let found = numbers(&code);
        let (mut hex, mut structural, mut in_rules) = (0, 0, 0);
        for (line, text, before) in &found {
            match verdict(text, before) {
                Ok(()) if text.starts_with("0x") => hex += 1,
                Ok(()) => structural += 1,
                // a number that is not structural: only in the initialiser of a listed constant.
                Err(why) if why == NOT_STRUCTURAL && consts.iter().any(|(name, from, to)| line >= from && line <= to && CONSTANTS.iter().any(|c| c.0 == file && c.1 == name)) => in_rules += 1,
                Err(why) => bad.push(format!("{file}:{line}: {text}: {why}")),
            }
        }
        println!("{file}: {} number literals: {structural} structural integers, {in_rules} in listed constants, {hex} colours, {} refused", found.len(), found.len() - structural - in_rules - hex);
        assert!(structural > 0, "{file}: the scanner found no literal at all");
    }
    for c in CONSTANTS {
        if !seen.iter().any(|s| s.0 == c.0 && s.1 == c.1) {
            bad.push(format!("{}: the listed constant {} is not in the file", c.0, c.1));
        }
    }
    println!("typed rules (figures of the files' author, from no source), {}:", CONSTANTS.iter().filter(|c| c.2).count());
    for c in CONSTANTS.iter().filter(|c| c.2) {
        println!("    {} {}: {}", c.0, c.1, c.3);
    }
    assert!(bad.is_empty(), "typed numbers in a city landmark generator:\n{}", bad.join("\n"));
}
