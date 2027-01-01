// SPDX-License-Identifier: Apache-2.0

//! The RCA CDP1802 CPU, which runs the TIM-011 keyboard.
//!
//! One machine cycle is 8 clock cycles. An instruction takes two machine
//! cycles, and the long branches, long skips and NOP take three.

/// What the CPU is connected to.
pub trait Bus {
    /// Reads a byte of memory.
    fn read(&mut self, addr: u16) -> u8;
    /// Writes a byte of memory.
    fn write(&mut self, addr: u16, value: u8);
    /// Output instruction `n`, 1 to 7, with the byte on the data bus.
    fn output(&mut self, n: u8, value: u8);
    /// The EF inputs. Bit 0 is EF1; a set bit is an active input.
    fn flags(&self) -> u8;
    /// The interrupt request.
    fn interrupt(&self) -> bool;
}

/// The CPU state.
pub struct Cdp1802 {
    r: [u16; 16],
    d: u8,
    df: bool,
    p: u8,
    x: u8,
    t: u8,
    ie: bool,
    /// The Q output.
    pub q: bool,
    idle: bool,
}

impl Default for Cdp1802 {
    fn default() -> Self {
        Self::new()
    }
}

impl Cdp1802 {
    /// Creates a CPU in its reset state.
    pub fn new() -> Self {
        Cdp1802 {
            r: [0; 16],
            d: 0,
            df: false,
            p: 0,
            x: 0,
            t: 0,
            ie: true,
            q: false,
            idle: false,
        }
    }

    fn fetch(&mut self, bus: &mut impl Bus) -> u8 {
        let p = usize::from(self.p);
        let v = bus.read(self.r[p]);
        self.r[p] = self.r[p].wrapping_add(1);
        v
    }

    fn add(&mut self, a: u8, b: u8, carry: bool) {
        let r = u16::from(a) + u16::from(b) + u16::from(carry);
        self.d = r as u8;
        self.df = r > 0xff;
    }

    /// Runs one instruction or interrupt response, and returns the number of
    /// machine cycles it took.
    pub fn step(&mut self, bus: &mut impl Bus) -> u32 {
        if self.ie && bus.interrupt() {
            self.idle = false;
            self.t = self.x << 4 | self.p;
            self.p = 1;
            self.x = 2;
            self.ie = false;
            return 1;
        }
        if self.idle {
            return 1;
        }
        let op = self.fetch(bus);
        let n = usize::from(op & 0x0f);
        let x = usize::from(self.x);
        let p = usize::from(self.p);
        match op >> 4 {
            0x0 if n == 0 => self.idle = true,
            0x0 => self.d = bus.read(self.r[n]),
            0x1 => self.r[n] = self.r[n].wrapping_add(1),
            0x2 => self.r[n] = self.r[n].wrapping_sub(1),
            0x3 => {
                let target = bus.read(self.r[p]);
                let ef = bus.flags();
                let taken = match op & 7 {
                    0 => true,
                    1 => self.q,
                    2 => self.d == 0,
                    3 => self.df,
                    i => ef & 1 << (i - 4) != 0,
                };
                if taken != (op & 8 != 0) {
                    self.r[p] = self.r[p] & 0xff00 | u16::from(target);
                } else {
                    self.r[p] = self.r[p].wrapping_add(1);
                }
            }
            0x4 => {
                self.d = bus.read(self.r[n]);
                self.r[n] = self.r[n].wrapping_add(1);
            }
            0x5 => bus.write(self.r[n], self.d),
            0x6 => match op & 0x0f {
                0 => self.r[x] = self.r[x].wrapping_add(1),
                i @ 1..=7 => {
                    let v = bus.read(self.r[x]);
                    self.r[x] = self.r[x].wrapping_add(1);
                    bus.output(i, v);
                }
                8 => {}
                _ => {
                    // No input port is fitted: the bus floats high.
                    self.d = 0xff;
                    bus.write(self.r[x], 0xff);
                }
            },
            0x7 => self.exec_7(bus, op),
            0x8 => self.d = self.r[n] as u8,
            0x9 => self.d = (self.r[n] >> 8) as u8,
            0xa => self.r[n] = self.r[n] & 0xff00 | u16::from(self.d),
            0xb => self.r[n] = self.r[n] & 0x00ff | u16::from(self.d) << 8,
            0xc => {
                self.exec_long(bus, op);
                return 3;
            }
            0xd => self.p = op & 0x0f,
            0xe => self.x = op & 0x0f,
            _ => self.exec_f(bus, op),
        }
        2
    }

    fn exec_7(&mut self, bus: &mut impl Bus, op: u8) {
        let x = usize::from(self.x);
        match op & 0x0f {
            0x0 | 0x1 => {
                let v = bus.read(self.r[x]);
                self.r[x] = self.r[x].wrapping_add(1);
                self.x = v >> 4;
                self.p = v & 0x0f;
                self.ie = op & 1 == 0;
            }
            0x2 => {
                self.d = bus.read(self.r[x]);
                self.r[x] = self.r[x].wrapping_add(1);
            }
            0x3 => {
                bus.write(self.r[x], self.d);
                self.r[x] = self.r[x].wrapping_sub(1);
            }
            0x4 => {
                let v = bus.read(self.r[x]);
                self.add(v, self.d, self.df);
            }
            0x5 => {
                let v = bus.read(self.r[x]);
                self.add(v, !self.d, self.df);
            }
            0x6 => {
                let c = self.df;
                self.df = self.d & 1 != 0;
                self.d = self.d >> 1 | u8::from(c) << 7;
            }
            0x7 => {
                let v = bus.read(self.r[x]);
                self.add(self.d, !v, self.df);
            }
            0x8 => bus.write(self.r[x], self.t),
            0x9 => {
                self.t = self.x << 4 | self.p;
                bus.write(self.r[2], self.t);
                self.x = self.p;
                self.r[2] = self.r[2].wrapping_sub(1);
            }
            0xa => self.q = false,
            0xb => self.q = true,
            0xc => {
                let v = self.fetch(bus);
                self.add(v, self.d, self.df);
            }
            0xd => {
                let v = self.fetch(bus);
                self.add(v, !self.d, self.df);
            }
            0xe => {
                let c = self.df;
                self.df = self.d & 0x80 != 0;
                self.d = self.d << 1 | u8::from(c);
            }
            _ => {
                let v = self.fetch(bus);
                self.add(self.d, !v, self.df);
            }
        }
    }

    /// The long branches and long skips.
    fn exec_long(&mut self, bus: &mut impl Bus, op: u8) {
        let p = usize::from(self.p);
        let low = op & 0x0f;
        if low == 4 {
            return;
        }
        let skip = low & 4 != 0;
        let holds = match low & 3 {
            0 => true,
            1 => self.q,
            2 => self.d == 0,
            _ => self.df,
        };
        if !skip {
            // LBR, LBQ, LBZ, LBDF, then NLBR, LBNQ, LBNZ, LBNF.
            if holds != (low & 8 != 0) {
                let hi = self.fetch(bus);
                let lo = self.fetch(bus);
                self.r[p] = u16::from_be_bytes([hi, lo]);
            } else {
                self.r[p] = self.r[p].wrapping_add(2);
            }
            return;
        }
        // LSNQ, LSNZ, LSNF, then LSIE, LSQ, LSZ, LSDF.
        let taken = match low {
            0xc => self.ie,
            _ => holds == (low & 8 != 0),
        };
        if taken {
            self.r[p] = self.r[p].wrapping_add(2);
        }
    }

    fn exec_f(&mut self, bus: &mut impl Bus, op: u8) {
        let low = op & 0x0f;
        match low {
            0x6 => {
                self.df = self.d & 1 != 0;
                self.d >>= 1;
                return;
            }
            0xe => {
                self.df = self.d & 0x80 != 0;
                self.d <<= 1;
                return;
            }
            _ => {}
        }
        let v = if low & 8 != 0 {
            self.fetch(bus)
        } else {
            bus.read(self.r[usize::from(self.x)])
        };
        match low & 7 {
            0 => self.d = v,
            1 => self.d |= v,
            2 => self.d &= v,
            3 => self.d ^= v,
            4 => self.add(v, self.d, false),
            5 => self.add(v, !self.d, true),
            _ => self.add(self.d, !v, true),
        }
    }
}
