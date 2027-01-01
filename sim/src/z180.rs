// SPDX-License-Identifier: Apache-2.0

//! The HD64180 (Z180) CPU core: registers, MMU and instruction set.
//!
//! The on-chip peripherals are in [`crate::onchip`].
//! Instruction times are the T-state counts of the Z180 data sheet with no
//! wait states; wait states are added for each memory and I/O access, as
//! programmed in the DCNTL register.

use crate::onchip::{OnChip, Pins};

/// What the CPU is connected to: physical memory and external I/O.
pub trait Bus {
    /// Reads a byte of physical memory.
    fn mem_read(&mut self, addr: u32) -> u8;
    /// Writes a byte of physical memory.
    fn mem_write(&mut self, addr: u32, value: u8);
    /// Reads an external I/O port. All 16 address bits are decoded.
    fn io_read(&mut self, port: u16) -> u8;
    /// Writes an external I/O port. All 16 address bits are decoded.
    fn io_write(&mut self, port: u16, value: u8);
    /// The level of the DREQ1 request, true when a device asks for DMA.
    fn dreq1(&self) -> bool;
    /// Signals that the DMA byte now transferred is the last one.
    fn tend1(&mut self);
    /// The external interrupt and serial inputs.
    fn pins(&self) -> Pins;
}

const SF: u8 = 0x80;
const ZF: u8 = 0x40;
const HF: u8 = 0x10;
const PF: u8 = 0x04;
const NF: u8 = 0x02;
const CF: u8 = 0x01;

/// Which register HL stands for in the current instruction.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Index {
    Hl,
    Ix,
    Iy,
}

/// The CPU state.
pub struct Z180 {
    pub a: u8,
    pub f: u8,
    pub bc: u16,
    pub de: u16,
    pub hl: u16,
    af2: u16,
    bc2: u16,
    de2: u16,
    hl2: u16,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    i: u8,
    r: u8,
    im: u8,
    iff1: bool,
    iff2: bool,
    /// Interrupts are held off for one instruction after EI.
    ei_shadow: bool,
    /// Set by HALT and SLP, cleared by an interrupt.
    pub halted: bool,
    sleeping: bool,
    /// The on-chip peripherals.
    pub onchip: OnChip,
    /// Clock cycles of the current step.
    t: u32,
    refresh: u32,
    /// Number of illegal instruction traps taken since reset.
    pub traps: u32,
}

impl Default for Z180 {
    fn default() -> Self {
        Self::new()
    }
}

fn parity(v: u8) -> u8 {
    if v.count_ones() & 1 == 0 {
        PF
    } else {
        0
    }
}

fn sz(v: u8) -> u8 {
    (v & SF) | if v == 0 { ZF } else { 0 }
}

impl Z180 {
    /// Creates a CPU in its reset state.
    pub fn new() -> Self {
        Z180 {
            a: 0xff,
            f: 0xff,
            bc: 0,
            de: 0,
            hl: 0,
            af2: 0,
            bc2: 0,
            de2: 0,
            hl2: 0,
            ix: 0,
            iy: 0,
            sp: 0,
            pc: 0,
            i: 0,
            r: 0,
            im: 0,
            iff1: false,
            iff2: false,
            ei_shadow: false,
            halted: false,
            sleeping: false,
            onchip: OnChip::new(),
            t: 0,
            refresh: 0,
            traps: 0,
        }
    }

    /// Translates a logical address to a physical address.
    pub fn translate(&self, addr: u16) -> u32 {
        let page = (addr >> 12) as u8;
        let bank = if page >= self.onchip.cbar >> 4 {
            self.onchip.cbr
        } else if page >= self.onchip.cbar & 0x0f {
            self.onchip.bbr
        } else {
            0
        };
        (u32::from(addr) + (u32::from(bank) << 12)) & 0xf_ffff
    }

    fn rd(&mut self, bus: &mut impl Bus, addr: u16) -> u8 {
        self.t += self.onchip.mem_waits();
        bus.mem_read(self.translate(addr))
    }

    fn wr(&mut self, bus: &mut impl Bus, addr: u16, v: u8) {
        self.t += self.onchip.mem_waits();
        bus.mem_write(self.translate(addr), v);
    }

    fn rd16(&mut self, bus: &mut impl Bus, addr: u16) -> u16 {
        let lo = self.rd(bus, addr);
        let hi = self.rd(bus, addr.wrapping_add(1));
        u16::from_le_bytes([lo, hi])
    }

    fn wr16(&mut self, bus: &mut impl Bus, addr: u16, v: u16) {
        let [lo, hi] = v.to_le_bytes();
        self.wr(bus, addr, lo);
        self.wr(bus, addr.wrapping_add(1), hi);
    }

    fn fetch(&mut self, bus: &mut impl Bus) -> u8 {
        let v = self.rd(bus, self.pc);
        self.pc = self.pc.wrapping_add(1);
        v
    }

    fn fetch16(&mut self, bus: &mut impl Bus) -> u16 {
        let lo = self.fetch(bus);
        let hi = self.fetch(bus);
        u16::from_le_bytes([lo, hi])
    }

    fn opcode(&mut self, bus: &mut impl Bus) -> u8 {
        self.r = (self.r & 0x80) | (self.r.wrapping_add(1) & 0x7f);
        self.fetch(bus)
    }

    fn io_in(&mut self, bus: &mut impl Bus, port: u16) -> u8 {
        if self.onchip.decodes(port) {
            self.onchip.read((port & 0x3f) as u8)
        } else {
            self.t += self.onchip.io_waits();
            bus.io_read(port)
        }
    }

    fn io_out(&mut self, bus: &mut impl Bus, port: u16, v: u8) {
        if self.onchip.decodes(port) {
            self.onchip.write((port & 0x3f) as u8, v);
        } else {
            self.t += self.onchip.io_waits();
            bus.io_write(port, v);
        }
    }

    fn push(&mut self, bus: &mut impl Bus, v: u16) {
        self.sp = self.sp.wrapping_sub(2);
        self.wr16(bus, self.sp, v);
    }

    fn pop(&mut self, bus: &mut impl Bus) -> u16 {
        let v = self.rd16(bus, self.sp);
        self.sp = self.sp.wrapping_add(2);
        v
    }

    fn af(&self) -> u16 {
        u16::from_be_bytes([self.a, self.f])
    }

    fn set_af(&mut self, v: u16) {
        [self.a, self.f] = v.to_be_bytes();
    }

    /// Reads register `r`, one of B C D E H L A in the instruction encoding.
    fn reg(&self, r: u8) -> u8 {
        match r {
            0 => (self.bc >> 8) as u8,
            1 => self.bc as u8,
            2 => (self.de >> 8) as u8,
            3 => self.de as u8,
            4 => (self.hl >> 8) as u8,
            5 => self.hl as u8,
            _ => self.a,
        }
    }

    fn set_reg(&mut self, r: u8, v: u8) {
        let hi = |w: u16| (w & 0x00ff) | (u16::from(v) << 8);
        let lo = |w: u16| (w & 0xff00) | u16::from(v);
        match r {
            0 => self.bc = hi(self.bc),
            1 => self.bc = lo(self.bc),
            2 => self.de = hi(self.de),
            3 => self.de = lo(self.de),
            4 => self.hl = hi(self.hl),
            5 => self.hl = lo(self.hl),
            _ => self.a = v,
        }
    }

    fn index(&self, x: Index) -> u16 {
        match x {
            Index::Hl => self.hl,
            Index::Ix => self.ix,
            Index::Iy => self.iy,
        }
    }

    fn set_index(&mut self, x: Index, v: u16) {
        match x {
            Index::Hl => self.hl = v,
            Index::Ix => self.ix = v,
            Index::Iy => self.iy = v,
        }
    }

    fn pair(&self, n: u8, x: Index) -> u16 {
        match n {
            0 => self.bc,
            1 => self.de,
            2 => self.index(x),
            _ => self.sp,
        }
    }

    fn set_pair(&mut self, n: u8, x: Index, v: u16) {
        match n {
            0 => self.bc = v,
            1 => self.de = v,
            2 => self.set_index(x, v),
            _ => self.sp = v,
        }
    }

    fn cond(&self, c: u8) -> bool {
        let bit = match c >> 1 {
            0 => ZF,
            1 => CF,
            2 => PF,
            _ => SF,
        };
        (self.f & bit != 0) == (c & 1 != 0)
    }

    /// The address of the memory operand: HL, or IX or IY plus a displacement.
    fn operand(&mut self, bus: &mut impl Bus, x: Index) -> u16 {
        if x == Index::Hl {
            return self.hl;
        }
        let d = self.fetch(bus) as i8;
        self.index(x).wrapping_add(d as u16)
    }

    fn alu(&mut self, op: u8, v: u8) {
        let a = self.a;
        let carry = self.f & CF;
        match op {
            0 | 1 => {
                let c = if op == 1 { carry } else { 0 };
                let r = u16::from(a) + u16::from(v) + u16::from(c);
                let b = r as u8;
                self.f = sz(b)
                    | ((a ^ v ^ b) & HF)
                    | if (a ^ b) & (v ^ b) & 0x80 != 0 { PF } else { 0 }
                    | (r >> 8) as u8;
                self.a = b;
            }
            2 | 3 | 7 => {
                let c = if op == 3 { carry } else { 0 };
                let r = u16::from(a)
                    .wrapping_sub(u16::from(v))
                    .wrapping_sub(u16::from(c));
                let b = r as u8;
                self.f = sz(b)
                    | ((a ^ v ^ b) & HF)
                    | if (a ^ v) & (a ^ b) & 0x80 != 0 { PF } else { 0 }
                    | NF
                    | ((r >> 8) as u8 & CF);
                if op != 7 {
                    self.a = b;
                }
            }
            4 => {
                self.a = a & v;
                self.f = sz(self.a) | HF | parity(self.a);
            }
            5 => {
                self.a = a ^ v;
                self.f = sz(self.a) | parity(self.a);
            }
            _ => {
                self.a = a | v;
                self.f = sz(self.a) | parity(self.a);
            }
        }
    }

    fn inc8(&mut self, v: u8) -> u8 {
        let r = v.wrapping_add(1);
        self.f = (self.f & CF)
            | sz(r)
            | if r & 0x0f == 0 { HF } else { 0 }
            | if r == 0x80 { PF } else { 0 };
        r
    }

    fn dec8(&mut self, v: u8) -> u8 {
        let r = v.wrapping_sub(1);
        self.f = (self.f & CF)
            | sz(r)
            | if v & 0x0f == 0 { HF } else { 0 }
            | if r == 0x7f { PF } else { 0 }
            | NF;
        r
    }

    fn add16(&mut self, a: u16, b: u16) -> u16 {
        let r = u32::from(a) + u32::from(b);
        let half = (a & 0xfff) + (b & 0xfff) > 0xfff;
        self.f = (self.f & (SF | ZF | PF)) | if half { HF } else { 0 } | (r >> 16) as u8;
        r as u16
    }

    fn adc16(&mut self, b: u16) {
        let (a, c) = (self.hl, u16::from(self.f & CF));
        let r = u32::from(a) + u32::from(b) + u32::from(c);
        let w = r as u16;
        self.f = ((w >> 8) as u8 & SF)
            | if w == 0 { ZF } else { 0 }
            | ((a ^ b ^ w) >> 8) as u8 & HF
            | if (a ^ w) & (b ^ w) & 0x8000 != 0 {
                PF
            } else {
                0
            }
            | (r >> 16) as u8;
        self.hl = w;
    }

    fn sbc16(&mut self, b: u16) {
        let (a, c) = (self.hl, u16::from(self.f & CF));
        let r = u32::from(a)
            .wrapping_sub(u32::from(b))
            .wrapping_sub(u32::from(c));
        let w = r as u16;
        self.f = ((w >> 8) as u8 & SF)
            | if w == 0 { ZF } else { 0 }
            | ((a ^ b ^ w) >> 8) as u8 & HF
            | if (a ^ b) & (a ^ w) & 0x8000 != 0 {
                PF
            } else {
                0
            }
            | NF
            | ((r >> 16) as u8 & CF);
        self.hl = w;
    }

    fn daa(&mut self) {
        let a = self.a;
        let mut adjust = 0;
        let mut carry = self.f & CF;
        if self.f & HF != 0 || a & 0x0f > 9 {
            adjust |= 0x06;
        }
        if carry != 0 || a > 0x99 {
            adjust |= 0x60;
            carry = CF;
        }
        let r = if self.f & NF != 0 {
            a.wrapping_sub(adjust)
        } else {
            a.wrapping_add(adjust)
        };
        self.f = (self.f & NF) | sz(r) | parity(r) | ((a ^ r) & HF) | carry;
        self.a = r;
    }

    /// The rotates and shifts of the CB page. `op` 6 is an illegal opcode.
    fn shift(&mut self, op: u8, v: u8) -> u8 {
        let c = self.f & CF;
        let (r, out) = match op {
            0 => (v.rotate_left(1), v >> 7),
            1 => (v.rotate_right(1), v & 1),
            2 => (v << 1 | c, v >> 7),
            3 => (v >> 1 | c << 7, v & 1),
            4 => (v << 1, v >> 7),
            5 => (v >> 1 | v & 0x80, v & 1),
            _ => (v >> 1, v & 1),
        };
        self.f = sz(r) | parity(r) | out;
        r
    }

    fn bit(&mut self, b: u8, v: u8) {
        let r = v & (1 << b);
        self.f = (self.f & CF) | HF | (r & SF) | if r == 0 { ZF | PF } else { 0 };
    }

    /// Takes the illegal instruction trap. The saved address is one past the
    /// start of the instruction, or two past it when `third` says that the
    /// illegal byte is the last one of an opcode of the DDCB or FDCB page.
    fn trap(&mut self, bus: &mut impl Bus, third: bool) {
        self.traps += 1;
        self.onchip.set_trap(third);
        let pc = self.pc.wrapping_sub(if third { 2 } else { 1 });
        self.push(bus, pc);
        self.pc = 0;
        self.t += 12;
    }

    fn service(&mut self, bus: &mut impl Bus, code: u8) {
        self.iff1 = false;
        self.iff2 = false;
        let pc = self.pc;
        self.push(bus, pc);
        let vector = u16::from_be_bytes([self.i, self.onchip.il & 0xe0 | code]);
        self.pc = self.rd16(bus, vector);
        self.t += 18;
    }

    /// Runs one instruction, one interrupt acknowledge, or one DMA transfer,
    /// and returns the number of clock cycles it took.
    pub fn step(&mut self, bus: &mut impl Bus) -> u32 {
        self.t = 0;
        let pins = bus.pins();
        if let Some(cycles) = self.onchip.dma_step(bus) {
            self.t += cycles;
        } else if !self.interrupt(bus, pins) {
            self.ei_shadow = false;
            if self.halted {
                self.t += 3;
            } else {
                self.execute(bus);
            }
        }
        self.refresh += self.t;
        let period = self.onchip.refresh_period();
        if period != 0 {
            while self.refresh >= period {
                self.refresh -= period;
                self.t += self.onchip.refresh_cycles();
            }
        } else {
            self.refresh = 0;
        }
        self.onchip.advance(self.t, pins);
        self.t
    }

    fn interrupt(&mut self, bus: &mut impl Bus, pins: Pins) -> bool {
        if self.ei_shadow {
            return false;
        }
        let Some(source) = self.onchip.pending(pins) else {
            return false;
        };
        if !self.iff1 {
            // SLP, unlike HALT, ends on a request that is not accepted.
            if self.sleeping {
                self.halted = false;
                self.sleeping = false;
            }
            return false;
        }
        self.halted = false;
        self.sleeping = false;
        match source {
            None => {
                // INT0. No device on the TIM-011 drives the data bus during
                // the acknowledge, so modes 0 and 1 both run RST 38h.
                self.iff1 = false;
                self.iff2 = false;
                let pc = self.pc;
                self.push(bus, pc);
                self.t += self.onchip.acknowledge_waits();
                self.pc = if self.im == 2 {
                    let v = u16::from_be_bytes([self.i, 0xff]);
                    self.t += 18;
                    self.rd16(bus, v)
                } else {
                    self.t += 11;
                    0x38
                };
            }
            Some(code) => self.service(bus, code),
        }
        true
    }

    fn execute(&mut self, bus: &mut impl Bus) {
        let op = self.opcode(bus);
        match op {
            0xcb => self.exec_cb(bus),
            0xed => self.exec_ed(bus),
            0xdd => self.exec_index(bus, Index::Ix),
            0xfd => self.exec_index(bus, Index::Iy),
            _ => self.exec_main(bus, op),
        }
    }

    fn exec_main(&mut self, bus: &mut impl Bus, op: u8) {
        let y = op >> 3 & 7;
        let z = op & 7;
        match op {
            0x00 => self.t += 3,
            0x08 => {
                let af = self.af();
                let af2 = self.af2;
                self.set_af(af2);
                self.af2 = af;
                self.t += 4;
            }
            0x10 => {
                let d = self.fetch(bus) as i8;
                let b = self.reg(0).wrapping_sub(1);
                self.set_reg(0, b);
                self.t += 7;
                if b != 0 {
                    self.pc = self.pc.wrapping_add(d as u16);
                    self.t += 2;
                }
            }
            0x18 => {
                let d = self.fetch(bus) as i8;
                self.pc = self.pc.wrapping_add(d as u16);
                self.t += 8;
            }
            0x20 | 0x28 | 0x30 | 0x38 => {
                let d = self.fetch(bus) as i8;
                self.t += 6;
                if self.cond(y - 4) {
                    self.pc = self.pc.wrapping_add(d as u16);
                    self.t += 2;
                }
            }
            0x02 | 0x12 => {
                let addr = if op == 0x02 { self.bc } else { self.de };
                let a = self.a;
                self.wr(bus, addr, a);
                self.t += 7;
            }
            0x0a | 0x1a => {
                let addr = if op == 0x0a { self.bc } else { self.de };
                self.a = self.rd(bus, addr);
                self.t += 6;
            }
            0x32 => {
                let addr = self.fetch16(bus);
                let a = self.a;
                self.wr(bus, addr, a);
                self.t += 13;
            }
            0x3a => {
                let addr = self.fetch16(bus);
                self.a = self.rd(bus, addr);
                self.t += 12;
            }
            0x07 | 0x0f | 0x17 | 0x1f => {
                let keep = self.f & (SF | ZF | PF);
                let a = self.a;
                self.a = self.shift(y, a);
                self.f = keep | (self.f & CF);
                self.t += 3;
            }
            0x27 => {
                self.daa();
                self.t += 4;
            }
            0x2f => {
                self.a = !self.a;
                self.f |= HF | NF;
                self.t += 3;
            }
            0x37 => {
                self.f = (self.f & (SF | ZF | PF)) | CF;
                self.t += 3;
            }
            0x3f => {
                let c = self.f & CF;
                self.f = (self.f & (SF | ZF | PF)) | if c != 0 { HF } else { CF };
                self.t += 3;
            }
            0x01 | 0x11 | 0x21 | 0x31 | 0x09 | 0x19 | 0x29 | 0x39 | 0x22 | 0x2a | 0x03 | 0x13
            | 0x23 | 0x33 | 0x0b | 0x1b | 0x2b | 0x3b => {
                self.exec_pair(bus, op, Index::Hl);
            }
            0x34..=0x36 => self.exec_mem(bus, op, Index::Hl),
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x3c => {
                let v = self.reg(y);
                let v = self.inc8(v);
                self.set_reg(y, v);
                self.t += 4;
            }
            0x05 | 0x0d | 0x15 | 0x1d | 0x25 | 0x2d | 0x3d => {
                let v = self.reg(y);
                let v = self.dec8(v);
                self.set_reg(y, v);
                self.t += 4;
            }
            0x06 | 0x0e | 0x16 | 0x1e | 0x26 | 0x2e | 0x3e => {
                let v = self.fetch(bus);
                self.set_reg(y, v);
                self.t += 6;
            }
            0x76 => {
                self.halted = true;
                self.t += 3;
            }
            0x40..=0xbf => {
                if z == 6 || (op < 0x80 && y == 6) {
                    self.exec_mem(bus, op, Index::Hl);
                } else {
                    let v = self.reg(z);
                    if op < 0x80 {
                        self.set_reg(y, v);
                    } else {
                        self.alu(y, v);
                    }
                    self.t += 4;
                }
            }
            0xc0 | 0xc8 | 0xd0 | 0xd8 | 0xe0 | 0xe8 | 0xf0 | 0xf8 => {
                self.t += 5;
                if self.cond(y) {
                    self.pc = self.pop(bus);
                    self.t += 5;
                }
            }
            0xc1 | 0xd1 | 0xf1 => {
                let v = self.pop(bus);
                match op {
                    0xc1 => self.bc = v,
                    0xd1 => self.de = v,
                    _ => self.set_af(v),
                }
                self.t += 9;
            }
            0xc5 | 0xd5 | 0xf5 => {
                let v = match op {
                    0xc5 => self.bc,
                    0xd5 => self.de,
                    _ => self.af(),
                };
                self.push(bus, v);
                self.t += 11;
            }
            0xe1 | 0xe5 | 0xe3 | 0xe9 | 0xf9 => self.exec_pair(bus, op, Index::Hl),
            0xc2 | 0xca | 0xd2 | 0xda | 0xe2 | 0xea | 0xf2 | 0xfa => {
                let addr = self.fetch16(bus);
                self.t += 6;
                if self.cond(y) {
                    self.pc = addr;
                    self.t += 3;
                }
            }
            0xc3 => {
                self.pc = self.fetch16(bus);
                self.t += 9;
            }
            0xc4 | 0xcc | 0xd4 | 0xdc | 0xe4 | 0xec | 0xf4 | 0xfc => {
                let addr = self.fetch16(bus);
                self.t += 6;
                if self.cond(y) {
                    let pc = self.pc;
                    self.push(bus, pc);
                    self.pc = addr;
                    self.t += 10;
                }
            }
            0xcd => {
                let addr = self.fetch16(bus);
                let pc = self.pc;
                self.push(bus, pc);
                self.pc = addr;
                self.t += 16;
            }
            0xc6 | 0xce | 0xd6 | 0xde | 0xe6 | 0xee | 0xf6 | 0xfe => {
                let v = self.fetch(bus);
                self.alu(y, v);
                self.t += 6;
            }
            0xc7 | 0xcf | 0xd7 | 0xdf | 0xe7 | 0xef | 0xf7 | 0xff => {
                let pc = self.pc;
                self.push(bus, pc);
                self.pc = u16::from(op & 0x38);
                self.t += 11;
            }
            0xc9 => {
                self.pc = self.pop(bus);
                self.t += 9;
            }
            0xd3 => {
                let n = self.fetch(bus);
                let a = self.a;
                self.io_out(bus, u16::from_be_bytes([a, n]), a);
                self.t += 10;
            }
            0xdb => {
                let n = self.fetch(bus);
                self.a = self.io_in(bus, u16::from_be_bytes([self.a, n]));
                self.t += 9;
            }
            0xd9 => {
                std::mem::swap(&mut self.bc, &mut self.bc2);
                std::mem::swap(&mut self.de, &mut self.de2);
                std::mem::swap(&mut self.hl, &mut self.hl2);
                self.t += 3;
            }
            0xeb => {
                std::mem::swap(&mut self.de, &mut self.hl);
                self.t += 3;
            }
            0xf3 => {
                self.iff1 = false;
                self.iff2 = false;
                self.t += 3;
            }
            0xfb => {
                self.iff1 = true;
                self.iff2 = true;
                self.ei_shadow = true;
                self.t += 3;
            }
            // The prefixes are decoded before this function.
            0xcb | 0xdd | 0xed | 0xfd => unreachable!("prefix {op:02x}"),
        }
    }

    /// Instructions on a register pair where HL can become IX or IY.
    fn exec_pair(&mut self, bus: &mut impl Bus, op: u8, x: Index) {
        let plain = x == Index::Hl;
        let p = op >> 4 & 3;
        match op {
            0x01 | 0x11 | 0x21 | 0x31 => {
                let v = self.fetch16(bus);
                self.set_pair(p, x, v);
                self.t += if plain { 9 } else { 12 };
            }
            0x09 | 0x19 | 0x29 | 0x39 => {
                let (a, b) = (self.index(x), self.pair(p, x));
                let v = self.add16(a, b);
                self.set_index(x, v);
                self.t += if plain { 7 } else { 10 };
            }
            0x22 => {
                let addr = self.fetch16(bus);
                let v = self.index(x);
                self.wr16(bus, addr, v);
                self.t += if plain { 16 } else { 19 };
            }
            0x2a => {
                let addr = self.fetch16(bus);
                let v = self.rd16(bus, addr);
                self.set_index(x, v);
                self.t += if plain { 15 } else { 18 };
            }
            0x03 | 0x13 | 0x23 | 0x33 | 0x0b | 0x1b | 0x2b | 0x3b => {
                let d = if op & 8 == 0 { 1 } else { 0xffff };
                let v = self.pair(p, x).wrapping_add(d);
                self.set_pair(p, x, v);
                self.t += if plain { 4 } else { 7 };
            }
            0xe1 => {
                let v = self.pop(bus);
                self.set_index(x, v);
                self.t += if plain { 9 } else { 12 };
            }
            0xe5 => {
                let v = self.index(x);
                self.push(bus, v);
                self.t += if plain { 11 } else { 14 };
            }
            0xe3 => {
                let v = self.rd16(bus, self.sp);
                let old = self.index(x);
                self.wr16(bus, self.sp, old);
                self.set_index(x, v);
                self.t += if plain { 16 } else { 19 };
            }
            0xe9 => {
                self.pc = self.index(x);
                self.t += if plain { 3 } else { 6 };
            }
            _ => {
                self.sp = self.index(x);
                self.t += if plain { 4 } else { 7 };
            }
        }
    }

    /// Instructions with a memory operand: (HL), (IX+d) or (IY+d).
    fn exec_mem(&mut self, bus: &mut impl Bus, op: u8, x: Index) {
        let plain = x == Index::Hl;
        let addr = self.operand(bus, x);
        let y = op >> 3 & 7;
        match op {
            0x34 | 0x35 => {
                let v = self.rd(bus, addr);
                let v = if op == 0x34 {
                    self.inc8(v)
                } else {
                    self.dec8(v)
                };
                self.wr(bus, addr, v);
                self.t += if plain { 10 } else { 18 };
            }
            0x36 => {
                let v = self.fetch(bus);
                self.wr(bus, addr, v);
                self.t += if plain { 9 } else { 15 };
            }
            0x70..=0x77 => {
                let v = self.reg(op & 7);
                self.wr(bus, addr, v);
                self.t += if plain { 7 } else { 15 };
            }
            0x40..=0x7f => {
                let v = self.rd(bus, addr);
                self.set_reg(y, v);
                self.t += if plain { 6 } else { 14 };
            }
            _ => {
                let v = self.rd(bus, addr);
                self.alu(y, v);
                self.t += if plain { 6 } else { 14 };
            }
        }
    }

    fn exec_index(&mut self, bus: &mut impl Bus, x: Index) {
        let op = self.opcode(bus);
        match op {
            0x09 | 0x19 | 0x29 | 0x39 | 0x21 | 0x22 | 0x2a | 0x23 | 0x2b | 0xe1 | 0xe3 | 0xe5
            | 0xe9 | 0xf9 => self.exec_pair(bus, op, x),
            0x34..=0x36
            | 0x46
            | 0x4e
            | 0x56
            | 0x5e
            | 0x66
            | 0x6e
            | 0x7e
            | 0x70..=0x75
            | 0x77
            | 0x86
            | 0x8e
            | 0x96
            | 0x9e
            | 0xa6
            | 0xae
            | 0xb6
            | 0xbe => self.exec_mem(bus, op, x),
            0xcb => {
                let addr = self.operand(bus, x);
                let op = self.fetch(bus);
                if op & 7 != 6 || op == 0x36 {
                    self.trap(bus, true);
                    return;
                }
                let v = self.rd(bus, addr);
                let b = op >> 3 & 7;
                let r = match op >> 6 {
                    0 => self.shift(b, v),
                    1 => {
                        self.bit(b, v);
                        self.t += 15;
                        return;
                    }
                    2 => v & !(1 << b),
                    _ => v | 1 << b,
                };
                self.wr(bus, addr, r);
                self.t += 19;
            }
            _ => self.trap(bus, false),
        }
    }

    fn exec_cb(&mut self, bus: &mut impl Bus) {
        let op = self.opcode(bus);
        if op & 0xf8 == 0x30 {
            self.trap(bus, false);
            return;
        }
        let (b, z) = (op >> 3 & 7, op & 7);
        let mem = z == 6;
        let v = if mem {
            self.rd(bus, self.hl)
        } else {
            self.reg(z)
        };
        let r = match op >> 6 {
            0 => self.shift(b, v),
            1 => {
                self.bit(b, v);
                self.t += if mem { 9 } else { 6 };
                return;
            }
            2 => v & !(1 << b),
            _ => v | 1 << b,
        };
        if mem {
            self.wr(bus, self.hl, r);
            self.t += 13;
        } else {
            self.set_reg(z, r);
            self.t += 7;
        }
    }

    fn in_flags(&mut self, v: u8) {
        self.f = (self.f & CF) | sz(v) | parity(v);
    }

    fn exec_ed(&mut self, bus: &mut impl Bus) {
        let op = self.opcode(bus);
        let y = op >> 3 & 7;
        let p = op >> 4 & 3;
        match op {
            // IN0 r,(n), with flags only for r = 6.
            0x00 | 0x08 | 0x10 | 0x18 | 0x20 | 0x28 | 0x30 | 0x38 => {
                let n = self.fetch(bus);
                let v = self.io_in(bus, u16::from(n));
                self.in_flags(v);
                if y != 6 {
                    self.set_reg(y, v);
                }
                self.t += 12;
            }
            // OUT0 (n),r.
            0x01 | 0x09 | 0x11 | 0x19 | 0x21 | 0x29 | 0x39 => {
                let n = self.fetch(bus);
                let v = self.reg(y);
                self.io_out(bus, u16::from(n), v);
                self.t += 13;
            }
            // TST r and TST (HL).
            0x04 | 0x0c | 0x14 | 0x1c | 0x24 | 0x2c | 0x34 | 0x3c => {
                let v = if y == 6 {
                    self.t += 3;
                    self.rd(bus, self.hl)
                } else {
                    self.reg(y)
                };
                self.tst(v);
                self.t += 7;
            }
            // TST n.
            0x64 => {
                let v = self.fetch(bus);
                self.tst(v);
                self.t += 9;
            }
            // TSTIO n.
            0x74 => {
                let n = self.fetch(bus);
                let v = self.io_in(bus, self.bc & 0xff) & n;
                self.f = sz(v) | HF | parity(v);
                self.t += 12;
            }
            // SLP.
            0x76 => {
                self.halted = true;
                self.sleeping = true;
                self.t += 8;
            }
            // MLT ss.
            0x4c | 0x5c | 0x6c | 0x7c => {
                let [h, l] = self.pair(p, Index::Hl).to_be_bytes();
                self.set_pair(p, Index::Hl, u16::from(h) * u16::from(l));
                self.t += 17;
            }
            // IN r,(C).
            0x40 | 0x48 | 0x50 | 0x58 | 0x60 | 0x68 | 0x78 => {
                let v = self.io_in(bus, self.bc);
                self.in_flags(v);
                self.set_reg(y, v);
                self.t += 9;
            }
            // OUT (C),r.
            0x41 | 0x49 | 0x51 | 0x59 | 0x61 | 0x69 | 0x79 => {
                let v = self.reg(y);
                self.io_out(bus, self.bc, v);
                self.t += 10;
            }
            0x42 | 0x52 | 0x62 | 0x72 => {
                let v = self.pair(p, Index::Hl);
                self.sbc16(v);
                self.t += 10;
            }
            0x4a | 0x5a | 0x6a | 0x7a => {
                let v = self.pair(p, Index::Hl);
                self.adc16(v);
                self.t += 10;
            }
            0x43 | 0x53 | 0x63 | 0x73 => {
                let addr = self.fetch16(bus);
                let v = self.pair(p, Index::Hl);
                self.wr16(bus, addr, v);
                self.t += 19;
            }
            0x4b | 0x5b | 0x6b | 0x7b => {
                let addr = self.fetch16(bus);
                let v = self.rd16(bus, addr);
                self.set_pair(p, Index::Hl, v);
                self.t += 18;
            }
            0x44 => {
                let v = self.a;
                self.a = 0;
                self.alu(2, v);
                self.t += 6;
            }
            0x45 | 0x4d => {
                if op == 0x45 {
                    self.iff1 = self.iff2;
                }
                self.pc = self.pop(bus);
                self.t += 12;
            }
            0x46 | 0x56 | 0x5e => {
                self.im = match op {
                    0x46 => 0,
                    0x56 => 1,
                    _ => 2,
                };
                self.t += 6;
            }
            0x47 | 0x4f => {
                if op == 0x47 {
                    self.i = self.a;
                } else {
                    self.r = self.a;
                }
                self.t += 6;
            }
            0x57 | 0x5f => {
                self.a = if op == 0x57 { self.i } else { self.r };
                self.f = (self.f & CF) | sz(self.a) | if self.iff2 { PF } else { 0 };
                self.t += 6;
            }
            // RRD and RLD.
            0x67 | 0x6f => {
                let m = self.rd(bus, self.hl);
                let a = self.a;
                let m2 = if op == 0x67 {
                    self.a = (a & 0xf0) | (m & 0x0f);
                    (m >> 4) | (a << 4)
                } else {
                    self.a = (a & 0xf0) | (m >> 4);
                    (m << 4) | (a & 0x0f)
                };
                self.wr(bus, self.hl, m2);
                self.f = (self.f & CF) | sz(self.a) | parity(self.a);
                self.t += 16;
            }
            0x83 | 0x8b | 0x93 | 0x9b => self.otim(bus, op),
            0xa0..=0xa3 | 0xa8..=0xab | 0xb0..=0xb3 | 0xb8..=0xbb => self.block(bus, op),
            _ => self.trap(bus, false),
        }
    }

    fn tst(&mut self, v: u8) {
        let r = self.a & v;
        self.f = sz(r) | HF | parity(r);
    }

    /// OTIM, OTDM, OTIMR and OTDMR: output to the on-chip registers.
    fn otim(&mut self, bus: &mut impl Bus, op: u8) {
        let d: u16 = if op & 8 == 0 { 1 } else { 0xffff };
        let v = self.rd(bus, self.hl);
        self.io_out(bus, self.bc & 0xff, v);
        self.hl = self.hl.wrapping_add(d);
        let c = self.reg(1).wrapping_add(d as u8);
        self.set_reg(1, c);
        let b = self.reg(0);
        let b = self.dec8(b);
        self.set_reg(0, b);
        self.f = (self.f & !(NF | CF | PF)) | ((v >> 7) * NF) | parity(b);
        self.t += 14;
        if op & 0x10 != 0 && b != 0 {
            self.pc = self.pc.wrapping_sub(2);
            self.t += 2;
        }
    }

    /// The block moves, compares, inputs and outputs of the ED page.
    fn block(&mut self, bus: &mut impl Bus, op: u8) {
        let d: u16 = if op & 8 == 0 { 1 } else { 0xffff };
        let repeat = op & 0x10 != 0;
        let again = match op & 3 {
            0 => {
                let v = self.rd(bus, self.hl);
                self.wr(bus, self.de, v);
                self.hl = self.hl.wrapping_add(d);
                self.de = self.de.wrapping_add(d);
                self.bc = self.bc.wrapping_sub(1);
                let more = self.bc != 0;
                self.f = (self.f & (SF | ZF | CF)) | if more { PF } else { 0 };
                more
            }
            1 => {
                let v = self.rd(bus, self.hl);
                let r = self.a.wrapping_sub(v);
                self.hl = self.hl.wrapping_add(d);
                self.bc = self.bc.wrapping_sub(1);
                let more = self.bc != 0;
                self.f = (self.f & CF)
                    | sz(r)
                    | ((self.a ^ v ^ r) & HF)
                    | if more { PF } else { 0 }
                    | NF;
                more && r != 0
            }
            _ => {
                // INI and OUTI drive B on the high half of the address. INI
                // puts it out before it counts B down, and OUTI after.
                let b = self.reg(0);
                let v = if op & 3 == 2 {
                    let v = self.io_in(bus, self.bc);
                    self.wr(bus, self.hl, v);
                    self.set_reg(0, b.wrapping_sub(1));
                    v
                } else {
                    let v = self.rd(bus, self.hl);
                    self.set_reg(0, b.wrapping_sub(1));
                    self.io_out(bus, self.bc, v);
                    v
                };
                self.hl = self.hl.wrapping_add(d);
                let b = self.reg(0);
                self.f = (self.f & CF) | sz(b) | parity(b) | ((v >> 7) * NF);
                b != 0
            }
        };
        self.t += 12;
        if repeat && again {
            self.pc = self.pc.wrapping_sub(2);
            self.t += 2;
        }
    }

    /// Resets the CPU and the on-chip peripherals.
    pub fn reset(&mut self) {
        *self = Self::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ram(Vec<u8>, Vec<(u16, u8)>);

    impl Bus for Ram {
        fn mem_read(&mut self, addr: u32) -> u8 {
            self.0[addr as usize & 0xffff]
        }
        fn mem_write(&mut self, addr: u32, value: u8) {
            self.0[addr as usize & 0xffff] = value;
        }
        fn io_read(&mut self, _port: u16) -> u8 {
            0xff
        }
        fn io_write(&mut self, port: u16, value: u8) {
            self.1.push((port, value));
        }
        fn dreq1(&self) -> bool {
            false
        }
        fn tend1(&mut self) {}
        fn pins(&self) -> Pins {
            Pins {
                int: [false; 3],
                rxa: [true; 2],
            }
        }
    }

    /// Runs a program up to its HALT.
    fn run(program: &[u8]) -> (Z180, Ram) {
        let mut ram = Ram(vec![0; 0x1_0000], Vec::new());
        ram.0[..program.len()].copy_from_slice(program);
        let mut cpu = Z180::new();
        for _ in 0..10_000 {
            cpu.step(&mut ram);
            if cpu.halted {
                return (cpu, ram);
            }
        }
        panic!("no HALT");
    }

    #[test]
    fn adds_and_corrects_to_decimal() {
        // LD A,19h; ADD A,28h; DAA; HALT
        let (cpu, _) = run(&[0x3e, 0x19, 0xc6, 0x28, 0x27, 0x76]);
        assert_eq!(cpu.a, 0x47);
    }

    #[test]
    fn multiplies() {
        // LD BC,0C17h; MLT BC; HALT
        let (cpu, _) = run(&[0x01, 0x17, 0x0c, 0xed, 0x4c, 0x76]);
        assert_eq!(cpu.bc, 0x0c * 0x17);
    }

    #[test]
    fn copies_a_block() {
        // LD HL,0; LD DE,1000h; LD BC,0Ch; LDIR; HALT
        let program = [0x21, 0, 0, 0x11, 0, 0x10, 0x01, 0x0c, 0, 0xed, 0xb0, 0x76];
        let (cpu, ram) = run(&program);
        assert_eq!(cpu.bc, 0);
        assert_eq!(ram.0[0x1000..0x100c], program);
    }

    #[test]
    fn puts_the_whole_of_bc_on_the_bus() {
        // LD BC,8123h; LD A,5Ah; OUT (C),A; HALT
        let (_, ram) = run(&[0x01, 0x23, 0x81, 0x3e, 0x5a, 0xed, 0x79, 0x76]);
        assert_eq!(ram.1, [(0x8123, 0x5a)]);
    }

    #[test]
    fn traps_an_unknown_instruction() {
        // ED 77 is not an HD64180 instruction. The trap goes to 0, where
        // the program finds A cleared and stops.
        let program = [0xb7, 0x20, 0x01, 0x76, 0xaf, 0x31, 0, 0x20, 0xed, 0x77];
        let (cpu, _) = run(&program);
        assert_eq!(cpu.traps, 1);
    }
}
