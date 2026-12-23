#![no_std]
#![no_main]

use boot_info::BootInfo;
use core::alloc::{GlobalAlloc, Layout};
use core::fmt::Write;
use core::ptr::NonNull;
use uefi::mem::memory_map::MemoryMap;
use uefi::prelude::*;
use uefi::proto::console::gop::{GraphicsOutput, PixelFormat};
use uefi::{boot, fs, system};

extern crate alloc;

use alloc::vec::Vec;

macro_rules! serial {
    ($($arg:tt)*) => {
        boot_info::serial::println(core::format_args!($($arg)*));
    };
}

struct UefiPoolAlloc;

unsafe impl GlobalAlloc for UefiPoolAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        match boot::allocate_pool(uefi::boot::MemoryType::LOADER_DATA, layout.size().max(1)) {
            Ok(ptr) => ptr.as_ptr(),
            Err(_) => core::ptr::null_mut(),
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        let _ = if let Some(p) = NonNull::new(ptr) {
            boot::free_pool(p)
        } else {
            Ok(())
        };
    }
}

#[global_allocator]
static ALLOCATOR: UefiPoolAlloc = UefiPoolAlloc;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {
        unsafe { core::arch::asm!("hlt", options(nomem, nostack)) };
    }
}

static mut BOOT_INFO_AREA: core::mem::MaybeUninit<BootInfo> = core::mem::MaybeUninit::uninit();

const PAGE_SIZE: u64 = 0x1000;
const STACK_PAGES: usize = 16; // 64 KiB scratch stack that survives ExitBootServices

#[repr(C)]
struct Elf64Ehdr {
    e_ident: [u8; 16],
    e_type: u16,
    e_machine: u16,
    e_version: u32,
    e_entry: u64,
    e_phoff: u64,
    e_shoff: u64,
    e_flags: u32,
    e_ehsize: u16,
    e_phentsize: u16,
    e_phnum: u16,
    e_shentsize: u16,
    e_shnum: u16,
    e_shstrndx: u16,
}

#[repr(C)]
struct Elf64Phdr {
    p_type: u32,
    p_flags: u32,
    p_offset: u64,
    p_vaddr: u64,
    p_paddr: u64,
    p_filesz: u64,
    p_memsz: u64,
    p_align: u64,
}

#[repr(C)]
struct Elf64Shdr {
    sh_name: u32,
    sh_type: u32,
    sh_flags: u64,
    sh_addr: u64,
    sh_offset: u64,
    sh_size: u64,
    sh_link: u32,
    sh_info: u32,
    sh_addralign: u64,
    sh_entsize: u64,
}

#[repr(C)]
struct Elf64Rela {
    r_offset: u64,
    r_info: u64,
    r_addend: i64,
}

const PT_LOAD: u32 = 1;
const SHT_RELA: u32 = 4;
const R_X86_64_64: u64 = 1;
const R_X86_64_RELATIVE: u64 = 8;

fn println_uefi(args: core::fmt::Arguments<'_>) {
    let _ = system::with_stdout(|out| out.write_fmt(args));
}

/// Apply `R_X86_64_RELATIVE` / `R_X86_64_64` relocations from `SHT_RELA`
/// sections to the already-loaded image at `image_base`.
///
/// The kernel is linked as a PIE (`ET_DYN`) and its `.data` contains pointer
/// tables (e.g. the noto font glyph tables). Without applying these relocations
/// the pointer slots stay zero at runtime and lookups silently fail.
fn apply_relocations(
    image_data: &[u8],
    image_base: u64,
    min_vaddr: u64,
    span_pages: usize,
) -> Result<usize, Status> {
    let hdr = unsafe { &*(image_data.as_ptr() as *const Elf64Ehdr) };
    if hdr.e_shoff == 0 || hdr.e_shnum == 0 {
        return Ok(0);
    }
    let shoff = hdr.e_shoff as usize;
    let shentsize = hdr.e_shentsize as usize;
    let shnum = hdr.e_shnum as usize;
    if shentsize < core::mem::size_of::<Elf64Shdr>() {
        return Err(Status::INVALID_PARAMETER);
    }
    let image_end = min_vaddr + (span_pages as u64) * PAGE_SIZE;
    if shoff.saturating_add(shnum.saturating_mul(shentsize)) > image_data.len() {
        return Err(Status::INVALID_PARAMETER);
    }

    let mut applied = 0usize;
    for i in 0..shnum {
        let sh_off = shoff + i * shentsize;
        let shdr = unsafe { &*(image_data.as_ptr().add(sh_off) as *const Elf64Shdr) };
        if shdr.sh_type != SHT_RELA || shdr.sh_entsize != 24 {
            continue;
        }
        let reloc_base = shdr.sh_offset as usize;
        let count = (shdr.sh_size / 24) as usize;
        if reloc_base.saturating_add(count.saturating_mul(24)) > image_data.len() {
            return Err(Status::INVALID_PARAMETER);
        }
        for j in 0..count {
            let rela_off = reloc_base + j * 24;
            let rela = unsafe { &*(image_data.as_ptr().add(rela_off) as *const Elf64Rela) };
            let r_type = rela.r_info & 0xffff_ffff;
            let r_offset = rela.r_offset;
            let r_addend = rela.r_addend as u64;

            if r_type != R_X86_64_RELATIVE && r_type != R_X86_64_64 {
                continue;
            }
            if r_offset < min_vaddr || r_offset >= image_end {
                return Err(Status::INVALID_PARAMETER);
            }
            let slot = (image_base + (r_offset - min_vaddr)) as *mut u64;
            // The image is loaded at its link addresses, so the load bias is 0.
            let value = r_addend;
            unsafe {
                core::ptr::write_unaligned(slot, value);
            }
            applied += 1;
        }
    }
    Ok(applied)
}

fn load_elf(image_data: &[u8]) -> Result<u64, Status> {
    if image_data.len() < core::mem::size_of::<Elf64Ehdr>() {
        return Err(Status::INVALID_PARAMETER);
    }
    let hdr = unsafe { &*(image_data.as_ptr() as *const Elf64Ehdr) };
    if hdr.e_ident[0..4] != [0x7f, b'E', b'L', b'F']
        || hdr.e_ident[4] != 2
        || hdr.e_ident[5] != 1
        || hdr.e_ident[6] != 1
        || hdr.e_machine != 0x3e
    {
        return Err(Status::INVALID_PARAMETER);
    }
    if hdr.e_phoff == 0 || (hdr.e_phentsize as usize) < core::mem::size_of::<Elf64Phdr>() {
        return Err(Status::INVALID_PARAMETER);
    }

    let mut segments: Vec<*const Elf64Phdr> = Vec::new();
    let mut min_vaddr: Option<u64> = None;
    let mut max_end = 0u64;
    for i in 0..hdr.e_phnum as usize {
        let phdr_off = hdr.e_phoff as usize + i * core::mem::size_of::<Elf64Phdr>();
        if phdr_off + core::mem::size_of::<Elf64Phdr>() > image_data.len() {
            return Err(Status::INVALID_PARAMETER);
        }
        let phdr = unsafe { &*(image_data.as_ptr().add(phdr_off) as *const Elf64Phdr) };
        if phdr.p_type != PT_LOAD || phdr.p_memsz == 0 {
            continue;
        }
        if phdr.p_filesz > phdr.p_memsz {
            return Err(Status::INVALID_PARAMETER);
        }
        let file_end = phdr.p_offset as usize + phdr.p_filesz as usize;
        if file_end > image_data.len() {
            return Err(Status::INVALID_PARAMETER);
        }

        let seg_start = phdr.p_vaddr & !(PAGE_SIZE - 1);
        let seg_end = (phdr.p_vaddr + phdr.p_memsz + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        min_vaddr = Some(min_vaddr.map_or(seg_start, |m| m.min(seg_start)));
        max_end = max_end.max(seg_end);
        segments.push(phdr);
    }

    if segments.is_empty() {
        return Err(Status::NOT_FOUND);
    }

    let min_vaddr = min_vaddr.expect("at least one segment");
    let span_pages = ((max_end - min_vaddr) / PAGE_SIZE) as usize;
    let image_base = match boot::allocate_pages(
        uefi::boot::AllocateType::Address(uefi::data_types::PhysicalAddress::from(0x100000u64)),
        uefi::boot::MemoryType::LOADER_CODE,
        span_pages,
    ) {
        Ok(p) => p.as_ptr() as u64,
        Err(err) => {
            serial!("[BOOTLOADER] image allocation failed: {:?}", err.status());
            return Err(err.status());
        }
    };

    serial!(
        "[BOOTLOADER] loading kernel image at 0x{:016X} ({} pages)",
        image_base,
        span_pages
    );

    for phdr in segments {
        let phdr = unsafe { &*phdr };
        serial!(
            "[BOOTLOADER] PT_LOAD vaddr=0x{:016X} -> 0x{:016X} filesz=0x{:X} memsz=0x{:X}",
            phdr.p_vaddr,
            image_base + (phdr.p_vaddr - min_vaddr),
            phdr.p_filesz,
            phdr.p_memsz
        );

        let dst = (image_base + (phdr.p_vaddr - min_vaddr)) as *mut u8;
        unsafe {
            core::ptr::copy_nonoverlapping(
                image_data.as_ptr().add(phdr.p_offset as usize),
                dst,
                phdr.p_filesz as usize,
            );
let zero_start = dst.add(phdr.p_filesz as usize);
            let zero_len = (phdr.p_memsz - phdr.p_filesz) as usize;
            core::ptr::write_bytes(zero_start, 0, zero_len);
        }
    }

    let applied = apply_relocations(image_data, image_base, min_vaddr, span_pages)
        .map_err(|status| {
            serial!("[BOOTLOADER] relocation application failed: {:?}", status);
            status
        })?;
    serial!("[BOOTLOADER] applied {} relative relocations", applied);

    Ok(image_base + (hdr.e_entry - min_vaddr))
}

#[uefi::entry]
fn main() -> Status {
    let image_handle = boot::image_handle();

    boot_info::serial::init();
    serial!("[BOOTLOADER] RustOS x64 UEFI bootloader starting");
    println_uefi(core::format_args!("[BOOTLOADER] RustOS x64 UEFI bootloader starting"));

    // --- Graphics Output Protocol and framebuffer ---
    let gop_handle = match boot::get_handle_for_protocol::<GraphicsOutput>() {
        Ok(h) => h,
        Err(err) => {
            serial!("[BOOTLOADER] no GOP: {:?}", err.status());
            return err.status();
        }
    };
    let mut gop = match boot::open_protocol_exclusive::<GraphicsOutput>(gop_handle) {
        Ok(g) => g,
        Err(err) => {
            serial!("[BOOTLOADER] open GOP failed: {:?}", err.status());
            return err.status();
        }
    };

    let mode_info = gop.current_mode_info();
    let (width, height) = mode_info.resolution();
    let stride = mode_info.stride();
    let pixel_format = mode_info.pixel_format();

    if pixel_format != PixelFormat::Bgr {
        serial!("[BOOTLOADER] unsupported pixel format {:?}", pixel_format);
        return Status::UNSUPPORTED;
    }

    let mut fb = gop.frame_buffer();
    let fb_addr = fb.as_mut_ptr() as u64;
    let fb_size = fb.size();

    serial!(
        "[BOOTLOADER] framebuffer addr=0x{:016X} size=0x{:X} {}x{} stride={}",
        fb_addr,
        fb_size,
        width,
        height,
        stride
    );
    println_uefi(core::format_args!(
        "[BOOTLOADER] framebuffer {}x{} at 0x{:016X}",
        width,
        height,
        fb_addr
    ));

    // --- Scratch stack that remains valid after ExitBootServices ---
    let stack = match boot::allocate_pages(
        uefi::boot::AllocateType::AnyPages,
        uefi::boot::MemoryType::LOADER_DATA,
        STACK_PAGES,
    ) {
        Ok(p) => p,
        Err(err) => {
            serial!("[BOOTLOADER] stack allocation failed: {:?}", err.status());
            return err.status();
        }
    };
    let stack_top =
        (stack.as_ptr() as usize + STACK_PAGES * PAGE_SIZE as usize) & !(16 - 1);

    // --- Load kernel.elf from the ESP ---
    let kernel_cstr = match uefi::CString16::try_from("\\EFI\\RUSTOS\\kernel.elf") {
        Ok(p) => p,
        Err(_) => {
            serial!("[BOOTLOADER] invalid kernel path");
            return Status::INVALID_PARAMETER;
        }
    };
    let kernel_path = fs::Path::new(&kernel_cstr);
    let fs_proto = match boot::get_image_file_system(image_handle) {
        Ok(fs) => fs,
        Err(err) => {
            serial!("[BOOTLOADER] get_image_file_system failed: {:?}", err.status());
            return err.status();
        }
    };
    let mut file_system = fs::FileSystem::new(fs_proto);
    let kernel_data = match file_system.read(kernel_path) {
        Ok(data) => data,
        Err(err) => {
            let status = match err {
                fs::Error::Io(ref io) => io.uefi_error.status(),
                _ => Status::ABORTED,
            };
            serial!("[BOOTLOADER] read kernel.elf failed: {:?}", err);
            return status;
        }
    };

    serial!(
        "[BOOTLOADER] kernel.elf loaded: {} bytes",
        kernel_data.len()
    );

    let entry = match load_elf(&kernel_data) {
        Ok(entry) => entry,
        Err(status) => return status,
    };
    serial!("[BOOTLOADER] kernel entry at 0x{:016X}", entry);

    // --- Retrieve memory map and exit boot services ---
    let mmap = unsafe { boot::exit_boot_services(None) };
    let map_addr = mmap.buffer().as_ptr() as u64;
    let map_len = mmap.meta().map_size;
    let desc_size = mmap.meta().desc_size;
    let regions = mmap.len();
    core::mem::forget(mmap);

    serial!(
        "[BOOTLOADER] memory map: addr=0x{:016X} len=0x{:X} desc_size={} regions={}",
        map_addr,
        map_len,
        desc_size,
        regions
    );

    // --- Pack BootInfo ---
    unsafe {
        BOOT_INFO_AREA.write(BootInfo {
            framebuffer_addr: fb_addr,
            framebuffer_size: fb_size,
            width: width as u32,
            height: height as u32,
            pixels_per_scan_line: stride as u32,
            memory_map_addr: map_addr,
            memory_map_len: map_len,
            descriptor_size: desc_size,
        });
    }
    let boot_info: &'static BootInfo = unsafe { &*BOOT_INFO_AREA.as_ptr() };

    serial!(
        "[BOOTLOADER] entry=0x{:016X} boot_info=0x{:016X} stack=0x{:016X}",
        entry,
        boot_info as *const BootInfo as u64,
        stack_top
    );

    // --- Jump to the kernel (System V AMD64 ABI: RDI = &BootInfo) ---
    unsafe {
        core::arch::asm!(
            "mov rsp, rax",
            "jmp r12",
            in("rdi") boot_info as *const BootInfo as u64,
            in("rax") stack_top,
            in("r12") entry,
            options(noreturn)
        );
    }
}

