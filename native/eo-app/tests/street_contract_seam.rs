//! The drawn-street contract seam, seen from the crate that links every
//! other: no crate's source but eo-street's own loads the frozen export
//! directly. Hosts start at `eo_structures::contract` (which contract this
//! city's street world is built from) and ask `eo_data::city::drawn_streets`
//! (whether it has one).
//!
//!   cargo test --release -p eo-app --test street_contract_seam -- --nocapture

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// No crate's `src` but eo-street's own calls `StreetCity::load()` or
/// `StreetCity::available()`: those mean San Francisco's frozen export, and
/// a host that used them would hand a city with a contract of its own no
/// streets, or the wrong ones. Hosts start at `eo_structures::contract` and
/// ask `eo_data::city::drawn_streets`. Tests and examples that load San
/// Francisco on purpose (`tests/`, `examples/`) are not scanned.
#[test]
fn no_other_crates_source_loads_the_frozen_export_directly() {
    let native = eo_data::native_dir();
    let mut crates: Vec<PathBuf> = std::fs::read_dir(&native).unwrap().flatten().map(|e| e.path()).filter(|p| p.join("Cargo.toml").is_file() && p.join("src").is_dir()).collect();
    crates.sort();
    assert!(crates.len() >= 15 && crates.iter().any(|c| c.ends_with("eo-app")) && crates.iter().any(|c| c.ends_with("eo-street")), "{} crates under {}", crates.len(), native.display());
    let (mut scanned, mut found) = (0, vec![]);
    for c in crates.iter().filter(|c| !c.ends_with("eo-street")) {
        let mut files = vec![];
        rust_files(&c.join("src"), &mut files);
        files.sort();
        for f in files {
            scanned += 1;
            let text = std::fs::read_to_string(&f).unwrap();
            for (n, line) in text.lines().enumerate() {
                // code only: what follows `//` is a comment.
                let code = line.split("//").next().unwrap_or_default();
                if code.contains("StreetCity::load()") || code.contains("StreetCity::available()") {
                    found.push(format!("{}:{}: {}", f.strip_prefix(&native).unwrap_or(&f).display(), n + 1, line.trim()));
                }
            }
        }
    }
    assert!(scanned > 200, "{scanned} source files scanned");
    assert!(found.is_empty(), "the frozen export is loaded outside eo-street:\n{}", found.join("\n"));
}
