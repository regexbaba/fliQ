//! Pixels in pieces that are freed one by one while an encoder reads them.
//!
//! Encoders keep most of a picture in a form of their own. Without this, both
//! that form and the pixels would be in memory in full at the end.

/// Large enough that few pieces are needed, small next to a photo.
const BYTES: usize = 1024 * 1024;

/// How many rows to take at a time. Even, since encoders average colors over
/// pairs of rows.
pub(super) fn rows(stride: usize) -> usize {
    (BYTES / stride.max(1)).max(2) & !1
}

/// Removes the rows from `top` on. The system takes the memory back at once.
pub(super) fn cut(pixels: &mut Vec<u8>, top: usize, stride: usize) {
    pixels.truncate(top * stride);
    pixels.shrink_to_fit();
}

/// The picture in pieces from top to bottom. Moving the pixels into them starts
/// at the end, so that no more than one piece exists twice.
pub(crate) fn split(mut pixels: Vec<u8>, stride: usize) -> impl Iterator<Item = Vec<u8>> {
    let rows = rows(stride);
    let mut pieces = Vec::new();
    while pixels.len() > rows * stride {
        let top = (pixels.len() / stride - 1) / rows * rows;
        pieces.push(pixels[top * stride..].to_vec());
        cut(&mut pixels, top, stride);
    }
    pieces.push(pixels);
    pieces.into_iter().rev()
}

#[test]
fn pieces_hold_the_same_pixels_in_order() {
    for (stride, height) in [
        (3, 1),
        (3000, 2000),
        (3000, 1),
        (6 * BYTES, 5),
        (1024, 1024),
    ] {
        let pixels: Vec<u8> = (0..stride * height).map(|i| (i / 7 + i) as u8).collect();
        let pieces: Vec<_> = split(pixels.clone(), stride).collect();
        assert!(pieces.iter().all(|piece| piece.len() % stride == 0));
        assert!(pieces.concat() == pixels, "{stride} {height}");
    }
}
