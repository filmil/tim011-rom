// SPDX-License-Identifier: Apache-2.0

//! Starts the simulator with the new boot ROM and a diskette whose boot
//! sector records the state that the ROM leaves, as docs/boot-rom-spec.md
//! says a boot sector finds it.

use std::env;
use std::fs;
use tim011::disk::Disk;
use tim011::machine::{Machine, FRAME_CYCLES};
use tim011::CLOCK_HZ;

/// Where the boot sector leaves what it found: logical 8F00h.
const FOUND: u32 = 0x48f00;
/// The byte after the record, once the boot sector has run.
const DONE: u8 = 0xa5;

/// The boot sector: it stores A, DCNTL, ITC, CBR, BBR, CBAR and SP from
/// 8F00h, then A5h, and stops.
const BOOT_SECTOR: &[u8] = &[
    0x32, 0x00, 0x8f, // ld (8F00h),a
    0xed, 0x38, 0x32, // in0 a,(DCNTL)
    0x32, 0x01, 0x8f, // ld (8F01h),a
    0xed, 0x38, 0x34, // in0 a,(ITC)
    0x32, 0x02, 0x8f, // ld (8F02h),a
    0xed, 0x38, 0x38, // in0 a,(CBR)
    0x32, 0x03, 0x8f, // ld (8F03h),a
    0xed, 0x38, 0x39, // in0 a,(BBR)
    0x32, 0x04, 0x8f, // ld (8F04h),a
    0xed, 0x38, 0x3a, // in0 a,(CBAR)
    0x32, 0x05, 0x8f, // ld (8F05h),a
    0xed, 0x73, 0x06, 0x8f, // ld (8F06h),sp
    0x3e, DONE, // ld a,A5h
    0x32, 0x08, 0x8f, // ld (8F08h),a
    0xf3, // di
    0x76, // halt
];

/// A keyboard ROM that only loops: BR 0000h.
fn keyboard_rom() -> Vec<u8> {
    let mut rom = vec![0xc4; 4096];
    rom[..2].copy_from_slice(&[0x30, 0x00]);
    rom
}

/// The first sector: the boot sector, then a pattern.
fn first_sector() -> Vec<u8> {
    let mut s: Vec<u8> = (0..1024).map(|i| (i * 7 + 3) as u8).collect();
    s[..BOOT_SECTOR.len()].copy_from_slice(BOOT_SECTOR);
    s
}

fn diskette() -> Disk {
    let mut d = Disk::blank();
    assert!(d.write_sector(0, 0, 17, &first_sector()));
    d
}

fn machine() -> Machine {
    let rom = fs::read(env::var("BOOT_ROM").unwrap()).unwrap();
    assert_eq!(rom.len(), 8192);
    Machine::new(&rom, &keyboard_rom(), 48_000).unwrap()
}

fn run(m: &mut Machine, seconds: f64) {
    let mut left = (seconds * f64::from(CLOCK_HZ)) as u64;
    while left > 0 {
        let n = left.min(u64::from(FRAME_CYCLES)) as u32;
        m.run(n);
        m.take_samples();
        left -= u64::from(n);
    }
}

fn started(m: &mut Machine) -> bool {
    m.peek(FOUND + 8) == DONE
}

#[test]
fn starts_the_boot_sector_as_the_spec_says() {
    let mut m = machine();
    m.insert(0, Some(diskette()));
    run(&mut m, 8.0);
    assert!(started(&mut m), "the boot sector did not run");
    let found: Vec<u8> = (0..8).map(|i| m.peek(FOUND + i)).collect();
    assert_eq!(found[0], 3, "A: the sector size code");
    assert_eq!(found[1], 0x6e, "DCNTL");
    assert_ne!(found[2] & 0x04, 0, "INT2 is off in ITC");
    assert_eq!(found[3], 0x40, "CBR");
    assert_eq!(found[4], 0x40, "BBR");
    assert_eq!(found[5], 0xf8, "CBAR");
    assert_eq!(&found[6..8], &[0, 0], "SP");
    let sector = first_sector();
    for (i, &b) in sector.iter().enumerate() {
        assert_eq!(m.peek(0x48000 + i as u32), b, "byte {i} of the sector");
    }
    assert!(m.motor(), "the motor is off");
    assert_eq!(m.fdc().cylinder(0), 0, "the heads are not at track 0");
}

#[test]
fn waits_for_a_diskette() {
    let mut m = machine();
    run(&mut m, 8.0);
    assert!(!started(&mut m));
    assert!(!m.motor(), "the motor runs without a diskette");
    m.insert(0, Some(diskette()));
    run(&mut m, 8.0);
    assert!(started(&mut m), "a diskette put in later did not start");
}
