// SPDX-License-Identifier: Apache-2.0

//! Starts the computer with the two new ROMs and no diskette.

use std::{env, fs};
use tim011::machine::{Machine, FRAME_CYCLES};

#[test]
fn starts_and_waits_for_a_diskette() {
    let read = |name| fs::read(env::var(name).unwrap()).unwrap();
    let (boot, keyboard) = (read("BOOT_ROM"), read("KEYBOARD_ROM"));
    assert_eq!((boot.len(), keyboard.len()), (8192, 4096));

    let mut m = Machine::new(&boot, &keyboard, 48_000).unwrap();
    let mut heard = false;
    for _ in 0..100 {
        m.run(FRAME_CYCLES);
        heard |= m.take_samples().iter().any(|s| *s != 0.0);
    }
    // The keyboard has beeped, and lights caps lock and LINE.
    assert!(heard);
    assert_eq!(m.keyboard().leds(), 0b1010);
}
