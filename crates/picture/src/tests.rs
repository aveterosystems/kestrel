use std::io::Cursor;
use std::sync::Arc;

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};

use super::*;

/// Three pixels by two, of which only the one at the top left is red.
fn picture(format: ImageFormat) -> Vec<u8> {
    let mut picture = RgbaImage::from_pixel(3, 2, Rgba([255, 255, 255, 255]));
    picture.put_pixel(0, 0, Rgba([255, 0, 0, 255]));
    let mut bytes = Cursor::new(vec![]);
    let picture = DynamicImage::from(picture);
    let picture = match format {
        ImageFormat::Jpeg => picture.into_rgb8().into(),
        _ => picture,
    };
    picture.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// A PNG that says how many pixels a metre has.
fn dense_png(per_metre: u32) -> Vec<u8> {
    let mut bytes = picture(ImageFormat::Png);
    // Readers skip what is wrong with a chunk they can do without, so its sum does not matter here.
    let mut chunk = vec![0, 0, 0, 9];
    chunk.extend(b"pHYs");
    chunk.extend(per_metre.to_be_bytes());
    chunk.extend(per_metre.to_be_bytes());
    chunk.extend([1, 0, 0, 0, 0]);
    let after_header = 8 + 25;
    bytes.splice(after_header..after_header, chunk);
    bytes
}

fn red(file: &Arc<ecad_model::PictureFile>) -> (u32, u32) {
    let all = pixels(file).unwrap();
    let n = all.levels[0].chunks(4).position(|p| p[1] < 100).unwrap() as u32;
    (n % all.width, n / all.width)
}

#[test]
fn every_kind_of_file_is_read() {
    use ImageFormat::*;
    for format in [Png, Jpeg, Bmp, Gif] {
        let file = Arc::new(read(picture(format)).unwrap());
        assert_eq!(file.pixels, (3, 2), "{format:?}");
        assert!(pixels(&file).is_some());
    }
    assert!(read(b"(kicad_sch)".to_vec()).is_none());
    let mut cut = picture(Png);
    cut.truncate(60);
    assert!(read(cut).is_none_or(|file| pixels(&Arc::new(file)).is_none()));
}

#[test]
fn pixels_are_as_large_as_in_kicad() {
    let dots = |bytes| read(bytes).unwrap().dots_per_inch;
    assert_eq!(dots(picture(ImageFormat::Png)), 300);
    // 300 for each inch is 118.11 for each centimetre, and 96 is 37.8, which KiCad cuts off.
    assert_eq!(dots(dense_png(11_811)), 300);
    assert_eq!(dots(dense_png(3_780)), 94);
    let mut jpeg = picture(ImageFormat::Jpeg);
    assert_eq!(&jpeg[6..10], b"JFIF");
    assert_eq!(dots(jpeg.clone()), 300);
    // Without a unit, for each inch and for each centimetre.
    for (unit, wanted) in [(0, 72), (1, 72), (2, 183)] {
        jpeg[13..16].copy_from_slice(&[unit, 0, 72]);
        assert_eq!(dots(jpeg.clone()), wanted);
    }
    // Cameras put something else first.
    jpeg.splice(2..2, [0xff, 0xe1, 0, 4, 1, 2]);
    assert_eq!(dots(jpeg), 183);
}

#[test]
fn a_turned_picture_has_its_corner_elsewhere() {
    let file = Arc::new(read(picture(ImageFormat::Png)).unwrap());
    let left = turned(&file, Turn::Left).unwrap();
    assert_eq!((left.pixels, red(&left)), ((2, 3), (0, 2)));
    assert_eq!(red(&turned(&file, Turn::Flip).unwrap()), (2, 0));
    assert_eq!(red(&turned(&file, Turn::Topple).unwrap()), (0, 1));
    let photo = Arc::new(read(picture(ImageFormat::Jpeg)).unwrap());
    let turned = turned(&photo, Turn::Left).unwrap();
    assert!(turned.bytes.starts_with(&[0xff, 0xd8]) && turned.pixels == (2, 3));
}

#[test]
fn the_same_work_is_not_done_twice() {
    let file = Arc::new(read(picture(ImageFormat::Png)).unwrap());
    let (first, again) = (pixels(&file).unwrap(), pixels(&file).unwrap());
    assert!(Arc::ptr_eq(&first, &again));
    let (first, again) = (turned(&file, Turn::Left).unwrap(), turned(&file, Turn::Left).unwrap());
    assert!(Arc::ptr_eq(&first, &again));
}

#[test]
fn smaller_pictures_are_what_their_pixels_are_together() {
    let file = Arc::new(read(picture(ImageFormat::Png)).unwrap());
    let all = pixels(&file).unwrap();
    // Three by two becomes one by one, of a red pixel and three white ones.
    assert_eq!(all.levels[1..], [vec![255, 191, 191, 255]]);
}
