const DATA: u16 = 0x1F0;
const SECTOR_COUNT: u16 = 0x1F2;
const LBA_LOW: u16 = 0x1F3;
const LBA_MID: u16 = 0x1F4;
const LBA_HIGH: u16 = 0x1F5;
const DRIVE_HEAD: u16 = 0x1F6;
const STATUS: u16 = 0x1F7;
const COMMAND: u16 = 0x1F7;
const CONTROL: u16 = 0x3F6;

const BSY: u8 = 0x80;
const DRQ: u8 = 0x08;
const ERR: u8 = 0x01;

static mut DRIVE_PRESENT: bool = false;
static mut SECTOR_COUNT_VAL: u64 = 0;

unsafe fn outb(port: u16, value: u8) {
    core::arch::asm!("out dx, al", in("dx") port, in("al") value, options(nomem, nostack, preserves_flags));
}

unsafe fn inb(port: u16) -> u8 {
    let value: u8;
    core::arch::asm!("in al, dx", out("al") value, in("dx") port, options(nomem, nostack, preserves_flags));
    value
}

unsafe fn inw(port: u16) -> u16 {
    let value: u16;
    core::arch::asm!("in ax, dx", out("ax") value, in("dx") port, options(nomem, nostack, preserves_flags));
    value
}

unsafe fn outw(port: u16, value: u16) {
    core::arch::asm!("out dx, ax", in("dx") port, in("ax") value, options(nomem, nostack, preserves_flags));
}

fn wait_bsy_clear() -> bool {
    for _ in 0..100000u32 {
        unsafe {
            if (inb(STATUS) & BSY) == 0 {
                return true;
            }
        }
    }
    false
}

fn wait_drq() -> bool {
    for _ in 0..100000u32 {
        unsafe {
            let s = inb(STATUS);
            if (s & BSY) == 0 {
                if (s & ERR) != 0 {
                    return false;
                }
                if (s & DRQ) != 0 {
                    return true;
                }
            }
        }
    }
    false
}

fn delay_400ns() {
    for _ in 0..4 {
        unsafe { let _ = inb(CONTROL); }
    }
}

pub fn init() {
    unsafe {
        outb(DRIVE_HEAD, 0xE0);
        delay_400ns();
        outb(CONTROL, 0x02);
        delay_400ns();

        outb(SECTOR_COUNT, 0);
        outb(LBA_LOW, 0);
        outb(LBA_MID, 0);
        outb(LBA_HIGH, 0);
        outb(COMMAND, 0xEC);

        let status = inb(STATUS);
        if status == 0xFF || status == 0x00 {
            DRIVE_PRESENT = false;
            SECTOR_COUNT_VAL = 0;
            return;
        }

        if !wait_bsy_clear() {
            DRIVE_PRESENT = false;
            SECTOR_COUNT_VAL = 0;
            return;
        }

        let s = inb(STATUS);
        if (s & ERR) != 0 {
            DRIVE_PRESENT = false;
            SECTOR_COUNT_VAL = 0;
            return;
        }

        if !wait_drq() {
            DRIVE_PRESENT = false;
            SECTOR_COUNT_VAL = 0;
            return;
        }

        let mut words = [0u16; 256];
        for w in words.iter_mut() {
            *w = inw(DATA);
        }

        let mut sectors: u64 = ((words[61] as u64) << 16) | (words[60] as u64);
        if sectors == 0 {
            sectors = (words[103] as u64) << 48
                | (words[102] as u64) << 32
                | (words[101] as u64) << 16
                | (words[100] as u64);
        }

        DRIVE_PRESENT = true;
        SECTOR_COUNT_VAL = sectors;
    }
}

pub fn is_present() -> bool {
    unsafe { DRIVE_PRESENT }
}

pub fn sector_count() -> u64 {
    unsafe { SECTOR_COUNT_VAL }
}

pub fn read_sector(lba: u32, buf: &mut [u8; 512]) -> bool {
    unsafe {
        if !DRIVE_PRESENT { return false; }
        if !wait_bsy_clear() { return false; }
        outb(DRIVE_HEAD, 0xE0 | ((lba >> 24) & 0x0F) as u8);
        delay_400ns();
        outb(SECTOR_COUNT, 1);
        outb(LBA_LOW, (lba & 0xFF) as u8);
        outb(LBA_MID, ((lba >> 8) & 0xFF) as u8);
        outb(LBA_HIGH, ((lba >> 16) & 0xFF) as u8);
        outb(COMMAND, 0x20);

        if !wait_drq() { return false; }

        for i in 0..256 {
            let w = inw(DATA);
            buf[i * 2] = (w & 0xFF) as u8;
            buf[i * 2 + 1] = ((w >> 8) & 0xFF) as u8;
        }
        let _ = inb(STATUS);
        true
    }
}

pub fn write_sector(lba: u32, buf: &[u8; 512]) -> bool {
    unsafe {
        if !DRIVE_PRESENT { return false; }
        if !wait_bsy_clear() { return false; }
        outb(DRIVE_HEAD, 0xE0 | ((lba >> 24) & 0x0F) as u8);
        delay_400ns();
        outb(SECTOR_COUNT, 1);
        outb(LBA_LOW, (lba & 0xFF) as u8);
        outb(LBA_MID, ((lba >> 8) & 0xFF) as u8);
        outb(LBA_HIGH, ((lba >> 16) & 0xFF) as u8);
        outb(COMMAND, 0x30);

        if !wait_drq() { return false; }

        for i in 0..256 {
            let w = (buf[i * 2] as u16) | ((buf[i * 2 + 1] as u16) << 8);
            outw(DATA, w);
        }

        if !wait_bsy_clear() { return false; }
        let s = inb(STATUS);
        if (s & ERR) != 0 { return false; }
        true
    }
}