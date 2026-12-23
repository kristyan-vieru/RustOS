use core::arch::asm;

#[repr(C, packed)]
struct GdtEntry {
    limit_lo: u16,
    base_lo: u16,
    base_mid: u8,
    access: u8,
    granularity: u8,
    base_hi: u8,
}

#[repr(C, packed)]
struct GdtPtr {
    limit: u16,
    base: u64,
}

#[repr(C, packed)]
struct Tss {
    _reserved0: u32,
    rsp: [u64; 3],
    _reserved1: u64,
    ist: [u64; 7],
    _reserved2: u64,
    _reserved3: u16,
    iomap_base: u16,
}

static mut GDT: [u64; 5] = [0; 5];
static mut TSS: Tss = Tss { _reserved0:0, rsp:[0;3], _reserved1:0, ist:[0;7], _reserved2:0, _reserved3:0, iomap_base:0 };
static mut DOUBLE_FAULT_STACK: [u8; 20*1024] = [0; 20*1024];

pub fn init() {
    unsafe {
        let tss_addr = &TSS as *const Tss as u64;
        let stack_top = DOUBLE_FAULT_STACK.as_ptr() as u64 + DOUBLE_FAULT_STACK.len() as u64;
        TSS.ist[0] = stack_top;

        GDT[0] = 0;
        GDT[1] = 0x00AF9A000000FFFF;
        GDT[2] = 0x00CF92000000FFFF;
        let limit = (core::mem::size_of::<Tss>() - 1) as u64;
        GDT[3] = (tss_addr & 0xFFFFFF) << 16
            | (limit & 0xFFFF)
            | ((tss_addr >> 24) & 0xFF) << 56
            | 0x89 << 40
            | ((limit >> 16) & 0xF) << 48
            | ((tss_addr >> 32) & 0xFFFFFFFF) << 32;
        GDT[4] = (tss_addr >> 32) & 0xFFFFFFFF;

        let gdt_ptr = GdtPtr { limit: (core::mem::size_of_val(&GDT) - 1) as u16, base: GDT.as_ptr() as u64 };
        asm!("lgdt [{}]", in(reg) &gdt_ptr, options(nostack));
        asm!(
            "push 0x08",
            "lea rax, [rip + 2f]",
            "push rax",
            "retfq",
            "2:",
            options(nostack)
        );
        asm!("mov ax, 0x10", "mov ds, ax", "mov es, ax", "mov ss, ax", options(nostack));
        asm!("mov ax, 0x18", "ltr ax", options(nostack));
    }
}
