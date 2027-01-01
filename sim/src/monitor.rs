// SPDX-License-Identifier: Apache-2.0

//! The monitors that the picture can be shown on.
//!
//! The TIM-011 sends four levels of brightness. A monochrome monitor shows
//! them in the color of its phosphor. The composite monitor gives each level
//! a color of its own, like the four-color modes of the CGA.

/// The shape of the picture on the tube, width to height. The 512 by 256
/// pixels fill a 4:3 tube, so a pixel is 1.5 times as high as it is wide.
pub const ASPECT: (u32, u32) = (4, 3);

/// A monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Monitor {
    /// The green phosphor of the original monitor.
    Green,
    Amber,
    White,
    /// Black, cyan, magenta and white.
    Composite,
}

impl Monitor {
    /// Every monitor.
    pub const ALL: [Monitor; 4] = [
        Monitor::Green,
        Monitor::Amber,
        Monitor::White,
        Monitor::Composite,
    ];

    /// The name to show to the user.
    pub fn name(self) -> &'static str {
        match self {
            Monitor::Green => "Green",
            Monitor::Amber => "Amber",
            Monitor::White => "Black and white",
            Monitor::Composite => "Composite",
        }
    }

    /// The red, green and blue of the four levels.
    pub fn palette(self) -> [[u8; 3]; 4] {
        let [r, g, b] = match self {
            Monitor::Green => [0x50, 0xff, 0xb4],
            Monitor::Amber => [0xff, 0xb0, 0x00],
            Monitor::White => [0xff, 0xff, 0xff],
            Monitor::Composite => {
                return [
                    [0x00, 0x00, 0x00],
                    [0x55, 0xff, 0xff],
                    [0xff, 0x55, 0xff],
                    [0xff, 0xff, 0xff],
                ]
            }
        };
        [0u8, 1, 2, 3]
            .map(|level| [r, g, b].map(|v: u8| (u16::from(v) * u16::from(level) / 3) as u8))
    }

    /// Writes a picture of levels as red, green, blue and alpha bytes.
    pub fn paint(self, picture: &[u8], rgba: &mut [u8]) {
        let palette = self.palette();
        for (level, out) in picture.iter().zip(rgba.chunks_exact_mut(4)) {
            let [r, g, b] = palette[usize::from(level & 3)];
            out.copy_from_slice(&[r, g, b, 0xff]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_monitor_tells_the_levels_apart() {
        for monitor in Monitor::ALL {
            let p = monitor.palette();
            assert_eq!(p[0], [0, 0, 0]);
            for i in 0..4 {
                for j in 0..i {
                    assert_ne!(p[i], p[j], "{}", monitor.name());
                }
            }
        }
    }

    #[test]
    fn paints_opaque_pixels() {
        let mut out = [0; 8];
        Monitor::White.paint(&[3, 1], &mut out);
        assert_eq!(out, [255, 255, 255, 255, 85, 85, 85, 255]);
    }
}
