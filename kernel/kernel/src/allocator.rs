#![allow(dead_code)]

use boot_info::serial;
use crate::memory;
use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicU64, Ordering};

const HEAP_SIZE: u64 = 1_048_576; // 1 MiB = 256 contiguous 4 KiB frames
const FRAME_COUNT: usize = 256;
const HEADER_SIZE: u64 = 9; // pad byte (1) + block size u64 (8), placed right before the user ptr
const MIN_BLOCK: u64 = 16;
const ALIGN_MIN: u64 = 8;

static mut HEAP_START: u64 = 0;
static mut HEAP_END: u64 = 0;
static FREE: AtomicU64 = AtomicU64::new(0);   // head of the free list (absolute address)
static BUMP: AtomicU64 = AtomicU64::new(0);   // bump pointer into the remaining heap
static LOCK: AtomicU64 = AtomicU64::new(0);   // spinlock, 0 = free, 1 = held
static USED: AtomicU64 = AtomicU64::new(0);   // bytes currently handed out

fn lock() {
    while LOCK.compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed).is_err() {
        core::hint::spin_loop();
    }
}

fn unlock() {
    LOCK.store(0, Ordering::Release);
}

unsafe fn read_u64(addr: u64) -> u64 {
    core::ptr::read_volatile(addr as *const u64)
}

unsafe fn write_u64(addr: u64, value: u64) {
    core::ptr::write_volatile(addr as *mut u64, value);
}

unsafe fn read_u8(addr: u64) -> u8 {
    core::ptr::read_volatile(addr as *const u8)
}

unsafe fn write_u8(addr: u64, value: u8) {
    core::ptr::write_volatile(addr as *mut u8, value);
}

fn align_up(value: u64, align: u64) -> u64 {
    (value + align - 1) & !(align - 1)
}

fn halt() -> ! {
    loop {
        unsafe { core::arch::asm!("hlt", options(nomem, nostack)); }
    }
}

/// Carve `FRAME_COUNT` frames from the physical frame allocator for the
/// kernel heap. All frames are identity-mapped (no paging), so the physical
/// address is the virtual address.
pub fn init() {
    unsafe {
        let mut frames = [0u64; FRAME_COUNT];
        let mut i = 0;
        while i < FRAME_COUNT {
            match memory::alloc_frame() {
                Some(addr) => {
                    frames[i] = addr;
                    i += 1;
                }
                None => halt(),
            }
        }
        HEAP_START = frames[0];
        HEAP_END = HEAP_START + HEAP_SIZE;
        BUMP.store(HEAP_START, Ordering::Relaxed);
        serial::write_str("[ALLOC] heap: ");
        serial::write_u64(HEAP_START);
        serial::write_str(" .. ");
        serial::write_u64(HEAP_END);
        serial::write_str(" (1 MiB)\r\n");
    }
}

pub fn heap_start() -> u64 {
    unsafe { HEAP_START }
}

pub fn heap_size() -> u64 {
    HEAP_SIZE
}

pub fn heap_used() -> u64 {
    USED.load(Ordering::Relaxed)
}

/// Layout of an allocated block (block = block_start, p = returned user ptr):
///   [pad: u8 @ p-9][size: u64 @ p-8][user data @ p .. p+size]
/// `pad` = distance from block+9 to p, so p satisfies `layout.align()`.
/// `size` = total block size (header + pad + payload), rounded up to 8.
/// Free blocks reuse the same storage as [next: u64 @ block+0][size: u64 @ block+8].
unsafe fn finalize(block: u64, total: u64, align: u64) -> *mut u8 {
    let p = align_up(block + HEADER_SIZE, align);
    let pad = p - (block + HEADER_SIZE);
    write_u8(p - 9, pad as u8);
    write_u64(p - 8, total);
    p as *mut u8
}

unsafe fn search_free_list(total: u64) -> Option<u64> {
    let mut cur = FREE.load(Ordering::Relaxed);
    let mut prev: u64 = 0; // 0 means head of list
    while cur != 0 {
        let bsize = read_u64(cur + 8);
        if bsize >= total {
            let next = read_u64(cur);
            if prev == 0 {
                FREE.store(next, Ordering::Relaxed);
            } else {
                write_u64(prev, next);
            }
            let rem = bsize - total;
            if rem >= MIN_BLOCK {
                let ra = cur + total;
                write_u64(ra + 8, rem);
                write_u64(ra, FREE.load(Ordering::Relaxed));
                FREE.store(ra, Ordering::Relaxed);
            }
            return Some(cur);
        }
        prev = cur;
        cur = read_u64(cur);
    }
    None
}

unsafe fn carve_bump(total: u64) -> Option<u64> {
    let cur = BUMP.load(Ordering::Relaxed);
    let end = HEAP_END;
    if cur == 0 || cur.wrapping_add(total) > end {
        return None;
    }
    BUMP.store(cur.wrapping_add(total), Ordering::Relaxed);
    Some(cur)
}

unsafe fn alloc_impl(layout: Layout) -> *mut u8 {
    let size = layout.size() as u64;
    let mut align = layout.align() as u64;
    if align < ALIGN_MIN {
        align = ALIGN_MIN;
    }
    if size == 0 {
        return align_up(1, align) as *mut u8;
    }
    let mut total = HEADER_SIZE + size;
    total = align_up(total, ALIGN_MIN);
    lock();
    let block = search_free_list(total).or_else(|| carve_bump(total));
    let addr = match block {
        Some(b) => finalize(b, total, align),
        None => {
            serial::write_str("[ALLOC] out of memory\r\n");
            halt(); // never returns: no `alloc_error_handler` lang item on stable
        }
    };
    USED.fetch_add(total, Ordering::Relaxed);
    unlock();
    addr
}

unsafe fn dealloc_impl(ptr: *mut u8, _layout: Layout) {
    if ptr.is_null() {
        return;
    }
    let p = ptr as u64;
    let pad = read_u8(p - 9) as u64;
    let size = read_u64(p - 8);
    let block = p - 9 - pad;
    write_u64(block, FREE.load(Ordering::Relaxed));
    write_u64(block + 8, size);
    FREE.store(block, Ordering::Relaxed);
    USED.fetch_sub(size, Ordering::Relaxed);
}

pub struct Allocator;

unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        alloc_impl(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        dealloc_impl(ptr, layout)
    }
}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;
