#![allow(dead_code)]

use boot_info::BootInfo;
use noto_sans_mono_bitmap::{get_raster, FontWeight, RasterHeight};

const DARK_SLATE: u32 = 0x0011_1418;
const ORANGE: u32 = 0x00F9_7316;
const FG: u32 = 0x00E2_E8F0;
const PROMPT: u32 = 0x00F9_7316;

const CELL_W: usize = 8;
const CELL_H: usize = 16;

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

    let cols = w / CELL_W;
    let rows = (h - 4) / CELL_H;
    let mut cx: usize = 0;
    let mut cy: usize = 0;
    // prompt
    let prompt = b"rustos> ";
    // draw prompt
    draw_str(fb, stride, fb_pixels, prompt, 0, 4, PROMPT);
    cx = prompt.len();

    let mut line_buf = [0u8; 128];
    let mut line_len = 0usize;

    loop {
        if let Some(k) = crate::idt::pop_key() {
            match k {
                b'\n' => {
                    // execute
                    let cmd = &line_buf[..line_len];
                    // newline
                    cy += 1;
                    cx = 0;
                    if cy >= rows { cy = 0; clear_region(fb, stride, fb_pixels, w, h); }
                    // handle command
                    handle_cmd(cmd, fb, stride, fb_pixels, w, h, &mut cx, &mut cy, boot_info);
                    // new prompt
                    draw_str(fb, stride, fb_pixels, b"rustos> ", cx * CELL_W, 4 + cy * CELL_H, PROMPT);
                    cx = 8;
                    line_len = 0;
                }
                0x08 => {
                    if line_len > 0 && cx > 8 {
                        line_len -= 1;
                        cx -= 1;
                        // erase cell
                        for dy in 0..CELL_H {
                            for dx in 0..CELL_W {
                                put_pixel(fb, stride, fb_pixels, cx * CELL_W + dx, 4 + cy * CELL_H + dy, DARK_SLATE);
                            }
                        }
                    }
                }
                c if c >= 0x20 && c <= 0x7E => {
                    if line_len < line_buf.len() && cx < cols {
                        line_buf[line_len] = c;
                        line_len += 1;
                        // draw char
                        draw_char(fb, stride, fb_pixels, c, cx * CELL_W, 4 + cy * CELL_H, FG);
                        cx += 1;
                    }
                }
                _ => {}
            }
        }
        unsafe { core::arch::asm!("hlt", options(nomem, nostack)); }
    }
}

fn clear_region(fb: *mut u32, stride: usize, fb_pixels: usize, w: usize, h: usize) {
    for y in 4..h {
        for x in 0..w {
            put_pixel(fb, stride, fb_pixels, x, y, DARK_SLATE);
        }
    }
}

fn handle_cmd(cmd: &[u8], fb: *mut u32, stride: usize, fb_pixels: usize, _w: usize, _h: usize, cx: &mut usize, cy: &mut usize, boot_info: &'static BootInfo) {
    let base_x = 0usize;
    let base_y = 4 + *cy * CELL_H;
    if cmd == b"help" {
        draw_str(fb, stride, fb_pixels, b"Commands: help clear mem ticks echo about", base_x, base_y, FG);
        *cy += 1;
    } else if cmd == b"clear" {
        clear_region(fb, stride, fb_pixels, _w, _h);
        *cy = 0;
        *cx = 0;
    } else if cmd == b"mem" {
        draw_str(fb, stride, fb_pixels, b"Framebuffer: 1280x800", base_x, base_y, FG);
        *cy += 1;
        draw_str(fb, stride, fb_pixels, b"Kernel: 0x100000", base_x, 4 + *cy * CELL_H, FG);
        *cy += 1;
        let rc = (boot_info.memory_map_len / boot_info.descriptor_size) as u64;
        // print region count
        let mut buf = [0u8; 16];
        let mut i = buf.len();
        let mut v = rc;
        if v == 0 { i -= 1; buf[i] = b'0'; }
        else { while v > 0 { i -= 1; buf[i] = b'0' + (v % 10) as u8; v /= 10; } }
        let s = &buf[i..];
        let mut out = [0u8; 32];
        // build "Memory regions: N"
        let prefix = b"Memory regions: ";
        for (j, &b) in prefix.iter().enumerate() { out[j] = b; }
        for (j, &b) in s.iter().enumerate() { out[prefix.len() + j] = b; }
        let total = prefix.len() + s.len();
        draw_bytes(fb, stride, fb_pixels, &out[..total], base_x, 4 + *cy * CELL_H, FG);
        *cy += 1;
    } else if cmd == b"ticks" {
        let t = crate::idt::ticks();
        let mut buf = [0u8; 16];
        let mut i = buf.len();
        let mut v = t;
        if v == 0 { i -= 1; buf[i] = b'0'; }
        else { while v > 0 { i -= 1; buf[i] = b'0' + (v % 10) as u8; v /= 10; } }
        let s = &buf[i..];
        let mut out = [0u8; 32];
        let prefix = b"ticks: ";
        for (j, &b) in prefix.iter().enumerate() { out[j] = b; }
        for (j, &b) in s.iter().enumerate() { out[prefix.len() + j] = b; }
        let total = prefix.len() + s.len();
        draw_bytes(fb, stride, fb_pixels, &out[..total], base_x, base_y, FG);
        *cy += 1;
    } else if cmd == b"about" {
        draw_str(fb, stride, fb_pixels, b"RustOS x86_64 v0.1 (no_std custom UEFI kernel)", base_x, base_y, FG);
        *cy += 1;
    } else if cmd.starts_with(b"echo ") {
        let text = &cmd[5..];
        draw_bytes(fb, stride, fb_pixels, text, base_x, base_y, FG);
        *cy += 1;
    } else if cmd.is_empty() {
        // nothing
    } else {
        draw_str(fb, stride, fb_pixels, b"Unknown command", base_x, base_y, FG);
        *cy += 1;
    }
}

fn put_pixel(fb: *mut u32, stride: usize, fb_pixels: usize, x: usize, y: usize, color: u32) {
    let offset = y * stride + x;
    if offset < fb_pixels {
        unsafe { core::ptr::write_volatile(fb.add(offset), color); }
    }
}

fn draw_char(fb: *mut u32, stride: usize, fb_pixels: usize, c: u8, x: usize, y: usize, color: u32) {
    if let Some(raster) = get_raster(c as char, FontWeight::Regular, RasterHeight::Size16) {
        let rw = raster.width() as usize;
        let rh = raster.height() as usize;
        for py in 0..rh {
            for px in 0..rw {
                let alpha = raster.raster()[py][px];
                if alpha == 0 { continue; }
                // simple: blend
                let offset = (y + py) * stride + (x + px);
                if offset < fb_pixels {
                    unsafe { core::ptr::write_volatile(fb.add(offset), color); }
                }
            }
        }
    }
}

fn draw_str(fb: *mut u32, stride: usize, fb_pixels: usize, s: &[u8], x: usize, y: usize, color: u32) {
    let mut cx = x;
    for &b in s {
        draw_char(fb, stride, fb_pixels, b, cx, y, color);
        cx += CELL_W;
    }
}

fn draw_bytes(fb: *mut u32, stride: usize, fb_pixels: usize, s: &[u8], x: usize, y: usize, color: u32) {
    draw_str(fb, stride, fb_pixels, s, x, y, color);
}
