#![cfg(target_os = "macos")]
//! PNG files and PNG bytes, through ImageIO.

#[test]
fn png_bytes_decode_to_the_pixels_they_were_written_from() {
    // Four pixels, blue, green, red and a byte ignored each, as written.
    let bgrx = [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 10, 20, 30, 0];
    let path = std::env::temp_dir().join(format!("moonship-png-{}.png", std::process::id()));
    macos::png::write(&path, 2, 2, &bgrx).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let decoded = macos::png::decode(&bytes).unwrap();
    assert_eq!(decoded, (2, 2, vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 30, 20, 10, 255]));
    // Bytes that are no image are none.
    assert!(macos::png::decode(b"not an image").is_err());
    assert!(macos::png::decode(&bytes[..bytes.len() / 2]).is_err());
}

#[test]
fn png_bytes_render_as_a_window_draws_them_within_a_bound() {
    let bgrx = [0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0, 0, 10, 20, 30, 0];
    let path = std::env::temp_dir().join(format!("moonship-png-render-{}.png", std::process::id()));
    macos::png::write(&path, 2, 2, &bgrx).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    // Opaque, the colors stay as they are; rows top to bottom.
    assert_eq!(macos::png::render(&bytes, 4).unwrap(), (2, 2, vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 30, 20, 10, 255]));
    // An image of more pixels than allowed is not drawn; nor is what is
    // no image.
    assert!(macos::png::render(&bytes, 3).is_err());
    assert!(macos::png::render(b"not an image", 4).is_err());
}
