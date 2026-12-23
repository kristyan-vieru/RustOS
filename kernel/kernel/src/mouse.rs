use core::sync::atomic::{AtomicI32, AtomicBool, AtomicU64, Ordering};

static X: AtomicI32 = AtomicI32::new(640);
static Y: AtomicI32 = AtomicI32::new(400);
static LEFT_EDGE: AtomicBool = AtomicBool::new(false);
static RIGHT_DOWN: AtomicBool = AtomicBool::new(false);
static PACKETS: AtomicU64 = AtomicU64::new(0);

static mut PACKET: [u8; 3] = [0; 3];
static mut IDX: usize = 0;

unsafe fn outb(port: u16, val: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") val, options(nomem, nostack, preserves_flags));
}

unsafe fn inb(port: u16) -> u8 {
    let v: u8;
    core::arch::asm!("in al, dx", out("al") v, in("dx") port, options(nomem, nostack, preserves_flags));
    v
}

fn wait_input() {
    for _ in 0..100000 { unsafe {
        if inb(0x64) & 0x02 == 0 { return; }
    } }
}

fn wait_output() {
    for _ in 0..100000 { unsafe {
        if inb(0x64) & 0x01 != 0 { return; }
    } }
}

pub fn init() {
    unsafe {
        wait_input(); outb(0x64, 0xA8);
        wait_input(); outb(0x64, 0x20);
        wait_output();
        let mut cfg = inb(0x60);
        cfg |= 0x02;
        cfg &= !0x20;
        wait_input(); outb(0x64, 0x60);
        wait_input(); outb(0x60, cfg);
        wait_input(); outb(0x64, 0xD4);
        wait_input(); outb(0x60, 0xF6);
        wait_output(); let _ = inb(0x60);
        wait_input(); outb(0x64, 0xD4);
        wait_input(); outb(0x60, 0xF4);
        wait_output(); let _ = inb(0x60);
    }
    unsafe {
        let m = inb(0x21); outb(0x21, m & !(1 << 2));
        let s = inb(0xA1); outb(0xA1, s & !(1 << 4));
    }
}

pub fn handle_byte() {
    let b = unsafe { inb(0x60) };
    unsafe {
        if IDX == 0 {
            if (b & 0x08) == 0 { return; }
            if (b & 0xC0) != 0 { return; }
        }
        PACKET[IDX] = b;
        IDX += 1;
        if IDX >= 3 {
            IDX = 0;
            let b0 = PACKET[0];
            let b1 = PACKET[1];
            let b2 = PACKET[2];
            if (b0 & 0xC0) != 0 { return; }
            let dx = if (b0 & 0x10) != 0 { (b1 as i32) - 256 } else { b1 as i32 };
            let dy = if (b0 & 0x20) != 0 { (b2 as i32) - 256 } else { b2 as i32 };
            let nx = (X.load(Ordering::Relaxed) + dx).clamp(0, 1279);
            let ny = (Y.load(Ordering::Relaxed) - dy).clamp(0, 799);
            X.store(nx, Ordering::Relaxed);
            Y.store(ny, Ordering::Relaxed);
            let left = b0 & 0x01 != 0;
            let right = b0 & 0x02 != 0;
            static mut PREV_LEFT: bool = false;
            let edge = left && !PREV_LEFT;
            PREV_LEFT = left;
            LEFT_EDGE.store(edge, Ordering::Release);
            RIGHT_DOWN.store(right, Ordering::Release);
            let _ = PACKETS.fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub fn state() -> (i32, i32, bool, bool) {
    (X.load(Ordering::Acquire), Y.load(Ordering::Acquire),
     LEFT_EDGE.swap(false, Ordering::AcqRel), RIGHT_DOWN.load(Ordering::Acquire))
}
