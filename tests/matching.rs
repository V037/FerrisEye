use ferriseye::{Error, FindOptions, Template, pixels};

/// Deterministic noise image: textured enough that every patch is unique.
fn noise(width: u32, height: u32, seed: u64) -> Vec<u8> {
    let mut state = seed;
    (0..width * height)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 56) as u8
        })
        .collect()
}

fn paste(dst: &mut [u8], dst_w: u32, src: &[u8], src_w: u32, src_h: u32, x: u32, y: u32) {
    for row in 0..src_h {
        let d = ((y + row) * dst_w + x) as usize;
        let s = (row * src_w) as usize;
        dst[d..d + src_w as usize].copy_from_slice(&src[s..s + src_w as usize]);
    }
}

fn crop(src: &[u8], w: u32, h: u32, x: u32, y: u32, cw: u32, ch: u32) -> Vec<u8> {
    pixels::crop(src, w, h, 1, ferriseye::Region::new(x, y, cw, ch)).unwrap()
}

#[test]
fn finds_exact_location() {
    let (w, h) = (640, 480);
    let screen = noise(w, h, 1);
    let template = Template::from_gray(crop(&screen, w, h, 301, 177, 48, 32), 48, 32).unwrap();
    let hit = template
        .find(&screen, w, h, &FindOptions::default())
        .unwrap()
        .expect("template should be found");
    assert_eq!((hit.x, hit.y, hit.width, hit.height), (301, 177, 48, 32));
    assert!(hit.score > 0.99, "score {}", hit.score);
    assert_eq!(hit.center(), (325, 193));
}

#[test]
fn same_result_with_any_thread_count() {
    let (w, h) = (800, 600);
    let screen = noise(w, h, 2);
    let template = Template::from_gray(crop(&screen, w, h, 10, 500, 40, 40), 40, 40).unwrap();
    for threads in [0, 1, 2, 3, 8] {
        let hit = template
            .find(&screen, w, h, &FindOptions::default().with_threads(threads))
            .unwrap()
            .unwrap();
        assert_eq!((hit.x, hit.y), (10, 500), "threads={threads}");
    }
}

#[test]
fn absent_template_is_none() {
    let (w, h) = (640, 480);
    let screen = noise(w, h, 3);
    let template = Template::from_gray(noise(32, 32, 99), 32, 32).unwrap();
    assert!(
        template
            .find(&screen, w, h, &FindOptions::default())
            .unwrap()
            .is_none()
    );
}

#[test]
fn template_bigger_than_image_is_none() {
    let template = Template::from_gray(noise(64, 64, 4), 64, 64).unwrap();
    let small = noise(32, 32, 5);
    assert!(
        template
            .find(&small, 32, 32, &FindOptions::default())
            .unwrap()
            .is_none()
    );
    assert!(
        template
            .find_all(&small, 32, 32, &FindOptions::default(), 5)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn finds_all_copies() {
    let (w, h) = (900, 600);
    let mut screen = noise(w, h, 6);
    let icon = noise(40, 30, 7);
    let spots = [(50, 60), (400, 300), (800, 500)];
    for (x, y) in spots {
        paste(&mut screen, w, &icon, 40, 30, x, y);
    }
    let template = Template::from_gray(icon, 40, 30).unwrap();
    let hits = template
        .find_all(&screen, w, h, &FindOptions::default(), 10)
        .unwrap();
    let mut found: Vec<(i32, i32)> = hits.iter().map(|m| (m.x, m.y)).collect();
    found.sort();
    assert_eq!(found, vec![(50, 60), (400, 300), (800, 500)]);
    assert!(hits.windows(2).all(|p| p[0].score >= p[1].score));

    let two = template
        .find_all(&screen, w, h, &FindOptions::default(), 2)
        .unwrap();
    assert_eq!(two.len(), 2);
}

#[test]
fn rejects_bad_input() {
    assert_eq!(
        Template::from_gray(vec![7; 100], 10, 10).unwrap_err(),
        Error::FlatTemplate
    );
    assert_eq!(
        Template::from_gray(vec![], 0, 10).unwrap_err(),
        Error::EmptyImage
    );
    assert!(matches!(
        Template::from_gray(vec![1, 2, 3], 2, 2).unwrap_err(),
        Error::BufferSize {
            expected: 4,
            actual: 3
        }
    ));
    let template = Template::from_gray(noise(8, 8, 8), 8, 8).unwrap();
    assert!(matches!(
        template.find(&[0; 10], 4, 4, &FindOptions::default()),
        Err(Error::BufferSize { .. })
    ));
}

#[test]
fn color_and_gray_constructors_agree() {
    let (w, h) = (320, 240);
    let gray = noise(w, h, 9);
    let rgba: Vec<u8> = gray.iter().flat_map(|&g| [g, g, g, 255]).collect();
    let bgra = rgba.clone();
    let rgba_crop = pixels::crop(&rgba, w, h, 4, ferriseye::Region::new(100, 80, 30, 30)).unwrap();
    let a = Template::from_rgba(&rgba_crop, 30, 30).unwrap();
    let b = Template::from_bgra(&bgra[..], w, h);
    assert!(b.is_ok());
    let hit = a
        .find(&gray, w, h, &FindOptions::default())
        .unwrap()
        .unwrap();
    assert_eq!((hit.x, hit.y), (100, 80));
}

#[test]
fn encoded_png_round_trip() {
    let (w, h) = (200, 150);
    let screen = noise(w, h, 10);
    let tpl = crop(&screen, w, h, 120, 90, 25, 25);
    let mut png = Vec::new();
    image::GrayImage::from_raw(25, 25, tpl)
        .unwrap()
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let template = Template::from_bytes(&png).unwrap();
    let haystack =
        image::DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, screen).unwrap());
    let hit = template
        .find_in_image(&haystack, &FindOptions::default())
        .unwrap()
        .unwrap();
    assert_eq!((hit.x, hit.y), (120, 90));
}

#[test]
fn grayscale_weights() {
    assert_eq!(pixels::rgb_pixel_to_gray(0, 0, 0), 0);
    assert_eq!(pixels::rgb_pixel_to_gray(255, 255, 255), 255);
    assert_eq!(pixels::rgb_pixel_to_gray(255, 0, 0), 76);
    assert_eq!(pixels::rgb_pixel_to_gray(0, 255, 0), 150);
    assert_eq!(pixels::rgb_pixel_to_gray(0, 0, 255), 29);
    assert_eq!(
        pixels::bgra_to_gray(&[0, 0, 255, 255], 1, 1).unwrap(),
        vec![76]
    );
}

#[test]
fn crop_checks_bounds() {
    let data = noise(10, 10, 11);
    assert_eq!(
        pixels::crop(&data, 10, 10, 1, ferriseye::Region::new(5, 5, 6, 1)).unwrap_err(),
        Error::InvalidRegion
    );
    assert_eq!(
        pixels::crop(&data, 10, 10, 1, ferriseye::Region::new(9, 9, 1, 1)).unwrap(),
        vec![data[99]]
    );
}
