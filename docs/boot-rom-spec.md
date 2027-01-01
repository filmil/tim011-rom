# TIM-011 boot ROM: specification

This document says what the boot ROM of the TIM-011 does, so that a new ROM
can be written that starts the same diskettes.
It describes behavior and interfaces, and contains no code of the original.

"Must" marks what a diskette depends on.
"Original" marks what the original does and a new ROM may do differently.

## Sources

* The original ROM, 8192 bytes, SHA-256
  `67f003f135077753deb313fd7fa0345ef1ed6dfcab83b5fcbbf863f247cc5f03`.
  The program ends at 039Ah.
* The source that Marko Šolajić rebuilt from that ROM,
  <https://github.com/msolajic/tim011-system-software>.
  A disassembly of the ROM agrees with it, apart from padding and the place
  of the interrupt table.
* The boot sector of five diskette images: three system diskettes, the games
  diskette and TimTris.
  The sector is the same in all five.
* Runs of the original ROM in this simulator, for times and register values.
  They have not been compared with a real machine.

Numbers that end in `h` are hexadecimal.

## The machine at reset

| Part | Value |
| --- | --- |
| CPU | HD64180 at 6.144 MHz |
| ROM | physical 00000h, the CPU starts at 0000h |
| RAM | 256 KB, physical 40000h to 7FFFFh |
| Video RAM | 32 KB in I/O space, ports 8000h to FFFFh |
| Disk controller | FDC9266, commands as the µPD765; status at port 80h, data at 81h, DMA access at A0h |
| Printer latch | port C0h |
| Keyboard | ASCI channel 1, 9600 baud, 8 bits, even parity |
| Disk motor | the output of the clocked serial port (CSI/O) |

The on-chip registers are at ports 00h to 3Fh.

## What the ROM does

1. Turns interrupts off, and points `I` and IL at a table of 9 vectors.
   Only the vector of INT2 has a handler that does work.
2. Waits for the power to settle.
   Original: 4 x 65536 turns of a short loop.
3. Clears the video RAM: writes 00h to ports 8000h to FFFFh.
4. Sets the on-chip devices to the values in the next section.
5. Maps RAM, and reads from it 255 times to start the memory chips.
6. Tests the RAM that the stack uses: FF01h to FFFFh, one byte at a time.
   It writes the complement, reads it back, and restores the byte.
   On a fault it reports a memory error.
7. Waits for the disk controller.
   Reads the data port, waits, and reads the status, up to 8 times, until the
   status is 80h.
   Otherwise it reports a disk error.
8. Sends the Specify command: 03h, AFh, 2Eh.
   This sets the step rate and the head times, and selects DMA.
9. Asks for the state of drive 0 (04h, 00h) until the Ready bit, 20h, is set.
   Without a diskette the ROM stays here, with the motor off and no message.
10. Starts the motor and waits 1.8 seconds.
    Then it waits for Ready again.
11. Recalibrates drive 0 (07h, 00h) and seeks to track 0 (0Fh, 00h, 00h).
    Starts again with Recalibrate as long as bit 6 of ST0 is set.
    Each command from here on turns interrupts on and waits for the handler.
12. Finds the disk type with Read ID (4Ah, 00h).
    Original: it does not look at the status of this result.
13. Reads 1024 bytes to 8000h by DMA.
    If bit 6 of ST0 is set, it reports a disk error.
14. Jumps to 8000h.

In the simulator the jump comes 4.2 seconds after power-on.

### Disk types

The sector size code N, the last byte of the Read ID result, decides.

| N | Sector size | Type | First sector | Last sector | `A` at the jump |
| --- | --- | --- | --- | --- | --- |
| 1 | 256 | Hitachi | 1 | 16 | 1 |
| 2 | 512 | 40 tracks | 17 | 10 | 2 |
| other | 1024 | 80 tracks | 17 | 5 | 3 |

All diskettes in the sources are of the last type: 80 tracks, 2 heads, 5
sectors of 1024 bytes, numbered 17 to 21.
A new ROM needs only this type.
The rest of the table is from the program and was not tried.

The read command is C6h, drive 0, track 0, head 0, the first sector, N as
Read ID gave it, the last sector, 0Eh, FFh.
The "last sector" is smaller than the first one for two of the types.
This does no harm, because the DMA channel ends the transfer after 400h
bytes.
The count is 400h for every type, so it covers 4 sectors of 256 bytes or 2 of
512 bytes.

## Register values

| Register | Port | Value | Meaning |
| --- | --- | --- | --- |
| CNTLA0, CNTLA1 | 00h, 01h | 64h, 76h | channel 1: 8 bits, parity |
| CNTLB0, CNTLB1 | 02h, 03h | 0Bh, 02h | 1200 and 9600 baud, even parity |
| STAT0, STAT1 | 04h, 05h | 00h, 04h | no serial interrupts |
| CNTR | 0Ah | 00h | 10h later, to start the motor |
| TCR | 10h | 00h | timers off |
| DSTAT | 30h | 00h | DMA off |
| DMODE | 31h | 02h | |
| DCNTL | 32h | 6Ch | 1 memory and 3 I/O wait states, DMA requests by edge |
| IL | 33h | 40h | low part of the vector table |
| ITC | 34h | 07h | INT0, INT1 and INT2 on |
| RCR | 36h | 82h | refresh each 40 cycles |
| CBR, BBR | 38h, 39h | 40h, 40h | RAM above the ROM |
| CBAR | 3Ah | F8h | ROM 0000h to 7FFFh, RAM from 8000h |

The printer latch gets 00h.
The motor starts with FFh in TRDR (0Bh) and then 10h in CNTR.

With this map the logical address 8000h is physical 48000h, and FFFFh is
physical 4FFFFh.

## Disk transfers

DMA channel 1 moves the bytes: memory address, bank 04h, I/O address 00A0h,
and the count.
DCNTL gets 02h in its low two bits for a transfer from the disk to memory.
Writing 80h to DSTAT starts the channel.

The controller raises INT2 at the end of Read, Read ID, Recalibrate and Seek.
Specify has no interrupt and no result.
The command for the state of the drive has no interrupt and a result of one
byte, which the ROM reads at once.

The handler reads the status port:

* Bit 4 set: Read or Read ID has a result.
  The handler reads the 7 bytes.
* Bit 4 clear: a seek has ended.
  The handler sends Sense Interrupt Status (08h) and reads 2 bytes.

Before each command byte the ROM waits for status bit 7 set and bit 6 clear.
Before each result byte it waits for both bits set.

## Errors

The ROM has no text output.
It shows an error with the keyboard's LEDs and then stops with `HALT`.

| Error | Bytes to the keyboard | LEDs |
| --- | --- | --- |
| Memory | 00h, 3Bh | L1, and LINE changes to LOCAL |
| Disk | 00h, 37h | L2, and LINE changes to LOCAL |

The first byte wakes the keyboard.
See [the keyboard ROM](keyboard-rom-spec.md).

## The state at the jump

The boot sector sets its own stack, vector table and memory map.
It depends on the following, so a new ROM must provide it:

* The first 1024 bytes of the diskette are at logical 8000h, physical 48000h.
* `A` is 3 for a diskette with 1024-byte sectors.
  The boot sector uses this value as the sector size code N of its own read
  commands.
* BBR and CBR are 40h.
  The boot sector changes only CBAR, to C0h, which takes the ROM out.
* DCNTL is 6Eh.
  The boot sector starts DMA transfers without setting it.
  The low two bits select the direction from the disk to memory, and bit 3
  selects DMA requests by edge for channel 1.
* INT2 is on in ITC, and the controller has no interrupt waiting.
* The controller has had its Specify command, with DMA selected.
* The motor of drive 0 runs, and the heads are at track 0.
* The refresh and the wait states are set.

Other values that the original leaves, and that the boot sector does not use:

* `SP` is 0000h, `I` is 03h, and interrupts are enabled.
* Its variables are at FF00h to FF3Fh.

The original never sets `SP`.
It uses the value 0000h that the CPU has after a reset, according to the Zilog
manual UM005003.
A new ROM should set it, because the ROM also starts again after an illegal
instruction.

The boot sector then reads 5 sectors from head 0 and 5 from head 1 of track 0
to physical 4B880h, and jumps to CF00h.
A new ROM needs no part in this.

It is not known whether any program calls into the ROM later.
The system maps the ROM out, so this is unlikely.

## How to test a new ROM

* The system diskettes, the games diskette and TimTris start.
* A diskette whose first sector cannot be read gives the disk error, and
  faulty RAM gives the memory error.
  The simulator cannot make these faults yet.
* Without a diskette the ROM waits, and a diskette put in later starts.
* A boot sector that stores the registers and then stops shows the state of
  the previous section.
