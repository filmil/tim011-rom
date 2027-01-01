; SPDX-License-Identifier: Apache-2.0
;
; A ROM for the TIM-011 keyboard, written from docs/keyboard-rom-spec.md.
;
; The CDP1802 has no RAM, so the state is in its 16 registers. The program
; scans the matrix about every 20.6 ms, sends key codes at 9600 baud with
; even parity (26 machine cycles a bit), and obeys the two-byte commands of
; the computer. It polls the line from the computer at least every 250
; cycles, because the 00h before a command is low for only 260.
;
; A new key is found without a copy of the matrix: each scan counts the keys
; that are down and adds up their numbers (8 * row + bit). When the count
; grows by one, the new key is the difference of the sums. When one key is
; down before and after, and the sum changed, the key is the sum.
;
; Left out, as the specification allows: the check sum, the rising tone at
; the start, and the BRK watch of commands C1h to FFh.

RZ   = 0    ; .0 samples of a low line while a code goes out
RMAT = 1    ; the key matrix, 8000h + row
RJNK = 2    ; X for OUT and for the LED writes; its value does not matter
RPC  = 3    ; the program counter
RTAB = 4    ; a pointer into the tables
RNOW = 5    ; this scan: .0 the sum of the key numbers, .1 the keys down
RPRV = 6    ; the same for the scan before
RSET = 7    ; .0 settings (command bits 0 to 5), .1 LED command bits 0 to 5
            ; and caps lock in bit 7
RKEY = 8    ; .0 scans to the next repeat (FEh blocked, FFh off),
            ; .1 the code to send (FFh none)
RSND = 9    ; .0 bells that wait (bits 0 to 3), a gap first (bit 7),
            ; .1 scans of hardware tone left
RLCK = 10   ; .0 the code kept while locked (FFh none),
            ; .1 Shift (bit 0) and Ctl (bit 1) in this scan
RBIT = 11   ; .0 the bits of a row, .1 the row; for a note, its fine step
RCNT = 12   ; counters
RD   = 13   ; .0 a key number, .1 0 for a new key and 1 for a repeat;
            ; for a note, the counts of the high and the low part
RID  = 14   ; X: RID.1 is the page of the identity table, so M(RID) = RID.0
RF   = 15   ; .0 the byte sent or received, .1 the parity bit to send (bit 7)

CAPS = 84           ; the key number of CAPS: row 10, bit 4
SCAN_IDLE = 291     ; the wait at the end of a scan, in 8-cycle steps
SCAN_TX = 257       ; the same after a code, which takes 34 steps

; Waste 2, 4 or 8 machine cycles.
.macro P2
        SEX RID
.endm
.macro P4
        P2
        P2
.endm
.macro P8
        NOP
        NOP
        P2
.endm

; Go to the receiver if the line from the computer is low.
.macro POLL
        BN1 p\@
        LBR rx_wake
p\@:
.endm

; An output instruction for the sound.
.macro SOUND n
        SEX RJNK
        OUT \n
        SEX RID
.endm

; Wait about 6 * n cycles, n from 1 to 65535.
.macro DELAY n
        LDI hi(\n)
        PHI RCNT
        LDI lo(\n)
        PLO RCNT
d\@:    DEC RCNT
        GLO RCNT
        BNZ d\@
        GHI RCNT
        BNZ d\@
.endm

; Wait about 8 * n cycles, and watch the line.
.macro WAITP n
        .align 32, 0C4h
        LDI hi(\n)
        PHI RCNT
        LDI lo(\n)
        PLO RCNT
w\@:    POLL
        DEC RCNT
        GLO RCNT
        BNZ w\@
        GHI RCNT
        BNZ w\@
.endm

; While a bit goes out: count a low line in RZ. 6 cycles on both paths.
.macro TXS
        BN1 ts\@
        INC RZ
        BR tt\@
ts\@:   SEX RID
        SEX RID
tt\@:
.endm

; Q from DF: a 1 bit is a high line, Q = 0. 6 cycles, and Q changes 2 cycles
; in on both paths.
.macro TXQ
        BDF o\@
        SEQ
        BR d\@
o\@:    REQ
        SEX RID
d\@:
.endm

; One data bit from RF.0: 26 cycles, Q changes 8 cycles in.
.macro TXBIT
        GLO RF
        SHR
        PLO RF
        TXQ
        TXS
        P8
.endm

; Send RF.0 with the parity bit in bit 7 of RF.1. The line from the
; computer is checked just before the start bit: a command that begins later
; ends after the code, and rx_after_tx catches its start bit. TX ends as the
; stop bit begins, so that the check of RZ after it comes soon enough: the
; 00h is low for 10 bits, so the start bit of a command can come 11 bits
; (286 cycles) after the low line began. The check comes after 273.
.macro TX
        LDI 0
        PLO RZ
        BN1 tk\@
        LBR rx_keep
tk\@:   P4
        P2
        SEQ
        SEX RID
        TXS
        P8
        TXBIT
        TXBIT
        TXBIT
        TXBIT
        TXBIT
        TXBIT
        TXBIT
        TXBIT
        GHI RF
        SHL
        SEX RID
        TXQ
        TXS
        P8
        P8
        REQ
.endm

; One received bit into bit 7 of reg, after a shift: 26 cycles, with the
; line read 4 cycles in.
.macro RXBIT reg
        GLO \reg
        SHR
        B1 z\@
        ORI 80h
        BR d\@
z\@:    SEX RID
        SEX RID
d\@:    PLO \reg
        P8
        P4
        P2
.endm

; Set a modifier bit if its key is down.
.macro MODIFIER row, bit, flag
        LDI \row
        PLO RMAT
        LDN RMAT
        ANI \bit
        LBNZ m\@
        GHI RLCK
        ORI \flag
        PHI RLCK
m\@:
.endm

; One bit to the LED register, from bit 0 of RF.0.
.macro LEDBIT
        GLO RF
        STR RJNK
        SHR
        PLO RF
.endm

; ---------------------------------------------------------------- start

        .org 0
        DIS                     ; interrupts off, X = P = 0
        .db 00h
        LDI hi(main)
        PHI RPC
        LDI lo(main)
        PLO RPC
        SEP RPC

main:   REQ                     ; the line to the computer is idle
        LDI 80h
        PHI RMAT
        LDI hi(identity)
        PHI RID
        SEX RID
        SOUND 2                 ; the hardware tone for 0.12 s
        DELAY 4992
        SOUND 1
        DELAY 26624             ; FFh goes out 0.76 s after power-on
        LDI 0BDh                ; caps lock on, LINE lit, not locked
        PHI RSET
        LDI 29h                 ; the settings of command A9h
        PLO RSET
        LDI 0FFh
        PHI RKEY
        PLO RLCK
        LDI 0FEh                ; no repeat for a key held at the start
        PLO RKEY
        LDI 0
        PHI RSND
        PLO RSND
        LDI 80h                 ; a count that no scan gives, so that keys
        PHI RPRV                ; held at the start are not new
        LDI 0FFh
        PLO RF
        LDI 0
        PHI RF
        .align 256, 0C4h        ; NOP: the short branches of TX stay in one page
idle:   B1 idle                 ; wait for an idle line
        TX
        GLO RZ                  ; a command during the FFh
        LBNZ rx_after_tx

; ----------------------------------------------------------------- scan

scan:   LDI 0
        PLO RNOW
        PHI RNOW
        PHI RLCK
        PLO RMAT                ; row 0
        PLO RID                 ; key number 0
        LDI hi(identity)
        PHI RD
        LDI lo(masks)
        PLO RTAB
        LDI hi(masks)
        PHI RTAB
        LBR sc_row
        .align 64               ; the short branches stay in one page
sc_row: POLL
sc_rd:  LDN RMAT                ; read until two reads agree
        XRI 0FFh
        PLO RD
        LDN RMAT
        XRI 0FFh
        SEX RD
        XOR
        SEX RID
        BNZ sc_rd
        GLO RD                  ; the keys of the row that count
        SEX RTAB
        AND
        SEX RID
        INC RTAB
        PLO RBIT
        LDI 8
        PLO RCNT
sc_bit: GLO RBIT                ; count them, and add their numbers
        SHR
        PLO RBIT
        BNF sc_up
        GHI RNOW
        ADI 1
        PHI RNOW
        GLO RNOW
        ADD
        PLO RNOW
sc_up:  INC RID
        POLL                    ; a row with all its keys down is long
        DEC RCNT
        GLO RCNT
        BNZ sc_bit
        INC RMAT
        GLO RMAT
        XRI 13
        BNZ sc_row
        .assert hi($ - 1), hi(sc_row) ; the short branches of the scan
        POLL
        MODIFIER 3, 04h, 1      ; SHIFT
        MODIFIER 11, 80h, 1     ; SHIFT
        MODIFIER 12, 10h, 2     ; CTL
        POLL

; Is there exactly one new key?
        GHI RPRV
        PLO RID
        GHI RNOW
        SM                      ; keys now - keys before
        XRI 1
        LBNZ se_same
        GLO RPRV
        PLO RID
        GLO RNOW
        SM                      ; the number of the new key
        LBR se_check
se_same:                        ; one key before and now, but another?
        GHI RNOW
        XRI 1
        LBNZ se_none
        GHI RPRV
        XRI 1
        LBNZ se_none
        GLO RPRV
        PLO RID
        GLO RNOW
        XOR
        LBZ se_none
        GLO RNOW
se_check:                       ; check that key D is down
        PLO RD
        SMI 104
        LBDF se_none
        GLO RD
        SHR
        SHR
        SHR
        PLO RMAT
        LDN RMAT
        XRI 0FFh
        PHI RBIT
        GLO RD
        ANI 7
        ADI lo(bits)
        PLO RTAB
        LDI hi(bits)
        PHI RTAB
        LDN RTAB
        PLO RID
        GHI RBIT
        AND
        LBZ se_none

; A new key, number RD.0.
        GLO RNOW
        PLO RPRV
        GHI RNOW
        PHI RPRV
        GLO RD
        XRI CAPS
        LBNZ nk_code
        GHI RLCK                ; not with Ctl alone
        ANI 3
        XRI 2
        LBZ nk_rpt
        GHI RSET                ; CAPS changes caps lock
        XRI 80h
        PHI RSET
        LBR nk_rpt
nk_code:
        LDI 0
        PHI RD
        LBR lookup
nk_found:                       ; its code is RF.0
        GLO RF
        XRI 0FFh
        LBZ nk_rpt
        GHI RSET
        ANI 1
        LBNZ nk_send
        GLO RLCK                ; locked: keep only the first key
        XRI 0FFh
        LBNZ nk_rpt
        GLO RF
        PLO RLCK
        LBR nk_rpt
nk_send:
        GHI RKEY                ; a code that waits goes first
        XRI 0FFh
        LBNZ nk_rpt
        GLO RF
        PHI RKEY
        GLO RSET                ; the beep: the hardware tone for one scan
        ANI 08h
        LBZ nk_rpt
        GHI RSND                ; not during a bell or its gap
        LBNZ nk_rpt
        GLO RSND
        ANI 80h
        LBNZ nk_rpt
        LDI 2                   ; the tick below takes one at once
        PHI RSND
        SOUND 2
nk_rpt:                         ; the first delay, if the key is alone
        GHI RNOW
        XRI 1
        LBNZ rp_off
        GLO RSET
        ANI 02h
        LBZ nk_short
        LDI 58
        LBR nk_set
nk_short:
        LDI 29
nk_set: PLO RKEY
        LBR keys_done

; No new key: repeat a key that is alone.
se_none:
        GLO RNOW
        PLO RPRV
        GHI RNOW
        PHI RPRV
        GHI RNOW
        XRI 1
        LBNZ rp_many
        GLO RKEY
        XRI 0FEh
        LBZ keys_done
        GLO RKEY
        XRI 0FFh
        LBZ nk_rpt              ; alone again: the first delay
        GLO RKEY
        SMI 1
        PLO RKEY
        LBNZ keys_done
        GLO RNOW                ; the key that is down
        PLO RD
        LDI 1
        PHI RD
        GLO RD
        XRI CAPS
        LBNZ lookup
        LDI 0FFh
        PLO RF
rp_found:                       ; its code is RF.0
        GLO RSET
        ANI 10h
        LBZ rp_fast
        LDI 6
        LBR rp_lf
rp_fast:
        LDI 4
rp_lf:  PLO RKEY
        GLO RF
        XRI 0Ah
        LBNZ rp_send
        GLO RSET
        ANI 01h
        LBZ rp_send
        LDI 9
        PLO RKEY
rp_send:
        GLO RSET                ; repeat on?
        ANI 20h
        LBZ keys_done
        GHI RSET                ; not locked?
        ANI 1
        LBZ keys_done
        GLO RF                  ; a code that repeats?
        SMI 20h
        LBDF rp_high
        GLO RF
        XRI 08h
        LBZ rp_yes
        GLO RF
        XRI 0Ah
        LBZ rp_yes
        LBR keys_done
rp_high:
        GLO RF
        XRI 80h
        LBZ keys_done
        GLO RF
        XRI 0DFh
        LBZ keys_done
        GLO RF
        SMI 0FAh
        LBDF keys_done
rp_yes: GHI RKEY                ; a code that waits goes first
        XRI 0FFh
        LBNZ keys_done
        GLO RF
        PHI RKEY
        LBR keys_done
rp_many:                        ; keys held at the start stay blocked
        GLO RKEY
        XRI 0FEh
        LBNZ rp_off
        GHI RNOW
        LBNZ keys_done
rp_off: LDI 0FFh
        PLO RKEY

keys_done:
        POLL

; The hardware tone: bells, beeps and their gaps.
        GHI RSND
        LBZ st_gap
        SMI 1
        PHI RSND
        LBNZ st_done
        SOUND 1
        GLO RSND                ; more bells: a gap of one scan first
        ANI 0Fh
        LBZ st_done
        GLO RSND
        ORI 80h
        PLO RSND
        LBR st_done
st_gap: GLO RSND
        ANI 80h
        LBZ st_done
        GLO RSND
        ANI 0Fh
        SMI 1
        PLO RSND
        LDI 15
        PHI RSND
        SOUND 2
st_done:

; The LEDs.
        GHI RSET
        ANI 3Fh
        ADI lo(ledtab)
        PLO RTAB
        LDI hi(ledtab)
        PHI RTAB
        LDN RTAB
        PLO RF
        GHI RSET
        ANI 80h
        LBNZ led_caps
        GLO RF
        ORI 02h
        PLO RF
led_caps:
        LEDBIT
        LEDBIT
        LEDBIT
        LEDBIT
        LEDBIT
        LEDBIT
        LEDBIT
        LEDBIT
        POLL

; A code to send.
        GHI RKEY
        XRI 0FFh
        LBZ no_tx
        GHI RSET                ; locked since the code was found: keep it
        ANI 1
        LBNZ tx_code
        GLO RLCK
        XRI 0FFh
        LBNZ tx_drop
        GHI RKEY
        PLO RLCK
tx_drop:
        LDI 0FFh
        PHI RKEY
        LBR no_tx
tx_code:
        GHI RKEY
        PLO RF
        PLO RTAB
        LDI hi(parity)
        PHI RTAB
        LDN RTAB
        PHI RF
        LDI 0FFh
        PHI RKEY
        GLO RSET                ; the click: the hardware tone meanwhile
        ANI 04h
        LBZ tx_go
        GHI RSND
        LBNZ tx_go
        SOUND 2
tx_go:  LBR tx_page
        .align 256
tx_page:
        TX
        GLO RZ                  ; did the computer start a command?
        LBNZ rx_after_tx
        GHI RSND
        LBNZ tx_quiet
        SOUND 1
tx_quiet:
        WAITP SCAN_TX
        LBR scan
no_tx:  WAITP SCAN_IDLE
        LBR scan

; Find the code of key RD.0 with the modifiers and caps lock, into RF.0.
; Continue at nk_found if RD.1 is 0, else at rp_found.
lookup: GHI RLCK
        ANI 1
        LBNZ lk_shift
        GHI RLCK
        ANI 2
        LBNZ lk_ctl
        GHI RSET
        ANI 80h
        LBNZ lk_caps
        LDI hi(t_plain)
        PHI RTAB
        GLO RD
        LBR lk_go
lk_caps:
        LDI hi(t_caps)
        PHI RTAB
        GLO RD
        ORI 80h
        LBR lk_go
lk_ctl: LDI hi(t_ctl)
        PHI RTAB
        GLO RD
        LBR lk_go
lk_shift:
        LDI hi(t_shift)
        PHI RTAB
        GLO RD
        ORI 80h
lk_go:  PLO RTAB
        LDN RTAB
        PLO RF
        GHI RD
        LBNZ rp_found
        LBR nk_found

; ------------------------------------------------------------- receiver

        .align 256
rx_keep:                        ; a command came before the code: send it
        GLO RF                  ; later
        PHI RKEY
        GHI RSND                ; and end the click
        LBNZ rx_wake
        SOUND 1
        LBR rx_wake
rx_after_tx:                    ; the line was low while a code went out
        BN1 rx_start_wait       ; high again: the 00h is over
rx_wake:                        ; the line is low: wait for the end
        LDI 0
        PLO RCNT
        PHI RCNT
rx_w1:  BN1 rx_start_wait
        DEC RCNT
        GLO RCNT
        BNZ rx_w1
        GHI RCNT
        BNZ rx_w1
        LBR cmd_end
rx_start_wait:                  ; the start bit must come within 6 ms
        LDI 125
        PLO RCNT
rx_w0:  B1 rx_got
        DEC RCNT
        B1 rx_got
        GLO RCNT
        B1 rx_got
        BNZ rx_w0
        LBR cmd_end
rx_got: NOP                     ; to the middle of the first data bit
        P8
        P8
        P8
        P4
        RXBIT RF
        RXBIT RF
        RXBIT RF
        RXBIT RF
        RXBIT RF
        RXBIT RF
        RXBIT RF
        RXBIT RF
        RXBIT RD                ; the parity bit
        GLO RF
        SEX RID
        BN1 rx_stop             ; the stop bit must be high
        LBR cmd_end
rx_stop:
        LDI hi(parity)
        PHI RTAB
        GLO RF
        PLO RTAB
        LDN RTAB
        PLO RID
        GLO RD
        ANI 80h
        XOR
        LBNZ cmd_end
        GLO RF
        SHL
        LBDF c_high
        SHL
        LBDF c_sound

; 00h to 3Fh: the LEDs and the lock.
        GLO RF
        PLO RID
        GHI RSET
        ANI 80h
        OR
        PHI RSET
        GLO RF
        ANI 1
        LBZ cmd_end
        GLO RLCK                ; unlocked: send the kept code
        XRI 0FFh
        LBZ cmd_end
        GLO RLCK
        PHI RKEY
        LDI 0FFh
        PLO RLCK
        LBR cmd_end

; 80h to BFh: the settings. C0h to FFh do nothing.
c_high: GLO RF
        ANI 40h
        LBNZ cmd_end
        GLO RF
        ANI 3Fh
        PLO RSET
        LBR cmd_end

; 40h to 7Fh: the sound.
c_sound:
        GLO RF
        XRI 40h
        LBZ c_bell
        GLO RF
        XRI 7Fh
        LBZ c_beep
        GLO RF
        XRI 41h
        LBZ cmd_end
        GLO RF
        XRI 60h
        LBZ cmd_end
        GLO RF
        XRI 61h
        LBZ cmd_end
        GLO RF
        SMI 62h
        LBDF c_wide
        GLO RF
        SMI 42h                 ; 0 to 29
        PLO RID
        ADD
        ADD
        ADI lo(t_narrow)
        LBR c_note
c_wide: PLO RID                 ; 0 to 28
        ADD
        ADD
        ADI lo(t_wide)
c_note: PLO RTAB
        LDI 0                   ; a note ends bells and beeps
        PHI RSND
        PLO RSND
        LDI hi(t_narrow)
        PHI RTAB
        LDA RTAB
        PHI RD
        LDA RTAB
        PLO RD
        LDN RTAB
        PHI RBIT
        LBR note
c_bell: GHI RSND
        LBNZ c_queue
        GLO RSND
        ANI 80h
        LBNZ c_queue
        LDI 16                  ; keys_done takes one at once
        PHI RSND
        SOUND 2
        LBR cmd_end
c_queue:                        ; up to 15 bells wait
        GLO RSND
        ANI 0Fh
        XRI 0Fh
        LBZ cmd_end
        INC RSND
        LBR cmd_end
c_beep: GHI RSND
        LBNZ cmd_end
        GLO RSND
        ANI 80h
        LBNZ cmd_end
        LDI 4                   ; keys_done takes one at once
        PHI RSND
        SOUND 2

; The end of a command: the click ends, and a new scan begins.
cmd_end:
        GHI RSND
        LBNZ scan
        SOUND 1
        LBR scan

; ---------------------------------------------------------------- notes

; Play a note until the line goes low: RD.1 and RD.0 are the counts of the
; high and the low part, and RBIT.1 the address of the fine step. One period
; is 18 + 8 * (high + low) + fine cycles.
        .align 128
note:   SEX RJNK
n_top:  OUT 6
        GHI RD
        PLO RCNT
n_hi:   B1 n_stop
        DEC RCNT
        GLO RCNT
        BNZ n_hi
        OUT 1
        GLO RD
        PLO RCNT
n_lo:   B1 n_stop
        DEC RCNT
        GLO RCNT
        BNZ n_lo
        GHI RBIT
        PLO RPC
e0:     BR n_top
e2:     SEX RJNK
        BR n_top
e3:     NOP
        BR n_top
e4:     SEX RJNK
        SEX RJNK
        BR n_top
e5:     NOP
        SEX RJNK
        BR n_top
e6:     SEX RJNK
        SEX RJNK
        SEX RJNK
        BR n_top
e7:     NOP
        SEX RJNK
        SEX RJNK
        BR n_top
e9:     NOP
        SEX RJNK
        SEX RJNK
        SEX RJNK
        BR n_top
n_stop: OUT 1
        SEX RID
        LBR rx_wake

; The keys of each row that count: not Shift, not Ctl, not the places
; without a key.
masks:  .db 0FFh, 0FFh, 0FEh, 0F9h, 0FFh, 0FDh, 0FDh, 0FFh
        .db 0FFh, 0FEh, 0FFh, 3Fh, 4Fh

; --------------------------------------------------------------- tables

; M(RID) = RID.0.
        .org 0B00h
identity:
        .db 000h, 001h, 002h, 003h, 004h, 005h, 006h, 007h
        .db 008h, 009h, 00Ah, 00Bh, 00Ch, 00Dh, 00Eh, 00Fh
        .db 010h, 011h, 012h, 013h, 014h, 015h, 016h, 017h
        .db 018h, 019h, 01Ah, 01Bh, 01Ch, 01Dh, 01Eh, 01Fh
        .db 020h, 021h, 022h, 023h, 024h, 025h, 026h, 027h
        .db 028h, 029h, 02Ah, 02Bh, 02Ch, 02Dh, 02Eh, 02Fh
        .db 030h, 031h, 032h, 033h, 034h, 035h, 036h, 037h
        .db 038h, 039h, 03Ah, 03Bh, 03Ch, 03Dh, 03Eh, 03Fh
        .db 040h, 041h, 042h, 043h, 044h, 045h, 046h, 047h
        .db 048h, 049h, 04Ah, 04Bh, 04Ch, 04Dh, 04Eh, 04Fh
        .db 050h, 051h, 052h, 053h, 054h, 055h, 056h, 057h
        .db 058h, 059h, 05Ah, 05Bh, 05Ch, 05Dh, 05Eh, 05Fh
        .db 060h, 061h, 062h, 063h, 064h, 065h, 066h, 067h
        .db 068h, 069h, 06Ah, 06Bh, 06Ch, 06Dh, 06Eh, 06Fh
        .db 070h, 071h, 072h, 073h, 074h, 075h, 076h, 077h
        .db 078h, 079h, 07Ah, 07Bh, 07Ch, 07Dh, 07Eh, 07Fh
        .db 080h, 081h, 082h, 083h, 084h, 085h, 086h, 087h
        .db 088h, 089h, 08Ah, 08Bh, 08Ch, 08Dh, 08Eh, 08Fh
        .db 090h, 091h, 092h, 093h, 094h, 095h, 096h, 097h
        .db 098h, 099h, 09Ah, 09Bh, 09Ch, 09Dh, 09Eh, 09Fh
        .db 0A0h, 0A1h, 0A2h, 0A3h, 0A4h, 0A5h, 0A6h, 0A7h
        .db 0A8h, 0A9h, 0AAh, 0ABh, 0ACh, 0ADh, 0AEh, 0AFh
        .db 0B0h, 0B1h, 0B2h, 0B3h, 0B4h, 0B5h, 0B6h, 0B7h
        .db 0B8h, 0B9h, 0BAh, 0BBh, 0BCh, 0BDh, 0BEh, 0BFh
        .db 0C0h, 0C1h, 0C2h, 0C3h, 0C4h, 0C5h, 0C6h, 0C7h
        .db 0C8h, 0C9h, 0CAh, 0CBh, 0CCh, 0CDh, 0CEh, 0CFh
        .db 0D0h, 0D1h, 0D2h, 0D3h, 0D4h, 0D5h, 0D6h, 0D7h
        .db 0D8h, 0D9h, 0DAh, 0DBh, 0DCh, 0DDh, 0DEh, 0DFh
        .db 0E0h, 0E1h, 0E2h, 0E3h, 0E4h, 0E5h, 0E6h, 0E7h
        .db 0E8h, 0E9h, 0EAh, 0EBh, 0ECh, 0EDh, 0EEh, 0EFh
        .db 0F0h, 0F1h, 0F2h, 0F3h, 0F4h, 0F5h, 0F6h, 0F7h
        .db 0F8h, 0F9h, 0FAh, 0FBh, 0FCh, 0FDh, 0FEh, 0FFh

; 80h for a byte with an odd number of ones: the parity bit.
        .org 0C00h
parity:
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 000h, 080h, 080h, 000h, 080h, 000h, 000h, 080h
        .db 080h, 000h, 000h, 080h, 000h, 080h, 080h, 000h

; The key codes by key number, 8 * row + bit. FFh sends nothing.
        .org 0D00h
t_plain:
        .db 0C1h, 0CCh, 02Bh, 02Dh, 0CEh, 0CBh, 02Fh, 0DEh   ; row 0
        .db 0C2h, 07Fh, 0FAh, 02Eh, 06Ch, 070h, 030h, 0DDh   ; row 1
        .db 0FFh, 0C0h, 0BDh, 02Ch, 06Bh, 06Fh, 039h, 0DCh   ; row 2
        .db 00Ah, 0FFh, 0FFh, 06Dh, 06Ah, 069h, 038h, 0DBh   ; row 3
        .db 0C4h, 008h, 0FFh, 06Eh, 068h, 075h, 037h, 0DAh   ; row 4
        .db 0C3h, 0FFh, 00Dh, 020h, 062h, 067h, 079h, 0D9h   ; row 5
        .db 0FFh, 0FFh, 0F1h, 076h, 066h, 074h, 036h, 0D8h   ; row 6
        .db 0D0h, 0F7h, 0F4h, 063h, 064h, 072h, 035h, 0D7h   ; row 7
        .db 0D1h, 0F8h, 0F5h, 0D6h, 034h, 065h, 073h, 078h   ; row 8
        .db 0FFh, 0CDh, 0F0h, 0D5h, 033h, 077h, 061h, 07Ah   ; row 9
        .db 0EEh, 0F3h, 0F2h, 03Ch, 0FFh, 071h, 032h, 0D4h   ; row 10
        .db 0D2h, 0F9h, 0F6h, 080h, 031h, 009h, 0FFh, 0FFh   ; row 11
        .db 0D3h, 0EDh, 0ECh, 0FFh, 0FFh, 0FFh, 01Bh, 0FFh   ; row 12
        .org 0D80h
t_caps:
        .db 0C1h, 05Ch, 02Bh, 02Dh, 05Eh, 05Bh, 02Fh, 0DEh   ; row 0
        .db 0C2h, 07Fh, 0FAh, 02Eh, 04Ch, 050h, 030h, 0DDh   ; row 1
        .db 0FFh, 040h, 05Dh, 02Ch, 04Bh, 04Fh, 039h, 0DCh   ; row 2
        .db 00Ah, 0FFh, 0FFh, 04Dh, 04Ah, 049h, 038h, 0DBh   ; row 3
        .db 0C4h, 008h, 0FFh, 04Eh, 048h, 055h, 037h, 0DAh   ; row 4
        .db 0C3h, 0FFh, 00Dh, 020h, 042h, 047h, 059h, 0D9h   ; row 5
        .db 0FFh, 0FFh, 0F1h, 056h, 046h, 054h, 036h, 0D8h   ; row 6
        .db 0D0h, 0F7h, 0F4h, 043h, 044h, 052h, 035h, 0D7h   ; row 7
        .db 0D1h, 0F8h, 0F5h, 0D6h, 034h, 045h, 053h, 058h   ; row 8
        .db 0FFh, 0CDh, 0F0h, 0D5h, 033h, 057h, 041h, 05Ah   ; row 9
        .db 0EEh, 0F3h, 0F2h, 03Ch, 0FFh, 051h, 032h, 0D4h   ; row 10
        .db 0D2h, 0F9h, 0F6h, 080h, 031h, 009h, 0FFh, 0FFh   ; row 11
        .db 0D3h, 0EDh, 0ECh, 0FFh, 0FFh, 0FFh, 01Bh, 0FFh   ; row 12
        .org 0E00h
t_ctl:
        .db 0FFh, 01Ch, 0FFh, 01Fh, 01Eh, 01Bh, 0FFh, 0FFh   ; row 0
        .db 0FFh, 0FFh, 0FBh, 0FFh, 00Ch, 010h, 0FFh, 0FFh   ; row 1
        .db 0FFh, 000h, 01Dh, 0FFh, 00Bh, 00Fh, 0FFh, 0FFh   ; row 2
        .db 0FFh, 0FFh, 0FFh, 00Dh, 00Ah, 009h, 0FFh, 0FFh   ; row 3
        .db 0FFh, 0FFh, 0FFh, 00Eh, 008h, 015h, 0FFh, 0FFh   ; row 4
        .db 0FFh, 0FFh, 00Dh, 000h, 002h, 007h, 019h, 0FFh   ; row 5
        .db 0DFh, 0FFh, 0FFh, 016h, 006h, 014h, 0FFh, 0FFh   ; row 6
        .db 0FFh, 0FFh, 0FFh, 003h, 004h, 012h, 0FFh, 0FFh   ; row 7
        .db 0FFh, 0FFh, 0FFh, 0FFh, 0FFh, 005h, 013h, 018h   ; row 8
        .db 0FFh, 0FFh, 0FFh, 0FFh, 0FFh, 017h, 001h, 01Ah   ; row 9
        .db 0FFh, 0FFh, 0FFh, 0FFh, 0FFh, 011h, 0FFh, 0FFh   ; row 10
        .db 0FFh, 0FFh, 0FFh, 080h, 0FFh, 0FFh, 0FFh, 0FFh   ; row 11
        .db 0FFh, 0FFh, 0FFh, 0FFh, 0FFh, 0FFh, 0FFh, 0FFh   ; row 12
        .org 0E80h
t_shift:
        .db 0C1h, 0BCh, 02Ah, 05Fh, 0BEh, 0BBh, 03Fh, 0DEh   ; row 0
        .db 0C2h, 07Fh, 0FAh, 03Ah, 04Ch, 050h, 03Dh, 0DDh   ; row 1
        .db 0FFh, 0B0h, 0ADh, 03Bh, 04Bh, 04Fh, 029h, 0DCh   ; row 2
        .db 00Ah, 0FFh, 0FFh, 04Dh, 04Ah, 049h, 028h, 0DBh   ; row 3
        .db 0C4h, 008h, 0FFh, 04Eh, 048h, 055h, 027h, 0DAh   ; row 4
        .db 0C3h, 0FFh, 00Dh, 020h, 042h, 047h, 059h, 0D9h   ; row 5
        .db 0FFh, 0FFh, 0F1h, 056h, 046h, 054h, 026h, 0D8h   ; row 6
        .db 0D0h, 0F7h, 0F4h, 043h, 044h, 052h, 025h, 0D7h   ; row 7
        .db 0D1h, 0F8h, 0F5h, 0D6h, 024h, 045h, 053h, 058h   ; row 8
        .db 0FFh, 0CDh, 0F0h, 0D5h, 023h, 057h, 041h, 05Ah   ; row 9
        .db 0EEh, 0F3h, 0F2h, 03Eh, 0FFh, 051h, 022h, 0D4h   ; row 10
        .db 0D2h, 0F9h, 0F6h, 080h, 021h, 009h, 0FFh, 0FFh   ; row 11
        .db 0D3h, 0EDh, 0ECh, 0FFh, 0FFh, 0FFh, 01Bh, 0FFh   ; row 12

; The LED register for LED command bits 0 to 5, with caps lock lit. A 0
; lights an LED: bit 0 locked, 1 caps lock, 2 LOCAL, 3 LINE, 4 to 7 L1 to L4.
        .org 0F00h
ledtab:
        .db 004h, 005h, 008h, 009h, 014h, 015h, 018h, 019h
        .db 024h, 025h, 028h, 029h, 034h, 035h, 038h, 039h
        .db 044h, 045h, 048h, 049h, 054h, 055h, 058h, 059h
        .db 064h, 065h, 068h, 069h, 074h, 075h, 078h, 079h
        .db 084h, 085h, 088h, 089h, 094h, 095h, 098h, 099h
        .db 0A4h, 0A5h, 0A8h, 0A9h, 0B4h, 0B5h, 0B8h, 0B9h
        .db 0C4h, 0C5h, 0C8h, 0C9h, 0D4h, 0D5h, 0D8h, 0D9h
        .db 0E4h, 0E5h, 0E8h, 0E9h, 0F4h, 0F5h, 0F8h, 0F9h

bits:   .db 1, 2, 4, 8, 10h, 20h, 40h, 80h


; The notes: the counts of the high and the low part, and the fine step.
; The period is 249600 / Hz cycles. Commands 42h to 5Fh have a pulse of a
; quarter of the period, 62h to 7Eh of a half.
t_narrow:
        .db 46, 141, lo(e3)   ; 164.5 Hz, 1517 cycles
        .db 44, 132, lo(e6)   ; 174.3 Hz, 1432 cycles
        .db 41, 125, lo(e5)   ; 184.8 Hz, 1351 cycles
        .db 39, 118, lo(e2)   ; 195.6 Hz, 1276 cycles
        .db 37, 111, lo(e2)   ; 207.3 Hz, 1204 cycles
        .db 34, 105, lo(e6)   ; 219.7 Hz, 1136 cycles
        .db 32, 99, lo(e7)   ; 232.6 Hz, 1073 cycles
        .db 31, 93, lo(e2)   ; 246.6 Hz, 1012 cycles
        .db 29, 88, lo(e2)   ; 261.1 Hz, 956 cycles
        .db 27, 83, lo(e4)   ; 276.7 Hz, 902 cycles
        .db 25, 78, lo(e9)   ; 293.3 Hz, 851 cycles
        .db 24, 74, lo(e2)   ; 310.4 Hz, 804 cycles
        .db 23, 69, lo(e4)   ; 329.3 Hz, 758 cycles
        .db 21, 66, lo(e2)   ; 348.6 Hz, 716 cycles
        .db 20, 62, lo(e2)   ; 369.2 Hz, 676 cycles
        .db 19, 58, lo(e4)   ; 391.2 Hz, 638 cycles
        .db 18, 55, lo(e0)   ; 414.6 Hz, 602 cycles
        .db 17, 51, lo(e6)   ; 439.4 Hz, 568 cycles
        .db 16, 48, lo(e6)   ; 465.7 Hz, 536 cycles
        .db 15, 46, lo(e0)   ; 493.3 Hz, 506 cycles
        .db 14, 43, lo(e4)   ; 522.2 Hz, 478 cycles
        .db 13, 40, lo(e9)   ; 553.4 Hz, 451 cycles
        .db 12, 39, lo(e0)   ; 585.9 Hz, 426 cycles
        .db 12, 36, lo(e0)   ; 620.9 Hz, 402 cycles
        .db 11, 33, lo(e9)   ; 658.6 Hz, 379 cycles
        .db 10, 32, lo(e4)   ; 697.2 Hz, 358 cycles
        .db 10, 30, lo(e0)   ; 738.5 Hz, 338 cycles
        .db 9, 28, lo(e5)   ; 782.4 Hz, 319 cycles
        .db 8, 27, lo(e3)   ; 829.2 Hz, 301 cycles
        .db 14, 44, lo(e6)   ; 512.0 Hz, 488 cycles
t_wide:
        .db 93, 94, lo(e3)   ; 164.5 Hz, 1517 cycles
        .db 88, 88, lo(e6)   ; 174.3 Hz, 1432 cycles
        .db 83, 83, lo(e5)   ; 184.8 Hz, 1351 cycles
        .db 78, 79, lo(e2)   ; 195.6 Hz, 1276 cycles
        .db 74, 74, lo(e2)   ; 207.3 Hz, 1204 cycles
        .db 69, 70, lo(e6)   ; 219.7 Hz, 1136 cycles
        .db 65, 66, lo(e7)   ; 232.6 Hz, 1073 cycles
        .db 62, 62, lo(e2)   ; 246.6 Hz, 1012 cycles
        .db 58, 59, lo(e2)   ; 261.1 Hz, 956 cycles
        .db 55, 55, lo(e4)   ; 276.7 Hz, 902 cycles
        .db 51, 52, lo(e9)   ; 293.3 Hz, 851 cycles
        .db 49, 49, lo(e2)   ; 310.4 Hz, 804 cycles
        .db 46, 46, lo(e4)   ; 329.3 Hz, 758 cycles
        .db 43, 44, lo(e2)   ; 348.6 Hz, 716 cycles
        .db 41, 41, lo(e2)   ; 369.2 Hz, 676 cycles
        .db 38, 39, lo(e4)   ; 391.2 Hz, 638 cycles
        .db 36, 37, lo(e0)   ; 414.6 Hz, 602 cycles
        .db 34, 34, lo(e6)   ; 439.4 Hz, 568 cycles
        .db 32, 32, lo(e6)   ; 465.7 Hz, 536 cycles
        .db 30, 31, lo(e0)   ; 493.3 Hz, 506 cycles
        .db 28, 29, lo(e4)   ; 522.2 Hz, 478 cycles
        .db 26, 27, lo(e9)   ; 553.4 Hz, 451 cycles
        .db 25, 26, lo(e0)   ; 585.9 Hz, 426 cycles
        .db 24, 24, lo(e0)   ; 620.9 Hz, 402 cycles
        .db 22, 22, lo(e9)   ; 658.6 Hz, 379 cycles
        .db 21, 21, lo(e4)   ; 697.2 Hz, 358 cycles
        .db 20, 20, lo(e0)   ; 738.5 Hz, 338 cycles
        .db 18, 19, lo(e5)   ; 782.4 Hz, 319 cycles
        .db 17, 18, lo(e3)   ; 829.2 Hz, 301 cycles
        .assert hi($ - 1), hi(t_narrow) ; c_note reads both tables in one page
