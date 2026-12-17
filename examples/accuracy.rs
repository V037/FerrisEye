//! Measure how often FerrisEye finds exact crops of *your* screenshot, and how fast.
//!
//!     cargo run --release --example accuracy -- screenshot.png
//!
//! Cuts random patches (16–96 px) out of the image, then searches for each one.
//! Patches that are nearly flat are skipped: they legitimately match in many places.

use ferriseye::{FindOptions, Template};
use std::time::Instant;

fn main() -> ferriseye::Result<()> {
    let path = std::env::args()
        .nth(1)
        .expect("usage: accuracy <screenshot.png>");
    let img = ferriseye::load_gray(&path)?;
    let (w, h) = img.dimensions();
    let data = img.as_raw();
    let mut state = 2024u64;
    let mut rnd = |n: u32| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) % u64::from(n)) as u32
    };
    println!("{w}x{h} image, 60 random patches per size\n");
    println!(
        "{:<6} {:>16} {:>16} {:>16}",
        "size", "found (default)", "found (fast)", "absent: ms d/f"
    );
    for size in [16u32, 24, 32, 48, 64, 96] {
        let (mut ok, mut ok_fast, mut n) = (0, 0, 0);
        let (mut t_hit, mut t_hit_fast) = (0.0, 0.0);
        while n < 60 {
            let (x, y) = (rnd(w - size), rnd(h - size));
            let mut patch = Vec::with_capacity((size * size) as usize);
            for row in y..y + size {
                let s = (row * w + x) as usize;
                patch.extend_from_slice(&data[s..s + size as usize]);
            }
            let mean = patch.iter().map(|&v| f64::from(v)).sum::<f64>() / patch.len() as f64;
            let var = patch
                .iter()
                .map(|&v| (f64::from(v) - mean).powi(2))
                .sum::<f64>()
                / patch.len() as f64;
            if var < 100.0 {
                continue;
            }
            n += 1;
            let t = Template::from_gray(patch, size, size)?;
            for (fast, hits, time) in [
                (false, &mut ok, &mut t_hit),
                (true, &mut ok_fast, &mut t_hit_fast),
            ] {
                let start = Instant::now();
                let m = t.find(data, w, h, &FindOptions::default().with_fast(fast))?;
                *time += start.elapsed().as_secs_f64() * 1e3;
                // Correct spot, or an identical-looking spot elsewhere (score ~1).
                if m.is_some_and(|m| {
                    ((m.x - x as i32).abs() <= 1 && (m.y - y as i32).abs() <= 1) || m.score > 0.999
                }) {
                    *hits += 1;
                }
            }
        }
        // Absent case: a patch of the image flipped upside down won't be on screen.
        let mut flipped = Vec::new();
        for row in (0..size).rev() {
            let s = ((h / 3 + row) * w + w / 3) as usize;
            flipped.extend_from_slice(&data[s..s + size as usize]);
        }
        flipped.reverse();
        let (mut miss_d, mut miss_f) = (0.0, 0.0);
        if let Ok(t) = Template::from_gray(flipped, size, size) {
            for (fast, time) in [(false, &mut miss_d), (true, &mut miss_f)] {
                let opts = FindOptions::default().with_fast(fast);
                t.find(data, w, h, &opts)?;
                let start = Instant::now();
                for _ in 0..5 {
                    t.find(data, w, h, &opts)?;
                }
                *time = start.elapsed().as_secs_f64() * 1e3 / 5.0;
            }
        }
        println!(
            "{:<6} {:>8}% {:>5.1}ms {:>8}% {:>5.1}ms {:>8.1} / {:.1}",
            format!("{size}px"),
            ok * 100 / n,
            t_hit / f64::from(n),
            ok_fast * 100 / n,
            t_hit_fast / f64::from(n),
            miss_d,
            miss_f
        );
    }
    Ok(())
}
