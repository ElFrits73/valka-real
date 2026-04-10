use valka_document::DocumentSession;
use super::{require_file, file_exists, separator};

pub fn run(args: &[String]) -> Result<(), String> {
    let path = require_file(args)?;
    file_exists(&path)?;

    let session = DocumentSession::open(&path).map_err(|e| e.to_string())?;

    println!();
    println!("  Valka — Page List");
    separator();
    println!("  File:   {}", path.display());
    println!("  Format: {}", session.kind.as_str());
    println!("  Pages:  {}", session.page_count());
    separator();
    println!("  {:>6}  {:>10}  {:>10}  {:>8}",
        "Page", "Width (pt)", "Height (pt)", "Rotation");
    separator();

    for i in 0..session.page_count() {
        if let Some(p) = session.page(i) {
            println!("  {:>6}  {:>10.2}  {:>10.2}  {:>7}°",
                i + 1, p.width_pts, p.height_pts, p.rotation);
        }
    }

    separator();
    println!();
    Ok(())
}
