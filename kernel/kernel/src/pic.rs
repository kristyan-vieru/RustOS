const PIC1_CMD: u16 = 0x20;
const PIC1_DATA: u16 = 0x21;
const PIC2_CMD: u16 = 0xA0;
const PIC2_DATA: u16 = 0xA1;

unsafe fn outb(port: u16, value: u8) {
    core::arch::asm!("out dx, al",
        in("dx") port,
        in("al") value,
        options(nomem, nostack, preserves_flags));
}

unsafe fn io_wait() {
    outb(0x80, 0);
}

/// Remap the legacy 8259 PICs so IRQ 0..15 map to IDT vectors 32..47 and
/// unmask only IRQ 0 (PIT timer) and IRQ 1 (PS/2 keyboard).
pub unsafe fn init() {
    outb(PIC1_CMD, 0x11); io_wait();   // ICW1: init, ICW4 needed
    outb(PIC2_CMD, 0x11); io_wait();
    outb(PIC1_DATA, 0x20); io_wait();  // ICW2: IRQ0-7 -> vectors 32-39
    outb(PIC2_DATA, 0x28); io_wait();  // ICW2: IRQ8-15 -> vectors 40-47
    outb(PIC1_DATA, 0x04); io_wait();  // ICW3: slave PIC on IRQ2
    outb(PIC2_DATA, 0x02); io_wait();  // ICW3: slave cascade identity
    outb(PIC1_DATA, 0x01); io_wait();  // ICW4: 8086 mode
    outb(PIC2_DATA, 0x01); io_wait();
    outb(PIC1_DATA, 0xFC); io_wait();  // OCW1: unmask IRQ0 and IRQ1, mask rest
    outb(PIC2_DATA, 0xFF); io_wait();  // mask all slave IRQs
}

pub unsafe fn end_of_interrupt(irq: u8) {
    if irq >= 8 {
        outb(PIC2_CMD, 0x20);          // slave EOI first
    }
    outb(PIC1_CMD, 0x20);              // master EOI
}
