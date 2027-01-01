// SPDX-License-Identifier: Apache-2.0

//! The noise of the floppy drive: the motor, the diskette that rubs in its
//! jacket, and a knock for each step of the head.
//!
//! The times come from the simulated drive. The sounds are made by
//! calculation and imitate a 3.5 inch drive in general. They are not
//! recordings of the drive in a TIM-011.

use std::f32::consts::TAU;

/// Turns of the diskette per second.
const TURNS: f32 = 5.0;
/// The time in which the motor mostly reaches or loses its speed, in seconds.
const SPIN_TIME: f32 = 0.25;
/// What a step of the head makes ring: frequency in Hz, decay time in
/// seconds, and level.
const STEP_RINGS: [(f32, f32, f32); 3] = [
    (140.0, 0.012, 0.10),
    (620.0, 0.005, 0.07),
    (2300.0, 0.002, 0.04),
];
const MOTOR_LEVEL: f32 = 0.012;
const RUB_LEVEL: f32 = 0.05;
/// The sample rate at which the noise has the level above.
const RUB_RATE: f32 = 48_000.0;

/// A damped oscillator, as the real and imaginary part of a turning vector.
struct Ring {
    state: (f32, f32),
    turn: (f32, f32),
    level: f32,
}

/// Makes the noise of one drive, sample by sample.
pub struct DriveSound {
    rate: f32,
    rings: [Ring; 3],
    /// The speed of the motor, 0 to 1.
    speed: f32,
    /// The angle of the diskette, in turns.
    angle: f32,
    /// The phase of the motor's hum, in periods.
    hum: f32,
    noise: u32,
    /// The noise after two low-pass filters, and the share of its way to the
    /// input that each filter goes in one sample.
    low: f32,
    lower: f32,
    low_share: f32,
    lower_share: f32,
    rub_level: f32,
}

impl DriveSound {
    /// Creates a drive for a number of samples per second, at least 8000.
    /// `motor` says whether its motor runs already.
    pub fn new(sample_rate: u32, motor: bool) -> Self {
        let rate = sample_rate as f32;
        let share = |hz: f32| 1.0 - (-TAU * hz / rate).exp();
        DriveSound {
            rate,
            rings: STEP_RINGS.map(|(hz, decay, level)| {
                let (sin, cos) = (TAU * hz / rate).sin_cos();
                let fade = (-1.0 / (decay * rate)).exp();
                Ring {
                    state: (0.0, 0.0),
                    turn: (fade * cos, fade * sin),
                    level,
                }
            }),
            speed: if motor { 1.0 } else { 0.0 },
            angle: 0.0,
            hum: 0.0,
            noise: 0x1234_5678,
            low: 0.0,
            lower: 0.0,
            low_share: share(2000.0),
            lower_share: share(300.0),
            rub_level: RUB_LEVEL * (rate / RUB_RATE).sqrt(),
        }
    }

    /// The next sample. `step` says whether a head has stepped since the last
    /// one.
    pub fn sample(&mut self, motor: bool, diskette: bool, step: bool) -> f32 {
        let goal = if motor { 1.0 } else { 0.0 };
        self.speed += (goal - self.speed) / (SPIN_TIME * self.rate);
        if !motor && self.speed < 0.001 {
            self.speed = 0.0;
        }
        self.angle = (self.angle + self.speed * TURNS / self.rate).fract();
        self.hum = (self.hum + self.speed * 24.0 * TURNS / self.rate).fract();

        let mut out = 0.0;
        for ring in &mut self.rings {
            if step {
                ring.state.1 += ring.level;
            }
            let ((x, y), (c, s)) = (ring.state, ring.turn);
            ring.state = (x * c - y * s, x * s + y * c);
            out += ring.state.0;
            // Very small numbers are slow on some processors.
            if ring.state.0.abs() + ring.state.1.abs() < 1e-9 {
                ring.state = (0.0, 0.0);
            }
        }
        if self.speed > 0.0 {
            let phase = TAU * self.hum;
            out += MOTOR_LEVEL * self.speed * (phase.sin() + 0.4 * (3.0 * phase).sin());
            if diskette {
                // Noise between about 300 and 2000 Hz. It swells once in
                // each turn.
                self.noise ^= self.noise << 13;
                self.noise ^= self.noise >> 17;
                self.noise ^= self.noise << 5;
                let white = self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0;
                self.low += (white - self.low) * self.low_share;
                self.lower += (self.low - self.lower) * self.lower_share;
                let swell = 0.6 + 0.4 * (TAU * self.angle).sin();
                out += self.rub_level * self.speed * swell * (self.low - self.lower);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    /// The loudest sample in a number of seconds.
    fn loudest(s: &mut DriveSound, seconds: f32, motor: bool, diskette: bool) -> f32 {
        (0..(seconds * RATE as f32) as u32)
            .map(|_| s.sample(motor, diskette, false).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn a_drive_at_rest_is_silent() {
        let mut s = DriveSound::new(RATE, false);
        assert_eq!(loudest(&mut s, 1.0, false, true), 0.0);
    }

    #[test]
    fn the_motor_starts_and_stops() {
        let mut s = DriveSound::new(RATE, false);
        let early = loudest(&mut s, 0.02, true, false);
        let empty = loudest(&mut s, 2.0, true, false);
        let full = loudest(&mut s, 2.0, true, true);
        assert!(early < empty && empty < full, "{early} {empty} {full}");
        loudest(&mut s, 3.0, false, true);
        assert_eq!(loudest(&mut s, 0.1, false, true), 0.0);
    }

    #[test]
    fn the_diskette_is_as_loud_at_every_rate() {
        for rate in [8_000, 22_050, RATE, 192_000] {
            let mut s = DriveSound::new(rate, true);
            let power = (0..4 * rate)
                .map(|_| s.sample(true, true, false).powi(2))
                .sum::<f32>();
            let level = (power / (4 * rate) as f32).sqrt();
            assert!((0.008..0.016).contains(&level), "{level} at {rate} Hz");
        }
    }

    #[test]
    fn a_step_knocks_and_fades() {
        for rate in [8_000, RATE, 192_000] {
            let mut s = DriveSound::new(rate, false);
            s.sample(false, true, true);
            let knock = (0..rate / 100)
                .map(|_| s.sample(false, true, false).abs())
                .fold(0.0, f32::max);
            assert!((0.05..0.3).contains(&knock), "{knock} at {rate} Hz");
            for _ in 0..rate {
                s.sample(false, true, false);
            }
            assert_eq!(s.sample(false, true, false), 0.0);
        }
    }
}
