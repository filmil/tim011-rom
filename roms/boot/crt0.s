; SPDX-License-Identifier: Apache-2.0
;
; The start of the boot ROM: everything before the RAM can hold a stack.
; It follows docs/boot-rom-spec.md, steps 1 to 6, and then calls main.

	.module	crt0
	.hd64

	.globl	_main
	.globl	_fdc_interrupt
	.globl	_keyboard_error
	.globl	_delay_ms

	.area	_HEADER (ABS)
	.org	0x0000
	di
	jp	start
	.ds	0x40 - 4

; The interrupt vectors, on a 32-byte boundary: INT1, INT2, the timers,
; the DMA channels, the clocked serial port and the two ASCI channels.
vectors:
	.dw	ignore, int2, ignore, ignore, ignore, ignore, ignore, ignore, ignore
	.ds	0x66 - 0x40 - 18
	retn				; NMI

	; The order of the areas in the ROM and in RAM. The link puts _CODE at
	; 0100h and _DATA at FF01h, the start
	; of the RAM that the test below checks.
	.area	_HOME
	.area	_CODE
	.area	_INITIALIZER
	.area	_GSINIT
	.area	_GSFINAL
	.area	_DATA
	.area	_INITIALIZED
	.area	_BSEG
	.area	_BSS
	.area	_HEAP

; On-chip registers.
CNTLA0	= 0x00
CNTLA1	= 0x01
CNTLB0	= 0x02
CNTLB1	= 0x03
STAT0	= 0x04
STAT1	= 0x05
TDR1	= 0x07
CNTR	= 0x0a
TCR	= 0x10
DSTAT	= 0x30
DMODE	= 0x31
DCNTL	= 0x32
IL	= 0x33
ITC	= 0x34
RCR	= 0x36
CBR	= 0x38
BBR	= 0x39
CBAR	= 0x3a

PRINTER	= 0xc0			; the printer latch

MEMORY_ERROR = 0x3b		; the LEDs L1 and LOCAL
STACK_TEST = 0xff01		; the RAM that the stack uses, to FFFFh

	.area	_CODE

start:
	; 1. No interrupts until a disk command waits for one.
	di
	ld	a,#>vectors
	ld	i,a
	im	2
	ld	a,#<vectors
	out0	(IL),a
	; 2. Let the power settle, about 0.3 seconds.
	ld	b,#1
1$:	ld	hl,#0
2$:	dec	hl
	ld	a,h
	or	l
	jr	nz,2$
	djnz	1$
	; 3. Black video memory: ports 8000h to FFFFh.
	xor	a
	ld	bc,#0x8000
3$:	out	(c),a
	inc	c
	jr	nz,3$
	inc	b
	jr	nz,3$
	; 4. The on-chip devices.
	ld	hl,#registers
4$:	ld	c,(hl)
	inc	hl
	ld	a,(hl)
	inc	hl
	out	(c),a			; B is 0: the on-chip registers
	ld	a,c
	cp	#BBR
	jr	nz,4$
	xor	a
	ld	c,#PRINTER
	out	(c),a
	; 5. Start the memory chips.
	ld	hl,#0x8000
	ld	b,#255
5$:	ld	a,(hl)
	djnz	5$
	; 6. Test the RAM of the stack, a byte at a time.
	ld	hl,#STACK_TEST
6$:	ld	a,(hl)
	ld	c,a
	cpl
	ld	(hl),a
	cp	(hl)
	jr	nz,memory_error
	ld	(hl),c
	inc	l
	jr	nz,6$
	ld	sp,#0x0000
	call	_main
	; main does not return.

memory_error:
	ld	l,#MEMORY_ERROR
	; fall through

; Sends 00h and then L to the keyboard, which lights the LEDs, and stops.
; It needs no stack.
keyboard_error:
	di
	xor	a
	ld	b,#2
1$:	ld	c,a
2$:	in0	a,(STAT1)
	and	#2			; TDRE
	jr	z,2$
	out0	(TDR1),c
	ld	a,l
	djnz	1$
3$:	halt
	jr	3$

; void keyboard_error(unsigned char leds)
_keyboard_error:
	ld	l,a
	jr	keyboard_error

; void delay_ms(unsigned int ms): about a millisecond a turn.
_delay_ms:
1$:	ld	a,h
	or	l
	ret	z
	ld	bc,#230
2$:	dec	bc
	ld	a,b
	or	c
	jr	nz,2$
	dec	hl
	jr	1$

; The disk controller's interrupt.
int2:
	push	af
	push	bc
	push	de
	push	hl
	push	iy
	call	_fdc_interrupt
	pop	iy
	pop	hl
	pop	de
	pop	bc
	pop	af
	; fall through
ignore:
	ei
	reti

; The on-chip registers: port, value, up to BBR.
registers:
	.db	CNTLA0, 0x64
	.db	CNTLA1, 0x76
	.db	CNTLB0, 0x0b
	.db	CNTLB1, 0x02
	.db	STAT0, 0x00
	.db	STAT1, 0x04
	.db	CNTR, 0x00
	.db	TCR, 0x00
	.db	DSTAT, 0x00
	.db	DMODE, 0x02
	.db	DCNTL, 0x6c
	.db	ITC, 0x07
	.db	RCR, 0x82
	; CBAR before BBR: at reset the bank area starts at 0000h, and BBR would
	; take the ROM away under the running code.
	.db	CBR, 0x40
	.db	CBAR, 0xf8
	.db	BBR, 0x40
