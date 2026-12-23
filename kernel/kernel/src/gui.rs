#![allow(dead_code)]

use boot_info::BootInfo;
use noto_sans_mono_bitmap::{get_raster, FontWeight, RasterHeight, RasterizedChar};

use crate::idt;
use crate::mouse;
use crate::memory;
use crate::paging;
use crate::ramfs;
use crate::task;

// Palette (stored as u32 0x00RRGGBB, written straight to the linear BGR fb).
const BG_TOP: u32 = 0x000F_172A;
const BG_BOT: u32 = 0x0011_1827;
const BAR: u32 = 0x001E_293B;
const BAR_EDGE: u32 = 0x0033_4155;
const WINDOW_BG: u32 = 0x000F_172A;
const WINDOW_BORDER: u32 = 0x0033_4155;
const TITLE_BAR: u32 = 0x001E_293B;
const WHITE: u32 = 0x00FF_FFFF;
const MUTED: u32 = 0x0094_A3B8;
const ORANGE: u32 = 0x00F9_7316;
const DOT_GRAY: u32 = 0x0064_748B;
const DOCK_BG: u32 = 0x001E_293B;
const DOCK_BORDER: u32 = 0x0033_4155;
const EXIT_CLEAR: u32 = 0x0011_1418;

const BAR_H: usize = 44;
const TITLE_H: usize = 34;

fn channel(c: u32, shift: usize) -> u32 {
    (c >> shift) & 0xFF
}

fn lerp_color(a: u32, b: u32, t: u32) -> u32 {
    let inv = 256u32 - t;
    let ar = channel(a, 16);
    let ag = channel(a, 8);
    let ab = channel(a, 0);
    let br = channel(b, 16);
    let bg = channel(b, 8);
    let bb = channel(b, 0);
    let r = (ar * inv + br * t) / 256;
    let g = (ag * inv + bg * t) / 256;
    let bb2 = (ab * inv + bb * t) / 256;
    (r << 16) | (g << 8) | bb2
}

fn put_pixel(fb: *mut u32, stride: usize, fb_pixels: usize, x: usize, y: usize, color: u32) {
    let offset = y * stride + x;
    if x < stride && offset < fb_pixels {
        unsafe {
            core::ptr::write_volatile(fb.add(offset), color);
        }
    }
}

fn fill_rect(fb: *mut u32, stride: usize, fb_pixels: usize, x: usize, y: usize, w: usize, h: usize, color: u32) {
    let mut dy = 0;
    while dy < h {
        let mut dx = 0;
        while dx < w {
            put_pixel(fb, stride, fb_pixels, x + dx, y + dy, color);
            dx += 1;
        }
        dy += 1;
    }
}

fn draw_border(fb: *mut u32, stride: usize, fb_pixels: usize, x: usize, y: usize, w: usize, h: usize, color: u32) {
    let bottom = y + h.saturating_sub(1);
    let right = x + w.saturating_sub(1);
    let mut dx = 0;
    while dx < w {
        put_pixel(fb, stride, fb_pixels, x + dx, y, color);
        put_pixel(fb, stride, fb_pixels, x + dx, bottom, color);
        dx += 1;
    }
    let mut dy = 0;
    while dy < h {
        put_pixel(fb, stride, fb_pixels, x, y + dy, color);
        put_pixel(fb, stride, fb_pixels, right, y + dy, color);
        dy += 1;
    }
}

fn measure_text_width(s: &[u8], weight: FontWeight, size: RasterHeight) -> usize {
    let mut width = 0;
    for &b in s {
        if let Some(raster) = lookup_glyph(b, weight, size) {
            width += raster.width() as usize;
        } else {
            width += 8;
        }
    }
    width
}

#[inline(never)]
fn lookup_glyph(b: u8, weight: FontWeight, height: RasterHeight) -> Option<RasterizedChar> {
    get_raster(b as char, weight, height)
}

fn alpha_blend(fg: u32, alpha: u32, bg: u32) -> u32 {
    let inv = 255u32 - alpha;
    let fg_b = channel(fg, 0);
    let fg_g = channel(fg, 8);
    let fg_r = channel(fg, 16);
    let bg_b = channel(bg, 0);
    let bg_g = channel(bg, 8);
    let bg_r = channel(bg, 16);
    let out_b = (bg_b * inv + fg_b * alpha) / 255;
    let out_g = (bg_g * inv + fg_g * alpha) / 255;
    let out_r = (bg_r * inv + fg_r * alpha) / 255;
    (out_r << 16) | (out_g << 8) | out_b
}

fn draw_text(
    fb: *mut u32,
    stride: usize,
    fb_pixels: usize,
    s: &[u8],
    mut x: usize,
    y: usize,
    fg: u32,
    weight: FontWeight,
    size: RasterHeight,
) -> usize {
    for &b in s {
        if let Some(raster) = lookup_glyph(b, weight, size) {
            let rw = raster.width() as usize;
            let rh = raster.height() as usize;
            let mut py = 0;
            while py < rh {
                let mut px = 0;
                while px < rw {
                    let alpha = raster.raster()[py][px] as u32;
                    if alpha != 0 {
                        let offset = (y + py) * stride + (x + px);
                        if offset < fb_pixels {
                            let bg = unsafe { core::ptr::read_volatile(fb.add(offset)) };
                            unsafe {
                                core::ptr::write_volatile(fb.add(offset), alpha_blend(fg, alpha, bg));
                            }
                        }
                    }
                    px += 1;
                }
                py += 1;
            }
            x += rw;
        } else {
            x += 8;
        }
    }
    x
}

fn write_dec(mut v: u64, buf: &mut [u8; 24]) -> &[u8] {
    let mut i = buf.len();
    if v == 0 {
        i -= 1;
        buf[i] = b'0';
    } else {
        while v > 0 {
            i -= 1;
            buf[i] = b'0' + (v % 10) as u8;
            v /= 10;
        }
    }
    &buf[i..]
}

fn write_hex(mut v: u64, buf: &mut [u8; 24]) -> &[u8] {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut i = buf.len();
    if v == 0 {
        i -= 1;
        buf[i] = b'0';
    } else {
        while v > 0 {
            i -= 1;
            buf[i] = HEX[(v & 0xF) as usize];
            v >>= 4;
        }
    }
    &buf[i..]
}

fn push_bytes(dst: &mut [u8], len: &mut usize, src: &[u8]) {
    if *len + src.len() > dst.len() {
        return;
    }
    let mut i = 0;
    while i < src.len() {
        dst[*len] = src[i];
        *len += 1;
        i += 1;
    }
}

/// Exit the GUI when the key ring yields `ESC` (`0x1B`), `q`, or `Q`.
fn exit_requested() -> bool {
    match idt::pop_key() {
        Some(c) if c == 0x1B || c == b'q' || c == b'Q' => true,
        _ => false,
    }
}

fn draw_window(
    fb: *mut u32,
    stride: usize,
    fb_pixels: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    title: &[u8],
) {
    fill_rect(fb, stride, fb_pixels, x, y, w, h, WINDOW_BG);
    fill_rect(fb, stride, fb_pixels, x, y, w, TITLE_H, TITLE_BAR);
    draw_border(fb, stride, fb_pixels, x, y, w, h, WINDOW_BORDER);
    // close/dot accents (#F97316 close dot, gray dots).
    let dot_y = y + TITLE_H / 2 - 3;
    let mut dx = x + w - 46;
    fill_rect(fb, stride, fb_pixels, dx, dot_y, 7, 7, ORANGE);
    dx += 10;
    fill_rect(fb, stride, fb_pixels, dx, dot_y, 7, 7, DOT_GRAY);
    dx += 10;
    fill_rect(fb, stride, fb_pixels, dx, dot_y, 7, 7, DOT_GRAY);
    draw_text(fb, stride, fb_pixels, title, x + 18, y + 9, WHITE, FontWeight::Bold, RasterHeight::Size16);
}

fn draw_text_lines(
    fb: *mut u32,
    stride: usize,
    fb_pixels: usize,
    x: usize,
    mut y: usize,
    lines: &[&[u8]],
    color: u32,
    line_h: usize,
) {
    for line in lines {
        draw_text(fb, stride, fb_pixels, line, x, y, color, FontWeight::Regular, RasterHeight::Size16);
        y += line_h;
    }
}

fn draw_sys_info_window(
    fb: *mut u32,
    stride: usize,
    fb_pixels: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    ticks: u64,
) {
    draw_window(fb, stride, fb_pixels, x, y, w, h, b"System Info");

    let mut buf = [0u8; 24];
    let ram_mib = memory::total_usable_bytes() / (1024 * 1024);
    let cr3 = paging::cr3();
    let ntasks = task::tasks().len() as u64;
    let preempt = task::is_preempt_enabled();

    let mut l = [0u8; 48];
    let mut n = 0usize;
    push_bytes(&mut l, &mut n, b"RAM: ");
    push_bytes(&mut l, &mut n, write_dec(ram_mib, &mut buf));
    push_bytes(&mut l, &mut n, b" MiB");
    let _ = draw_text(fb, stride, fb_pixels, &l[..n], x + 24, y + TITLE_H + 16, MUTED, FontWeight::Regular, RasterHeight::Size16);

    n = 0;
    push_bytes(&mut l, &mut n, b"CR3: 0x");
    push_bytes(&mut l, &mut n, write_hex(cr3, &mut buf));
    draw_text(fb, stride, fb_pixels, &l[..n], x + 24, y + TITLE_H + 16 + 22, MUTED, FontWeight::Regular, RasterHeight::Size16);

    n = 0;
    push_bytes(&mut l, &mut n, b"tasks: ");
    push_bytes(&mut l, &mut n, write_dec(ntasks, &mut buf));
    draw_text(fb, stride, fb_pixels, &l[..n], x + 24, y + TITLE_H + 16 + 44, MUTED, FontWeight::Regular, RasterHeight::Size16);

    n = 0;
    push_bytes(&mut l, &mut n, b"sched: ");
    push_bytes(&mut l, &mut n, if preempt { b"on" } else { b"off" });
    draw_text(fb, stride, fb_pixels, &l[..n], x + 24, y + TITLE_H + 16 + 66, MUTED, FontWeight::Regular, RasterHeight::Size16);

    n = 0;
    push_bytes(&mut l, &mut n, b"uptime: ");
    push_bytes(&mut l, &mut n, write_dec(ticks, &mut buf));
    push_bytes(&mut l, &mut n, b" ticks");
    draw_text(fb, stride, fb_pixels, &l[..n], x + 24, y + TITLE_H + 16 + 88, MUTED, FontWeight::Regular, RasterHeight::Size16);
}

fn draw_files_window(
    fb: *mut u32,
    stride: usize,
    fb_pixels: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) {
    draw_window(fb, stride, fb_pixels, x, y, w, h, b"Files");

    let files = ramfs::file_list();
    let mut buf = [0u8; 24];
    let mut l = [0u8; 64];
    let mut n = 0usize;
    push_bytes(&mut l, &mut n, b"ramfs entries:");
    draw_text(fb, stride, fb_pixels, &l[..n], x + 24, y + TITLE_H + 16, MUTED, FontWeight::Regular, RasterHeight::Size16);

    let mut row = 0;
    for f in files.iter() {
        if row >= 7 {
            break;
        }
        n = 0;
        push_bytes(&mut l, &mut n, &f.name);
        push_bytes(&mut l, &mut n, b"  (");
        push_bytes(&mut l, &mut n, write_dec(f.content.len() as u64, &mut buf));
        push_bytes(&mut l, &mut n, b" bytes)");
        draw_text(fb, stride, fb_pixels, &l[..n], x + 24, y + TITLE_H + 16 + (row + 1) * 20, MUTED, FontWeight::Regular, RasterHeight::Size16);
        row += 1;
    }
}

fn draw_dock(fb: *mut u32, stride: usize, fb_pixels: usize, w: usize, h: usize) {
    const TILE_W: usize = 100;
    const TILE_H: usize = 90;
    const GAP: usize = 20;
    let total = 3 * TILE_W + 2 * GAP;
    let mut dx = if w > total { (w - total) / 2 } else { 0 };
    let dy = h - 130;

    let items: [(&[u8], &[u8]); 3] = [(b"$", b"Shell"), (b"@", b"Files"), (b"#", b"Sys")];
    for &(icon, label) in items.iter() {
        fill_rect(fb, stride, fb_pixels, dx, dy, TILE_W, TILE_H, DOCK_BG);
        draw_border(fb, stride, fb_pixels, dx, dy, TILE_W, TILE_H, DOCK_BORDER);
        let iw = measure_text_width(icon, FontWeight::Bold, RasterHeight::Size24);
        draw_text(fb, stride, fb_pixels, icon, dx + (TILE_W - iw) / 2, dy + 20, WHITE, FontWeight::Bold, RasterHeight::Size24);
        let lw = measure_text_width(label, FontWeight::Regular, RasterHeight::Size16);
        draw_text(fb, stride, fb_pixels, label, dx + (TILE_W - lw) / 2, dy + TILE_H - 22, MUTED, FontWeight::Regular, RasterHeight::Size16);
        dx += TILE_W + GAP;
    }
}

fn draw_desktop(fb: *mut u32, stride: usize, fb_pixels: usize, w: usize, h: usize, ticks: u64, show_sys: bool, show_files: bool) {
    fill_rect(fb, stride, fb_pixels, 0, 0, w, h, 0x000F_172A);
    // top bar: dark strip with "RustOS" left, live uptime right.
    fill_rect(fb, stride, fb_pixels, 0, 0, w, BAR_H, BAR);
    fill_rect(fb, stride, fb_pixels, 0, BAR_H, w, 2, BAR_EDGE);

    draw_text(fb, stride, fb_pixels, b"RustOS", 20, 14, WHITE, FontWeight::Bold, RasterHeight::Size16);

    let mut buf = [0u8; 24];
    let mut up = [0u8; 32];
    let mut n = 0usize;
    push_bytes(&mut up, &mut n, b"uptime: ");
    push_bytes(&mut up, &mut n, write_dec(ticks, &mut buf));
    push_bytes(&mut up, &mut n, b" ticks");
    let up_w = measure_text_width(&up[..n], FontWeight::Regular, RasterHeight::Size16);
    let up_x = if w > up_w + 20 { w - up_w - 20 } else { 0 };
    draw_text(fb, stride, fb_pixels, &up[..n], up_x, 14, MUTED, FontWeight::Regular, RasterHeight::Size16);

    if show_sys { draw_sys_info_window(fb, stride, fb_pixels, 120, 100, 470, 190, ticks); }
    if show_files { draw_files_window(fb, stride, fb_pixels, 620, 100, 540, 190); }
    draw_dock(fb, stride, fb_pixels, w, h);

    draw_text(fb, stride, fb_pixels, b"ESC/q: shell", w - 150, h - 26, MUTED, FontWeight::Regular, RasterHeight::Size16);
}

const CUR_W: usize = 10;
const CUR_H: usize = 14;
static CURSOR_BMP: [u8; CUR_W * CUR_H] = [
    1,0,0,0,0,0,0,0,0,0,
    1,1,0,0,0,0,0,0,0,0,
    1,1,1,0,0,0,0,0,0,0,
    1,1,1,1,0,0,0,0,0,0,
    1,1,1,1,1,0,0,0,0,0,
    1,1,1,1,1,1,0,0,0,0,
    1,1,1,1,1,1,1,0,0,0,
    1,1,1,1,1,1,1,1,0,0,
    1,1,1,1,1,1,1,1,1,0,
    1,1,1,1,1,1,0,0,0,0,
    1,1,0,1,1,0,0,0,0,0,
    1,0,0,0,1,1,0,0,0,0,
    0,0,0,0,0,1,1,0,0,0,
    0,0,0,0,0,0,1,0,0,0,
];

fn save_patch(fb: *mut u32, stride: usize, fb_pixels: usize, x: usize, y: usize, w: usize, h: usize, saved: &mut [u32]) {
    let mut row = 0;
    while row < CUR_H {
        let mut col = 0;
        while col < CUR_W {
            let px = x + col;
            let py = y + row;
            let idx = row * CUR_W + col;
            if px < w && py < h {
                saved[idx] = unsafe { *fb.add(py * stride + px) };
            } else { saved[idx] = 0; }
            col += 1;
        }
        row += 1;
    }
}

fn restore_patch(fb: *mut u32, stride: usize, fb_pixels: usize, x: usize, y: usize, w: usize, h: usize, saved: &[u32]) {
    let mut row = 0;
    while row < CUR_H {
        let mut col = 0;
        while col < CUR_W {
            let px = x + col;
            let py = y + row;
            if px < w && py < h {
                put_pixel(fb, stride, fb_pixels, px, py, saved[row * CUR_W + col]);
            }
            col += 1;
        }
        row += 1;
    }
}

fn draw_cursor(fb: *mut u32, stride: usize, fb_pixels: usize, x: usize, y: usize, w: usize, h: usize) {
    let mut i = 0;
    while i < CUR_W * CUR_H {
        if CURSOR_BMP[i] == 1 {
            let col = i % CUR_W;
            let row = i / CUR_W;
            let px = x + col;
            let py = y + row;
            if px < w && py < h {
                put_pixel(fb, stride, fb_pixels, px, py, 0x00F8FAFC);
            }
        }
        i += 1;
    }
}
static mut BACKBUF: [u32; 1280 * 800] = [0; 1280 * 800];
pub fn desktop(boot_info: &'static BootInfo) {
    let fb = boot_info.framebuffer_addr as *mut u32;
    let stride = boot_info.pixels_per_scan_line as usize;
    let fb_pixels = boot_info.framebuffer_size / 4;
    let w = boot_info.width as usize;
    let h = boot_info.height as usize;
    let back = unsafe { BACKBUF.as_mut_ptr() };

    // Background gradient (drawn once; windows redraw over it each frame).
    let band = 8usize;
    let mut by = 0usize;
    while by < h {
        let t = ((by as u32) * 256 / h.max(1) as u32).min(255);
        let bh = band.min(h - by);
        fill_rect(fb, stride, fb_pixels, 0, by, w, bh, lerp_color(BG_TOP, BG_BOT, t));
        by += band;
    }

    let mut last_ticks = idt::ticks();
    let mut redraw = true;
    let mut show_sys = true;
    let mut show_files = true;
    let (px0, py0, _, _) = mouse::state();
    let mut prev_x = px0 as usize;
    let mut prev_y = py0 as usize;
    let mut saved: [u32; CUR_W * CUR_H] = [0; CUR_W * CUR_H];
    save_patch(fb, stride, fb_pixels, prev_x, prev_y, w, h, &mut saved);
    draw_cursor(fb, stride, fb_pixels, prev_x, prev_y, w, h);
    let mut last_mx: i32 = -1;
    let mut last_my: i32 = -1;

    'gui: loop {
        if exit_requested() {
            break 'gui;
        }
        let (mx, my, left_edge, _) = mouse::state();
        if mx != last_mx || my != last_my { last_mx = mx; last_my = my; redraw = true; }
        if left_edge {
            // dock tiles geometry
            const TILE_W: usize = 100;
            const TILE_H: usize = 90;
            const GAP: usize = 20;
            let total = 3 * TILE_W + 2 * GAP;
            let mut dx = if w > total { (w - total) / 2 } else { 0 };
            let dy = h as i32 - 130;
            // Shell tile
            if mx >= dx as i32 && mx < (dx + TILE_W) as i32 && my >= dy && my < dy + TILE_H as i32 {
                break 'gui;
            }
            dx += TILE_W + GAP;
            // Files tile
            if mx >= dx as i32 && mx < (dx + TILE_W) as i32 && my >= dy && my < dy + TILE_H as i32 {
                show_files = !show_files;
                redraw = true;
            }
            dx += TILE_W + GAP;
            // Sys tile
            if mx >= dx as i32 && mx < (dx + TILE_W) as i32 && my >= dy && my < dy + TILE_H as i32 {
                show_sys = !show_sys;
                redraw = true;
            }
            // close dots: sys window
            if show_sys {
                let cx = 120usize + 470 - 46;
                let cy = 100usize + TITLE_H / 2 - 3;
                if mx >= cx as i32 && mx < (cx + 7) as i32 && my >= cy as i32 && my < (cy + 7) as i32 {
                    show_sys = false; redraw = true;
                }
            }
            if show_files {
                let cx = 620usize + 540 - 46;
                let cy = 100usize + TITLE_H / 2 - 3;
                if mx >= cx as i32 && mx < (cx + 7) as i32 && my >= cy as i32 && my < (cy + 7) as i32 {
                    show_files = false; redraw = true;
                }
            }
        }
        let now = idt::ticks();
        if mx as usize != prev_x || my as usize != prev_y {
            let nx = mx as usize; let ny = my as usize;
            prev_x = nx; prev_y = ny;
            redraw = true;
        }
        if now != last_ticks || redraw {
            last_ticks = now;
            redraw = false;
            draw_desktop(back, stride, fb_pixels, w, h, now, show_sys, show_files);
            let cx = prev_x; let cy = prev_y;
            if cx < w && cy < h { draw_cursor(back, stride, fb_pixels, cx, cy, w, h); }
            // copy
            let mut row = 0;
            while row < h {
                unsafe { core::ptr::copy_nonoverlapping(back.add(row * w), fb.add(row * stride), w); }
                row += 1;
            }
        }
        task::yield_now();
        unsafe { core::arch::asm!("hlt", options(nomem, nostack)); }
    }

    // Clear the screen back to #111418 and return control to the text shell.
    let mut y = 0usize;
    while y < h {
        let mut x = 0usize;
        while x < w {
            put_pixel(fb, stride, fb_pixels, x, y, EXIT_CLEAR);
            x += 1;
        }
        y += 1;
    }
}
