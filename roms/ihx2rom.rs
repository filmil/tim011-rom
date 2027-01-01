// SPDX-License-Identifier: Apache-2.0

//! Makes a ROM image from an Intel hex file.
//!
//! ```text
//! ihx2rom IN.ihx SIZE OUT.bin
//! ```
//!
//! The image has SIZE bytes from address 0. Bytes that no record gives are
//! FFh, as in an erased EPROM. A record outside the image, a byte that two
//! records give, and a file without its end record are errors.

use std::error::Error;
use std::fs;

/// Returns the image, or what is wrong with the hex file.
pub fn rom(hex: &str, size: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0xff; size];
    let mut given = vec![false; size];
    for (n, line) in hex.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let digits = line
            .strip_prefix(':')
            .ok_or(format!("line {}: no colon", n + 1))?;
        if !digits.is_ascii() || digits.len() % 2 != 0 {
            return Err(format!("line {}: not pairs of hex digits", n + 1));
        }
        let bytes = (0..digits.len() / 2)
            .map(|i| u8::from_str_radix(&digits[2 * i..2 * i + 2], 16))
            .collect::<Result<Vec<u8>, _>>()
            .map_err(|e| format!("line {}: {e}", n + 1))?;
        if bytes.len() < 5 || bytes.len() != usize::from(bytes[0]) + 5 {
            return Err(format!("line {}: wrong length", n + 1));
        }
        if bytes.iter().fold(0u8, |a, &b| a.wrapping_add(b)) != 0 {
            return Err(format!("line {}: wrong check sum", n + 1));
        }
        let address = usize::from(bytes[1]) << 8 | usize::from(bytes[2]);
        match bytes[3] {
            0 => {
                let data = &bytes[4..bytes.len() - 1];
                if address + data.len() > size {
                    return Err(format!("line {}: {address:04X}h is past the ROM", n + 1));
                }
                if given[address..address + data.len()].contains(&true) {
                    return Err(format!("line {}: a byte is given twice", n + 1));
                }
                given[address..address + data.len()].fill(true);
                out[address..address + data.len()].copy_from_slice(data);
            }
            1 => return Ok(out),
            t => return Err(format!("line {}: record type {t}", n + 1)),
        }
    }
    Err("no end record".into())
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, size, output] = &args[..] else {
        return Err("usage: ihx2rom IN.ihx SIZE OUT.bin".into());
    };
    let image = rom(&fs::read_to_string(input)?, size.parse()?)?;
    fs::write(output, image)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_the_records_and_fills_the_rest() {
        let hex = ":03000200AABBCCCA\n:00000001FF\n";
        let r = rom(hex, 8).unwrap();
        assert_eq!(r, [0xff, 0xff, 0xaa, 0xbb, 0xcc, 0xff, 0xff, 0xff]);
    }

    #[test]
    fn refuses_a_record_past_the_end() {
        assert!(rom(":03000600AABBCCC6\n:00000001FF\n", 8).is_err());
    }

    #[test]
    fn refuses_a_file_without_its_end() {
        assert!(rom(":03000200AABBCCCA\n", 8).is_err());
    }

    #[test]
    fn refuses_a_byte_given_twice() {
        assert!(rom(":03000200AABBCCCA\n:03000200AABBCCCA\n:00000001FF\n", 8).is_err());
    }

    #[test]
    fn refuses_odd_digits() {
        assert!(rom(":03000200AABBCCCA0\n:00000001FF\n", 8).is_err());
    }

    #[test]
    fn refuses_a_wrong_check_sum() {
        assert!(rom(":03000200AABBCCCB\n:00000001FF\n", 8).is_err());
    }
}
