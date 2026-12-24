//! Usage: `split PROFILE...` prints where the wall time of one `rustc -Zself-profile` run went, in ms.
//!
//! Follows the main thread, because time summed over threads says nothing about waiting. Each moment belongs to the innermost event.
//! `free` is the part of a class during which no other thread worked: only that part surely shortens the build when the class goes away.
use analyzeme::{EventPayload, ProfilingData, Timestamp};
use std::collections::HashMap;
use std::path::Path;

const CLASSES: [&str; 5] = ["storage", "reading source", "library info", "checking", "machine code"];

fn class(label: &str, kind: &str, parent: usize) -> usize {
    let has = |words: &[&str]| words.iter().any(|w| label.contains(w));
    if kind == "IncrementalLoadResult" || label.starts_with("incr_comp") || has(&["encode_query_results", "serialize_dep_graph", "serialize_work_products", "copy_artifacts_from_incr", "garbage_collect_incremental", "drop_dep_graph"]) {
        0
    } else if has(&["parse_crate", "expand_", "macro_expand", "resolve", "lower_to_hir", "hir_crate", "early_lint", "AST_validation", "complete_gated", "looking_for_", "drop_ast", "crate_injection"]) {
        1
    } else if label.starts_with("metadata_") {
        2
    } else if has(&["codegen", "LLVM", "link", "monomorphization", "cgu", "collect_and_partition", "symbols_are_distinct", "symbol_name", "items_of_instance", "fn_abi", "mir_shims", "size_estimate", "exported_"]) {
        4
    } else if label.starts_with("self_profile") {
        3
    } else if parent == 4 {
        4 // queries that code generation asks for
    } else {
        3
    }
}

fn main() {
    for path in std::env::args().skip(1) {
        let data = ProfilingData::new(Path::new(path.trim_end_matches(".mm_profdata"))).expect("a readable profile");
        let mut threads: HashMap<u32, Vec<(u64, u64, String, String)>> = HashMap::new();
        let mut origin = None;
        for event in data.iter_full() {
            let EventPayload::Timestamp(Timestamp::Interval { start, end }) = event.payload else { continue };
            let origin = *origin.get_or_insert(start);
            let us = |t: std::time::SystemTime| 10_000_000_000 + t.duration_since(origin).map_or_else(|e| -(e.duration().as_micros() as i64), |d| d.as_micros() as i64) as u64;
            threads.entry(event.thread_id).or_default().push((us(start), us(end), event.label.to_string(), event.event_kind.to_string()));
        }
        let main = *threads.iter().find(|(_, events)| events.iter().any(|e| e.2 == "expand_crate")).expect("a compile").0;
        let first = threads.values().flatten().map(|e| e.0).min().expect("events");
        let last = threads.values().flatten().map(|e| e.1).max().expect("events");
        let n = (last - first) as usize + 1;
        let mut busy = vec![false; n];
        for (_, events) in threads.iter().filter(|(id, _)| **id != main) {
            for e in events {
                busy[(e.0 - first) as usize..(e.1 - first) as usize].fill(true);
            }
        }
        let mut events = threads.remove(&main).expect("main thread");
        events.sort_by_key(|e| (e.0, std::cmp::Reverse(e.1)));
        let mut owner = vec![(3usize, usize::MAX); n]; // class and event per microsecond
        let mut stack: Vec<(u64, usize)> = vec![];
        for (i, e) in events.iter().enumerate() {
            while stack.last().is_some_and(|s| s.0 <= e.0) {
                stack.pop();
            }
            let c = class(&e.2, &e.3, stack.last().map_or(3, |s| s.1));
            owner[(e.0 - first) as usize..(e.1 - first) as usize].fill((c, i));
            stack.push((e.1, c));
        }
        let (mut total, mut free, mut labels) = ([0u64; 5], [0u64; 5], HashMap::<(usize, &str), u64>::new());
        for (o, b) in owner.iter().zip(&busy) {
            total[o.0] += 1;
            free[o.0] += u64::from(!b);
            *labels.entry((o.0, events.get(o.1).map_or("(no event)", |e| e.2.as_str()))).or_default() += 1;
        }
        println!("{path}: {} ms", n / 1000);
        for c in 0..5 {
            let mut top: Vec<_> = labels.iter().filter(|l| l.0.0 == c).map(|l| (*l.1 / 1000, l.0.1)).collect();
            top.sort_by(|a, b| b.cmp(a));
            top.truncate(6);
            println!("  {:15} {:5} ms, free {:5}  {:?}", CLASSES[c], total[c] / 1000, free[c] / 1000, top);
        }
    }
}
