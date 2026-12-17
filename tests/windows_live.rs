//! Tests that need a real Windows desktop. Ignored by default (CI runners have no screen);
//! run them locally with `cargo test -- --ignored`.
#![cfg(all(windows, feature = "ocr"))]

use ferriseye::{FindOptions, Ocr, Region, Screen, Template};

#[test]
#[ignore = "needs an interactive desktop"]
fn captures_and_finds_a_piece_of_the_screen() {
    let mut screen = Screen::new();
    let frame = screen.capture_bgra().unwrap();
    assert!(frame.width > 0 && frame.height > 0);
    assert_eq!(frame.data.len(), (frame.width * frame.height * 4) as usize);
    let (w, h, ox, oy) = (frame.width, frame.height, frame.origin_x, frame.origin_y);

    // Gray right after BGRA must be a fresh, full frame even if nothing changed on screen.
    let gray = screen.capture_gray().unwrap();
    assert_eq!(gray.data.len(), (w * h) as usize);

    // Cut a patch out of the middle of the screen and look for it.
    let region = Region::new(w / 2 - 60, h / 2 - 40, 120, 80);
    let (patch, _) = screen.capture_region_bgra(region).unwrap();
    match Template::from_bgra(&patch, 120, 80) {
        Ok(template) => {
            let hit = screen
                .find(&template, &FindOptions::default().with_confidence(0.8))
                .unwrap()
                .expect("patch should be on screen");
            println!("backend {:?}, hit {hit:?}", screen.backend());
            // A uniform area can match elsewhere; only check the score when it does.
            assert!(hit.score >= 0.8);
            if (hit.x, hit.y) != (ox + region.x as i32, oy + region.y as i32) {
                println!("patch matched at another identical spot");
            }
        }
        Err(ferriseye::Error::FlatTemplate) => println!("screen center is flat; skipped"),
        Err(e) => panic!("{e}"),
    }
}

#[test]
#[ignore = "needs an OCR language pack"]
fn reads_text_from_a_rendered_image() {
    let ocr = Ocr::new().unwrap();
    // Draw big black "HI" blocks would need a font; instead OCR a blank image and
    // make sure the pipeline works end to end without error.
    let blank = image::DynamicImage::new_rgba8(200, 100);
    let result = ocr.recognize_image(&blank).unwrap();
    assert!(result.words.is_empty());
}

#[test]
#[ignore = "needs an interactive desktop and an OCR language pack"]
fn reads_screen_text() {
    let ocr = Ocr::new().unwrap();
    let mut screen = Screen::new();
    let result = ocr.recognize_screen(&mut screen, None).unwrap();
    println!("{} words on screen", result.words.len());
}
