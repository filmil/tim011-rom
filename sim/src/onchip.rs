// SPDX-License-Identifier: Apache-2.0

//! The on-chip peripherals of the HD64180: MMU registers, two serial ports
//! (ASCI), two timers (PRT), two DMA channels, the clocked serial port
//! (CSI/O), and the interrupt and refresh control registers.

use crate::z180::Bus;

/// The external inputs that the peripherals watch.
#[derive(Clone, Copy, Default, Debug)]
pub struct Pins {
    /// Interrupt requests INT0, INT1 and INT2; true is active.
    pub int: [bool; 3],
    /// The levels of the serial inputs RXA0 and RXA1; true is the idle level.
    pub rxa: [bool; 2],
}

/// One bit-level asynchronous serial port.
#[derive(Default)]
struct Asci {
    cntla: u8,
    cntlb: u8,
    /// The writable bits and the error flags of STAT.
    stat: u8,
    tdr: u8,
    tdr_full: bool,
    rdr: u8,
    rdr_full: bool,
    tx_shift: u16,
    tx_bits: u8,
    tx_time: u32,
    tx_level: bool,
    rx_shift: u16,
    rx_bits: u8,
    rx_time: u32,
    rx_busy: bool,
}

const RIE: u8 = 0x08;
const TIE: u8 = 0x01;
const ERRORS: u8 = 0x70;

impl Asci {
    fn new() -> Self {
        Asci {
            cntla: 0x10,
            cntlb: 0x07,
            tx_level: true,
            ..Default::default()
        }
    }

    /// Clock cycles per bit, or `None` with the external clock selected.
    fn bit_time(&self) -> Option<u32> {
        let ss = self.cntlb & 7;
        if ss == 7 {
            return None;
        }
        let prescale = if self.cntlb & 0x20 != 0 { 30 } else { 10 };
        let divide = if self.cntlb & 0x08 != 0 { 64 } else { 16 };
        Some((prescale * divide) << ss)
    }

    fn data_bits(&self) -> u8 {
        if self.cntla & 4 != 0 {
            8
        } else {
            7
        }
    }

    fn has_parity(&self) -> bool {
        self.cntla & 2 != 0 && self.cntlb & 0x40 == 0
    }

    /// The parity bit of `v`: even parity, or odd with PEO set.
    fn parity_bit(&self, v: u8) -> bool {
        (v.count_ones() & 1 == 1) != (self.cntlb & 0x10 != 0)
    }

    fn status(&self) -> u8 {
        (self.stat & (ERRORS | RIE | TIE | 0x04))
            | if self.rdr_full { 0x80 } else { 0 }
            | if self.tdr_full { 0 } else { 0x02 }
    }

    fn irq(&self) -> bool {
        let receive = self.stat & RIE != 0 && (self.rdr_full || self.stat & ERRORS != 0);
        let send = self.stat & TIE != 0 && !self.tdr_full;
        receive || send
    }

    fn write_control(&mut self, v: u8) {
        if v & 0x08 == 0 {
            self.stat &= !ERRORS;
        }
        self.cntla = v;
    }

    fn write_status(&mut self, v: u8) {
        let keep = ERRORS;
        self.stat = (self.stat & keep) | (v & (RIE | TIE | 0x04));
    }

    fn read_data(&mut self) -> u8 {
        self.rdr_full = false;
        self.rdr
    }

    fn write_data(&mut self, v: u8) {
        self.tdr = v;
        self.tdr_full = true;
    }

    fn advance(&mut self, cycles: u32, rx: bool) {
        let Some(bit) = self.bit_time() else { return };
        self.send(cycles, bit);
        self.receive(cycles, bit, rx);
    }

    fn send(&mut self, cycles: u32, bit: u32) {
        if self.tx_bits > 0 {
            self.tx_time += cycles;
            while self.tx_time >= bit && self.tx_bits > 0 {
                self.tx_time -= bit;
                self.tx_bits -= 1;
                self.tx_shift >>= 1;
                self.tx_level = self.tx_bits == 0 || self.tx_shift & 1 != 0;
            }
        }
        if self.tx_bits == 0 && self.tdr_full && self.cntla & 0x20 != 0 {
            let n = self.data_bits();
            let v = self.tdr & (0xff >> (8 - n));
            let mut frame = u16::from(v) << 1;
            let mut len = n + 1;
            if self.has_parity() {
                frame |= u16::from(self.parity_bit(v)) << len;
                len += 1;
            }
            let stops = 1 + (self.cntla & 1);
            for _ in 0..stops {
                frame |= 1 << len;
                len += 1;
            }
            self.tx_shift = frame;
            self.tx_bits = len;
            self.tx_time = 0;
            self.tx_level = false;
            self.tdr_full = false;
        }
    }

    fn receive(&mut self, cycles: u32, bit: u32, rx: bool) {
        if self.cntla & 0x40 == 0 {
            self.rx_busy = false;
            return;
        }
        if !self.rx_busy {
            if !rx {
                self.rx_busy = true;
                self.rx_time = bit / 2;
                self.rx_bits = 0;
                self.rx_shift = 0;
            }
            return;
        }
        self.rx_time += cycles;
        if self.rx_time < bit {
            return;
        }
        self.rx_time -= bit;
        if self.rx_bits == 0 && rx {
            // The line went back to idle: this was not a start bit.
            self.rx_busy = false;
            return;
        }
        self.rx_shift |= u16::from(rx) << self.rx_bits;
        self.rx_bits += 1;
        let n = self.data_bits();
        let total = 2 + n + u8::from(self.has_parity());
        if self.rx_bits < total {
            return;
        }
        self.rx_busy = false;
        let v = (self.rx_shift >> 1) as u8 & (0xff >> (8 - n));
        if self.rdr_full {
            self.stat |= 0x40;
            return;
        }
        if self.has_parity() && (self.rx_shift >> (n + 1) & 1 != 0) != self.parity_bit(v) {
            self.stat |= 0x20;
        }
        if !rx {
            self.stat |= 0x10;
        }
        self.rdr = v;
        self.rdr_full = true;
    }
}

/// One channel of the programmable reload timer.
#[derive(Default)]
struct Timer {
    count: u16,
    reload: u16,
    /// The high byte, held when the low byte is read.
    latch: u8,
    flag: bool,
    /// The control register was read with the flag set.
    seen: bool,
}

impl Timer {
    fn tick(&mut self) {
        if self.count == 0 {
            self.count = self.reload;
        } else {
            self.count -= 1;
            if self.count == 0 {
                self.flag = true;
            }
        }
    }

    fn acknowledge(&mut self) {
        if self.seen {
            self.flag = false;
            self.seen = false;
        }
    }
}

/// The on-chip peripherals and their registers.
pub struct OnChip {
    /// MMU common base, bank base, and common/bank area registers.
    pub cbr: u8,
    pub bbr: u8,
    pub cbar: u8,
    /// The low byte of the interrupt vector table address.
    pub il: u8,
    asci: [Asci; 2],
    timer: [Timer; 2],
    tcr: u8,
    timer_phase: u32,
    sar0: u32,
    dar0: u32,
    bcr0: u16,
    mar1: u32,
    iar1: u16,
    bcr1: u16,
    dstat: u8,
    dmode: u8,
    dcntl: u8,
    /// In cycle steal mode, the CPU has the next turn.
    cpu_turn: bool,
    cntr: u8,
    trdr: u8,
    csio_time: u32,
    /// The level of TXS, which the TIM-011 uses to switch the disk motor.
    pub txs: bool,
    itc: u8,
    rcr: u8,
    icr: u8,
    frc: u32,
}

fn set_byte(reg: &mut u32, byte: u8, v: u8) {
    let shift = 8 * byte;
    *reg = (*reg & !(0xff << shift)) | u32::from(v) << shift;
}

fn set_half(reg: &mut u16, high: bool, v: u8) {
    let [mut h, mut l] = reg.to_be_bytes();
    if high {
        h = v;
    } else {
        l = v;
    }
    *reg = u16::from_be_bytes([h, l]);
}

const DE1: u8 = 0x80;
const DE0: u8 = 0x40;
const DIE1: u8 = 0x08;
const DIE0: u8 = 0x04;

impl OnChip {
    /// Creates the peripherals in their reset state.
    pub fn new() -> Self {
        let timer = || Timer {
            count: 0xffff,
            reload: 0xffff,
            ..Default::default()
        };
        OnChip {
            cbr: 0,
            bbr: 0,
            cbar: 0xf0,
            il: 0,
            asci: [Asci::new(), Asci::new()],
            timer: [timer(), timer()],
            tcr: 0,
            timer_phase: 0,
            sar0: 0,
            dar0: 0,
            bcr0: 0,
            mar1: 0,
            iar1: 0,
            bcr1: 0,
            dstat: 0,
            dmode: 0,
            dcntl: 0xf0,
            cpu_turn: false,
            cntr: 0x07,
            trdr: 0,
            csio_time: 0,
            txs: false,
            itc: 0x01,
            rcr: 0xfc,
            icr: 0,
            frc: 0,
        }
    }

    /// Whether `port` is in the block of 64 on-chip registers.
    pub fn decodes(&self, port: u16) -> bool {
        port & 0xffc0 == u16::from(self.icr & 0xc0)
    }

    /// The level of the serial output TXA0 or TXA1.
    pub fn txa(&self, channel: usize) -> bool {
        self.asci[channel].tx_level
    }

    /// Wait states of one memory access.
    pub fn mem_waits(&self) -> u32 {
        u32::from(self.dcntl >> 6)
    }

    /// Wait states of one external I/O access.
    pub fn io_waits(&self) -> u32 {
        u32::from(self.dcntl >> 4 & 3) + 1
    }

    /// Wait states of the INT0 acknowledge cycle beyond the two that it
    /// always has. The other interrupts do not add any.
    pub fn acknowledge_waits(&self) -> u32 {
        match self.dcntl >> 4 & 3 {
            0 => 0,
            n => u32::from(n) + 1,
        }
    }

    /// Clock cycles between two refresh cycles, or 0 with refresh off.
    pub fn refresh_period(&self) -> u32 {
        if self.rcr & 0x80 == 0 {
            0
        } else {
            10 << (self.rcr & 3)
        }
    }

    /// Clock cycles of one refresh cycle.
    pub fn refresh_cycles(&self) -> u32 {
        if self.rcr & 0x40 != 0 {
            3
        } else {
            2
        }
    }

    /// Records an illegal instruction trap in the ITC register.
    pub fn set_trap(&mut self, third_byte: bool) {
        self.itc = (self.itc & 0x07) | 0x80 | if third_byte { 0x40 } else { 0 };
    }

    /// Reads register `n`, its offset in the block.
    pub fn read(&mut self, n: u8) -> u8 {
        let ch = usize::from(n & 1);
        match n {
            0x00 | 0x01 => {
                let port = &self.asci[ch];
                port.cntla & !0x08 | if port.stat & ERRORS != 0 { 0x08 } else { 0 }
            }
            0x02 | 0x03 => {
                self.asci[ch].cntlb & !0x20
                    | if ch == 1 {
                        self.asci[1].cntlb & 0x20
                    } else {
                        0
                    }
            }
            0x04 | 0x05 => self.asci[ch].status(),
            0x06 | 0x07 => self.asci[ch].tdr,
            0x08 | 0x09 => self.asci[ch].read_data(),
            0x0a => self.cntr | 0x08,
            0x0b => {
                self.cntr &= !0x80;
                self.trdr
            }
            0x0c | 0x14 => {
                let t = &mut self.timer[usize::from(n >> 4)];
                t.acknowledge();
                t.latch = (t.count >> 8) as u8;
                t.count as u8
            }
            0x0d | 0x15 => {
                let running = self.tcr & 1 << (n >> 4) != 0;
                let t = &mut self.timer[usize::from(n >> 4)];
                t.acknowledge();
                if running {
                    t.latch
                } else {
                    (t.count >> 8) as u8
                }
            }
            0x0e | 0x16 => self.timer[usize::from(n >> 4)].reload as u8,
            0x0f | 0x17 => (self.timer[usize::from(n >> 4)].reload >> 8) as u8,
            0x10 => {
                let mut v = self.tcr;
                for (i, t) in self.timer.iter_mut().enumerate() {
                    if t.flag {
                        v |= 0x40 << i;
                        t.seen = true;
                    }
                }
                v
            }
            0x18 => !(self.frc / 10) as u8,
            0x20..=0x22 => (self.sar0 >> (8 * (n - 0x20))) as u8,
            0x23..=0x25 => (self.dar0 >> (8 * (n - 0x23))) as u8,
            0x26 => self.bcr0 as u8,
            0x27 => (self.bcr0 >> 8) as u8,
            0x28..=0x2a => (self.mar1 >> (8 * (n - 0x28))) as u8,
            0x2b => self.iar1 as u8,
            0x2c => (self.iar1 >> 8) as u8,
            0x2e => self.bcr1 as u8,
            0x2f => (self.bcr1 >> 8) as u8,
            0x30 => self.dstat | 0x32,
            0x31 => self.dmode | 0xc1,
            0x32 => self.dcntl,
            0x33 => self.il,
            0x34 => self.itc | 0x38,
            0x36 => self.rcr | 0x3c,
            0x38 => self.cbr,
            0x39 => self.bbr,
            0x3a => self.cbar,
            0x3f => self.icr | 0x1f,
            _ => 0xff,
        }
    }

    /// Writes register `n`, its offset in the block.
    pub fn write(&mut self, n: u8, v: u8) {
        let ch = usize::from(n & 1);
        let t = usize::from(n >> 4 & 1);
        match n {
            0x00 | 0x01 => self.asci[ch].write_control(v),
            0x02 | 0x03 => self.asci[ch].cntlb = v,
            0x04 | 0x05 => self.asci[ch].write_status(v),
            0x06 | 0x07 => self.asci[ch].write_data(v),
            0x0a => {
                self.cntr = v & 0x77 | self.cntr & 0x80;
                self.csio_time = 0;
            }
            0x0b => {
                self.cntr &= !0x80;
                self.trdr = v;
            }
            0x0c | 0x14 => set_half(&mut self.timer[t].count, false, v),
            0x0d | 0x15 => set_half(&mut self.timer[t].count, true, v),
            0x0e | 0x16 => set_half(&mut self.timer[t].reload, false, v),
            0x0f | 0x17 => set_half(&mut self.timer[t].reload, true, v),
            0x10 => self.tcr = v & 0x3f,
            0x20..=0x22 => set_byte(&mut self.sar0, n - 0x20, v),
            0x23..=0x25 => set_byte(&mut self.dar0, n - 0x23, v),
            0x26 => set_half(&mut self.bcr0, false, v),
            0x27 => set_half(&mut self.bcr0, true, v),
            0x28..=0x2a => set_byte(&mut self.mar1, n - 0x28, v),
            0x2b => set_half(&mut self.iar1, false, v),
            0x2c => set_half(&mut self.iar1, true, v),
            0x2e => set_half(&mut self.bcr1, false, v),
            0x2f => set_half(&mut self.bcr1, true, v),
            0x30 => self.write_dstat(v),
            0x31 => self.dmode = v & 0x3e,
            0x32 => self.dcntl = v,
            0x33 => self.il = v & 0xe0,
            // Software can clear TRAP but not set it. UFO is read only.
            0x34 => self.itc = (self.itc & 0xc0 & (v | 0x7f)) | v & 7,
            0x36 => self.rcr = v & 0xc3,
            0x38 => self.cbr = v,
            0x39 => self.bbr = v,
            0x3a => self.cbar = v,
            0x3f => self.icr = v & 0xe0,
            _ => {}
        }
    }

    /// An enable bit of DSTAT changes only when its write enable is 0.
    fn write_dstat(&mut self, v: u8) {
        self.dstat = (self.dstat & 0xf1) | (v & (DIE1 | DIE0));
        for (enable, guard) in [(DE1, 0x20), (DE0, 0x10)] {
            if v & guard == 0 {
                self.dstat = (self.dstat & !enable) | (v & enable);
                if v & enable != 0 {
                    self.dstat |= 1;
                }
            }
        }
    }

    /// Transfers one byte by DMA if a channel can run, and returns the
    /// number of clock cycles.
    pub fn dma_step(&mut self, bus: &mut impl Bus) -> Option<u32> {
        if self.dstat & 1 == 0 {
            return None;
        }
        if self.dstat & DE0 != 0 && self.dma0_ready() {
            return Some(self.dma0(bus));
        }
        if self.dstat & DE1 != 0 && bus.dreq1() {
            return Some(self.dma1(bus));
        }
        None
    }

    fn dma0_ready(&mut self) -> bool {
        let source_io = self.dmode & 0x0c == 0x0c;
        let dest_io = self.dmode & 0x30 == 0x30;
        if !source_io && !dest_io {
            // Memory to memory: burst, or one byte per instruction.
            self.cpu_turn = self.dmode & 2 == 0 && !self.cpu_turn;
            return self.dmode & 2 != 0 || self.cpu_turn;
        }
        // The request comes from the pin, which nothing drives on the
        // TIM-011, or from a serial port.
        let select = if source_io { self.sar0 } else { self.dar0 } >> 16 & 3;
        match select {
            1 | 2 => {
                let port = &self.asci[select as usize - 1];
                if source_io {
                    port.rdr_full
                } else {
                    !port.tdr_full
                }
            }
            _ => false,
        }
    }

    fn dma_io_read(&mut self, bus: &mut impl Bus, port: u16) -> u8 {
        if self.decodes(port) {
            self.read((port & 0x3f) as u8)
        } else {
            bus.io_read(port)
        }
    }

    fn dma_io_write(&mut self, bus: &mut impl Bus, port: u16, v: u8) {
        if self.decodes(port) {
            self.write((port & 0x3f) as u8, v);
        } else {
            bus.io_write(port, v);
        }
    }

    fn dma0(&mut self, bus: &mut impl Bus) -> u32 {
        let mut cycles = 6;
        let source = self.dmode >> 2 & 3;
        let dest = self.dmode >> 4 & 3;
        let v = if source == 3 {
            cycles += self.io_waits();
            self.dma_io_read(bus, self.sar0 as u16)
        } else {
            cycles += self.mem_waits();
            bus.mem_read(self.sar0 & 0xf_ffff)
        };
        if dest == 3 {
            cycles += self.io_waits();
            self.dma_io_write(bus, self.dar0 as u16, v);
        } else {
            cycles += self.mem_waits();
            bus.mem_write(self.dar0 & 0xf_ffff, v);
        }
        let next = |addr: u32, mode: u8| match mode {
            0 => addr.wrapping_add(1) & 0xff_ffff,
            1 => addr.wrapping_sub(1) & 0xff_ffff,
            _ => addr,
        };
        self.sar0 = next(self.sar0, source);
        self.dar0 = next(self.dar0, dest);
        self.bcr0 = self.bcr0.wrapping_sub(1);
        if self.bcr0 == 0 {
            self.dstat &= !DE0;
        }
        cycles
    }

    fn dma1(&mut self, bus: &mut impl Bus) -> u32 {
        let addr = self.mar1 & 0xf_ffff;
        let last = self.bcr1 == 1;
        if self.dcntl & 2 != 0 {
            let v = self.dma_io_read(bus, self.iar1);
            bus.mem_write(addr, v);
        } else {
            let v = bus.mem_read(addr);
            self.dma_io_write(bus, self.iar1, v);
        }
        if last {
            bus.tend1();
        }
        let d = if self.dcntl & 1 != 0 { 0xff_ffff } else { 1 };
        self.mar1 = (self.mar1 + d) & 0xff_ffff;
        self.bcr1 = self.bcr1.wrapping_sub(1);
        if self.bcr1 == 0 {
            self.dstat &= !DE1;
        }
        6 + self.mem_waits() + self.io_waits()
    }

    /// The highest pending interrupt: `Some(None)` for INT0, otherwise the
    /// offset of its entry in the vector table.
    pub fn pending(&self, pins: Pins) -> Option<Option<u8>> {
        for (i, active) in pins.int.iter().enumerate() {
            if *active && self.itc & 1 << i != 0 {
                return Some(if i == 0 {
                    None
                } else {
                    Some(2 * (i as u8 - 1))
                });
            }
        }
        let dma = |enable: u8, mask: u8| self.dstat & (enable | mask) == mask;
        let sources = [
            (self.timer[0].flag && self.tcr & 0x10 != 0, 0x04),
            (self.timer[1].flag && self.tcr & 0x20 != 0, 0x06),
            (dma(DE0, DIE0), 0x08),
            (dma(DE1, DIE1), 0x0a),
            (self.cntr & 0xc0 == 0xc0, 0x0c),
            (self.asci[0].irq(), 0x0e),
            (self.asci[1].irq(), 0x10),
        ];
        sources
            .iter()
            .find(|(active, _)| *active)
            .map(|(_, code)| Some(*code))
    }

    /// Lets `cycles` clock cycles pass.
    pub fn advance(&mut self, cycles: u32, pins: Pins) {
        self.frc = self.frc.wrapping_add(cycles) % 2560;
        self.timer_phase += cycles;
        while self.timer_phase >= 20 {
            self.timer_phase -= 20;
            for (i, t) in self.timer.iter_mut().enumerate() {
                if self.tcr & 1 << i != 0 {
                    t.tick();
                }
            }
        }
        for (port, rx) in self.asci.iter_mut().zip(pins.rxa) {
            port.advance(cycles, rx);
        }
        if self.cntr & 0x30 != 0 && self.cntr & 7 != 7 {
            self.csio_time += cycles;
            if self.csio_time >= 8 * (20 << (self.cntr & 7)) {
                if self.cntr & 0x10 != 0 {
                    self.txs = self.trdr & 0x80 != 0;
                }
                self.cntr = self.cntr & !0x30 | 0x80;
            }
        }
    }
}

impl Default for OnChip {
    fn default() -> Self {
        Self::new()
    }
}
