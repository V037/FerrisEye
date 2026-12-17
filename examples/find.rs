//! Find a template inside an image file.
//!
//!     cargo run --release --example find -- template.png screenshot.png [confidence]

use ferriseye::{FindOptions, Template};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(template_path), Some(image_path)) = (args.next(), args.next()) else {
        eprintln!("usage: find <template.png> <image.png> [confidence]");
        std::process::exit(2);
    };
    let confidence = args.next().map(|c| c.parse()).transpose()?.unwrap_or(0.9);

    let template = Template::open(&template_path)?;
    let image = ferriseye::load_gray(&image_path)?;
    let options = FindOptions::default().with_confidence(confidence);

    let start = Instant::now();
    let hits = template.find_all(image.as_raw(), image.width(), image.height(), &options, 20)?;
    let elapsed = start.elapsed();

    if hits.is_empty() {
        println!("not found (searched in {elapsed:.2?})");
    }
    for hit in &hits {
        println!(
            "found at x={} y={} (center {:?}) score={:.4}",
            hit.x,
            hit.y,
            hit.center(),
            hit.score
        );
    }
    println!("{} match(es) in {elapsed:.2?}", hits.len());
    Ok(())
}
