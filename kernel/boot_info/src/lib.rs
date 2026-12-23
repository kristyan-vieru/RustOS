#![no_std]

pub mod serial;

/// Information passed from the UEFI bootloader to the `x86_64-unknown-none` kernel.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BootInfo {
    /// Physical address of the GOP linear framebuffer.
    pub framebuffer_addr: u64,
    /// Size of the framebuffer region, in bytes.
    pub framebuffer_size: usize,
    /// Horizontal resolution in pixels.
    pub width: u32,
    /// Vertical resolution in pixels.
    pub height: u32,
    /// Stride between consecutive scan lines, in bytes.
    pub pixels_per_scan_line: u32,
    /// Physical address of the UEFI memory map.
    pub memory_map_addr: u64,
    /// Total size of the memory map, in bytes.
    pub memory_map_len: usize,
    /// Size of one memory map descriptor, in bytes.
    pub descriptor_size: usize,
}
