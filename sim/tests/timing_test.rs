// SPDX-License-Identifier: Apache-2.0

//! Checks the number of clock cycles of every instruction.
//!
//! The figures are those of the Zilog Z8018x Family MPU User Manual,
//! UM005003-0703, "Instruction Summary" and table 52, which also hold for
//! the HD64180. A 0 marks a code that is not an instruction, or a prefix.

use tim011::onchip::Pins;
use tim011::z180::{Bus, Z180};

/// Instructions without a prefix, with the condition false.
#[rustfmt::skip]
const MAIN: [u32; 256] = [
    3, 9, 7, 4, 4, 4, 6, 3, 4, 7, 6, 4, 4, 4, 6, 3, // 00
    7, 9, 7, 4, 4, 4, 6, 3, 8, 7, 6, 4, 4, 4, 6, 3, // 10
    6, 9, 16, 4, 4, 4, 6, 4, 6, 7, 15, 4, 4, 4, 6, 3, // 20
    6, 9, 13, 4, 10, 10, 9, 3, 6, 7, 12, 4, 4, 4, 6, 3, // 30
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 40
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 50
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 60
    7, 7, 7, 7, 7, 7, 3, 7, 4, 4, 4, 4, 4, 4, 6, 4, // 70
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 80
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 90
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // A0
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // B0
    5, 9, 6, 9, 6, 11, 6, 11, 5, 9, 6, 0, 6, 16, 6, 11, // C0
    5, 9, 6, 10, 6, 11, 6, 11, 5, 3, 6, 9, 6, 0, 6, 11, // D0
    5, 9, 6, 16, 6, 11, 6, 11, 5, 3, 6, 3, 6, 0, 6, 11, // E0
    5, 9, 6, 3, 6, 11, 6, 11, 5, 4, 6, 3, 6, 0, 6, 11, // F0
];

/// The same, with the condition true.
#[rustfmt::skip]
const MAIN_TAKEN: [u32; 256] = [
    3, 9, 7, 4, 4, 4, 6, 3, 4, 7, 6, 4, 4, 4, 6, 3, // 00
    9, 9, 7, 4, 4, 4, 6, 3, 8, 7, 6, 4, 4, 4, 6, 3, // 10
    8, 9, 16, 4, 4, 4, 6, 4, 8, 7, 15, 4, 4, 4, 6, 3, // 20
    8, 9, 13, 4, 10, 10, 9, 3, 8, 7, 12, 4, 4, 4, 6, 3, // 30
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 40
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 50
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 60
    7, 7, 7, 7, 7, 7, 3, 7, 4, 4, 4, 4, 4, 4, 6, 4, // 70
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 80
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // 90
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // A0
    4, 4, 4, 4, 4, 4, 6, 4, 4, 4, 4, 4, 4, 4, 6, 4, // B0
    10, 9, 9, 9, 16, 11, 6, 11, 10, 9, 9, 0, 16, 16, 6, 11, // C0
    10, 9, 9, 10, 16, 11, 6, 11, 10, 3, 9, 9, 16, 0, 6, 11, // D0
    10, 9, 9, 16, 16, 11, 6, 11, 10, 3, 9, 3, 16, 0, 6, 11, // E0
    10, 9, 9, 3, 16, 11, 6, 11, 10, 4, 9, 3, 16, 0, 6, 11, // F0
];

/// Instructions after CB.
#[rustfmt::skip]
const CB: [u32; 256] = [
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // 00
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // 10
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // 20
    0, 0, 0, 0, 0, 0, 0, 0, 7, 7, 7, 7, 7, 7, 13, 7, // 30
    6, 6, 6, 6, 6, 6, 9, 6, 6, 6, 6, 6, 6, 6, 9, 6, // 40
    6, 6, 6, 6, 6, 6, 9, 6, 6, 6, 6, 6, 6, 6, 9, 6, // 50
    6, 6, 6, 6, 6, 6, 9, 6, 6, 6, 6, 6, 6, 6, 9, 6, // 60
    6, 6, 6, 6, 6, 6, 9, 6, 6, 6, 6, 6, 6, 6, 9, 6, // 70
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // 80
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // 90
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // A0
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // B0
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // C0
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // D0
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // E0
    7, 7, 7, 7, 7, 7, 13, 7, 7, 7, 7, 7, 7, 7, 13, 7, // F0
];

/// Instructions after ED. A repeated one is in its last round.
#[rustfmt::skip]
const ED: [u32; 256] = [
    12, 13, 0, 0, 7, 0, 0, 0, 12, 13, 0, 0, 7, 0, 0, 0, // 00
    12, 13, 0, 0, 7, 0, 0, 0, 12, 13, 0, 0, 7, 0, 0, 0, // 10
    12, 13, 0, 0, 7, 0, 0, 0, 12, 13, 0, 0, 7, 0, 0, 0, // 20
    12, 0, 0, 0, 10, 0, 0, 0, 12, 13, 0, 0, 7, 0, 0, 0, // 30
    9, 10, 10, 19, 6, 12, 6, 6, 9, 10, 10, 18, 17, 12, 0, 6, // 40
    9, 10, 10, 19, 0, 0, 6, 6, 9, 10, 10, 18, 17, 0, 6, 6, // 50
    9, 10, 10, 19, 9, 0, 0, 16, 9, 10, 10, 18, 17, 0, 0, 16, // 60
    0, 0, 10, 19, 12, 0, 8, 0, 9, 10, 10, 18, 17, 0, 0, 0, // 70
    0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, // 80
    0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, // 90
    12, 12, 12, 12, 0, 0, 0, 0, 12, 12, 12, 12, 0, 0, 0, 0, // A0
    12, 12, 12, 12, 0, 0, 0, 0, 12, 12, 12, 12, 0, 0, 0, 0, // B0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // C0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // D0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // E0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // F0
];

/// The same, with a repeated one before its last round.
#[rustfmt::skip]
const ED_REPEAT: [u32; 256] = [
    12, 13, 0, 0, 7, 0, 0, 0, 12, 13, 0, 0, 7, 0, 0, 0, // 00
    12, 13, 0, 0, 7, 0, 0, 0, 12, 13, 0, 0, 7, 0, 0, 0, // 10
    12, 13, 0, 0, 7, 0, 0, 0, 12, 13, 0, 0, 7, 0, 0, 0, // 20
    12, 0, 0, 0, 10, 0, 0, 0, 12, 13, 0, 0, 7, 0, 0, 0, // 30
    9, 10, 10, 19, 6, 12, 6, 6, 9, 10, 10, 18, 17, 12, 0, 6, // 40
    9, 10, 10, 19, 0, 0, 6, 6, 9, 10, 10, 18, 17, 0, 6, 6, // 50
    9, 10, 10, 19, 9, 0, 0, 16, 9, 10, 10, 18, 17, 0, 0, 16, // 60
    0, 0, 10, 19, 12, 0, 8, 0, 9, 10, 10, 18, 17, 0, 0, 0, // 70
    0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, // 80
    0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 16, 0, 0, 0, 0, // 90
    12, 12, 12, 12, 0, 0, 0, 0, 12, 12, 12, 12, 0, 0, 0, 0, // A0
    14, 14, 14, 14, 0, 0, 0, 0, 14, 14, 14, 14, 0, 0, 0, 0, // B0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // C0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // D0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // E0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // F0
];

/// Instructions after DD or FD.
#[rustfmt::skip]
const INDEX: [u32; 256] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, // 00
    0, 0, 0, 0, 0, 0, 0, 0, 0, 10, 0, 0, 0, 0, 0, 0, // 10
    0, 12, 19, 7, 0, 0, 0, 0, 0, 10, 18, 7, 0, 0, 0, 0, // 20
    0, 0, 0, 0, 18, 18, 15, 0, 0, 10, 0, 0, 0, 0, 0, 0, // 30
    0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, // 40
    0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, // 50
    0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, // 60
    15, 15, 15, 15, 15, 15, 0, 15, 0, 0, 0, 0, 0, 0, 14, 0, // 70
    0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, // 80
    0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, // 90
    0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, // A0
    0, 0, 0, 0, 0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 14, 0, // B0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // C0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // D0
    0, 12, 0, 19, 0, 14, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, // E0
    0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, // F0
];

/// Instructions after DD CB d or FD CB d.
#[rustfmt::skip]
const INDEX_CB: [u32; 256] = [
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // 00
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // 10
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // 20
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 19, 0, // 30
    0, 0, 0, 0, 0, 0, 15, 0, 0, 0, 0, 0, 0, 0, 15, 0, // 40
    0, 0, 0, 0, 0, 0, 15, 0, 0, 0, 0, 0, 0, 0, 15, 0, // 50
    0, 0, 0, 0, 0, 0, 15, 0, 0, 0, 0, 0, 0, 0, 15, 0, // 60
    0, 0, 0, 0, 0, 0, 15, 0, 0, 0, 0, 0, 0, 0, 15, 0, // 70
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // 80
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // 90
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // A0
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // B0
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // C0
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // D0
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // E0
    0, 0, 0, 0, 0, 0, 19, 0, 0, 0, 0, 0, 0, 0, 19, 0, // F0
];

struct Memory {
    bytes: Vec<u8>,
    int: [bool; 3],
    /// Accesses to external I/O, each of which has one more cycle.
    io: u32,
}

impl Bus for Memory {
    fn mem_read(&mut self, addr: u32) -> u8 {
        self.bytes[addr as usize & 0xffff]
    }
    fn mem_write(&mut self, addr: u32, value: u8) {
        self.bytes[addr as usize & 0xffff] = value;
    }
    fn io_read(&mut self, _port: u16) -> u8 {
        self.io += 1;
        0
    }
    fn io_write(&mut self, _port: u16, _value: u8) {
        self.io += 1;
    }
    fn dreq1(&self) -> bool {
        false
    }
    fn tend1(&mut self) {}
    fn pins(&self) -> Pins {
        Pins {
            int: self.int,
            rxa: [true; 2],
        }
    }
}

/// A CPU at address 100h, without wait states and refresh.
fn setup(code: &[u8]) -> (Z180, Memory) {
    let mut memory = Memory {
        bytes: vec![0; 0x1_0000],
        int: [false; 3],
        io: 0,
    };
    memory.bytes[0x100..0x100 + code.len()].copy_from_slice(code);
    let mut cpu = Z180::new();
    cpu.onchip.write(0x32, 0);
    cpu.onchip.write(0x36, 0);
    cpu.pc = 0x100;
    cpu.sp = 0x8000;
    cpu.hl = 0x4000;
    cpu.de = 0x5000;
    cpu.ix = 0x6000;
    cpu.iy = 0x6000;
    cpu.a = 1;
    (cpu, memory)
}

fn check(prefix: &[u8], op: u8, f: u8, bc: u16, want: u32) {
    let mut code = prefix.to_vec();
    code.extend([op, 0x80, 0x40, 0]);
    let (mut cpu, mut memory) = setup(&code);
    cpu.f = f;
    cpu.bc = bc;
    let took = cpu.step(&mut memory) - memory.io;
    if want == 0 {
        assert_eq!(cpu.traps, 1, "{code:02x?} is not an instruction");
    } else {
        assert_eq!(memory.io, external_io(prefix, op), "I/O of {code:02x?}");
        assert_eq!(cpu.traps, 0, "{code:02x?} is an instruction");
        assert_eq!(took, want, "cycles of {code:02x?}, f={f:02x}");
    }
}

/// How often an instruction accesses external I/O. Its ports in these tests
/// are all outside the chip.
fn external_io(prefix: &[u8], op: u8) -> u32 {
    let accesses = match prefix {
        [] => op == 0xd3 || op == 0xdb,
        [0xed] => {
            let single = (0x40..0x80).contains(&op) && op & 6 == 0;
            let block = (0xa0..0xc0).contains(&op) && op & 6 == 2;
            // IN0 and OUT0, OTIM and OTDM with their repeats, and TSTIO.
            let page_zero = op < 0x40 && op & 6 == 0;
            let block_zero = [0x83, 0x8b, 0x93, 0x9b, 0x74].contains(&op);
            single || block || page_zero || block_zero
        }
        _ => false,
    };
    u32::from(accesses)
}

/// The flags that make the condition of a jump, call or return true, and
/// the ones that make it false.
fn flags(op: u8) -> (u8, u8) {
    let bit = match op >> 4 & 3 {
        // JR has two conditions, at 20h to 38h.
        2 if op < 0x40 => 0x40,
        3 if op < 0x40 => 0x01,
        0 => 0x40,
        1 => 0x01,
        2 => 0x04,
        _ => 0x80,
    };
    if op & 8 != 0 {
        (bit, 0)
    } else {
        (0, bit)
    }
}

#[test]
fn main_instructions() {
    for op in 0..=255u8 {
        if [0xcb, 0xdd, 0xed, 0xfd].contains(&op) {
            continue;
        }
        let (yes, no) = flags(op);
        let n = usize::from(op);
        // DJNZ ends its loop when B was 1.
        check(&[], op, no, 0x0140, MAIN[n]);
        check(&[], op, yes, 0x0540, MAIN_TAKEN[n]);
    }
}

#[test]
fn bit_instructions() {
    for op in 0..=255u8 {
        check(&[0xcb], op, 0, 0x0540, CB[usize::from(op)]);
    }
}

#[test]
fn extended_instructions() {
    for op in 0..=255u8 {
        let n = usize::from(op);
        // The block moves count in BC, the block I/O in B.
        let io = op & 3 >= 2 || op < 0xa0;
        check(&[0xed], op, 0, if io { 0x0140 } else { 1 }, ED[n]);
        check(&[0xed], op, 0, 0x0540, ED_REPEAT[n]);
    }
}

#[test]
fn index_instructions() {
    for prefix in [0xdd, 0xfd] {
        for op in 0..=255u8 {
            if op != 0xcb {
                check(&[prefix], op, 0, 0x0540, INDEX[usize::from(op)]);
            }
            let want = INDEX_CB[usize::from(op)];
            check_index_bit(prefix, op, want);
        }
    }
}

fn check_index_bit(prefix: u8, op: u8, want: u32) {
    let code = [prefix, 0xcb, 5, op];
    let (mut cpu, mut memory) = setup(&code);
    let took = cpu.step(&mut memory);
    if want == 0 {
        assert_eq!(cpu.traps, 1, "{code:02x?} is not an instruction");
    } else {
        assert_eq!(cpu.traps, 0, "{code:02x?} is an instruction");
        assert_eq!(took, want, "cycles of {code:02x?}");
    }
}

#[test]
fn a_block_search_ends_at_a_match() {
    for op in [0xb1, 0xb9] {
        let (mut cpu, mut memory) = setup(&[0xed, op]);
        memory.bytes[0x4000] = cpu.a;
        cpu.bc = 5;
        assert_eq!(cpu.step(&mut memory), 12);
    }
}

/// Waits for INT0 in mode 1, for INT0 in mode 2, for INT1 and for INT2, and
/// returns their cycles.
fn interrupts(dcntl: u8) -> [u32; 4] {
    [(0, 0x56), (0, 0x5e), (1, 0x56), (2, 0x56)].map(|(line, mode)| {
        // IM, EI, NOP, NOP.
        let (mut cpu, mut memory) = setup(&[0xed, mode, 0xfb, 0, 0]);
        cpu.onchip.write(0x32, dcntl);
        cpu.onchip.write(0x34, 0x07);
        for _ in 0..3 {
            cpu.step(&mut memory);
        }
        memory.int[line] = true;
        cpu.step(&mut memory)
    })
}

#[test]
fn interrupt_acknowledge() {
    // The I/O wait states of DCNTL hold for INT0 only.
    assert_eq!(interrupts(0x00), [11, 18, 18, 18]);
    assert_eq!(interrupts(0x10), [13, 20, 18, 18]);
    assert_eq!(interrupts(0x20), [14, 21, 18, 18]);
    assert_eq!(interrupts(0x30), [15, 22, 18, 18]);
    // One wait state for each of the two or four memory accesses.
    assert_eq!(interrupts(0x40), [13, 22, 22, 22]);
}

#[test]
fn memory_wait_states() {
    // The instruction, its cycles and its memory accesses.
    let cases: [(&[u8], u32, u32); 5] = [
        (&[0x3a, 0, 0x40], 12, 4), // LD A,(4000h)
        (&[0x32, 0, 0x40], 13, 4), // LD (4000h),A
        (&[0x34], 10, 3),          // INC (HL)
        (&[0xc5], 11, 3),          // PUSH BC
        (&[0xcd, 0, 0x40], 16, 5), // CALL 4000h
    ];
    for (code, cycles, accesses) in cases {
        for waits in 0..4 {
            let (mut cpu, mut memory) = setup(code);
            cpu.onchip.write(0x32, waits << 6);
            let want = cycles + accesses * u32::from(waits);
            assert_eq!(cpu.step(&mut memory), want, "{code:02x?}");
        }
    }
}

#[test]
fn io_wait_states() {
    for (dcntl, waits) in [(0x00, 1), (0x10, 2), (0x20, 3), (0x30, 4)] {
        // OUT (80h),A has one external I/O cycle.
        let (mut cpu, mut memory) = setup(&[0xd3, 0x80]);
        cpu.onchip.write(0x32, dcntl);
        assert_eq!(cpu.step(&mut memory), 10 + waits);

        // OUT0 (38h),A and IN0 A,(38h) use a register on the chip.
        for (op, cycles) in [(0x39, 13), (0x38, 12)] {
            let (mut cpu, mut memory) = setup(&[0xed, op, 0x38]);
            cpu.onchip.write(0x32, dcntl);
            assert_eq!(cpu.step(&mut memory), cycles);
        }
    }
}

#[test]
fn refresh() {
    for (rcr, period, length) in [
        (0x80, 10, 2),
        (0x81, 20, 2),
        (0x82, 40, 2),
        (0x83, 80, 2),
        (0xc3, 80, 3),
    ] {
        // 800 NOPs of 3 cycles.
        let (mut cpu, mut memory) = setup(&[]);
        cpu.onchip.write(0x36, rcr);
        let took: u32 = (0..800).map(|_| cpu.step(&mut memory)).sum();
        assert_eq!(took, 2400 + length * (2400 / period), "RCR {rcr:02x}");
    }
}
