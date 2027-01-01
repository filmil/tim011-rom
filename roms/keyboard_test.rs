// SPDX-License-Identifier: Apache-2.0

//! Runs the keyboard ROM in the simulator's keyboard, and checks it against
//! docs/keyboard-rom-spec.md. The key codes come from the table in that
//! document.

use std::collections::VecDeque;
use std::env;
use std::fs;
use tim011::keyboard::{Keyboard, MACHINE_HZ};

/// Machine cycles in one bit at 9600 baud.
const BIT: u64 = 26;
/// Machine cycles in a millisecond, rounded down.
const MS: u64 = MACHINE_HZ as u64 / 1000;

/// A byte that the keyboard sent.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sent {
    byte: u8,
    /// When its start bit began, in machine cycles.
    at: u64,
    /// Whether the parity and the stop bit were right.
    good: bool,
}

/// A position in the key matrix.
#[derive(Clone, Copy, Debug)]
struct Key {
    row: usize,
    bit: u8,
}

const SHIFT: Key = Key { row: 3, bit: 2 };
const RIGHT_SHIFT: Key = Key { row: 11, bit: 7 };
const TAB: Key = Key { row: 11, bit: 5 };
const ESC: Key = Key { row: 12, bit: 6 };
const SET_UP: Key = Key { row: 11, bit: 3 };
const COPY: Key = Key { row: 6, bit: 0 };
const BRK: Key = Key { row: 1, bit: 2 };
const CTL: Key = Key { row: 12, bit: 4 };
const CAPS: Key = Key { row: 10, bit: 4 };
const A: Key = Key { row: 9, bit: 6 };
const B: Key = Key { row: 5, bit: 4 };
const Z: Key = Key { row: 9, bit: 7 };
const LF: Key = Key { row: 3, bit: 0 };
const RET: Key = Key { row: 5, bit: 2 };
const BS: Key = Key { row: 4, bit: 1 };

/// The keyboard with the computer's end of the serial line.
struct Bench {
    kb: Keyboard,
    now: u64,
    /// Levels of the line from the computer, one per machine cycle.
    line: VecDeque<bool>,
    /// The byte being received from the keyboard: its start and its bits.
    frame: Option<(u64, Vec<bool>)>,
    sent: Vec<Sent>,
    /// When the speaker changed level, and to which.
    edges: Vec<(u64, bool)>,
    speaker: bool,
}

impl Bench {
    fn new() -> Bench {
        let rom = fs::read(env::var("KEYBOARD_ROM").unwrap()).unwrap();
        Bench {
            kb: Keyboard::new(&rom).unwrap(),
            now: 0,
            line: VecDeque::new(),
            frame: None,
            sent: Vec::new(),
            edges: Vec::new(),
            speaker: false,
        }
    }

    /// A keyboard after its start, with the FFh taken.
    fn started() -> Bench {
        let mut b = Bench::new();
        b.run_ms(900);
        assert_eq!(b.take(), vec![0xff]);
        b.edges.clear();
        b
    }

    fn run(&mut self, cycles: u64) {
        for _ in 0..cycles {
            let rx = self.line.pop_front().unwrap_or(true);
            self.kb.advance(1, rx);
            self.now += 1;
            self.watch_tx();
            let sp = self.kb.speaker();
            if sp != self.speaker {
                self.speaker = sp;
                self.edges.push((self.now, sp));
            }
        }
    }

    /// Receives from the keyboard as a UART does: the bits are sampled in
    /// their middles.
    fn watch_tx(&mut self) {
        let tx = self.kb.tx();
        match &mut self.frame {
            None if !tx => self.frame = Some((self.now, Vec::new())),
            None => {}
            Some((start, bits)) => {
                let t = self.now - *start;
                if t % BIT == BIT / 2 && t > BIT {
                    bits.push(tx);
                }
                if bits.len() == 10 {
                    let byte = (0..8).fold(0u8, |a, i| a | u8::from(bits[i]) << i);
                    let ones = bits[..9].iter().filter(|&&b| b).count();
                    self.sent.push(Sent {
                        byte,
                        at: *start,
                        good: ones % 2 == 0 && bits[9],
                    });
                    self.frame = None;
                }
            }
        }
    }

    fn run_ms(&mut self, ms: u64) {
        self.run(ms * MS);
    }

    /// Runs until the line from the computer has been sent, and a little
    /// more.
    fn flush(&mut self) {
        let n = self.line.len() as u64;
        self.run(n + 2 * MS);
    }

    /// The bytes sent since the last call; each must be well formed.
    fn take(&mut self) -> Vec<u8> {
        let sent = std::mem::take(&mut self.sent);
        for s in &sent {
            assert!(s.good, "a bad frame: {s:?}");
        }
        sent.iter().map(|s| s.byte).collect()
    }

    /// Queues bytes from the computer, one after the other.
    fn send(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.frame_in(b, b.count_ones() % 2 == 1);
        }
    }

    fn frame_in(&mut self, b: u8, parity: bool) {
        let mut bits = vec![false];
        bits.extend((0..8).map(|i| b >> i & 1 != 0));
        bits.push(parity);
        bits.push(true);
        for bit in bits {
            self.line.extend(std::iter::repeat_n(bit, BIT as usize));
        }
    }

    /// Queues an idle line.
    fn idle(&mut self, cycles: u64) {
        self.line.extend(std::iter::repeat_n(true, cycles as usize));
    }

    /// Sends a command and waits until it is obeyed.
    fn command(&mut self, c: u8) {
        self.send(&[0, c]);
        self.flush();
    }

    fn key(&mut self, k: Key, down: bool) {
        self.kb.set_key(k.row, k.bit, down);
    }

    /// Presses and releases a key, and returns what it sent.
    fn tap(&mut self, k: Key) -> Vec<u8> {
        self.key(k, true);
        self.run_ms(60);
        self.key(k, false);
        self.run_ms(60);
        self.take()
    }

    /// Holds a key for `ms`, and returns the times of the codes sent.
    fn hold(&mut self, k: Key, ms: u64) -> Vec<Sent> {
        self.key(k, true);
        self.run_ms(ms);
        self.key(k, false);
        self.run_ms(60);
        std::mem::take(&mut self.sent)
    }

    /// The time the speaker is on in its first full period, in machine
    /// cycles.
    fn high(&self) -> u64 {
        let i = self.edges.iter().position(|e| e.1).unwrap();
        self.edges[i + 1].0 - self.edges[i].0
    }

    /// The periods of the speaker, in machine cycles, from rising edge to
    /// rising edge.
    fn periods(&self) -> Vec<u64> {
        let rising: Vec<u64> = self.edges.iter().filter(|e| e.1).map(|e| e.0).collect();
        rising.windows(2).map(|w| w[1] - w[0]).collect()
    }
}

/// The key table of the specification: key, then its plain, caps lock, Ctl
/// and Shift codes, None for "none".
fn spec_keys() -> Vec<(Key, String, [Option<u8>; 4])> {
    let text = fs::read_to_string(env::var("KEYBOARD_SPEC").unwrap()).unwrap();
    let mut out = Vec::new();
    for line in text.lines() {
        let cells: Vec<&str> = line
            .split(" | ")
            .map(|c| c.trim_matches(|c| c == '|' || c == ' '))
            .collect();
        if cells.len() != 7 {
            continue;
        }
        let (Ok(row), Ok(bit)) = (cells[0].parse(), cells[1].parse()) else {
            continue;
        };
        let code = |c: &str| {
            c.strip_suffix('h')
                .filter(|h| h.len() == 2)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        };
        let codes = [
            code(cells[3]),
            code(cells[4]),
            code(cells[5]),
            code(cells[6]),
        ];
        if codes.iter().all(Option::is_none) {
            continue;
        }
        out.push((Key { row, bit }, cells[2].to_string(), codes));
    }
    assert!(out.len() >= 90, "the table has {} keys", out.len());
    out
}

fn ms(cycles: u64) -> f64 {
    cycles as f64 / MACHINE_HZ as f64 * 1000.0
}

#[test]
fn sends_ffh_after_the_start() {
    let mut b = Bench::new();
    b.run_ms(1000);
    assert_eq!(b.sent.len(), 1);
    assert_eq!(b.sent[0].byte, 0xff);
    assert!(b.sent[0].good);
    let at = ms(b.sent[0].at);
    assert!((700.0..820.0).contains(&at), "FFh at {at} ms");
}

#[test]
fn every_key_gives_its_code() {
    let mut b = Bench::started();
    let keys = spec_keys();
    // Caps lock is on after the start.
    for (k, name, codes) in &keys {
        assert_eq!(
            b.tap(*k),
            codes[1].into_iter().collect::<Vec<_>>(),
            "{name} with caps lock"
        );
    }
    assert!(b.tap(CAPS).is_empty());
    for (k, name, codes) in &keys {
        assert_eq!(
            b.tap(*k),
            codes[0].into_iter().collect::<Vec<_>>(),
            "{name}"
        );
    }
    for (modifier, column, what) in [
        (CTL, 2, "Ctl"),
        (SHIFT, 3, "Shift"),
        (RIGHT_SHIFT, 3, "right Shift"),
    ] {
        b.key(modifier, true);
        b.run_ms(60);
        for (k, name, codes) in &keys {
            assert_eq!(
                b.tap(*k),
                codes[column].into_iter().collect::<Vec<_>>(),
                "{what} {name}"
            );
        }
        b.key(modifier, false);
        b.run_ms(60);
    }
    assert!(b.take().is_empty());
}

#[test]
fn caps_with_ctl_alone_changes_nothing() {
    let mut b = Bench::started();
    b.run_ms(30);
    let lit = b.kb.leds();
    b.key(CTL, true);
    b.run_ms(60);
    assert!(b.tap(CAPS).is_empty());
    b.run_ms(30);
    assert_eq!(b.kb.leds(), lit, "Ctl CAPS");
    b.key(SHIFT, true);
    b.run_ms(60);
    b.tap(CAPS);
    b.run_ms(30);
    assert_eq!(b.kb.leds(), lit & !0b10, "Shift Ctl CAPS: caps lock off");
    b.key(CTL, false);
    b.run_ms(60);
    b.tap(CAPS);
    b.run_ms(30);
    assert_eq!(b.kb.leds(), lit, "Shift CAPS: caps lock on again");
    b.key(SHIFT, false);
    b.run_ms(60);
    assert_eq!(b.tap(A), vec![0x41]);
}

#[test]
fn shift_comes_before_ctl() {
    let mut b = Bench::started();
    b.key(SHIFT, true);
    b.key(CTL, true);
    b.run_ms(60);
    assert_eq!(b.tap(A), vec![0x41]);
}

#[test]
fn repeats_at_the_times_of_the_specification() {
    let cases = [
        // Setting, key, first delay, next delays (ms).
        (None, BS, 596.0, 82.0),
        (Some(0xb9), BS, 596.0, 122.0),
        (Some(0xab), BS, 1188.0, 82.0),
        (None, LF, 596.0, 181.0),
        (Some(0xa8), LF, 596.0, 82.0),
    ];
    for (setting, k, first, next) in cases {
        let mut b = Bench::started();
        if let Some(s) = setting {
            b.command(s);
        }
        let sent = b.hold(k, first as u64 + 5 * next as u64 + 40);
        let at: Vec<f64> = sent.iter().map(|s| ms(s.at)).collect();
        assert!(at.len() >= 5, "{setting:?}: {at:?}");
        let d = at[1] - at[0];
        assert!(
            (d - first).abs() < first * 0.03,
            "{setting:?}: the first repeat after {d} ms"
        );
        for w in at[1..].windows(2) {
            let d = w[1] - w[0];
            assert!(
                (d - next).abs() < next * 0.05,
                "{setting:?}: a repeat after {d} ms, {at:?}"
            );
        }
    }
}

#[test]
fn some_codes_do_not_repeat() {
    let mut b = Bench::started();
    for k in [RET, TAB, ESC, SET_UP, BRK] {
        assert_eq!(b.hold(k, 1500).len(), 1, "{k:?}");
    }
    b.key(CTL, true);
    b.run_ms(60);
    for k in [COPY, BRK, A] {
        assert_eq!(b.hold(k, 1500).len(), 1, "Ctl {k:?}");
    }
    b.key(CTL, false);
    b.run_ms(60);
    b.run_ms(30);
    let before = b.kb.leds();
    assert!(b.hold(CAPS, 1500).is_empty());
    b.run_ms(30);
    assert_eq!(
        b.kb.leds(),
        before & !0b10,
        "CAPS held changes caps lock once"
    );
    b.command(0x3c); // locked: one kept code, no repeats
    b.hold(A, 1500);
    b.command(0x3d);
    b.run_ms(60);
    assert_eq!(b.take(), vec![0x61]);
    b.command(0x89); // keys do not repeat
    assert_eq!(b.hold(A, 1500).len(), 1);
}

#[test]
fn two_new_keys_in_one_scan_send_nothing() {
    // Two keys of one row go down in the same scan for sure.
    let mut b = Bench::started();
    b.key(A, true);
    b.key(Z, true);
    b.run_ms(1500);
    b.key(A, false);
    b.key(Z, false);
    b.run_ms(60);
    assert!(b.take().is_empty());
}

#[test]
fn a_key_among_held_keys_sends_and_stops_the_repeat() {
    let mut b = Bench::started();
    b.key(A, true);
    b.run_ms(60);
    b.key(B, true);
    b.run_ms(1500);
    assert_eq!(b.take(), vec![0x41, 0x42]);
    // One key again: it repeats after the first delay.
    b.key(B, false);
    b.run_ms(560);
    assert!(b.take().is_empty());
    b.run_ms(80);
    assert_eq!(b.take(), vec![0x41]);
}

#[test]
fn a_key_held_at_the_start_waits_for_a_new_press() {
    let mut b = Bench::new();
    b.key(A, true);
    b.run_ms(2500);
    assert_eq!(b.take(), vec![0xff]);
    b.key(A, false);
    b.run_ms(60);
    assert_eq!(b.tap(A), vec![0x41]);
}

/// The LEDs as the simulator shows them, 1 for lit: bit 0 locked, 1 caps
/// lock, 2 LOCAL, 3 LINE, 4 to 7 L1 to L4.
#[test]
fn shows_the_leds_of_the_commands() {
    let mut b = Bench::started();
    b.run_ms(30);
    assert_eq!(b.kb.leds(), 0b0000_1010, "caps lock and LINE");
    b.command(0x3b);
    b.run_ms(30);
    assert_eq!(b.kb.leds(), 0b0001_0110, "the memory error: L1, LOCAL");
    b.command(0x37);
    b.run_ms(30);
    assert_eq!(b.kb.leds(), 0b0010_0110, "the disk error: L2, LOCAL");
    b.tap(CAPS);
    b.run_ms(30);
    assert_eq!(b.kb.leds(), 0b0010_0100, "caps lock off");
}

#[test]
fn a_locked_keyboard_keeps_the_first_key() {
    let mut b = Bench::started();
    b.command(0x3c);
    assert!(b.tap(A).is_empty());
    assert!(b.tap(B).is_empty());
    b.command(0x3d);
    b.run_ms(60);
    assert_eq!(b.take(), vec![0x41]);
    assert_eq!(b.tap(B), vec![0x42]);
}

#[test]
fn ignores_bad_commands() {
    let mut b = Bench::started();
    let lit = b.kb.leds();
    b.send(&[0]);
    b.frame_in(0x3b, false); // 3Bh has five ones: its parity bit is 1
    b.flush();
    b.run_ms(30);
    assert_eq!(b.kb.leds(), lit, "a wrong parity bit");
    b.send(&[0x3b]);
    b.flush();
    b.run_ms(30);
    assert_eq!(b.kb.leds(), lit, "no 00h before it");
    b.send(&[0]);
    b.idle(8 * MS);
    b.send(&[0x3b]);
    b.flush();
    b.run_ms(30);
    assert_eq!(b.kb.leds(), lit, "later than 6 ms after the 00h");
    b.send(&[0]);
    let n = b.line.len();
    b.frame_in(0x3b, true);
    let stop = b.line.len() - BIT as usize;
    for level in b.line.range_mut(n.max(stop)..) {
        *level = false;
    }
    b.idle(BIT);
    b.flush();
    b.run_ms(30);
    assert_eq!(b.kb.leds(), lit, "a stop bit of 0");
    b.command(0x3b);
    b.run_ms(30);
    assert_ne!(b.kb.leds(), lit);
}

#[test]
fn obeys_commands_that_come_while_a_code_goes_out() {
    for offset in 0..60 {
        let mut b = Bench::started();
        b.key(A, true);
        // Find when the code starts, then do it again with a command.
        b.run_ms(60);
        let start = b.sent[0].at;
        let mut b = Bench::started();
        let lead = start - b.now;
        b.idle(lead - 300 + offset * 10);
        b.send(&[0, 0x3b]);
        b.key(A, true);
        b.run_ms(60);
        b.run_ms(30);
        assert_eq!(b.take(), vec![0x41], "offset {offset}");
        assert_eq!(b.kb.leds(), 0b0001_0110, "offset {offset}");
    }
}

#[test]
fn plays_the_notes_of_the_specification() {
    let hz = [
        164.5, 174.3, 184.8, 195.6, 207.3, 219.7, 232.6, 246.6, 261.1, 276.7, 293.3, 310.4, 329.3,
        348.6, 369.2, 391.2, 414.6, 439.4, 465.7, 493.3, 522.2, 553.4, 585.9, 620.9, 658.6, 697.2,
        738.5, 782.4, 829.2,
    ];
    let mut b = Bench::started();
    for (base, duty) in [(0x42u8, 0.25), (0x62, 0.5)] {
        for (i, &f) in hz.iter().enumerate() {
            b.send(&[0, base + i as u8]);
            b.flush();
            b.edges.clear();
            b.run_ms(100);
            let p = b.periods();
            assert!(p.len() > 10, "{:02X}h", base + i as u8);
            let got = MACHINE_HZ as f64 / p[2] as f64;
            assert!(
                (got / f - 1.0).abs() < 0.003,
                "{:02X}h: {got} Hz, not {f}",
                base + i as u8
            );
            let high = b.high() as f64 / p[2] as f64;
            assert!(
                (high - duty).abs() < 0.05,
                "{:02X}h: a pulse of {high}",
                base + i as u8
            );
        }
    }
    b.command(0x5f);
    b.edges.clear();
    b.run_ms(100);
    let got = MACHINE_HZ as f64 / b.periods()[2] as f64;
    assert!((got - 512.0).abs() < 3.0, "5Fh: {got} Hz");
    // A command ends the note, and the keys work again.
    b.command(0x41);
    b.edges.clear();
    b.run_ms(50);
    assert!(b.edges.is_empty() && !b.kb.speaker());
    assert_eq!(b.tap(A), vec![0x41]);
}

/// How long the speaker sounds in a window, in ms, counting gaps shorter
/// than 5 ms as sound.
fn sounds(edges: &[(u64, bool)]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for &(e, _) in edges {
        let t = ms(e);
        match out.last_mut() {
            Some(last) if t - last.1 < 5.0 => last.1 = t,
            _ => out.push((t, t)),
        }
    }
    out.iter().map(|&(a, z)| (a, z - a)).collect()
}

#[test]
fn rings_the_bell_as_often_as_asked() {
    let mut b = Bench::started();
    b.send(&[0, 0x40, 0, 0x40, 0, 0x40]);
    b.run_ms(1500);
    let s = sounds(&b.edges);
    assert_eq!(s.len(), 3, "{s:?}");
    for (_, d) in &s {
        assert!((d - 309.0).abs() < 12.0, "a bell of {d} ms");
    }
    b.edges.clear();
    b.command(0x7f);
    b.run_ms(300);
    let s = sounds(&b.edges);
    assert_eq!(s.len(), 1, "{s:?}");
    assert!((s[0].1 - 62.0).abs() < 12.0, "7Fh: {} ms", s[0].1);
}

#[test]
fn beeps_or_clicks_for_each_key() {
    let mut b = Bench::started();
    b.tap(A);
    let s = sounds(&b.edges);
    assert_eq!(s.len(), 1, "{s:?}");
    assert!((s[0].1 - 20.0).abs() < 8.0, "a beep of {} ms", s[0].1);
    b.command(0xa5); // a click instead
    b.edges.clear();
    b.tap(A);
    let s = sounds(&b.edges);
    assert_eq!(s.len(), 1, "{s:?}");
    assert!(s[0].1 < 2.0, "a click of {} ms", s[0].1);
    b.command(0xa1); // neither
    b.edges.clear();
    b.tap(A);
    assert!(b.edges.is_empty());
}

#[test]
fn obeys_a_command_that_comes_during_the_first_ffh() {
    // Find when the FFh starts, then send a command that overlaps it.
    let mut b = Bench::new();
    b.run_ms(900);
    let start = b.sent[0].at;
    for offset in [0u64, 50, 100, 150, 200, 250] {
        let mut b = Bench::new();
        b.idle(start + offset);
        b.send(&[0, 0x3b]);
        b.run_ms(1000);
        assert_eq!(b.take(), vec![0xff], "offset {offset}");
        b.run_ms(30);
        assert_eq!(b.kb.leds(), 0b0001_0110, "offset {offset}");
    }
}

#[test]
fn obeys_a_command_while_a_whole_row_is_down() {
    let mut b = Bench::started();
    for bit in 0..8 {
        b.key(Key { row: 0, bit }, true);
    }
    b.run_ms(60);
    b.take();
    for _ in 0..10 {
        b.command(0x3b);
        b.run_ms(30);
        assert_eq!(b.kb.leds(), 0b0001_0110);
        b.command(0x3d);
        b.run_ms(30);
        assert_eq!(b.kb.leds(), 0b0000_1010);
        b.idle(MS * 7);
    }
}

#[test]
fn a_note_ends_the_bells() {
    let mut b = Bench::started();
    b.send(&[0, 0x40, 0, 0x40]);
    b.flush();
    b.run_ms(100);
    b.command(0x56);
    b.command(0x41);
    b.edges.clear();
    b.run_ms(800);
    assert!(b.edges.is_empty(), "{:?}", sounds(&b.edges));
    // And the beep of a key works at once.
    b.tap(A);
    assert_eq!(sounds(&b.edges).len(), 1);
}

#[test]
fn a_code_found_before_a_lock_is_kept() {
    let mut b = Bench::started();
    // Press A, and lock the keyboard in the scan that finds it: the code
    // waits, and the lock keeps it.
    b.key(A, true);
    b.send(&[0, 0x3c]);
    b.run_ms(60);
    b.key(A, false);
    b.run_ms(60);
    let early = b.take();
    b.command(0x3d);
    b.run_ms(60);
    let late = b.take();
    assert_eq!(
        [early, late].concat(),
        vec![0x41],
        "one A, before or after the lock"
    );
}
