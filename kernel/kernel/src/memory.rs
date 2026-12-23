#![allow(dead_code)]

use boot_info::BootInfo;
use core::sync::atomic::{AtomicU64, Ordering};

const FRAME_SIZE: u64 = 4096;
const SKIP_BYTES: u64 = 2 * 1024 * 1024; // 2 MiB: kernel.elf at 0x100000 + low BIOS/UEFI memory
const MAX_REGIONS: usize = 128;

const EFI_CONVENTIONAL_MEMORY: u32 = 7;

#[derive(Copy, Clone)]
struct Region {
    start: u64,
    end: u64,
}

static mut REGIONS: [Region; MAX_REGIONS] = [Region { start: 0, end: 0 }; MAX_REGIONS];
static mut REGION_COUNT: usize = 0;
static mut REGION_IDX: usize = 0;
static mut BUMP: u64 = 0;
static mut TOTAL_BYTES: u64 = 0;
static mut TOTAL_FRAMES: u64 = 0;
static LOCK: AtomicU64 = AtomicU64::new(0);

unsafe fn read_u32(addr: u64) -> u32 {
    core::ptr::read_volatile(addr as *const u32)
}

unsafe fn read_u64(addr: u64) -> u64 {
    core::ptr::read_volatile(addr as *const u64)
}

fn lock() {
    while LOCK.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
    }
}

fn unlock() {
    LOCK.store(0, Ordering::Release);
}

/// Parse the UEFI memory map from `BootInfo`, keeping only
/// `EFI_CONVENTIONAL_MEMORY` (type 7) regions, skipping the first 2 MiB.
pub fn init(boot_info: &'static BootInfo) {
    unsafe {
        let count = (boot_info.memory_map_len / boot_info.descriptor_size) as usize;
        let mut n = 0usize;
        let mut total_bytes: u64 = 0;
        let mut total_frames: u64 = 0;
        let mut idx = 0usize;
        while idx < count && n < MAX_REGIONS {
            let base = boot_info.memory_map_addr + (idx * boot_info.descriptor_size) as u64;
            let mtype = read_u32(base);
            if mtype == EFI_CONVENTIONAL_MEMORY {
                let phys_start = read_u64(base + 8);
                let pages = read_u64(base + 24);
                let mut start = phys_start;
                let end = phys_start.wrapping_add(pages * FRAME_SIZE);
                if start < SKIP_BYTES {
                    start = SKIP_BYTES;
                }
                if start < end {
                    REGIONS[n] = Region { start, end };
                    n += 1;
                    let len = end - start;
                    total_bytes += len;
                    total_frames += len / FRAME_SIZE;
                }
            }
            idx += 1;
        }
        REGION_COUNT = n;
        TOTAL_BYTES = total_bytes;
        TOTAL_FRAMES = total_frames;
        if n > 0 {
            BUMP = REGIONS[0].start;
            REGION_IDX = 0;
        } else {
            BUMP = 0;
            REGION_IDX = 0;
        }
    }
}

pub fn total_usable_bytes() -> u64 {
    unsafe { TOTAL_BYTES }
}

pub fn total_usable_frames() -> u64 {
    unsafe { TOTAL_FRAMES }
}

/// Bump-allocate one 4 KiB-aligned physical frame from the usable regions.
/// Interrupt-safe via a spinlock (allocators must not be called from IRQ
/// context while the lock is held, or it would deadlock).
pub fn alloc_frame() -> Option<u64> {
    unsafe {
        lock();
        let addr = loop {
            if REGION_IDX >= REGION_COUNT {
                break None;
            }
            let r = REGIONS[REGION_IDX];
            if BUMP.wrapping_add(FRAME_SIZE) <= r.end {
                let a = BUMP;
                BUMP = BUMP.wrapping_add(FRAME_SIZE);
                break Some(a);
            } else {
                REGION_IDX += 1;
                if REGION_IDX < REGION_COUNT {
                    BUMP = REGIONS[REGION_IDX].start;
                }
            }
        };
        unlock();
        addr
    }
}
