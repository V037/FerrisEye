//! Capture the screen, save it as PNG and print timings.
//!
//!     cargo run --release --example screenshot -- out.png

#[cfg(all(windows, feature = "capture"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::time::Instant;
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "screenshot.png".into());
    let mut screen = ferriseye::Screen::new();

    let start = Instant::now();
    screen.capture_bgra()?;
    println!("first capture (setup): {:.2?}", start.elapsed());

    let mut times = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        screen.capture_gray()?;
        times.push(start.elapsed());
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    times.sort();
    println!(
        "backend: {:?}, median gray capture: {:.2?}",
        screen.backend(),
        times[times.len() / 2]
    );

    let frame = screen.capture_bgra()?;
    let mut rgba = frame.data.to_vec();
    for p in rgba.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
    image::RgbaImage::from_raw(frame.width, frame.height, rgba)
        .ok_or("bad frame")?
        .save(&out)?;
    println!(
        "saved {}x{} frame at desktop ({}, {}) to {out}",
        frame.width, frame.height, frame.origin_x, frame.origin_y
    );
    Ok(())
}

#[cfg(not(all(windows, feature = "capture")))]
fn main() {
    eprintln!("screen capture is only available on Windows");
}
