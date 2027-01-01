// SPDX-License-Identifier: Apache-2.0

//! The FDC9266 floppy disk controller, compatible with the uPD765A, and its
//! disk drives.
//!
//! Times are in CPU clock cycles. The drive turns at 300 rpm and the
//! sectors pass the head in the order of [`PHYSICAL_ORDER`], so a program
//! sees the delays of the real drive.

use crate::disk::{Disk, PHYSICAL_ORDER, SECTORS, SECTOR_SIZE};
use crate::CLOCK_HZ;

/// Drives that are fitted.
pub const DRIVES: usize = 2;

/// One revolution, 200 ms.
const REVOLUTION: u32 = CLOCK_HZ / 5;
/// The time in which one sector passes the head.
const SLOT: u32 = REVOLUTION / SECTORS as u32;
/// The time of one byte at 250 kbit/s, 32 microseconds.
const BYTE: i64 = (CLOCK_HZ / 31_250) as i64;
/// From the start of a sector's header to its first data byte.
const HEADER: i64 = 60 * BYTE;
/// One millisecond.
const MS: i64 = (CLOCK_HZ / 1000) as i64;

/// Main status register bits.
const RQM: u8 = 0x80;
const DIO: u8 = 0x40;
const NDM: u8 = 0x20;
const CB: u8 = 0x10;

/// A head on its way to another cylinder.
struct Seek {
    /// Clock cycles until the seek ends.
    left: i64,
    target: u8,
    /// Steps still to make, and the clock cycles of one.
    steps: i64,
    step: i64,
}

#[derive(Default)]
struct Drive {
    disk: Option<Disk>,
    cylinder: u8,
    seek: Option<Seek>,
    recalibrating: bool,
    /// Shown in the main status register until the interrupt is sensed.
    seeking: bool,
    /// ST0 of an interrupt that the program has not sensed.
    event: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operation {
    Read,
    Write,
    Format,
    ReadId,
}

enum Phase {
    Command,
    /// A command on a sector or track is running.
    Execute {
        op: Operation,
        timer: i64,
        index: usize,
        started: bool,
    },
    Result,
}

/// The controller state.
pub struct Fdc {
    drives: [Drive; DRIVES],
    phase: Phase,
    command: Vec<u8>,
    result: Vec<u8>,
    buffer: Vec<u8>,
    drq: bool,
    tc: bool,
    irq: bool,
    in_reset: bool,
    step_ms: i64,
    non_dma: bool,
    time: u32,
    /// The drive that last transferred data or moved its head.
    pub active: usize,
    /// Counts data bytes and steps, to show that a drive is working.
    pub activity: u32,
    /// Counts the steps of the heads of all drives.
    pub steps: u32,
}

impl Default for Fdc {
    fn default() -> Self {
        Self::new()
    }
}

fn command_length(op: u8) -> usize {
    match op & 0x1f {
        0x02 | 0x05 | 0x06 | 0x09 | 0x0c => 9,
        0x03 | 0x0f => 3,
        0x04 | 0x07 | 0x0a => 2,
        0x0d => 6,
        _ => 1,
    }
}

impl Fdc {
    /// Creates a controller with empty drives.
    pub fn new() -> Self {
        Fdc {
            drives: Default::default(),
            phase: Phase::Command,
            command: Vec::new(),
            result: Vec::new(),
            buffer: vec![0; SECTOR_SIZE],
            drq: false,
            tc: false,
            irq: false,
            in_reset: false,
            step_ms: 12,
            non_dma: false,
            time: 0,
            active: 0,
            activity: 0,
            steps: 0,
        }
    }

    /// Resets the controller. The diskettes stay in the drives.
    pub fn reset(&mut self) {
        self.phase = Phase::Command;
        self.command.clear();
        self.result.clear();
        self.drq = false;
        self.tc = false;
        self.irq = false;
        self.activity = 0;
        for d in &mut self.drives {
            d.seek = None;
            d.seeking = false;
            d.event = None;
        }
    }

    /// Holds the controller in reset, or releases it.
    pub fn set_reset(&mut self, on: bool) {
        if on {
            self.reset();
        }
        self.in_reset = on;
    }

    /// Puts a diskette in a drive and returns the one that was there.
    pub fn insert(&mut self, drive: usize, disk: Option<Disk>) -> Option<Disk> {
        let d = self.drives.get_mut(drive)?;
        let ready = disk.is_some();
        let old = std::mem::replace(&mut d.disk, disk);
        if ready != old.is_some() && !self.in_reset {
            // The controller polls the drives and reports a changed READY.
            d.event = Some(0xc0 | if ready { 0 } else { 0x08 } | drive as u8);
            self.irq = true;
        }
        old
    }

    /// The diskette in a drive.
    pub fn disk(&self, drive: usize) -> Option<&Disk> {
        self.drives.get(drive)?.disk.as_ref()
    }

    /// The diskette in a drive.
    pub fn disk_mut(&mut self, drive: usize) -> Option<&mut Disk> {
        self.drives.get_mut(drive)?.disk.as_mut()
    }

    /// The cylinder under the head of a drive.
    pub fn cylinder(&self, drive: usize) -> u8 {
        self.drives.get(drive).map_or(0, |d| d.cylinder)
    }

    /// The level of the interrupt request.
    ///
    /// Every read of the data register clears it. When the result of a
    /// command has been read, a finished seek that the program has not
    /// sensed raises it again; a change of READY does not.
    pub fn irq(&self) -> bool {
        self.irq
    }

    /// The level of the DMA request.
    pub fn drq(&self) -> bool {
        self.drq && !self.non_dma
    }

    /// Terminal count: the byte just transferred was the last one.
    pub fn terminal_count(&mut self) {
        if matches!(self.phase, Phase::Execute { .. }) {
            self.tc = true;
        }
    }

    /// Reads the main status register.
    pub fn status(&self) -> u8 {
        if self.in_reset {
            return 0;
        }
        let mut v = 0;
        for (i, d) in self.drives.iter().enumerate() {
            if d.seeking {
                v |= 1 << i;
            }
        }
        v | match self.phase {
            Phase::Command if self.command.is_empty() => RQM,
            Phase::Command => RQM | CB,
            Phase::Result => RQM | DIO | CB,
            Phase::Execute { op, .. } => {
                let mut v = CB;
                if self.non_dma {
                    v |= NDM;
                    if self.drq {
                        v |= RQM;
                    }
                    if op == Operation::Read {
                        v |= DIO;
                    }
                }
                v
            }
        }
    }

    /// Reads the data register.
    pub fn read_data(&mut self) -> u8 {
        self.irq = false;
        match self.phase {
            Phase::Result => {
                let v = self.result.remove(0);
                if self.result.is_empty() {
                    self.phase = Phase::Command;
                    self.irq = self
                        .drives
                        .iter()
                        .any(|d| d.event.is_some_and(|e| e & 0x80 == 0));
                }
                v
            }
            Phase::Execute { .. } if self.non_dma => self.dma_read(),
            Phase::Command if !self.command.is_empty() => {
                // A read strobe in the middle of a command enters FFh as
                // the next byte. The boot ROM uses this to clear a command
                // that was left unfinished.
                self.write_data(0xff);
                0xff
            }
            _ => 0xff,
        }
    }

    /// Writes the data register.
    pub fn write_data(&mut self, v: u8) {
        if self.in_reset {
            return;
        }
        match self.phase {
            Phase::Command => {
                self.command.push(v);
                if self.command.len() == command_length(self.command[0]) {
                    self.start();
                }
            }
            Phase::Execute { .. } if self.non_dma => self.dma_write(v),
            _ => {}
        }
    }

    /// Reads a data byte with DMA acknowledge.
    pub fn dma_read(&mut self) -> u8 {
        self.drq = false;
        if self.non_dma {
            self.irq = false;
        }
        match self.phase {
            Phase::Execute { index, .. } => self.buffer[index.min(SECTOR_SIZE - 1)],
            _ => 0xff,
        }
    }

    /// Writes a data byte with DMA acknowledge.
    pub fn dma_write(&mut self, v: u8) {
        self.drq = false;
        if self.non_dma {
            self.irq = false;
        }
        if let Phase::Execute { index, .. } = self.phase {
            self.buffer[index.min(SECTOR_SIZE - 1)] = v;
        }
    }

    fn request_byte(&mut self) {
        self.drq = true;
        if self.non_dma {
            self.irq = true;
        }
    }

    fn unit(&self) -> usize {
        usize::from(self.command[1] & 3)
    }

    fn head(&self) -> u8 {
        self.command[1] >> 2 & 1
    }

    fn ready(&self, drive: usize) -> bool {
        self.disk(drive).is_some()
    }

    fn finish_with(&mut self, result: &[u8], interrupt: bool) {
        self.result = result.to_vec();
        self.command.clear();
        self.phase = Phase::Result;
        self.irq |= interrupt;
        self.drq = false;
        self.tc = false;
    }

    fn start(&mut self) {
        match self.command[0] & 0x1f {
            0x03 => {
                self.step_ms = 2 * (16 - i64::from(self.command[1] >> 4));
                self.non_dma = self.command[2] & 1 != 0;
                self.command.clear();
            }
            0x04 => {
                let unit = self.unit();
                let mut st3 = self.command[1] & 7;
                if let Some(d) = self.drives.get(unit) {
                    st3 |= 0x08 | if d.cylinder == 0 { 0x10 } else { 0 };
                    if let Some(disk) = &d.disk {
                        st3 |= 0x20 | if disk.write_protected { 0x40 } else { 0 };
                    }
                }
                self.finish_with(&[st3], false);
            }
            0x07 | 0x0f => self.start_seek(),
            0x08 => self.sense_interrupt(),
            0x05 | 0x09 => self.start_transfer(Operation::Write),
            0x02 | 0x06 | 0x0c => self.start_transfer(Operation::Read),
            0x0a => self.start_transfer(Operation::ReadId),
            0x0d => self.start_transfer(Operation::Format),
            _ => self.finish_with(&[0x80], false),
        }
    }

    fn start_seek(&mut self) {
        let unit = self.unit();
        let recalibrate = self.command[0] & 0x1f == 0x07;
        let target = if recalibrate { 0 } else { self.command[2] };
        let step = self.step_ms * MS;
        let head = self.command[1] & 7;
        self.command.clear();
        let Some(d) = self.drives.get_mut(unit) else {
            // No drive answers on this unit: equipment check.
            return;
        };
        let steps = i64::from(d.cylinder.abs_diff(target));
        d.seek = Some(Seek {
            left: steps * step + MS / 2,
            target,
            steps,
            step,
        });
        d.seeking = true;
        d.recalibrating = recalibrate;
        d.event = None;
        self.active = usize::from(head & 3).min(DRIVES - 1);
        self.activity += 1;
    }

    fn sense_interrupt(&mut self) {
        let found = self
            .drives
            .iter_mut()
            .find_map(|d| d.event.take().map(|e| (e, d)));
        let Some((st0, d)) = found else {
            self.finish_with(&[0x80], false);
            return;
        };
        if st0 & 0xc0 != 0xc0 {
            d.seeking = false;
        }
        let cylinder = d.cylinder;
        self.finish_with(&[st0, cylinder], false);
    }

    fn start_transfer(&mut self, op: Operation) {
        let unit = self.unit();
        self.active = unit.min(DRIVES - 1);
        self.tc = false;
        self.drq = false;
        let not_ready = !self.ready(unit);
        self.phase = Phase::Execute {
            op,
            timer: if not_ready { MS / 10 } else { 0 },
            index: 0,
            started: false,
        };
    }

    /// The time until the sector in slot `slot` passes the head.
    fn time_to_slot(&self, slot: usize) -> i64 {
        let start = slot as u32 * SLOT;
        let now = self.time % REVOLUTION;
        i64::from((start + REVOLUTION - now) % REVOLUTION)
    }

    /// Ends a data command with its seven result bytes.
    fn finish(&mut self, error: u8, st1: u8, st2: u8) {
        let st0 = error | self.command[1] & 7;
        let mut chrn = match self.command.get(2..6) {
            Some(id) => [id[0], id[1], id[2], id[3]],
            None => [0; 4],
        };
        if error == 0 && self.command.len() == 9 {
            let multi = self.command[0] & 0x80 != 0;
            if chrn[2] == self.command[6] {
                chrn[2] = 1;
                if multi && chrn[1] & 1 == 0 {
                    chrn[1] ^= 1;
                } else {
                    chrn[0] = chrn[0].wrapping_add(1);
                    if multi {
                        chrn[1] ^= 1;
                    }
                }
            } else {
                chrn[2] = chrn[2].wrapping_add(1);
            }
        }
        let [c, h, r, n] = chrn;
        self.finish_with(&[st0, st1, st2, c, h, r, n], true);
    }

    /// Lets `cycles` clock cycles pass.
    pub fn advance(&mut self, cycles: u32) {
        self.time = (self.time + cycles) % REVOLUTION;
        for (i, d) in self.drives.iter_mut().enumerate() {
            if let Some(seek) = &mut d.seek {
                seek.left -= i64::from(cycles);
                // The head makes one step at the start of each step time.
                let steps = ((seek.left - MS / 2).max(0) / seek.step).min(seek.steps);
                self.steps = self.steps.wrapping_add((seek.steps - steps) as u32);
                seek.steps = steps;
                if seek.left > 0 {
                    continue;
                }
                let target = seek.target;
                d.seek = None;
                d.cylinder = target.min(81);
                let failed = d.recalibrating && d.disk.is_none();
                d.event = Some(0x20 | if failed { 0x48 } else { 0 } | i as u8);
                self.irq = true;
            }
        }
        if let Phase::Execute { ref mut timer, .. } = self.phase {
            *timer -= i64::from(cycles);
            if *timer <= 0 {
                self.event();
            }
        }
    }

    fn set_timer(&mut self, delay: i64, next_index: usize, now_started: bool) {
        if let Phase::Execute {
            ref mut timer,
            ref mut index,
            ref mut started,
            ..
        } = self.phase
        {
            *timer += delay;
            *index = next_index;
            *started = now_started;
        }
    }

    /// The running command has something to do now.
    fn event(&mut self) {
        let Phase::Execute {
            op, index, started, ..
        } = self.phase
        else {
            return;
        };
        let unit = self.unit();
        if !self.ready(unit) {
            self.finish(0x48, 0, 0);
            return;
        }
        match (op, started) {
            (Operation::ReadId, _) => self.read_id(started),
            (Operation::Format, _) => self.format(index, started),
            (_, false) => self.find_sector(op),
            (_, true) => self.transfer(op, index),
        }
    }

    fn read_id(&mut self, started: bool) {
        let mfm = self.command[0] & 0x40 != 0;
        let cylinder = self.cylinder(self.unit());
        if !started {
            let slot = (self.time / SLOT) as usize + 1;
            let wait = if mfm {
                self.time_to_slot(slot % SECTORS) + 10 * BYTE
            } else {
                2 * i64::from(REVOLUTION)
            };
            self.set_timer(wait, slot % SECTORS, true);
            return;
        }
        let Phase::Execute { index, .. } = self.phase else {
            return;
        };
        let head = self.head();
        if !mfm || usize::from(cylinder) >= crate::disk::CYLINDERS {
            self.finish(0x40, 0x01, 0);
            return;
        }
        let st0 = self.command[1] & 7;
        let id = [st0, 0, 0, cylinder, head, PHYSICAL_ORDER[index], 3];
        self.finish_with(&id, true);
    }

    fn find_sector(&mut self, op: Operation) {
        let unit = self.unit();
        let mfm = self.command[0] & 0x40 != 0;
        let [c, r, n] = [self.command[2], self.command[4], self.command[5]];
        let cylinder = self.cylinder(unit);
        let Some(disk) = self.disk(unit) else { return };
        if op == Operation::Write && disk.write_protected {
            self.finish(0x40, 0x02, 0);
            return;
        }
        let head = self.head();
        let sector = disk.sector(cylinder, head, r).map(<[u8]>::to_vec);
        let (Some(data), true, true, true) = (sector, mfm, n == 3, c == cylinder) else {
            // The index hole passes twice before the controller gives up.
            if let Phase::Execute { index: 0, .. } = self.phase {
                self.set_timer(2 * i64::from(REVOLUTION), 1, false);
            } else {
                let st2 = if c == cylinder { 0 } else { 0x10 };
                self.finish(0x40, if mfm { 0x04 } else { 0x01 }, st2);
            }
            return;
        };
        let slot = PHYSICAL_ORDER.iter().position(|s| *s == r).unwrap_or(0);
        let wait = self.time_to_slot(slot) + HEADER;
        if op == Operation::Read {
            self.buffer = data;
        } else {
            self.buffer = vec![0; SECTOR_SIZE];
        }
        // usize::MAX is the position before the first byte.
        self.set_timer(wait, usize::MAX, true);
    }

    fn transfer(&mut self, op: Operation, index: usize) {
        if self.drq {
            // Nobody took or gave the previous byte in time.
            self.finish(0x40, 0x10, 0);
            return;
        }
        let next = index.wrapping_add(1);
        if next < SECTOR_SIZE && !self.tc {
            self.set_timer(BYTE, next, true);
            self.activity = self.activity.wrapping_add(1);
            self.request_byte();
            return;
        }
        if op == Operation::Write {
            let (unit, head, r) = (self.unit(), self.head(), self.command[4]);
            let cylinder = self.cylinder(unit);
            let bytes = std::mem::take(&mut self.buffer);
            if let Some(disk) = self.disk_mut(unit) {
                disk.write_sector(cylinder, head, r, &bytes);
            }
            self.buffer = bytes;
        }
        if self.tc {
            self.finish(0, 0, 0);
            return;
        }
        if self.command[4] != self.command[6] {
            self.command[4] = self.command[4].wrapping_add(1);
        } else if self.command[0] & 0x80 != 0 && self.head() == 0 {
            // Multi-track: go on with the first sector of the other side.
            self.command[1] |= 4;
            self.command[3] = 1;
            self.command[4] = 1;
        } else {
            // End of cylinder without a terminal count.
            self.finish(0x40, 0x80, 0);
            return;
        }
        self.set_timer(BYTE, 0, false);
    }

    /// Formats a track. The program sends four identification bytes for
    /// each sector. The diskette keeps the one format that this simulator
    /// knows, so only sectors with a valid number are filled.
    fn format(&mut self, index: usize, started: bool) {
        let unit = self.unit();
        let Some(disk) = self.disk(unit) else { return };
        if disk.write_protected {
            self.finish(0x40, 0x02, 0);
            return;
        }
        if !started {
            let wait = self.time_to_slot(0) + HEADER;
            self.buffer = vec![0; SECTOR_SIZE];
            self.set_timer(wait, usize::MAX, true);
            return;
        }
        if self.drq {
            self.finish(0x40, 0x10, 0);
            return;
        }
        let sectors = usize::from(self.command[3]);
        let next = index.wrapping_add(1);
        if next < 4 * sectors && next < SECTOR_SIZE && !self.tc {
            let gap = if next > 0 && next.is_multiple_of(4) {
                i64::from(REVOLUTION) / sectors as i64 - 3 * BYTE
            } else {
                BYTE
            };
            self.set_timer(gap, next, true);
            self.activity = self.activity.wrapping_add(1);
            self.request_byte();
            return;
        }
        let (head, filler) = (self.head(), self.command[5]);
        let cylinder = self.cylinder(unit);
        let ids: Vec<u8> = self
            .buffer
            .chunks(4)
            .take(sectors)
            .map(|id| id[2])
            .collect();
        if let Some(disk) = self.disk_mut(unit) {
            for r in ids {
                disk.write_sector(cylinder, head, r, &[filler; SECTOR_SIZE]);
            }
        }
        self.finish(0, 0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(fdc: &mut Fdc, bytes: &[u8]) {
        for b in bytes {
            assert_eq!(fdc.status() & (RQM | DIO), RQM);
            fdc.write_data(*b);
        }
    }

    /// Runs until the interrupt, and moves data by DMA. Each byte read goes
    /// to `data`, or each byte written comes from it. The terminal count
    /// comes with the last byte when `tc` is set.
    fn transfer(fdc: &mut Fdc, data: &mut [u8], write: bool, tc: bool) -> usize {
        let mut n = 0;
        for _ in 0..3_000_000 {
            fdc.advance(4);
            if fdc.drq() && n < data.len() {
                if write {
                    fdc.dma_write(data[n]);
                } else {
                    data[n] = fdc.dma_read();
                }
                n += 1;
                if tc && n == data.len() {
                    fdc.terminal_count();
                }
            }
            if fdc.irq() {
                return n;
            }
        }
        panic!("the command does not end");
    }

    fn results(fdc: &mut Fdc) -> Vec<u8> {
        let mut out = Vec::new();
        while fdc.status() & DIO != 0 {
            out.push(fdc.read_data());
        }
        out
    }

    fn with_disk(disk: Disk) -> Fdc {
        let mut fdc = Fdc::new();
        fdc.set_reset(true);
        fdc.insert(0, Some(disk));
        fdc.set_reset(false);
        command(&mut fdc, &[0x03, 0xc1, 0x0a]);
        fdc
    }

    fn seek(fdc: &mut Fdc, cylinder: u8) {
        command(fdc, &[0x0f, 0, cylinder]);
        transfer(fdc, &mut [], false, false);
        command(fdc, &[0x08]);
        assert_eq!(results(fdc), [0x20, cylinder]);
        assert!(!fdc.irq());
    }

    #[test]
    fn steps_the_head_at_the_rate_of_the_drive() {
        let mut fdc = with_disk(Disk::blank());
        // Specify, with 12 ms for a step, as the boot ROM does.
        command(&mut fdc, &[0x03, 0xaf, 0x2e]);
        command(&mut fdc, &[0x0f, 0, 10]);
        let before = fdc.steps;
        let mut times = Vec::new();
        for ms in 0..200 {
            let last = fdc.steps;
            fdc.advance(MS as u32);
            times.extend((last..fdc.steps).map(|_| ms));
        }
        assert_eq!(fdc.steps - before, 10);
        assert!(times.windows(2).all(|t| t[1] - t[0] == 12), "{times:?}");
        assert_eq!(fdc.cylinder(0), 10);

        // To the same cylinder, and back with Recalibrate, in one go and in
        // small parts.
        for (bytes, steps, part) in [
            (&[0x0f, 0, 10][..], 0, 100),
            (&[0x07, 0], 10, 100),
            (&[0x0f, 0, 5], 5, 300 * MS as u32),
        ] {
            let before = fdc.steps;
            command(&mut fdc, bytes);
            for _ in 0..300 * MS as u32 / part {
                fdc.advance(part);
            }
            assert_eq!(fdc.steps - before, steps, "{bytes:?}");
        }
    }

    #[test]
    fn reads_what_it_wrote() {
        let mut fdc = with_disk(Disk::blank());
        seek(&mut fdc, 7);
        let mut out: Vec<u8> = (0..2048).map(|i| (i * 7 / 3) as u8).collect();
        command(&mut fdc, &[0x45, 4, 7, 1, 18, 3, 21, 53, 0xff]);
        assert_eq!(transfer(&mut fdc, &mut out, true, true), 2048);
        assert_eq!(results(&mut fdc), [4, 0, 0, 7, 1, 20, 3]);

        let disk = fdc.disk(0).unwrap();
        assert_eq!(disk.sector(7, 1, 18).unwrap(), &out[..1024]);
        assert_eq!(disk.sector(7, 1, 19).unwrap(), &out[1024..]);
        assert_eq!(disk.sector(7, 0, 18).unwrap()[0], crate::disk::FILLER);

        let mut back = vec![0; 2048];
        command(&mut fdc, &[0x46, 4, 7, 1, 18, 3, 21, 53, 0xff]);
        assert_eq!(transfer(&mut fdc, &mut back, false, true), 2048);
        assert_eq!(results(&mut fdc)[..3], [4, 0, 0]);
        assert_eq!(back, out);
    }

    #[test]
    fn reports_a_missing_sector() {
        let mut fdc = with_disk(Disk::blank());
        command(&mut fdc, &[0x46, 0, 0, 0, 1, 3, 5, 53, 0xff]);
        transfer(&mut fdc, &mut [], false, false);
        assert_eq!(results(&mut fdc)[..3], [0x40, 0x04, 0]);
    }

    #[test]
    fn does_not_write_on_a_protected_disk() {
        let disk = Disk::from_image(vec![0; crate::disk::IMAGE_SIZE], true);
        let mut fdc = with_disk(disk.unwrap());
        command(&mut fdc, &[0x45, 0, 0, 0, 17, 3, 21, 53, 0xff]);
        transfer(&mut fdc, &mut [1; 1024], true, true);
        assert_eq!(results(&mut fdc)[..3], [0x40, 0x02, 0]);
        assert_eq!(fdc.disk(0).unwrap().writes, 0);
    }

    #[test]
    fn formats_a_track() {
        let image = vec![0; crate::disk::IMAGE_SIZE];
        let mut fdc = with_disk(Disk::from_image(image, false).unwrap());
        seek(&mut fdc, 2);
        let mut ids: Vec<u8> = PHYSICAL_ORDER.iter().flat_map(|r| [2, 0, *r, 3]).collect();
        command(&mut fdc, &[0x4d, 0, 3, 5, 53, 0xe5]);
        assert_eq!(transfer(&mut fdc, &mut ids, true, false), 20);
        assert_eq!(results(&mut fdc)[..3], [0, 0, 0]);
        let disk = fdc.disk(0).unwrap();
        assert!(disk.sector(2, 0, 21).unwrap().iter().all(|b| *b == 0xe5));
        assert!(disk.sector(2, 1, 21).unwrap().iter().all(|b| *b == 0));
    }

    #[test]
    fn reports_a_changed_diskette() {
        let mut fdc = with_disk(Disk::blank());
        assert!(!fdc.irq());
        assert!(fdc.insert(0, None).is_some());
        assert!(fdc.irq());
        command(&mut fdc, &[0x08]);
        assert_eq!(results(&mut fdc), [0xc8, 0]);
        command(&mut fdc, &[0x04, 0]);
        assert_eq!(results(&mut fdc)[0] & 0x20, 0);
    }

    #[test]
    fn a_read_fills_an_unfinished_command() {
        let mut fdc = with_disk(Disk::blank());
        command(&mut fdc, &[0x46]);
        for _ in 0..8 {
            fdc.read_data();
        }
        assert_eq!(fdc.status() & RQM, 0);
    }
}
