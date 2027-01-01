// SPDX-License-Identifier: Apache-2.0

//! TIM-011 diskettes: 80 cylinders, 2 sides, 5 sectors of 1024 bytes.
//!
//! An image file holds the sectors in the order of their numbers, side 0
//! before side 1 of each cylinder. This is the `.img` format that
//! FlashFloppy and the `timdisk` tool use.

/// Cylinders on a diskette.
pub const CYLINDERS: usize = 80;
/// Sides of a diskette.
pub const HEADS: usize = 2;
/// Sectors on one track.
pub const SECTORS: usize = 5;
/// Bytes in one sector.
pub const SECTOR_SIZE: usize = 1024;
/// The number of the first sector of a track.
pub const FIRST_SECTOR: u8 = 17;
/// Bytes in an image file.
pub const IMAGE_SIZE: usize = CYLINDERS * HEADS * SECTORS * SECTOR_SIZE;
/// The byte that CP/M formatting leaves in every position.
pub const FILLER: u8 = 0xe5;

/// The sector numbers in the order in which they pass the head.
pub const PHYSICAL_ORDER: [u8; SECTORS] = [17, 20, 18, 21, 19];

/// A diskette.
#[derive(Clone)]
pub struct Disk {
    data: Vec<u8>,
    /// The write protect tab is open.
    pub write_protected: bool,
    /// Counts the sectors written since the diskette was made.
    pub writes: u32,
}

impl Disk {
    /// Makes a formatted diskette with an empty directory.
    pub fn blank() -> Self {
        Disk {
            data: vec![FILLER; IMAGE_SIZE],
            write_protected: false,
            writes: 0,
        }
    }

    /// Makes a diskette from an image file, or returns what is wrong with it.
    pub fn from_image(data: Vec<u8>, write_protected: bool) -> Result<Self, String> {
        if data.len() != IMAGE_SIZE {
            return Err(format!(
                "a TIM-011 image has {IMAGE_SIZE} bytes, this one has {}",
                data.len()
            ));
        }
        Ok(Disk {
            data,
            write_protected,
            writes: 0,
        })
    }

    /// The contents, in the image file format.
    pub fn image(&self) -> &[u8] {
        &self.data
    }

    fn offset(cylinder: u8, head: u8, sector: u8) -> Option<usize> {
        let (c, h) = (usize::from(cylinder), usize::from(head));
        let s = usize::from(sector.checked_sub(FIRST_SECTOR)?);
        if c >= CYLINDERS || h >= HEADS || s >= SECTORS {
            return None;
        }
        Some(((c * HEADS + h) * SECTORS + s) * SECTOR_SIZE)
    }

    /// The bytes of a sector, or `None` if there is no such sector.
    pub fn sector(&self, cylinder: u8, head: u8, sector: u8) -> Option<&[u8]> {
        let start = Self::offset(cylinder, head, sector)?;
        Some(&self.data[start..start + SECTOR_SIZE])
    }

    /// Overwrites a sector. Returns false if there is no such sector.
    pub fn write_sector(&mut self, cylinder: u8, head: u8, sector: u8, bytes: &[u8]) -> bool {
        let Some(start) = Self::offset(cylinder, head, sector) else {
            return false;
        };
        self.data[start..start + SECTOR_SIZE].copy_from_slice(bytes);
        self.writes += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_diskette_has_an_empty_directory() {
        let disk = Disk::blank();
        assert_eq!(disk.image().len(), 819_200);
        assert!(disk.image().iter().all(|b| *b == FILLER));
    }

    #[test]
    fn sectors_are_in_the_order_of_the_image() {
        let mut disk = Disk::blank();
        assert!(disk.write_sector(1, 1, 18, &[7; SECTOR_SIZE]));
        assert_eq!(disk.image()[16 * 1024 - 1], FILLER);
        assert_eq!(disk.image()[16 * 1024], 7);
        assert!(!disk.write_sector(80, 0, 17, &[7; SECTOR_SIZE]));
        assert!(disk.sector(0, 0, 16).is_none());
        assert!(disk.sector(0, 0, 22).is_none());
    }

    #[test]
    fn refuses_a_file_of_another_size() {
        assert!(Disk::from_image(vec![0; 737_280], false).is_err());
    }
}
