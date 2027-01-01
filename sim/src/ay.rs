// SPDX-License-Identifier: Apache-2.0

//! The AY-3-8912 sound generator of the TIM-011 sound card.
//!
//! The generator runs at one eighth of its clock: [`Ay::tick`] is called
//! [`TICK_HZ`] times per second.

/// The chip's clock on the sound card.
pub const AY_CLOCK_HZ: u32 = 1_843_200;
/// How often [`Ay::tick`] is called in one second.
pub const TICK_HZ: u32 = AY_CLOCK_HZ / 8;

/// Output levels of the 16 volume steps.
const LEVELS: [f32; 16] = [
    0.0, 0.009_99, 0.014_45, 0.021_06, 0.030_70, 0.045_55, 0.064_50, 0.107_36, 0.126_59, 0.204_99,
    0.292_21, 0.372_84, 0.492_53, 0.635_32, 0.805_58, 1.0,
];

/// The bits of each register that the chip keeps.
const MASKS: [u8; 16] = [
    0xff, 0x0f, 0xff, 0x0f, 0xff, 0x0f, 0x1f, 0xff, 0x1f, 0x1f, 0x1f, 0xff, 0xff, 0x0f, 0xff, 0xff,
];

/// The chip state.
pub struct Ay {
    regs: [u8; 16],
    selected: u8,
    tone_count: [u16; 3],
    tone: [bool; 3],
    noise_count: u16,
    noise: u32,
    env_count: u32,
    env_step: u8,
    env_attack: bool,
    env_holding: bool,
    /// The joystick on port A: a cleared bit is a closed switch.
    pub port_a: u8,
}

impl Default for Ay {
    fn default() -> Self {
        Self::new()
    }
}

impl Ay {
    /// Creates a chip in its reset state.
    pub fn new() -> Self {
        Ay {
            regs: [0; 16],
            selected: 0,
            tone_count: [0; 3],
            tone: [false; 3],
            noise_count: 0,
            noise: 1,
            env_count: 0,
            env_step: 0,
            env_attack: false,
            env_holding: true,
            port_a: 0xff,
        }
    }

    /// Selects a register. The chip ignores an address above 15.
    pub fn select(&mut self, v: u8) {
        self.selected = v;
    }

    /// Writes the selected register.
    pub fn write(&mut self, v: u8) {
        let n = usize::from(self.selected);
        if n >= 16 {
            return;
        }
        self.regs[n] = v & MASKS[n];
        if n == 13 {
            self.env_attack = v & 4 != 0;
            self.env_step = 0;
            self.env_count = 0;
            self.env_holding = false;
        }
    }

    /// Reads the selected register.
    pub fn read(&self) -> u8 {
        match self.selected {
            14 if self.regs[7] & 0x40 == 0 => self.port_a,
            n if n < 16 => self.regs[usize::from(n)],
            _ => 0xff,
        }
    }

    fn period(&self, channel: usize) -> u16 {
        let p = u16::from_le_bytes([self.regs[2 * channel], self.regs[2 * channel + 1]]);
        p.max(1)
    }

    fn envelope_level(&self) -> u8 {
        if self.env_attack {
            self.env_step
        } else {
            15 - self.env_step
        }
    }

    fn step_envelope(&mut self) {
        if self.env_holding {
            return;
        }
        if self.env_step < 15 {
            self.env_step += 1;
            return;
        }
        let shape = self.regs[13];
        let (cont, alternate, hold) = (shape & 8 != 0, shape & 2 != 0, shape & 1 != 0);
        if !cont {
            // The level goes to 0 and stays there.
            self.env_attack = false;
            self.env_holding = true;
        } else if hold {
            if alternate {
                self.env_attack = !self.env_attack;
            }
            self.env_holding = true;
        } else {
            if alternate {
                self.env_attack = !self.env_attack;
            }
            self.env_step = 0;
        }
    }

    /// Advances the generators and returns the levels of channels A, B, C.
    pub fn tick(&mut self) -> [f32; 3] {
        for ch in 0..3 {
            self.tone_count[ch] += 1;
            if self.tone_count[ch] >= self.period(ch) {
                self.tone_count[ch] = 0;
                self.tone[ch] = !self.tone[ch];
            }
        }
        self.noise_count += 1;
        if self.noise_count >= 2 * u16::from(self.regs[6].max(1)) {
            self.noise_count = 0;
            let bit = (self.noise ^ self.noise >> 3) & 1;
            self.noise = self.noise >> 1 | bit << 16;
        }
        self.env_count += 1;
        let env_period = u16::from_le_bytes([self.regs[11], self.regs[12]]).max(1);
        if self.env_count >= 2 * u32::from(env_period) {
            self.env_count = 0;
            self.step_envelope();
        }
        let mixer = self.regs[7];
        let noise = self.noise & 1 != 0;
        let mut out = [0.0; 3];
        for (ch, level) in out.iter_mut().enumerate() {
            let tone_on = self.tone[ch] || mixer & 1 << ch != 0;
            let noise_on = noise || mixer & 8 << ch != 0;
            if tone_on && noise_on {
                let volume = self.regs[8 + ch];
                let step = if volume & 0x10 != 0 {
                    self.envelope_level()
                } else {
                    volume & 0x0f
                };
                *level = LEVELS[usize::from(step)];
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(ay: &mut Ay, register: u8, value: u8) {
        ay.select(register);
        ay.write(value);
    }

    #[test]
    fn plays_a_tone_of_the_right_pitch() {
        let mut ay = Ay::new();
        // 1843200 / 16 / 262 = 440 Hz on channel B.
        set(&mut ay, 2, 6);
        set(&mut ay, 3, 1);
        set(&mut ay, 7, 0x3d);
        set(&mut ay, 9, 15);
        let mut rises = 0;
        let mut last = 0.0;
        for _ in 0..TICK_HZ {
            let [a, b, c] = ay.tick();
            assert_eq!((a, c), (0.0, 0.0));
            if b > last {
                rises += 1;
            }
            last = b;
        }
        assert!((439..=440).contains(&rises), "{rises} Hz");
    }

    #[test]
    fn the_envelope_falls_and_stays_silent() {
        let mut ay = Ay::new();
        set(&mut ay, 7, 0x3f);
        set(&mut ay, 8, 0x10);
        set(&mut ay, 11, 1);
        set(&mut ay, 13, 0);
        assert_eq!(ay.tick()[0], 1.0);
        for _ in 0..64 {
            ay.tick();
        }
        assert_eq!(ay.tick()[0], 0.0);
    }

    #[test]
    fn the_joystick_is_on_port_a() {
        let mut ay = Ay::new();
        ay.port_a = 0xfe;
        ay.select(14);
        assert_eq!(ay.read(), 0xfe);
        ay.select(16);
        assert_eq!(ay.read(), 0xff);
    }
}
