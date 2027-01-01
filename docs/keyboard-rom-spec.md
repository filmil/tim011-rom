# TIM-011 keyboard ROM: specification

This document says what the ROM in the TIM-011 keyboard does, so that a new
ROM can be written that works with the same programs.
It describes behavior and interfaces, and contains no code of the original.

## Sources

* The original ROM, 4096 bytes, SHA-256
  `3d6a7fcf930ce74db11cb202a0481dc2026e04e2fa8d81573caa7ce2af72d963`.
  The program is 2048 bytes long, and the ROM has it twice.
* A disassembly of it.
* Runs of the original ROM in this simulator, which confirm the times, the
  commands, and the code of every key.
  They have not been compared with a real keyboard.
* The source of a replacement keyboard by another author,
  <https://github.com/Board-Folk/TIM011B>, in `Extensions/TIMPS2Key`.
  It agrees on the command format, the notes, and the click and beep bits.

Numbers that end in `h` are hexadecimal.

## The hardware

| Part | Value |
| --- | --- |
| CPU | CDP1802, about 1.997 MHz: 249600 machine cycles per second |
| ROM | from 0000h |
| Key matrix | rows 0 to 12 at 8000h to 800Ch, a 0 bit is a pressed key |
| LEDs | an 8-bit shift register; see below |
| To the computer | the Q output, inverted: Q = 1 is a 0 on the line |
| From the computer | EF1 and the interrupt input, both active when the line is 0 |
| Sound | the output instructions below |

There is no RAM.
A program has only the registers of the CPU.

Each write to memory, at any address, shifts bit 0 of the data into the LED
register.
A program writes 8 times, and the first write gives bit 0 of the register.
The ROM does this in each scan.

| Output instruction | Effect |
| --- | --- |
| `OUT 1` | sound off, also the tone of `OUT 2` |
| `OUT 2` | a tone that the hardware makes |
| `OUT 6` | sound output on; with `OUT 1`, a program makes its own tone |

The data byte of these instructions has no known meaning.
The tone lasts until `OUT 1`.
The effect of `OUT 2` is inferred.
The ROM gives it once in each scan for the bell, and nothing else in the
program could make a tone then.
The replacement keyboard uses 770 Hz for the bell.

## The serial line

9600 baud, 8 data bits with the lowest bit first, even parity, one stop bit.
One bit is 26 machine cycles.

## Start

1. Adds all 2048 bytes of the program.
   The low byte of the sum must be 0, or the ROM tries again for ever.
   The hardware tone sounds meanwhile, for 0.12 seconds.
2. Plays a rising tone, from about 215 Hz to about 925 Hz, for 0.64 seconds.
3. Waits until the line from the computer is idle.
4. Sends FFh.

In the simulator FFh arrives 0.76 seconds after power-on.
A key that is held during the start sends nothing until it is released and
pressed again.

The state after the start:

| Setting | Value |
| --- | --- |
| Caps lock | on |
| Repeat | on, short delay, fast, slow for LF |
| Sound of a key | beep |
| LEDs | caps lock and LINE lit |
| Keyboard lock | off |

## Keys

The ROM scans the matrix about every 20.6 ms.
It reads each row until two reads agree.
A key that is down for 20 ms is always seen.

Exactly one key must be new in a scan.
If two keys go down in the same scan, neither sends a code.
A key that goes down while others are held sends its code.
Shift and Ctl do not count as keys in these rules or in those for repeat.
CAPS does.

Each key has four codes.
Shift comes first, then Ctl, then caps lock.
With both Shift and Ctl, the code is the one for Shift.

| Row | Bit | Key | Plain | Caps lock | Ctl | Shift |
| --- | --- | --- | --- | --- | --- | --- |
| 0 | 0 | `↑` | C1h | C1h | none | C1h |
| 0 | 1 | `\ and Đ or ¦` | CCh | 5Ch | 1Ch | BCh |
| 0 | 2 | `+ and *` | 2Bh | 2Bh | none | 2Ah |
| 0 | 3 | `- and _` | 2Dh | 2Dh | 1Fh | 5Fh |
| 0 | 4 | `^ and Č or ~` | CEh | 5Eh | 1Eh | BEh |
| 0 | 5 | `[ and Š or {` | CBh | 5Bh | 1Bh | BBh |
| 0 | 6 | `/ and ?` | 2Fh | 2Fh | none | 3Fh |
| 0 | 7 | `F11` | DEh | DEh | none | DEh |
| 1 | 0 | `↓` | C2h | C2h | none | C2h |
| 1 | 1 | `DELETE` | 7Fh | 7Fh | none | 7Fh |
| 1 | 2 | `BRK` | FAh | FAh | FBh | FAh |
| 1 | 3 | `. and :` | 2Eh | 2Eh | none | 3Ah |
| 1 | 4 | `L` | 6Ch | 4Ch | 0Ch | 4Ch |
| 1 | 5 | `P` | 70h | 50h | 10h | 50h |
| 1 | 6 | `0 and =` | 30h | 30h | none | 3Dh |
| 1 | 7 | `F10` | DDh | DDh | none | DDh |
| 2 | 1 | `` @ and Ž or ` `` | C0h | 40h | 00h | B0h |
| 2 | 2 | `] and Ć or }` | BDh | 5Dh | 1Dh | ADh |
| 2 | 3 | `, and ;` | 2Ch | 2Ch | none | 3Bh |
| 2 | 4 | `K` | 6Bh | 4Bh | 0Bh | 4Bh |
| 2 | 5 | `O` | 6Fh | 4Fh | 0Fh | 4Fh |
| 2 | 6 | `9 and )` | 39h | 39h | none | 29h |
| 2 | 7 | `F9` | DCh | DCh | none | DCh |
| 3 | 0 | `LF` | 0Ah | 0Ah | none | 0Ah |
| 3 | 2 | `SHIFT` | Shift | | | |
| 3 | 3 | `M` | 6Dh | 4Dh | 0Dh | 4Dh |
| 3 | 4 | `J` | 6Ah | 4Ah | 0Ah | 4Ah |
| 3 | 5 | `I` | 69h | 49h | 09h | 49h |
| 3 | 6 | `8 and (` | 38h | 38h | none | 28h |
| 3 | 7 | `F8` | DBh | DBh | none | DBh |
| 4 | 0 | `←` | C4h | C4h | none | C4h |
| 4 | 1 | `BS` | 08h | 08h | none | 08h |
| 4 | 3 | `N` | 6Eh | 4Eh | 0Eh | 4Eh |
| 4 | 4 | `H` | 68h | 48h | 08h | 48h |
| 4 | 5 | `U` | 75h | 55h | 15h | 55h |
| 4 | 6 | `7 and '` | 37h | 37h | none | 27h |
| 4 | 7 | `F7` | DAh | DAh | none | DAh |
| 5 | 0 | `→` | C3h | C3h | none | C3h |
| 5 | 2 | `RET` | 0Dh | 0Dh | 0Dh | 0Dh |
| 5 | 3 | `Space` | 20h | 20h | 00h | 20h |
| 5 | 4 | `B` | 62h | 42h | 02h | 42h |
| 5 | 5 | `G` | 67h | 47h | 07h | 47h |
| 5 | 6 | `Y` | 79h | 59h | 19h | 59h |
| 5 | 7 | `F6` | D9h | D9h | none | D9h |
| 6 | 0 | `COPY` | none | none | DFh | none |
| 6 | 2 | `1 (keypad)` | F1h | F1h | none | F1h |
| 6 | 3 | `V` | 76h | 56h | 16h | 56h |
| 6 | 4 | `F` | 66h | 46h | 06h | 46h |
| 6 | 5 | `T` | 74h | 54h | 14h | 54h |
| 6 | 6 | `6 and &` | 36h | 36h | none | 26h |
| 6 | 7 | `F5` | D8h | D8h | none | D8h |
| 7 | 0 | `PF1` | D0h | D0h | none | D0h |
| 7 | 1 | `7 (keypad)` | F7h | F7h | none | F7h |
| 7 | 2 | `4 (keypad)` | F4h | F4h | none | F4h |
| 7 | 3 | `C` | 63h | 43h | 03h | 43h |
| 7 | 4 | `D` | 64h | 44h | 04h | 44h |
| 7 | 5 | `R` | 72h | 52h | 12h | 52h |
| 7 | 6 | `5 and %` | 35h | 35h | none | 25h |
| 7 | 7 | `F4` | D7h | D7h | none | D7h |
| 8 | 0 | `PF2` | D1h | D1h | none | D1h |
| 8 | 1 | `8 (keypad)` | F8h | F8h | none | F8h |
| 8 | 2 | `5 (keypad)` | F5h | F5h | none | F5h |
| 8 | 3 | `F3` | D6h | D6h | none | D6h |
| 8 | 4 | `4 and $` | 34h | 34h | none | 24h |
| 8 | 5 | `E` | 65h | 45h | 05h | 45h |
| 8 | 6 | `S` | 73h | 53h | 13h | 53h |
| 8 | 7 | `X` | 78h | 58h | 18h | 58h |
| 9 | 1 | `ENTER (keypad)` | CDh | CDh | none | CDh |
| 9 | 2 | `0 (keypad)` | F0h | F0h | none | F0h |
| 9 | 3 | `F2` | D5h | D5h | none | D5h |
| 9 | 4 | `3 and #` | 33h | 33h | none | 23h |
| 9 | 5 | `W` | 77h | 57h | 17h | 57h |
| 9 | 6 | `A` | 61h | 41h | 01h | 41h |
| 9 | 7 | `Z` | 7Ah | 5Ah | 1Ah | 5Ah |
| 10 | 0 | `. (keypad)` | EEh | EEh | none | EEh |
| 10 | 1 | `3 (keypad)` | F3h | F3h | none | F3h |
| 10 | 2 | `2 (keypad)` | F2h | F2h | none | F2h |
| 10 | 3 | `< and >` | 3Ch | 3Ch | none | 3Eh |
| 10 | 4 | `CAPS` | changes caps lock | | | |
| 10 | 5 | `Q` | 71h | 51h | 11h | 51h |
| 10 | 6 | `2 and "` | 32h | 32h | none | 22h |
| 10 | 7 | `F1` | D4h | D4h | none | D4h |
| 11 | 0 | `PF3` | D2h | D2h | none | D2h |
| 11 | 1 | `9 (keypad)` | F9h | F9h | none | F9h |
| 11 | 2 | `6 (keypad)` | F6h | F6h | none | F6h |
| 11 | 3 | `SET UP` | 80h | 80h | 80h | 80h |
| 11 | 4 | `1 and !` | 31h | 31h | none | 21h |
| 11 | 5 | `TAB` | 09h | 09h | none | 09h |
| 11 | 7 | `SHIFT` | Shift | | | |
| 12 | 0 | `PF4` | D3h | D3h | none | D3h |
| 12 | 1 | `- (keypad)` | EDh | EDh | none | EDh |
| 12 | 2 | `, (keypad)` | ECh | ECh | none | ECh |
| 12 | 4 | `CTL` | Ctl | | | |
| 12 | 6 | `ESC` | 1Bh | 1Bh | none | 1Bh |

"None" means that the key sends nothing.
Caps lock sends nothing; it changes the state and the LED.
With Ctl held and Shift not held, CAPS changes nothing, neither the state nor the LED.
With Shift held, also together with Ctl, it changes both.

Row 4 bit 2 and row 12 bit 3 have no key either.
The program treats them as keys that send nothing.

The program ignores these positions, which have no key: row 2 bit 0, row 3
bit 1, row 5 bit 1, row 6 bit 1, row 9 bit 0, row 11 bit 6, and row 12 bits
5 and 7.

The ROM can also hold and continue the output of the computer: one internal
code sends 13h and 11h in turn.
No key has this code.

## Repeat

Only while exactly one key is down, the key repeats:

| Event | Scans | Time |
| --- | --- | --- |
| First repeat, short delay | 29 | 596 ms |
| First repeat, long delay | about 58 | 1188 ms |
| Next repeats, fast | 4 | 82 ms |
| Next repeats, slow | 6 | 122 ms |
| Next repeats of LF, when slow for LF is set | 9 | 181 ms |

A second key stops the repeat.
When one key is down again, it repeats after the first delay.

These codes do not repeat: 00h to 07h, 09h, 0Bh to 1Fh, 80h, DFh, and FAh to
FFh.
So BS (08h) and LF (0Ah) repeat, and RET, TAB and ESC do not.

## Commands from the computer

A command is two bytes: 00h, and then the command.
The 00h wakes the keyboard.
The program does not check its value.
It waits for the line to go to 0 and back to 1, and takes the next 0 as the
start bit of the command.
A byte with more than one run of zeros on the line, such as FFh with its
parity bit, therefore does not work, and 00h does.
The command must begin within about 6 ms after it, or the keyboard ignores
it.
A command without the 00h before it has no effect.
Commands with a parity error or a stop bit error are ignored.

A command may come while the keyboard sends a code.
In a test with 60 different offsets, every command was obeyed and every code
arrived.

### 00h to 3Fh: LEDs and lock

An LED is lit when its bit is 0.

| Bit | LED |
| --- | --- |
| 0 | keyboard locked |
| 1 | 0 lights LINE, 1 lights LOCAL |
| 2 | L1 |
| 3 | L2 |
| 4 | L3 |
| 5 | L4 |

The caps lock LED belongs to the keyboard, and commands do not change it.

The LED register of the hardware has this order, also with 0 for lit: bit 0
keyboard locked, bit 1 caps lock, bit 2 LOCAL, bit 3 LINE, bits 4 to 7 L1 to
L4.

While the keyboard is locked, it keeps the first key that is pressed and
ignores the later ones.
It sends the kept code when the lock ends.

### 40h to 7Fh: sound

| Command | Effect |
| --- | --- |
| 40h | bell: the hardware tone for 15 scans, about 310 ms |
| 41h, 60h, 61h | silence; ends a note |
| 42h to 5Eh | a note, until the line from the computer becomes active |
| 5Fh | a note of about 512 Hz |
| 62h to 7Eh | the same notes as 42h to 5Eh, with a wider pulse |
| 7Fh | the hardware tone for 3 scans, about 60 ms |

More 40h commands during a bell are counted, up to 15, and follow with a gap
of one scan.

The notes are a chromatic scale.
42h is E3, 4Ah is C4, 56h is C5, and 5Eh is G sharp 5.
They are within about 0.3 percent of equal temperament with A4 = 440 Hz.

| Command | Hz | Command | Hz | Command | Hz |
| --- | --- | --- | --- | --- | --- |
| 42h | 164.5 | 4Ch | 293.3 | 56h | 522.2 |
| 43h | 174.3 | 4Dh | 310.4 | 57h | 553.4 |
| 44h | 184.8 | 4Eh | 329.3 | 58h | 585.9 |
| 45h | 195.6 | 4Fh | 348.6 | 59h | 620.9 |
| 46h | 207.3 | 50h | 369.2 | 5Ah | 658.6 |
| 47h | 219.7 | 51h | 391.2 | 5Bh | 697.2 |
| 48h | 232.6 | 52h | 414.6 | 5Ch | 738.5 |
| 49h | 246.6 | 53h | 439.4 | 5Dh | 782.4 |
| 4Ah | 261.1 | 54h | 465.7 | 5Eh | 829.2 |
| 4Bh | 276.7 | 55h | 493.3 | | |

A note ends as soon as the line goes to 0, so the 00h of any command ends it.
While a note plays, the keyboard does not scan the keys.

### 80h to BFh: settings

| Bit | Value 1 | Value 0 |
| --- | --- | --- |
| 5 | keys repeat | keys do not repeat |
| 4 | slow repeat | fast repeat |
| 3 | beep for each key: the hardware tone for one scan | no beep |
| 2 | click for each key: the hardware tone while the code is sent | no click |
| 1 | long delay before the first repeat | short delay |
| 0 | LF repeats at 181 ms | LF repeats like other keys |

The setting after the start corresponds to A9h.
The system diskette sends A5h when it starts, which changes the beep to a
click.

### C0h to FFh: watch the BRK key

C0h has no effect.
The others make the keyboard wait for a long 0 on the line from the computer.
It must begin within about 6 ms.
As long as it lasts, the keyboard looks only at the BRK key.
When BRK goes down, the keyboard holds its own line at 0 for about 74 ms, or
until the computer's line returns to 1.

No program that uses this has been found.

## What a new ROM must keep

* The serial format, the FFh after the start, and the key codes.
* The two-byte command format with its 6 ms window.
* The LED and setting commands, the lock with its one kept key, and all the
  sound commands.
* The repeat codes and times, which users notice.

It may leave out the check sum, the rising tone, and the BRK watch.

## Open questions

* The frequency of the hardware tone on a real keyboard.
* The sources do not agree on bit 1 of the LED command.
  The source of the boot ROM says that 1 means LOCAL, as above.
  The replacement keyboard has it the other way in its comments.
* The replacement keyboard calls bit 0 of the settings "line/local".
  In the original ROM the bit has only the effect above.

## How to test a new ROM

* The system diskette starts, and every key gives the code in the table.
* The LEDs show the two error patterns of
  [the boot ROM](boot-rom-spec.md).
* The notes have the frequencies above, and every command ends a note.
* The repeat times and the codes that do not repeat are right for each
  setting.
* A locked keyboard keeps the first key and sends it after the lock.
* Several 40h commands give as many bells.
* Commands with a wrong parity bit, without 00h, or later than 6 ms after it
  do nothing.
* Commands that arrive while a code is sent are obeyed.
