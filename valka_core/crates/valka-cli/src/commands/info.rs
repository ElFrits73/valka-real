use std::path::PathBuf;
use valka_document::{DocumentSession, DocumentKind};
use valka_image::read_info;
use super::{require_file, file_exists, human_size, separator, kv};

pub fn run(args: &[String]) -> Result<(), String> {
    let path = require_file(args)?;
    file_exists(&path)?;

    let raw = std::fs::read(&path).map_err(|e| e.to_string())?;
    let file_size = raw.len() as u64;

    println!();
    println!("  Valka — Document Info");
    separator();
    kv("File", &path.display().to_string());
    kv("Size", &human_size(file_size));

    match DocumentSession::open(&path) {
        Ok(session) => {
            kv("Format",  session.kind.as_str());
            kv("Pages",   &session.meta.page_count.to_string());
            if !session.meta.version.is_empty() {
                kv("Version", &session.meta.version);
            }
            if !session.meta.title.is_empty()  { kv("Title",  &session.meta.title); }
            if !session.meta.author.is_empty() { kv("Author", &session.meta.author); }
            if session.meta.word_count > 0     { kv("Words",  &session.meta.word_count.to_string()); }

            if session.page_count() > 0 {
                separator();
                println!("  Pages");
                separator();
                let show = session.page_count().min(5);
                for i in 0..show {
                    if let Some(p) = session.page(i) {
                        println!("  Page {:>4}  {:.1} × {:.1} pt{}",
                            i + 1, p.width_pts, p.height_pts,
                            if p.rotation != 0 { format!("  (rotated {}°)", p.rotation) } else { String::new() });
                    }
                }
                if session.page_count() > 5 {
                    println!("  ... and {} more pages", session.page_count() - 5);
                }
            }

            // Extra info for images
            if session.kind == DocumentKind::Image {
                if let Ok(info) = read_info(&raw) {
                    separator();
                    println!("  Image Details");
                    separator();
                    kv("Format",    &info.format.to_string());
                    kv("Dimensions", &format!("{} × {} px", info.width, info.height));
                    kv("Channels",  &info.channels.to_string());
                    kv("Bit depth", &format!("{} bit", info.bit_depth));
                }
            }
        }
        Err(e) => {
            // Try image fallback
            if let Ok(info) = read_info(&raw) {
                kv("Format",     &info.format.to_string());
                kv("Dimensions", &format!("{} × {} px", info.width, info.height));
                kv("Channels",   &info.channels.to_string());
                kv("Bit depth",  &format!("{} bit", info.bit_depth));
            } else {
                kv("Format", "Unknown");
                kv("Error",  &e.to_string());
            }
        }
    }

    separator();
    println!();
    Ok(())
}
