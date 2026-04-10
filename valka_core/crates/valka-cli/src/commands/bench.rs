use valka_document::DocumentSession;
use valka_search::SearchIndex;
use super::{require_file, file_exists, human_size, separator};
use std::time::Instant;

pub fn run(args: &[String]) -> Result<(), String> {
    let path = require_file(args)?;
    file_exists(&path)?;

    let raw = std::fs::read(&path).map_err(|e| e.to_string())?;

    println!();
    println!("  Valka — Benchmark");
    separator();
    println!("  File: {}", path.display());
    println!("  Size: {}", human_size(raw.len() as u64));
    separator();

    // ── Benchmark 1: Open + parse ────────────────────────────────────────────
    let t0 = Instant::now();
    let session = DocumentSession::open(&path).map_err(|e| e.to_string())?;
    let t_open = t0.elapsed();

    println!("  {:.<40} {:>8.2}ms   {} pages",
        "Open + parse ", t_open.as_secs_f64() * 1000.0,
        session.page_count());

    // ── Benchmark 2: Text extraction ─────────────────────────────────────────
    if let Some(text) = session.plain_text() {
        let t1 = Instant::now();
        let words = text.split_whitespace().count();
        let t_text = t1.elapsed();
        println!("  {:.<40} {:>8.2}ms   {} words",
            "Text count ", t_text.as_secs_f64() * 1000.0, words);

        // ── Benchmark 3: Build search index ──────────────────────────────────
        let t2 = Instant::now();
        let idx = SearchIndex::build(text);
        let t_idx = t2.elapsed();
        println!("  {:.<40} {:>8.2}ms   {} chars",
            "Build search index ", t_idx.as_secs_f64() * 1000.0, text.len());

        // ── Benchmark 4: Search ───────────────────────────────────────────────
        let queries = ["the", "a", "and"];
        for q in &queries {
            let t3 = Instant::now();
            let results = idx.find(q);
            let t_srch = t3.elapsed();
            println!("  {:.<40} {:>8.2}ms   {} hits for {:?}",
                "Search ", t_srch.as_secs_f64() * 1000.0, results.len(), q);
        }

        // ── Benchmark 5: Repeated opens (throughput) ──────────────────────────
        let rounds = 5usize;
        let t4 = Instant::now();
        for _ in 0..rounds { let _ = DocumentSession::open(&path); }
        let t_rep = t4.elapsed();
        println!("  {:.<40} {:>8.2}ms avg ({} rounds)",
            "Repeated open ", t_rep.as_secs_f64() * 1000.0 / rounds as f64, rounds);
    }

    // ── Throughput summary ────────────────────────────────────────────────────
    separator();
    let mb_per_sec = (raw.len() as f64 / 1_048_576.0) / t_open.as_secs_f64();
    println!("  Parse throughput: {:.1} MB/s", mb_per_sec);
    println!("  Total open time:  {:.2}ms", t_open.as_secs_f64() * 1000.0);
    separator();
    println!();
    Ok(())
}
