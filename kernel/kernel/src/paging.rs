#![allow(dead_code)]

pub const PRESENT: u64 = 1;
pub const WRITABLE: u64 = 2;
pub const HUGE_PAGE: u64 = 1 << 7;

#[repr(C, align(4096))]
pub struct PageTable {
    pub entries: [u64; 512],
}

static mut TABLES_ALLOCATED: u64 = 0;
static mut REGIONS_MAPPED: u64 = 0;
static mut KERNEL_PML4: u64 = 0;

fn alloc_table() -> Option<u64> {
    let frame = crate::memory::alloc_frame()?;
    unsafe {
        let p = frame as *mut u8;
        for i in 0..4096usize {
            core::ptr::write_volatile(p.add(i), 0);
        }
        TABLES_ALLOCATED += 1;
    }
    Some(frame)
}

pub fn init(boot_info: &'static boot_info::BootInfo) {
    let pml4 = match alloc_table() { Some(f) => f, None => return };
    unsafe { KERNEL_PML4 = pml4; }

    // Identity-map first 1 GiB using 2 MiB huge pages in PD.
    let pdpt = match alloc_table() { Some(f) => f, None => return };
    unsafe {
        *(pml4 as *mut u64) = pdpt | PRESENT | WRITABLE;
    }
    let pd = match alloc_table() { Some(f) => f, None => return };
    unsafe {
        *(pdpt as *mut u64) = pd | PRESENT | WRITABLE;
    }
    for i in 0..512usize {
        let phys = (i as u64) * 2 * 1024 * 1024;
        unsafe {
            *((pd as *mut u64).add(i)) = phys | PRESENT | WRITABLE | HUGE_PAGE;
        }
            unsafe { REGIONS_MAPPED += 1; }
    }

    // Map framebuffer region with 4 KiB pages.
    let fb_addr = boot_info.framebuffer_addr;
    let fb_size = boot_info.framebuffer_size as u64;
    if fb_size > 0 {
        let mut addr = fb_addr;
        let end = fb_addr + fb_size;
        while addr < end {
            map_page(pml4, addr, addr, PRESENT | WRITABLE);
            addr += 4096;
        unsafe { REGIONS_MAPPED += 1; }
        }
    }

    // Load CR3
    unsafe {
        core::arch::asm!("mov cr3, {}", in(reg) pml4, options(nostack, preserves_flags));
    }
}

pub fn map_page(pml4_phys: u64, virt: u64, phys: u64, flags: u64) {
    let pml4_idx = ((virt >> 39) & 0x1FF) as usize;
    let pdpt_idx = ((virt >> 30) & 0x1FF) as usize;
    let pd_idx = ((virt >> 21) & 0x1FF) as usize;
    let pt_idx = ((virt >> 12) & 0x1FF) as usize;

    unsafe {
        let pml4 = pml4_phys as *mut u64;
        if *pml4.add(pml4_idx) == 0 {
            if let Some(f) = alloc_table() {
                *pml4.add(pml4_idx) = f | PRESENT | WRITABLE;
            } else { return; }
        }
        let pdpt = (*pml4.add(pml4_idx) & !0xFFF) as *mut u64;
        if *pdpt.add(pdpt_idx) == 0 {
            if let Some(f) = alloc_table() {
                *pdpt.add(pdpt_idx) = f | PRESENT | WRITABLE;
            } else { return; }
        }
        let pd = (*pdpt.add(pdpt_idx) & !0xFFF) as *mut u64;
        if *pd.add(pd_idx) == 0 {
            if let Some(f) = alloc_table() {
                *pd.add(pd_idx) = f | PRESENT | WRITABLE;
            } else { return; }
        }
        let pt = (*pd.add(pd_idx) & !0xFFF) as *mut u64;
        *pt.add(pt_idx) = (phys & !0xFFF) | (flags & 0xFFF) | flags;
    }
}

pub fn map_region_identity(pml4_phys: u64, start: u64, size: u64, flags: u64) {
    let mut addr = start;
    let end = start + size;
    while addr < end {
        map_page(pml4_phys, addr, addr, flags);
        addr += 4096;
    }
}

pub fn cr3() -> u64 {
    let v: u64;
    unsafe {
        core::arch::asm!("mov {}, cr3", out(reg) v, options(nostack, preserves_flags));
    }
    v
}

pub fn page_tables_allocated() -> u64 {
    unsafe { TABLES_ALLOCATED }
}

pub fn mapped_regions_count() -> u64 {
    unsafe { REGIONS_MAPPED }
}
