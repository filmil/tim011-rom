// SPDX-License-Identifier: Apache-2.0

//! The TIM-011 as a whole: memory, video, disk controller, keyboard and
//! sound card around the HD64180.

use std::collections::VecDeque;

use crate::ay::{self, Ay};
use crate::disk::Disk;
use crate::drive_sound::DriveSound;
use crate::fdc::{Fdc, DRIVES};
use crate::keyboard::{self, Keyboard};
use crate::layout::{self, Stroke};
use crate::onchip::Pins;
use crate::z180::{Bus, Z180};
use crate::CLOCK_HZ;

/// Picture width in pixels.
pub const WIDTH: usize = 512;
/// Picture height in pixels.
pub const HEIGHT: usize = 256;
/// Size of the boot ROM.
pub const BOOT_ROM_SIZE: usize = 8192;

/// Scan lines of a frame, the vertical blanking included.
const LINES: usize = 320;
/// Clock cycles of one scan line: 768 pixels at twice the CPU clock.
const LINE_CYCLES: u32 = 384;
const RAM_SIZE: usize = 256 * 1024;

/// How long the typing helper holds a key, and waits after it.
const KEY_DOWN: i64 = CLOCK_HZ as i64 / 25;
const KEY_UP: i64 = CLOCK_HZ as i64 / 25;

/// The sound of the beeper in the mix.
const BEEP_LEVEL: f32 = 0.25;
/// The sound of each side of the sound card in the mix.
const CARD_LEVEL: f32 = 0.5;

struct Board {
    rom: Vec<u8>,
    ram: Vec<u8>,
    vram: Vec<u8>,
    scroll: u8,
    fdc: Fdc,
    keyboard: Keyboard,
    ay: Ay,
    card_fitted: bool,
    printed: Vec<u8>,
    printer_irq: bool,
    printer_strobe: bool,
    printer_data: u8,
}

impl Bus for Board {
    fn mem_read(&mut self, addr: u32) -> u8 {
        // The HD64180 has 19 address lines. A18 selects RAM.
        let a = addr as usize;
        if a & 0x4_0000 != 0 {
            self.ram[a % RAM_SIZE]
        } else {
            self.rom[a % BOOT_ROM_SIZE]
        }
    }

    fn mem_write(&mut self, addr: u32, value: u8) {
        let a = addr as usize;
        if a & 0x4_0000 != 0 {
            self.ram[a % RAM_SIZE] = value;
        }
    }

    fn io_read(&mut self, port: u16) -> u8 {
        if port & 0x8000 != 0 {
            return self.vram[usize::from(port & 0x7fff)];
        }
        match port as u8 {
            p @ 0x80..=0x9f => match p & 7 {
                0 => self.fdc.status(),
                1 => self.fdc.read_data(),
                2 | 3 => {
                    self.fdc.set_reset(true);
                    0xff
                }
                4 | 5 => {
                    self.fdc.set_reset(false);
                    0xff
                }
                _ => 0xff,
            },
            0xa0..=0xbf => self.fdc.dma_read(),
            0xc0..=0xcf => 0,
            0xd0..=0xdf => self.scroll,
            // The card decodes A3, A4 and /RD.
            0xf8..=0xff if self.card_fitted => self.ay.read(),
            _ => 0xff,
        }
    }

    fn io_write(&mut self, port: u16, value: u8) {
        if port & 0x8000 != 0 {
            self.vram[usize::from(port & 0x7fff)] = value;
            return;
        }
        match port as u8 {
            p @ 0x80..=0x9f => match p & 7 {
                1 => self.fdc.write_data(value),
                2 | 3 => self.fdc.set_reset(true),
                4 | 5 => self.fdc.set_reset(false),
                _ => {}
            },
            0xa0..=0xbf => self.fdc.dma_write(value),
            p @ 0xc0..=0xcf => self.print(p & 1 != 0, value),
            0xd0..=0xdf => self.scroll = value,
            0xf0..=0xf7 if self.card_fitted => self.ay.write(value),
            0xf8..=0xff if self.card_fitted => self.ay.select(value),
            _ => {}
        }
    }

    fn dreq1(&self) -> bool {
        self.fdc.drq()
    }

    fn tend1(&mut self) {
        self.fdc.terminal_count();
    }

    fn pins(&self) -> Pins {
        Pins {
            int: [false, self.printer_irq, self.fdc.irq()],
            rxa: [true, self.keyboard.tx()],
        }
    }
}

impl Board {
    /// The printer port. A write to C0h sets the data latch, clears the
    /// interrupt and ends the strobe; a write to C1h starts the strobe. The
    /// printer takes the character when the strobe ends, and answers with
    /// an interrupt.
    fn print(&mut self, strobe: bool, value: u8) {
        self.printer_data = value;
        if strobe {
            self.printer_strobe = true;
            return;
        }
        self.printer_irq = self.printer_strobe;
        if self.printer_strobe {
            self.printed.push(self.printer_data);
        }
        self.printer_strobe = false;
    }
}

/// The system has started when the drive rests for this long. The pauses
/// while it starts are shorter than 0.8 seconds.
const START_REST: u32 = CLOCK_HZ / 2 * 3;

/// Follows the start of the system from the diskette.
#[derive(Default)]
struct Start {
    over: bool,
    /// The disk controller's count of activity, once the drive has worked.
    activity: Option<u32>,
    /// Clock cycles since the drive last worked.
    rest: u32,
}

/// What the typing helper does next.
enum Typing {
    Press(Stroke),
    Release(Stroke),
}

/// A running TIM-011.
pub struct Machine {
    cpu: Z180,
    board: Board,
    /// Clock cycles that the last run went past its end.
    overrun: i64,
    line: usize,
    line_cycles: u32,
    frames: u32,
    picture: Vec<u8>,
    keyboard_phase: u32,
    sound_phase: u32,
    sample_rate: u32,
    sample_phase: u32,
    sum: [f32; 2],
    sum_ticks: u32,
    high_pass: [f32; 2],
    previous: [f32; 2],
    samples: Vec<f32>,
    drive_sound: Option<DriveSound>,
    /// The head steps that have been heard.
    heard_steps: u32,
    typing: VecDeque<Typing>,
    typing_time: i64,
    start: Start,
}

impl Machine {
    /// Creates a machine and switches it on.
    ///
    /// `sample_rate` is the rate of the stereo sound that
    /// [`Machine::take_samples`] returns.
    pub fn new(boot_rom: &[u8], keyboard_rom: &[u8], sample_rate: u32) -> Result<Self, String> {
        if boot_rom.len() != BOOT_ROM_SIZE {
            return Err(format!(
                "the boot ROM has {BOOT_ROM_SIZE} bytes, not {}",
                boot_rom.len()
            ));
        }
        if !(8_000..=192_000).contains(&sample_rate) {
            return Err(format!("unsupported sample rate {sample_rate}"));
        }
        Ok(Machine {
            cpu: Z180::new(),
            board: Board {
                rom: boot_rom.to_vec(),
                ram: vec![0; RAM_SIZE],
                vram: vec![0; 0x8000],
                scroll: 0,
                fdc: Fdc::new(),
                keyboard: Keyboard::new(keyboard_rom)?,
                ay: Ay::new(),
                card_fitted: true,
                printed: Vec::new(),
                printer_irq: false,
                printer_strobe: false,
                printer_data: 0,
            },
            overrun: 0,
            line: 0,
            line_cycles: 0,
            frames: 0,
            picture: vec![0; WIDTH * HEIGHT],
            keyboard_phase: 0,
            sound_phase: 0,
            sample_rate,
            sample_phase: 0,
            sum: [0.0; 2],
            sum_ticks: 0,
            high_pass: [0.0; 2],
            previous: [0.0; 2],
            samples: Vec::new(),
            drive_sound: None,
            heard_steps: 0,
            typing: VecDeque::new(),
            typing_time: 0,
            start: Start::default(),
        })
    }

    /// Presses the reset button. Memory and diskettes keep their contents.
    pub fn reset(&mut self) {
        self.cpu.reset();
        self.board.fdc.reset();
        self.board.ay = Ay::new();
        self.board.scroll = 0;
        self.board.printer_irq = false;
        self.typing.clear();
        self.start = Start::default();
    }

    /// Switches the machine off and on. The diskettes stay in the drives.
    pub fn power_cycle(&mut self) {
        self.reset();
        self.board.keyboard.reset();
        self.board.ram.fill(0);
        self.board.vram.fill(0);
    }

    /// Runs for `cycles` clock cycles of the CPU.
    pub fn run(&mut self, cycles: u32) {
        let mut left = i64::from(cycles) - self.overrun;
        while left > 0 {
            let t = self.cpu.step(&mut self.board);
            self.advance(t);
            left -= i64::from(t);
        }
        self.overrun = -left;
        self.follow_start(cycles);
    }

    fn follow_start(&mut self, cycles: u32) {
        if !self.is_starting() {
            return;
        }
        let activity = self.board.fdc.activity;
        match self.start.activity {
            None if activity == 0 => {}
            Some(last) if last == activity => {
                self.start.rest = self.start.rest.saturating_add(cycles);
                self.start.over = self.start.rest >= START_REST;
            }
            _ => {
                self.start.activity = Some(activity);
                self.start.rest = 0;
            }
        }
    }

    /// Whether the system is being started from a diskette. This is a good
    /// time to run faster than the real computer.
    pub fn is_starting(&self) -> bool {
        !self.start.over && self.board.fdc.disk(0).is_some()
    }

    /// Ends the start early, because the user does something.
    pub fn end_start(&mut self) {
        self.start.over = true;
    }

    fn advance(&mut self, t: u32) {
        self.board.fdc.advance(t);

        // 13 keyboard machine cycles in 320 CPU clock cycles.
        self.keyboard_phase += 13 * t;
        let n = self.keyboard_phase / 320;
        if n > 0 {
            self.keyboard_phase %= 320;
            let rx = self.cpu.onchip.txa(1);
            self.board.keyboard.advance(n, rx);
        }

        // 3 ticks of the sound generator in 80 CPU clock cycles.
        self.sound_phase += 3 * t;
        while self.sound_phase >= 80 {
            self.sound_phase -= 80;
            self.sound_tick();
        }

        self.line_cycles += t;
        while self.line_cycles >= LINE_CYCLES {
            self.line_cycles -= LINE_CYCLES;
            self.draw_line();
        }

        if !self.typing.is_empty() {
            self.typing_time -= i64::from(t);
            if self.typing_time <= 0 {
                self.type_next();
            }
        }
    }

    fn sound_tick(&mut self) {
        let beep = if self.board.keyboard.speaker() {
            BEEP_LEVEL
        } else {
            0.0
        };
        let [a, b, c] = if self.board.card_fitted {
            self.board.ay.tick()
        } else {
            [0.0; 3]
        };
        // The card mixes A into both sides through 22k resistors, and C and
        // B into one side each through 10k.
        let middle = a * (10.0 / 32.0);
        let side = 22.0 / 32.0;
        self.sum[0] += beep + CARD_LEVEL * (middle + c * side);
        self.sum[1] += beep + CARD_LEVEL * (middle + b * side);
        self.sum_ticks += 1;
        self.sample_phase += self.sample_rate;
        if self.sample_phase >= ay::TICK_HZ {
            self.sample_phase -= ay::TICK_HZ;
            let drive = self.drive_sample();
            for side in 0..2 {
                let level = self.sum[side] / self.sum_ticks as f32;
                // The coupling capacitor of the amplifier removes the
                // constant part.
                let out = level - self.previous[side] + 0.998 * self.high_pass[side];
                self.previous[side] = level;
                self.high_pass[side] = out;
                self.samples.push(out + drive);
            }
            self.sum = [0.0; 2];
            self.sum_ticks = 0;
        }
    }

    fn drive_sample(&mut self) -> f32 {
        let motor = self.motor();
        let fdc = &self.board.fdc;
        let step = fdc.steps != self.heard_steps;
        self.heard_steps = fdc.steps;
        let diskette = (0..DRIVES).any(|d| fdc.disk(d).is_some());
        self.drive_sound
            .as_mut()
            .map_or(0.0, |s| s.sample(motor, diskette, step))
    }

    fn draw_line(&mut self) {
        if self.line < HEIGHT {
            let row = (self.line + usize::from(self.board.scroll)) & 0xff;
            let pixels = &mut self.picture[self.line * WIDTH..][..WIDTH];
            for (x, four) in pixels.chunks_exact_mut(4).enumerate() {
                let v = self.board.vram[x << 8 | row];
                for (i, p) in four.iter_mut().enumerate() {
                    *p = v >> (2 * i) & 3;
                }
            }
        }
        self.line += 1;
        if self.line == LINES {
            self.line = 0;
            self.frames = self.frames.wrapping_add(1);
        }
    }

    fn type_next(&mut self) {
        let Some(next) = self.typing.pop_front() else {
            return;
        };
        let (s, down) = match next {
            Typing::Press(s) => (s, true),
            Typing::Release(s) => (s, false),
        };
        let keyboard = &mut self.board.keyboard;
        if s.shift {
            keyboard.set_key(layout::SHIFT.0.into(), layout::SHIFT.1, down);
        }
        if s.control {
            keyboard.set_key(layout::CONTROL.0.into(), layout::CONTROL.1, down);
        }
        keyboard.set_key(s.row.into(), s.bit, down);
        if down {
            self.typing_time = KEY_DOWN;
            self.typing.push_front(Typing::Release(s));
        } else {
            self.typing_time = KEY_UP;
        }
    }

    /// Queues text to be typed on the keyboard. Characters that the
    /// keyboard does not have are left out.
    pub fn type_text(&mut self, text: &str) {
        for s in text.chars().filter_map(layout::stroke) {
            self.typing.push_back(Typing::Press(s));
        }
    }

    /// Whether queued text is still being typed.
    pub fn is_typing(&self) -> bool {
        !self.typing.is_empty()
    }

    /// The keyboard.
    pub fn keyboard(&mut self) -> &mut Keyboard {
        &mut self.board.keyboard
    }

    /// The disk controller and its drives.
    pub fn fdc(&mut self) -> &mut Fdc {
        &mut self.board.fdc
    }

    /// Changes the diskette in a drive, and returns the one that was there.
    pub fn insert(&mut self, drive: usize, disk: Option<Disk>) -> Option<Disk> {
        self.board.fdc.insert(drive, disk)
    }

    /// Plugs the sound card in, or takes it out.
    pub fn fit_sound_card(&mut self, fitted: bool) {
        self.board.card_fitted = fitted;
        self.board.ay = Ay::new();
    }

    /// Makes the noise of the disk drive part of the sound, or not. It is off
    /// in a new machine.
    pub fn hear_drive(&mut self, on: bool) {
        if on != self.drive_sound.is_some() {
            let motor = self.motor();
            self.drive_sound = on.then(|| DriveSound::new(self.sample_rate, motor));
        }
    }

    /// Sets the joystick on the sound card: bit 0 is right, then left, down,
    /// up, and the three buttons at bits 4, 5 and 7. A set bit is active.
    pub fn set_joystick(&mut self, active: u8) {
        self.board.ay.port_a = !active;
    }

    /// The picture: one byte per pixel, brightness 0 to 3.
    pub fn picture(&self) -> &[u8] {
        &self.picture
    }

    /// The video memory and the scroll register, for finding faults.
    pub fn video_memory(&self) -> (&[u8], u8) {
        (&self.board.vram, self.board.scroll)
    }

    /// The scan line that the beam draws now. Lines from [`HEIGHT`] on are
    /// in the vertical blanking.
    pub fn beam_line(&self) -> usize {
        self.line
    }

    /// The number of complete frames since the machine was made.
    pub fn frames(&self) -> u32 {
        self.frames
    }

    /// Takes the sound made since the last call, left and right in turn.
    pub fn take_samples(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.samples)
    }

    /// Takes what was printed since the last call.
    pub fn take_printed(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.board.printed)
    }

    /// Whether the disk motor is on.
    pub fn motor(&self) -> bool {
        self.cpu.onchip.txs
    }

    /// The program counter and the count of illegal instruction traps, for
    /// tests and for finding faults.
    pub fn cpu_state(&self) -> (u16, u32) {
        (self.cpu.pc, self.cpu.traps)
    }

    /// The CPU registers, for finding faults.
    pub fn registers(&self) -> String {
        let c = &self.cpu;
        format!(
            "a={:02x} f={:02x} bc={:04x} de={:04x} hl={:04x} ix={:04x} iy={:04x} sp={:04x} pc={:04x}",
            c.a, c.f, c.bc, c.de, c.hl, c.ix, c.iy, c.sp, c.pc
        )
    }

    /// Reads physical memory without side effects.
    pub fn peek(&mut self, addr: u32) -> u8 {
        self.board.mem_read(addr)
    }
}

/// How many CPU clock cycles pass in one frame.
pub const FRAME_CYCLES: u32 = LINE_CYCLES * LINES as u32;

// The ratios in `advance` hold for these clocks.
const _: () = assert!(CLOCK_HZ / 320 * 13 == keyboard::MACHINE_HZ);
const _: () = assert!(CLOCK_HZ / 80 * 3 == ay::TICK_HZ);

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine whose boot ROM starts with `program`, and whose keyboard
    /// does nothing.
    fn machine(program: &[u8]) -> Machine {
        let mut rom = vec![0x76; BOOT_ROM_SIZE];
        rom[..program.len()].copy_from_slice(program);
        let mut keyboard = vec![0xc4; keyboard::ROM_SIZE];
        keyboard[..2].copy_from_slice(&[0x30, 0]);
        Machine::new(&rom, &keyboard, 48_000).unwrap()
    }

    #[test]
    fn shows_the_video_memory() {
        // LD BC,8203h; LD A,0E4h; OUT (C),A; HALT: the byte at column 2,
        // row 3 holds the levels 0, 1, 2 and 3.
        let mut m = machine(&[0x01, 0x03, 0x82, 0x3e, 0xe4, 0xed, 0x79, 0x76]);
        m.run(2 * FRAME_CYCLES);
        let at = 3 * WIDTH + 8;
        assert_eq!(m.picture()[at..at + 4], [0, 1, 2, 3]);
        assert_eq!(m.picture().iter().filter(|p| **p != 0).count(), 3);
    }

    #[test]
    fn scrolls_the_picture() {
        // As above, then LD A,2; OUT (0D0h),A.
        let mut m = machine(&[
            0x01, 0x03, 0x82, 0x3e, 0xe4, 0xed, 0x79, 0x3e, 0x02, 0xd3, 0xd0, 0x76,
        ]);
        m.run(2 * FRAME_CYCLES);
        assert_eq!(m.picture()[WIDTH + 9], 1);
    }

    #[test]
    fn the_drive_is_heard_only_when_asked_for() {
        // Switches the disk motor on, and stops.
        let program = [
            0x3e, 0xff, 0xed, 0x39, 0x0b, 0x3e, 0x10, 0xed, 0x39, 0x0a, 0x76,
        ];
        for on in [false, true] {
            let mut m = machine(&program);
            m.insert(0, Some(Disk::blank()));
            m.hear_drive(on);
            m.run(CLOCK_HZ);
            assert!(m.motor());
            assert_eq!(m.take_samples().iter().any(|s| *s != 0.0), on);

            // A seek adds knocks, which are louder than the motor.
            m.fdc().read_data();
            for byte in [0x0f, 0, 20] {
                m.fdc().write_data(byte);
            }
            m.run(CLOCK_HZ / 4);
            let loudest = m.take_samples().iter().fold(0f32, |a, s| a.max(s.abs()));
            assert_eq!(loudest > 0.1, on, "{loudest}");

            m.hear_drive(false);
            m.run(CLOCK_HZ / 4);
            assert!(m.take_samples().iter().all(|s| *s == 0.0));
        }
    }

    #[test]
    fn the_start_ends_when_the_drive_rests() {
        // Releases the controller, sends it a Recalibrate command, and stops.
        let mut m = machine(&[0xdb, 0x84, 0x3e, 0x07, 0xd3, 0x81, 0xaf, 0xd3, 0x81, 0x76]);
        assert!(!m.is_starting(), "there is no diskette");
        m.insert(0, Some(Disk::blank()));
        m.run(CLOCK_HZ);
        assert!(m.is_starting());
        m.run(CLOCK_HZ);
        m.run(CLOCK_HZ);
        assert!(!m.is_starting());

        m.reset();
        assert!(m.is_starting());
        m.end_start();
        assert!(!m.is_starting());
    }

    #[test]
    fn makes_sound_at_the_sample_rate() {
        let mut m = machine(&[0x76]);
        for _ in 0..50 {
            m.run(FRAME_CYCLES);
        }
        assert_eq!(m.frames(), 50);
        assert!((95_998..=96_002).contains(&m.take_samples().len()));
    }
}
