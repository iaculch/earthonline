//! Does a drawn-street contract file load, and what street plan does it give?
//!
//!   cargo run --release -p eo-structures --example street_contract_check -- <contract.json.gz> [<contract.json.gz> ...]
//!
//! Each file is read by its path through the contract loader every host
//! uses (`eo_structures::contract::load_file`: `StreetCity::load_gz`, this
//! process's ground plan, the compiled street options with no edit) and
//! planned by `eo_street::plan::build_plan`. One line per file: what the
//! file holds (segments, junction records, crossings, crossing nodes) and
//! what the plan makes of it (entries, that is the stretches it paves;
//! nodes; signalised nodes). Several files print side by side, so a built
//! contract can be read against the frozen one beside eo-street.
//!
//! It loads and plans; it builds no surface and draws nothing, so it says
//! nothing about how a street looks. A file that does not load ends the run
//! with its error and exit status 1.

use eo_structures::contract;
use std::path::Path;
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let files: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(!files.is_empty(), "usage: street_contract_check <contract.json.gz> [<contract.json.gz> ...]");
    println!("ground plan scale {}", eo_data::groundscale::scale());
    for file in &files {
        let t = Instant::now();
        let loaded = contract::load_file(Path::new(file), &[])?;
        let plan = eo_street::plan::build_plan(&loaded.city, &loaded.options);
        let signalised = plan.nodes.iter().filter(|n| n.signalised()).count();
        println!(
            "{file}\n  file: segments {} junction records {} crossings {} crossing nodes {}\n  plan: entries {} nodes {} signalised nodes {} ({:.1} s)",
            loaded.city.segments.len(),
            loaded.city.intersections.len(),
            loaded.city.crossings.len(),
            loaded.city.crossing_nodes.len(),
            plan.entries.len(),
            plan.nodes.len(),
            signalised,
            t.elapsed().as_secs_f64()
        );
    }
    Ok(())
}
