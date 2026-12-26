//! Turns HDR video into the colors of a normal screen, which H.264 uploads need.
//!
//! The whole conversion depends only on the color of a pixel, so FFmpeg gets it
//! as a table. That is faster than its own tone mapping and, with 6 instead of
//! 12 bytes per pixel, leaves room for the encoder with 4K sources.
use std::{fmt::Write, fs, io, path::Path};

pub(super) const FILE: &str = "hdr.cube";
const SIDE: usize = 33;
/// Brightness in cd/m² of the grading display, and of white on a normal screen.
const PEAK: f64 = 1000.0;
const WHITE: f64 = 203.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hdr {
    /// Phones and broadcasts.
    Hlg,
    /// HDR10 and Dolby Vision.
    Pq,
}

impl Hdr {
    pub(super) fn from_transfer(name: Option<&str>) -> Option<Self> {
        match name? {
            "arib-std-b67" => Some(Self::Hlg),
            "smpte2084" => Some(Self::Pq),
            _ => None,
        }
    }

    /// Light on the display in cd/m².
    fn light(self, rgb: [f64; 3]) -> [f64; 3] {
        match self {
            Self::Pq => rgb.map(from_pq),
            Self::Hlg => {
                let scene = rgb.map(|v| {
                    if v <= 0.5 {
                        v * v / 3.0
                    } else {
                        (((v - 0.559_910_73) / 0.178_832_77).exp() + 0.284_668_92) / 12.0
                    }
                });
                let luminance = 0.2627 * scene[0] + 0.678 * scene[1] + 0.0593 * scene[2];
                scene.map(|v| v * luminance.powf(0.2) * PEAK)
            }
        }
    }

    /// One color of the table, from 0 to 1.
    fn map(self, rgb: [f64; 3]) -> [f64; 3] {
        let light = self.light(rgb);
        let brightest = light.into_iter().fold(0.0, f64::max);
        if brightest <= 0.0 {
            return [0.0; 3];
        }
        let scale = compress(brightest) / brightest / WHITE;
        let [r, g, b] = light.map(|v| v * scale);
        // BT.2020 to BT.709 primaries
        [
            1.6605 * r - 0.5876 * g - 0.0728 * b,
            -0.1246 * r + 1.1329 * g - 0.0083 * b,
            -0.0182 * r - 0.1006 * g + 1.1187 * b,
        ]
        .map(|v| v.clamp(0.0, 1.0).powf(1.0 / 2.2))
    }

    /// Write the table as a `.cube` file.
    pub(super) fn write(self, dir: &Path) -> io::Result<()> {
        let mut text = format!("LUT_3D_SIZE {SIDE}\n");
        let step = |i: usize| i as f64 / (SIDE - 1) as f64;
        for i in 0..SIDE * SIDE * SIDE {
            let rgb = [i % SIDE, i / SIDE % SIDE, i / SIDE / SIDE].map(step);
            let [r, g, b] = self.map(rgb);
            let _ = writeln!(text, "{r:.5} {g:.5} {b:.5}");
        }
        fs::write(dir.join(FILE), text)
    }
}

const M1: f64 = 2610.0 / 16384.0;
const M2: f64 = 2523.0 / 32.0;
const C1: f64 = 3424.0 / 4096.0;
const C2: f64 = 2413.0 / 128.0;
const C3: f64 = 2392.0 / 128.0;

fn from_pq(v: f64) -> f64 {
    let v = v.powf(1.0 / M2);
    ((v - C1).max(0.0) / (C2 - C3 * v)).powf(1.0 / M1) * 10_000.0
}

fn to_pq(light: f64) -> f64 {
    let y = (light / 10_000.0).powf(M1);
    ((C1 + C2 * y) / (1.0 + C3 * y)).powf(M2)
}

/// The curve of ITU-R BT.2390: dark and middle tones stay as they are, and only
/// highlights are squeezed into the range of a normal screen.
fn compress(light: f64) -> f64 {
    let peak = to_pq(PEAK);
    let top = to_pq(WHITE) / peak;
    let knee = 1.5 * top - 0.5;
    let v = (to_pq(light) / peak).min(1.0);
    if v <= knee {
        return light;
    }
    let t = (v - knee) / (1.0 - knee);
    let (t2, t3) = (t * t, t * t * t);
    let v = (2.0 * t3 - 3.0 * t2 + 1.0) * knee
        + (t3 - 2.0 * t2 + t) * (1.0 - knee)
        + (3.0 * t2 - 2.0 * t3) * top;
    from_pq(v * peak)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grays_stay_gray_and_get_steadily_brighter() {
        for hdr in [Hdr::Hlg, Hdr::Pq] {
            let mut last = -1.0;
            for i in 0..=100 {
                let [r, g, b] = hdr.map([f64::from(i) / 100.0; 3]);
                assert!((r - g).abs() < 0.002 && (g - b).abs() < 0.002);
                assert!(g >= last, "{hdr:?} {i}");
                last = g;
            }
            assert_eq!(hdr.map([0.0; 3]), [0.0; 3]);
            assert!(last > 0.995);
        }
    }

    #[test]
    fn known_levels() {
        // White paper is 203 cd/m² in both systems and stays below the maximum.
        assert!((Hdr::Hlg.light([0.75; 3])[1] - 203.0).abs() < 1.0);
        assert!((from_pq(to_pq(203.0)) - 203.0).abs() < 1e-6);
        let paper = Hdr::Hlg.map([0.75; 3])[1];
        assert!((0.85..0.95).contains(&paper), "{paper}");
        assert_eq!(compress(50.0), 50.0);
        assert!((compress(1000.0) - WHITE).abs() < 0.01);
    }

    #[test]
    fn the_table_has_every_color_with_red_first() {
        let dir = tempfile::tempdir().unwrap();
        Hdr::Hlg.write(dir.path()).unwrap();
        let text = fs::read_to_string(dir.path().join(FILE)).unwrap();
        let lines: Vec<_> = text.lines().skip(1).collect();
        assert_eq!(lines.len(), SIDE * SIDE * SIDE);
        assert_eq!(lines[0], "0.00000 0.00000 0.00000");
        let red: Vec<f64> = lines[SIDE - 1]
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect();
        assert!(red[0] > 0.9 && red[1] < 0.1 && red[2] < 0.1, "{red:?}");
    }
}
