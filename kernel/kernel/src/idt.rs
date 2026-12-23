use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use boot_info::serial;
use crate::pic;
use crate::task;
use crate::mouse;

static TICKS: AtomicU64 = AtomicU64::new(0);

const RING_SIZE: usize = 256;
static mut KEY_RING: [u8; RING_SIZE] = [0; RING_SIZE];
static RING_HEAD: AtomicUsize = AtomicUsize::new(0);
static RING_TAIL: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
#[derive(Copy, Clone)]
struct IdtEntry {
    offset_lo: u16,
    selector: u16,
    ist: u8,
    flags: u8,
    offset_mid: u16,
    offset_hi: u32,
    _reserved: u32,
}

#[repr(C, packed)]
struct IdtPtr {
    limit: u16,
    base: u64,
}

static mut IDT: [IdtEntry; 256] = [IdtEntry { offset_lo: 0, selector: 0, ist: 0, flags: 0, offset_mid: 0, offset_hi: 0, _reserved: 0 }; 256];

extern "C" fn common_handler(vec: u64) {
    serial::write_str("[EXC] vector ");
    serial::write_u64(vec);
    serial::write_str("\r\n");
    loop { unsafe { core::arch::asm!("hlt", options(nomem, nostack)); } }
}

unsafe fn set_gate(index: usize, addr: u64, ist: u8) {
    IDT[index].offset_lo = addr as u16;
    IDT[index].selector = 0x08;
    IDT[index].ist = ist;
    IDT[index].flags = 0x8E;
    IDT[index].offset_mid = (addr >> 16) as u16;
    IDT[index].offset_hi = (addr >> 32) as u32;
}

/// PIT timer IRQ (vector 32 / IRQ 0): increment the static tick counter and
/// send EOI, then drive the preemptive scheduler tick, then return via IRETQ.
fn timer_irq() {
    TICKS.fetch_add(1, Ordering::Relaxed);
    unsafe { pic::end_of_interrupt(0); }
    task::preempt_tick();
}

/// PS/2 keyboard IRQ (vector 33 / IRQ 1): read scancode from port 0x60,
/// translate basic US QWERTY press scancodes (Set 1, break codes >= 0x80
/// ignored) to ASCII, echo the character to COM1, and send EOI.
fn keyboard_irq() {
    let sc = unsafe { inb(0x60) };
    if sc < 0x80 {
        if let Some(c) = scancode_to_ascii(sc) {
            serial::write_raw(c);
            let head = RING_HEAD.load(Ordering::Relaxed);
            let next = (head + 1) % RING_SIZE;
            let tail = RING_TAIL.load(Ordering::Relaxed);
            if next != tail {
                unsafe { KEY_RING[head] = c; }
                RING_HEAD.store(next, Ordering::Release);
            }
        }
    }
    unsafe { pic::end_of_interrupt(1); }
}

unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!("in al, dx",
        out("al") value,
        in("dx") port,
        options(nomem, nostack, preserves_flags));
    value
}

fn scancode_to_ascii(sc: u8) -> Option<u8> {
    match sc {
        0x01 => Some(b'\x1B'), // ESC
        0x02 => Some(b'1'), 0x03 => Some(b'2'), 0x04 => Some(b'3'), 0x05 => Some(b'4'),
        0x06 => Some(b'5'), 0x07 => Some(b'6'), 0x08 => Some(b'7'), 0x09 => Some(b'8'),
        0x0A => Some(b'9'), 0x0B => Some(b'0'),         0x0C => Some(b'-'), 0x0D => Some(b'='),
        0x0E => Some(0x08),
        0x10 => Some(b'q'), 0x11 => Some(b'w'), 0x12 => Some(b'e'), 0x13 => Some(b'r'),
        0x14 => Some(b't'), 0x15 => Some(b'y'), 0x16 => Some(b'u'), 0x17 => Some(b'i'),
        0x18 => Some(b'o'), 0x19 => Some(b'p'), 0x1A => Some(b'['), 0x1B => Some(b']'),
        0x1C => Some(b'\n'),
        0x1E => Some(b'a'), 0x1F => Some(b's'), 0x20 => Some(b'd'), 0x21 => Some(b'f'),
        0x22 => Some(b'g'), 0x23 => Some(b'h'), 0x24 => Some(b'j'), 0x25 => Some(b'k'),
        0x26 => Some(b'l'), 0x27 => Some(b';'), 0x28 => Some(b'\''), 0x29 => Some(b'`'),
        0x2C => Some(b'z'), 0x2D => Some(b'x'), 0x2E => Some(b'c'), 0x2F => Some(b'v'),
        0x30 => Some(b'b'), 0x31 => Some(b'n'), 0x32 => Some(b'm'), 0x33 => Some(b','),
        0x34 => Some(b'.'), 0x35 => Some(b'/'), 0x39 => Some(b' '),
        _ => None,
    }
}

#[unsafe(naked)]
extern "C" fn timer_handler() {
    core::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rbx",
        "push rbp",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "call {}",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rbp",
        "pop rbx",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        sym timer_irq
    );
}

#[unsafe(naked)]
extern "C" fn keyboard_handler() {
    core::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rbx",
        "push rbp",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "call {}",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rbp",
        "pop rbx",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        sym keyboard_irq
    );
}

/// PS/2 mouse IRQ (vector 44 / IRQ 12): read byte from 0x60 via mouse.
fn mouse_irq() {
    mouse::handle_byte();
    unsafe { pic::end_of_interrupt(12); }
}

pub fn ticks() -> u64 {
    TICKS.load(Ordering::Relaxed)
}

pub fn pop_key() -> Option<u8> {
    let tail = RING_TAIL.load(Ordering::Relaxed);
    let head = RING_HEAD.load(Ordering::Acquire);
    if tail == head {
        return None;
    }
    let c = unsafe { KEY_RING[tail] };
    RING_TAIL.store((tail + 1) % RING_SIZE, Ordering::Release);
    Some(c)
}

#[unsafe(naked)]
extern "C" fn mouse_handler() {
    core::arch::naked_asm!(
        "push rax",
        "push rcx",
        "push rdx",
        "push rbx",
        "push rbp",
        "push rsi",
        "push rdi",
        "push r8",
        "push r9",
        "push r10",
        "push r11",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "call {}",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop r11",
        "pop r10",
        "pop r9",
        "pop r8",
        "pop rdi",
        "pop rsi",
        "pop rbp",
        "pop rbx",
        "pop rdx",
        "pop rcx",
        "pop rax",
        "iretq",
        sym mouse_irq
    );
}

pub fn init() {
    unsafe {
        for i in 0..256usize {
            let addr = generic_stub as *const () as u64;
            set_gate(i, addr, 0);
        }
        IDT[8].ist = 1;
        set_gate(32, timer_handler as *const () as u64, 0);
        set_gate(33, keyboard_handler as *const () as u64, 0);
        set_gate(44, mouse_handler as *const () as u64, 0);
        let idt_ptr = IdtPtr { limit: (core::mem::size_of_val(&IDT) - 1) as u16, base: IDT.as_ptr() as u64 };
        core::arch::asm!("lidt [{}]", in(reg) &idt_ptr, options(nostack));
    }
}

#[unsafe(naked)]
extern "C" fn generic_stub() {
    core::arch::naked_asm!(
        "mov rdi, 0",
        "jmp {}",
        sym common_handler
    )
}
