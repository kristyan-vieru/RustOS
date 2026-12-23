#![allow(dead_code)]

use alloc::{string::String, vec::Vec};
use boot_info::BootInfo;
use noto_sans_mono_bitmap::{get_raster, FontWeight, RasterHeight};

const DARK_SLATE: u32 = 0x0011_1418;
const ORANGE: u32 = 0x00F9_7316;
const FG: u32 = 0x00E2_E8F0;
const PROMPT: u32 = 0x00F9_7316;

const CELL_W: usize = 8;
const CELL_H: usize = 16;

fn put_pixel(fb: *mut u32, stride: usize, fb_pixels: usize, x: usize, y: usize, color: u32) {
    let offset = y * stride + x;
    if x < stride && offset < fb_pixels {
        unsafe { core::ptr::write_volatile(fb.add(offset), color); }
    }
}

fn clear_region(fb: *mut u32, stride: usize, fb_pixels: usize, w: usize, h: usize) {
    for y in 4..h {
        for x in 0..w {
            put_pixel(fb, stride, fb_pixels, x, y, DARK_SLATE);
        }
    }
}

/// Sequential framebuffer writer with a single cursor (`cursor_x` / `cursor_y`).
/// Every output path goes through `write_str` / `write_u64` / `write_line`,
/// so nothing ever resets `cursor_x` mid-line or overlaps existing text.
struct Screen {
    fb: *mut u32,
    stride: usize,
    fb_pixels: usize,
    w: usize,
    h: usize,
    cursor_x: usize,
    cursor_y: usize,
}

impl Screen {
    fn new(fb: *mut u32, stride: usize, fb_pixels: usize, w: usize, h: usize) -> Self {
        Self { fb, stride, fb_pixels, w, h, cursor_x: 0, cursor_y: 4 }
    }

    fn clear_cell(&self, x: usize, y: usize) {
        for dy in 0..CELL_H {
            for dx in 0..CELL_W {
                put_pixel(self.fb, self.stride, self.fb_pixels, x + dx, y + dy, DARK_SLATE);
            }
        }
    }

    fn newline(&mut self) {
        self.cursor_x = 0;
        self.cursor_y += CELL_H;
        if self.cursor_y + CELL_H > self.h {
            clear_region(self.fb, self.stride, self.fb_pixels, self.w, self.h);
            self.cursor_y = 4;
        }
    }

    fn maybe_wrap(&mut self) {
        if self.cursor_x + CELL_W > self.w {
            self.newline();
        }
    }

    /// Draw one glyph at the cursor, clearing its cell first so old glyphs
    /// never mix with new ones, then advance `cursor_x` by the glyph's
    /// actual width (never `.chars()` / `core::fmt`).
    fn write_char(&mut self, c: u8, color: u32) {
        self.maybe_wrap();
        let x = self.cursor_x;
        let y = self.cursor_y;
        self.clear_cell(x, y);
        if let Some(raster) = get_raster(c as char, FontWeight::Regular, RasterHeight::Size16) {
            let rw = raster.width() as usize;
            let rh = raster.height() as usize;
            for py in 0..rh {
                for px in 0..rw {
                    let alpha = raster.raster()[py][px];
                    if alpha == 0 { continue; }
                    put_pixel(self.fb, self.stride, self.fb_pixels, x + px, y + py, color);
                }
            }
            self.cursor_x += rw;
        } else {
            self.cursor_x += CELL_W;
        }
    }

    fn write_str(&mut self, s: &[u8], color: u32) {
        for &b in s {
            if b == b'\n' {
                self.newline();
            } else {
                self.write_char(b, color);
            }
        }
    }

    /// Format an unsigned 64-bit decimal into a local stack buffer and write
    /// it sequentially via `write_str`. No `core::fmt`, no hardcoded `x`.
    fn write_u64(&mut self, mut val: u64, color: u32) {
        let mut buf = [0u8; 20];
        let mut i = buf.len();
        if val == 0 {
            i -= 1;
            buf[i] = b'0';
        } else {
            while val > 0 {
                i -= 1;
                buf[i] = b'0' + (val % 10) as u8;
                val /= 10;
            }
        }
        self.write_str(&buf[i..], color);
    }

    fn write_line(&mut self, s: &[u8], color: u32) {
        self.write_str(s, color);
        self.newline();
    }
}

fn handle_cmd(cmd: &[u8], screen: &mut Screen, boot_info: &'static BootInfo) {
    if cmd == b"help" {
        screen.write_line(b"Commands: help clear mem ticks echo about heaptest", FG);
    } else if cmd == b"clear" {
        clear_region(screen.fb, screen.stride, screen.fb_pixels, screen.w, screen.h);
        screen.cursor_x = 0;
        screen.cursor_y = 4;
    } else if cmd == b"mem" {
        screen.write_line(b"Framebuffer: 1280x800", FG);
        screen.write_line(b"Kernel: 0x100000", FG);
        screen.write_str(b"Memory regions: ", FG);
        screen.write_u64((boot_info.memory_map_len / boot_info.descriptor_size) as u64, FG);
        screen.newline();
        screen.write_str(b"Total usable RAM: ", FG);
        screen.write_u64(crate::memory::total_usable_bytes() / (1024 * 1024), FG);
        screen.write_str(b" MiB", FG);
        screen.newline();
        screen.write_str(b"Kernel heap: 1 MiB, used: ", FG);
        screen.write_u64(crate::allocator::heap_used(), FG);
        screen.write_str(b" bytes", FG);
        screen.newline();
    } else if cmd == b"heaptest" {
        let mut v: Vec<u64> = Vec::new();
        v.push(0xDEAD_BEEF_CAFE_BABE);
        v.push(12345);
        let vlen = v.len() as u64;
        let mut s: String = String::from("heap-ok");
        s.push_str("-test");
        let slen = s.len() as u64;
        let hused = crate::allocator::heap_used();
        screen.write_str(b"heaptest: vec=", FG);
        screen.write_u64(vlen, FG);
        screen.newline();
        screen.write_str(b"str=", FG);
        screen.write_u64(slen, FG);
        screen.newline();
        screen.write_str(b"heap used: ", FG);
        screen.write_u64(hused, FG);
        screen.newline();
        drop(v);
        drop(s);
        let hused2 = crate::allocator::heap_used();
        screen.write_str(b"after drop: ", FG);
        screen.write_u64(hused2, FG);
        screen.newline();
    } else if cmd == b"ticks" {
        screen.write_str(b"ticks: ", FG);
        screen.write_u64(crate::idt::ticks(), FG);
        screen.newline();
    } else if cmd == b"about" {
        screen.write_line(b"RustOS x86_64 v0.1 (no_std custom UEFI kernel)", FG);
    } else if cmd.starts_with(b"echo ") {
        screen.write_str(&cmd[5..], FG);
        screen.newline();
    } else if cmd.is_empty() {
        // nothing
    } else {
        screen.write_line(b"Unknown command", FG);
    }
}

pub fn run(boot_info: &'static BootInfo) -> ! {
    let fb = boot_info.framebuffer_addr as *mut u32;
    let stride = boot_info.pixels_per_scan_line as usize;
    let fb_pixels = boot_info.framebuffer_size / 4;
    let w = boot_info.width as usize;
    let h = boot_info.height as usize;

    // clear screen (below accent bar)
    for y in 4..h {
        for x in 0..w {
            put_pixel(fb, stride, fb_pixels, x, y, DARK_SLATE);
        }
    }

    let mut screen = Screen::new(fb, stride, fb_pixels, w, h);

    let mut line_buf = [0u8; 128];
    let mut line_len = 0usize;

    // initial prompt
    screen.write_str(b"rustos> ", PROMPT);

    loop {
        if let Some(k) = crate::idt::pop_key() {
            match k {
                b'\n' => {
                    let cmd = &line_buf[..line_len];
                    screen.newline();
                    handle_cmd(cmd, &mut screen, boot_info);
                    // new prompt on the current output line
                    screen.write_str(b"rustos> ", PROMPT);
                    line_len = 0;
                }
                0x08 => {
                    if line_len > 0 {
                        line_len -= 1;
                        if screen.cursor_x >= CELL_W {
                            screen.cursor_x -= CELL_W;
                        }
                        screen.clear_cell(screen.cursor_x, screen.cursor_y);
                    }
                }
                c if c >= 0x20 && c <= 0x7E => {
                    if line_len < line_buf.len() {
                        line_buf[line_len] = c;
                        line_len += 1;
                        screen.write_char(c, FG);
                    }
                }
                _ => {}
            }
        }
        unsafe { core::arch::asm!("hlt", options(nomem, nostack)); }
    }
}
