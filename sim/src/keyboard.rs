// SPDX-License-Identifier: Apache-2.0

//! The TIM-011 keyboard: a CDP1802 with its own ROM, a matrix of 13 rows,
//! eight LEDs, and the beeper.
//!
//! The ROM scans the matrix, sends key codes at 9600 baud with even parity,
//! and obeys the codes that the computer sends: LEDs, key click, repeat and
//! the bell.

use crate::cdp1802::{self, Cdp1802};

/// Rows in the key matrix.
pub const ROWS: usize = 13;
/// Machine cycles per second: 208 clock cycles per bit at 9600 baud.
pub const MACHINE_HZ: u32 = 9600 * 208 / 8;
/// Half a period, in machine cycles, of the tone that the hardware makes for
/// the bell and the key click. The frequency, about 770 Hz, is the one that the
/// replacement keyboard of the TIM011B project uses. Nobody measured it on an
/// original keyboard.
const TONE_HALF: u32 = MACHINE_HZ / (2 * 770);
/// The size of the ROM.
pub const ROM_SIZE: usize = 4096;

/// What drives the beeper.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sound {
    Off,
    /// The level that a program sets to make its own tone.
    On,
    /// The tone of the hardware.
    Tone,
}

struct Hardware {
    rom: Vec<u8>,
    /// Pressed keys, a set bit for each.
    matrix: [u8; ROWS],
    /// The serial line from the computer; true is idle.
    rx: bool,
    shifter: u8,
    leds: u8,
    sound: Sound,
    /// Machine cycles within a period of the hardware tone.
    tone_phase: u32,
}

impl cdp1802::Bus for Hardware {
    fn read(&mut self, addr: u16) -> u8 {
        if addr & 0x8000 == 0 {
            return self.rom[usize::from(addr) % ROM_SIZE];
        }
        let row = usize::from(addr & 0x0f);
        !self.matrix.get(row).copied().unwrap_or(0)
    }

    fn write(&mut self, _addr: u16, value: u8) {
        // Every memory write clocks the LED shift register.
        let last = self.shifter & 1 != 0;
        self.shifter = self.shifter >> 1 | value << 7;
        if last {
            self.leds = !self.shifter;
            self.shifter = 0x80;
        }
    }

    fn output(&mut self, n: u8, _value: u8) {
        match n {
            // The instructions control only the beeper. The ROM gives OUT 2
            // again in each scan while the bell sounds, which does not
            // disturb the tone.
            1 => self.sound = Sound::Off,
            2 if self.sound != Sound::Tone => {
                self.sound = Sound::Tone;
                self.tone_phase = 0;
            }
            6 => self.sound = Sound::On,
            _ => {}
        }
    }

    fn flags(&self) -> u8 {
        u8::from(!self.rx)
    }

    fn interrupt(&self) -> bool {
        !self.rx
    }
}

/// The keyboard state.
pub struct Keyboard {
    cpu: Cdp1802,
    hw: Hardware,
    debt: i64,
}

impl Keyboard {
    /// Creates a keyboard that runs `rom`.
    pub fn new(rom: &[u8]) -> Result<Self, String> {
        if rom.len() != ROM_SIZE {
            return Err(format!(
                "the keyboard ROM has {ROM_SIZE} bytes, not {}",
                rom.len()
            ));
        }
        Ok(Keyboard {
            cpu: Cdp1802::new(),
            hw: Hardware {
                rom: rom.to_vec(),
                matrix: [0; ROWS],
                rx: true,
                shifter: 0x80,
                leds: 0,
                sound: Sound::Off,
                tone_phase: 0,
            },
            debt: 0,
        })
    }

    /// Restarts the keyboard's program.
    pub fn reset(&mut self) {
        self.cpu = Cdp1802::new();
        self.hw.shifter = 0x80;
        self.hw.sound = Sound::Off;
        self.debt = 0;
    }

    /// Presses or releases the key at a position of the matrix.
    pub fn set_key(&mut self, row: usize, bit: u8, down: bool) {
        if let Some(r) = self.hw.matrix.get_mut(row) {
            if down {
                *r |= 1 << (bit & 7);
            } else {
                *r &= !(1 << (bit & 7));
            }
        }
    }

    /// Releases every key.
    pub fn release_all(&mut self) {
        self.hw.matrix = [0; ROWS];
    }

    /// The eight LEDs, a set bit for each that is lit.
    pub fn leds(&self) -> u8 {
        self.hw.leds
    }

    /// The level of the beeper.
    pub fn speaker(&self) -> bool {
        match self.hw.sound {
            Sound::Off => false,
            Sound::On => true,
            Sound::Tone => self.hw.tone_phase < TONE_HALF,
        }
    }

    /// The level of the serial line to the computer; true is idle.
    pub fn tx(&self) -> bool {
        !self.cpu.q
    }

    /// Runs `cycles` machine cycles with the serial input at level `rx`.
    pub fn advance(&mut self, cycles: u32, rx: bool) {
        self.hw.rx = rx;
        self.debt += i64::from(cycles);
        while self.debt > 0 {
            let taken = self.cpu.step(&mut self.hw);
            self.hw.tone_phase = (self.hw.tone_phase + taken) % (2 * TONE_HALF);
            self.debt -= i64::from(taken);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a program, and returns the keyboard.
    fn run(program: &[u8], prepare: impl Fn(&mut Keyboard)) -> Keyboard {
        let mut rom = vec![0xc4; ROM_SIZE];
        rom[..program.len()].copy_from_slice(program);
        let mut keyboard = Keyboard::new(&rom).unwrap();
        prepare(&mut keyboard);
        keyboard.advance(2000, true);
        keyboard
    }

    #[test]
    fn a_program_drives_the_speaker() {
        // OUT 6 with its data byte, then a branch to itself.
        let keyboard = run(&[0xe0, 0x66, 0, 0x30, 0x03], |_| {});
        assert!(keyboard.speaker());
        let keyboard = run(&[0xe0, 0x66, 0, 0x61, 0, 0x30, 0x05], |_| {});
        assert!(!keyboard.speaker());
    }

    #[test]
    fn output_2_starts_the_tone_of_the_hardware() {
        let mut keyboard = run(&[0xe0, 0x62, 0, 0x30, 0x03], |_| {});
        let mut rises = 0;
        let mut last = keyboard.speaker();
        for _ in 0..MACHINE_HZ / 10 {
            keyboard.advance(1, true);
            rises += u32::from(keyboard.speaker() && !last);
            last = keyboard.speaker();
        }
        assert!((76..=78).contains(&rises), "{rises} periods in 0.1 seconds");

        keyboard.reset();
        assert!(!keyboard.speaker());
    }

    #[test]
    fn a_program_ends_the_tone_of_the_hardware() {
        for (output, level) in [(0x61, false), (0x66, true)] {
            let program = [0xe0, 0x62, 0, output, 0, 0x30, 0x05];
            let mut keyboard = run(&program, |_| {});
            for _ in 0..100 {
                assert_eq!(keyboard.speaker(), level);
                keyboard.advance(37, true);
            }
        }
    }

    #[test]
    fn a_program_sees_a_pressed_key() {
        // R1 = 8005h, LDN 1, ANI 04h, SEQ if it is 0, then a loop.
        let program = [
            0xf8, 0x80, 0xb1, 0xf8, 0x05, 0xa1, 0x01, 0xfa, 0x04, 0x3a, 0x0c, 0x7b, 0x30, 0x0c,
        ];
        assert!(run(&program, |_| {}).tx());
        assert!(!run(&program, |k| k.set_key(5, 2, true)).tx());
    }

    #[test]
    fn refuses_a_rom_of_another_size() {
        assert!(Keyboard::new(&[0; 8192]).is_err());
    }
}
