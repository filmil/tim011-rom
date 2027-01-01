// SPDX-License-Identifier: Apache-2.0
//
// The boot ROM of the TIM-011, from docs/boot-rom-spec.md, steps 7 to 14:
// it reads the first 1024 bytes of the diskette in drive 0 to 8000h and
// jumps there. crt0.s has done steps 1 to 6.

#include <stdint.h>

// Every port has a 0 high byte: ports 8000h to FFFFh are the video memory.
__sfr __banked __at 0x0080 fdc_status;
__sfr __banked __at 0x0081 fdc_data;
__sfr __banked __at 0x000a cntr;
__sfr __banked __at 0x000b trdr;
__sfr __banked __at 0x0028 mar1l;
__sfr __banked __at 0x0029 mar1h;
__sfr __banked __at 0x002a mar1b;
__sfr __banked __at 0x002b iar1l;
__sfr __banked __at 0x002c iar1h;
__sfr __banked __at 0x002e bcr1l;
__sfr __banked __at 0x002f bcr1h;
__sfr __banked __at 0x0030 dstat;
__sfr __banked __at 0x0032 dcntl;

#define DISK_ERROR 0x37  // the LEDs L2 and LOCAL
#define ST0_ABNORMAL 0x40
#define ST3_READY 0x20
#define STATUS_RQM 0x80
#define STATUS_DIO 0x40
#define STATUS_BUSY 0x10

void keyboard_error(uint8_t leds);
void delay_ms(uint16_t ms);

// The result of the last command that interrupts.
static volatile uint8_t result[7];
static volatile uint8_t done;

// Sends a command byte.
static void put(uint8_t b) {
  while ((fdc_status & (STATUS_RQM | STATUS_DIO)) != STATUS_RQM) {
  }
  fdc_data = b;
}

// Takes a result byte.
static uint8_t get(void) {
  while ((fdc_status & (STATUS_RQM | STATUS_DIO)) != (STATUS_RQM | STATUS_DIO)) {
  }
  return fdc_data;
}

// INT2: a command has ended. Read, Read ID and Write have a result;
// Recalibrate and Seek need Sense Interrupt Status.
void fdc_interrupt(void) {
  uint8_t i;
  if (fdc_status & STATUS_BUSY) {
    for (i = 0; i < 7; i++) {
      result[i] = get();
    }
  } else {
    put(0x08);
    result[0] = get();
    result[1] = get();
  }
  done = 1;
}

// Sends the n bytes of a command that ends with an interrupt, and waits
// for it. Interrupts are turned on after the last byte, so that the handler
// never runs in the middle of a command. They stay on, as the specification
// says.
static void command(const uint8_t *bytes, uint8_t n) {
  __asm__("di");
  done = 0;
  while (n--) {
    put(*bytes++);
  }
  __asm__("ei");
  while (!done) {
  }
}

static void wait_ready(void) {
  uint8_t st3;
  do {
    put(0x04);  // Sense Drive Status, drive 0
    put(0x00);
    st3 = get();
  } while (!(st3 & ST3_READY));
}

static const uint8_t specify[] = {0x03, 0xaf, 0x2e};
static const uint8_t recalibrate[] = {0x07, 0x00};
static const uint8_t seek[] = {0x0f, 0x00, 0x00};
static const uint8_t read_id[] = {0x4a, 0x00};

// Jumps to the boot sector with A = the sector size code, and with the
// stack pointer as the CPU has it after a reset.
static void start_sector(uint8_t a) __naked {
  (void)a;
  __asm__("ld sp, #0x0000\n jp 0x8000");
}

void main(void) {
  uint8_t i, n, first, last, a;
  uint8_t read[9];

  // 7. Wait for the disk controller.
  for (i = 0;; i++) {
    if (i == 8) {
      keyboard_error(DISK_ERROR);
    }
    (void)fdc_data;
    delay_ms(1);
    if (fdc_status == STATUS_RQM) {
      break;
    }
  }

  // 8. Step rate, head times, DMA. Specify has no result.
  for (i = 0; i < sizeof specify; i++) {
    put(specify[i]);
  }

  // 9. Wait for a diskette, and 10. start the motor.
  wait_ready();
  trdr = 0xff;
  cntr = 0x10;
  delay_ms(1800);
  wait_ready();

  // 11. Track 0, again as long as the controller says it went wrong.
  do {
    command(recalibrate, sizeof recalibrate);
    if (result[0] & ST0_ABNORMAL) {
      continue;
    }
    command(seek, sizeof seek);
  } while (result[0] & ST0_ABNORMAL);

  // 12. The sector size.
  command(read_id, sizeof read_id);
  n = result[6];
  if (n == 1) {
    first = 1;
    last = 16;
    a = 1;
  } else if (n == 2) {
    // The last sector is smaller than the first for this type and the
    // next, as in the specification. DMA ends the transfer after 400h bytes.
    first = 17;
    last = 10;
    a = 2;
  } else {
    first = 17;
    last = 5;
    a = 3;
  }

  // 13. 1024 bytes to physical 48000h, logical 8000h, by DMA channel 1.
  mar1l = 0x00;
  mar1h = 0x80;
  mar1b = 0x04;
  iar1l = 0xa0;
  iar1h = 0x00;
  bcr1l = 0x00;
  bcr1h = 0x04;
  dcntl = 0x6e;  // from the disk to memory
  dstat = 0x80;
  read[0] = 0xc6;
  read[1] = 0x00;
  read[2] = 0x00;
  read[3] = 0x00;
  read[4] = first;
  read[5] = n;
  read[6] = last;
  read[7] = 0x0e;
  read[8] = 0xff;
  command(read, sizeof read);
  if (result[0] & ST0_ABNORMAL) {
    keyboard_error(DISK_ERROR);
  }

  // 14.
  start_sector(a);
}
