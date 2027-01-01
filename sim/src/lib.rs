// SPDX-License-Identifier: Apache-2.0

//! A simulator of the TIM-011, a CP/M school computer that the Mihajlo
//! Pupin Institute in Belgrade made from 1987.
//!
//! [`machine::Machine`] is the computer. It needs the boot ROM and the
//! keyboard ROM, and it does not depend on a browser or an operating
//! system.

pub mod ay;
pub mod cdp1802;
pub mod disk;
pub mod drive_sound;
pub mod fdc;
pub mod keyboard;
pub mod layout;
pub mod machine;
pub mod monitor;
pub mod onchip;
pub mod z180;

/// The CPU clock.
pub const CLOCK_HZ: u32 = 6_144_000;
