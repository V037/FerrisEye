//! Synthetic speed test: search a 64×64 template in a 1920×1080 frame.
//!
//!     cargo run --release --example bench

use ferriseye::{FindOptions, Template};
use std::time::{Duration, Instant};

fn noise(len: usize, mut state: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 56) as u8
        })
        .collect()
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

fn main() -> ferriseye::Result<()> {
    let (w, h, t) = (1920u32, 1080u32, 64u32);
    let frame = noise((w * h) as usize, 1);
    let (tx, ty) = (1500, 700);
    let mut patch = Vec::with_capacity((t * t) as usize);
    for row in ty..ty + t {
        let start = (row * w + tx) as usize;
        patch.extend_from_slice(&frame[start..start + t as usize]);
    }
    let present = Template::from_gray(patch, t, t)?;
    let absent = Template::from_gray(noise((t * t) as usize, 42), t, t)?;

    println!(
        "1920x1080 random-noise frame (worst case for the pyramid), 64x64 template, {} logical cores\n",
        std::thread::available_parallelism().map_or(1, |n| n.get())
    );
    println!(
        "{:<8} {:>16} {:>16} {:>16} {:>16}",
        "threads", "present (ms)", "absent (ms)", "present, fast", "absent, fast"
    );
    let missed = std::cell::Cell::new(false);
    for threads in [1, 2, 4, 8, 0] {
        let mut row = Vec::new();
        for fast in [false, true] {
            let opts = FindOptions::default().with_threads(threads).with_fast(fast);
            let run = |tpl: &Template| -> ferriseye::Result<Duration> {
                // Warm-up, and flag a present template that this mode fails to find.
                if std::ptr::eq(tpl, &present) && tpl.find(&frame, w, h, &opts)?.is_none() {
                    missed.set(true);
                }
                let mut samples = Vec::new();
                for _ in 0..15 {
                    let start = Instant::now();
                    std::hint::black_box(tpl.find(&frame, w, h, &opts)?);
                    samples.push(start.elapsed());
                }
                Ok(median(samples))
            };
            row.push(run(&present)?);
            row.push(run(&absent)?);
        }
        let label = if threads == 0 {
            "all".to_string()
        } else {
            threads.to_string()
        };
        println!(
            "{label:<8} {:>16.2} {:>16.2} {:>16.2} {:>16.2}",
            row[0].as_secs_f64() * 1e3,
            row[1].as_secs_f64() * 1e3,
            row[2].as_secs_f64() * 1e3,
            row[3].as_secs_f64() * 1e3
        );
    }
    if missed.get() {
        println!(
            "\nnote: fast mode MISSED the present template here (pyramid alignment); default found it"
        );
    }
    Ok(())
}
