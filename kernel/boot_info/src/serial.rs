use core::fmt::{self, Write};

const COM1: u16 = 0x3F8;

pub fn init() {
    unsafe {
        outb(COM1 + 1, 0x00);
        outb(COM1 + 3, 0x80);
        outb(COM1 + 0, 0x01);
        outb(COM1 + 1, 0x00);
        outb(COM1 + 3, 0x03);
        outb(COM1 + 2, 0xC7);
        outb(COM1 + 1, 0x00);
        outb(COM1 + 4, 0x03);
    }
}

unsafe fn outb(port: u16, value: u8) {
    core::arch::asm!("out dx, al",
        in("dx") port,
        in("al") value,
        options(nomem, nostack, preserves_flags));
}

unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!("in al, dx",
        out("al") value,
        in("dx") port,
        options(nomem, nostack, preserves_flags));
    value
}

struct Writer;

impl Write for Writer {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                unsafe { outb(COM1, b'\r'); }
            }
            unsafe {
                while inb(COM1 + 5) & 0x20 == 0 {}
                outb(COM1, b);
            }
        }
        Ok(())
    }
}

pub fn write_str(s: &str) {
    let _ = Writer.write_str(s);
}

pub fn write_raw(b: u8) {
    unsafe {
        while inb(COM1 + 5) & 0x20 == 0 {}
        outb(COM1, b);
    }
}

pub fn println(args: fmt::Arguments<'_>) {
    let _ = Writer.write_fmt(args);
    let _ = Writer.write_str("\n");
}
