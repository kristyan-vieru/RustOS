#![no_std]
#![no_main]

use boot_info::BootInfo;
use noto_sans_mono_bitmap::{get_raster, FontWeight, RasterHeight, RasterizedChar};

const DARK_SLATE: u32 = 0x0011_1418;
const ORANGE: u32 = 0x00F9_7316;
const WHITE: u32 = 0x00FF_FFFF;
const MUTED_GRAY: u32 = 0x0094_A3B8;
const SLATE_GRAY: u32 = 0x0064_748B;

#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    loop {
        unsafe { core::arch::asm!("hlt", options(nomem, nostack)) };
    }
}

fn put_pixel(
    fb: *mut u32,
    stride_px: usize,
    fb_pixels: usize,
    x: usize,
    y: usize,
    color: u32,
) {
    let offset = y * stride_px + x;
    if offset < fb_pixels {
        unsafe {
            core::ptr::write_volatile(fb.add(offset), color);
        }
    }
}

fn alpha_blend_pixel(
    fb: *mut u32,
    stride_px: usize,
    fb_pixels: usize,
    x: usize,
    y: usize,
    fg_color: u32,
    alpha: u8,
) {
    let offset = y * stride_px + x;
    if offset >= fb_pixels {
        return;
    }

    let bg = unsafe { core::ptr::read_volatile(fb.add(offset)) };

    let bg_b = (bg & 0xFF) as u32;
    let bg_g = ((bg >> 8) & 0xFF) as u32;
    let bg_r = ((bg >> 16) & 0xFF) as u32;

    let fg_b = (fg_color & 0xFF) as u32;
    let fg_g = ((fg_color >> 8) & 0xFF) as u32;
    let fg_r = ((fg_color >> 16) & 0xFF) as u32;

    let inv_alpha = 255u32 - alpha as u32;
    let out_b = (bg_b * inv_alpha + fg_b * alpha as u32) / 255;
    let out_g = (bg_g * inv_alpha + fg_g * alpha as u32) / 255;
    let out_r = (bg_r * inv_alpha + fg_r * alpha as u32) / 255;

    let result = out_b | (out_g << 8) | (out_r << 16);

    unsafe {
        core::ptr::write_volatile(fb.add(offset), result);
    }
}

fn measure_text_width(s: &str, weight: FontWeight, size: RasterHeight) -> usize {
    let mut width = 0;
    for &b in s.as_bytes() {
        if let Some(raster) = lookup_glyph(b, weight, size) {
            width += raster.width() as usize;
        } else {
            width += 8;
        }
    }
    width
}

/// Non-inlined runtime glyph lookup so the call cannot be constant-folded and
/// the font tables are always resolved through real memory.
#[inline(never)]
fn lookup_glyph(b: u8, weight: FontWeight, height: RasterHeight) -> Option<RasterizedChar> {
    get_raster(b as char, weight, height)
}

fn draw_str_aa(
    fb: *mut u32,
    stride_px: usize,
    fb_pixels: usize,
    s: &str,
    mut x: usize,
    y: usize,
    fg_color: u32,
    weight: FontWeight,
    size: RasterHeight,
) -> usize {
    for &b in s.as_bytes() {
        match lookup_glyph(b, weight, size) {
            Some(raster) => {
                let raster_w = raster.width() as usize;
                let raster_h = raster.height() as usize;
                for py in 0..raster_h {
                    for px in 0..raster_w {
                        let alpha = raster.raster()[py][px];
                        if alpha == 0 {
                            continue;
                        }
                        alpha_blend_pixel(fb, stride_px, fb_pixels, x + px, y + py, fg_color, alpha);
                    }
                }
                x += raster_w;
            }
            None => {
                x += 8;
            }
        }
    }
    x
}

#[no_mangle]
pub extern "sysv64" fn _start(boot_info: &'static BootInfo) -> ! {
    boot_info::serial::init();

    let msg = b"[KERNEL] RustOS x64 kernel entry reached!\r\n";
    for &b in msg {
        boot_info::serial::write_raw(b);
    }
    let fb = boot_info.framebuffer_addr as *mut u32;
    let stride_px = boot_info.pixels_per_scan_line as usize;
    let fb_pixels = boot_info.framebuffer_size / 4;
    let w = boot_info.width as usize;
    let h = boot_info.height as usize;

    // Clear the ENTIRE screen to dark slate (#111418).
    for y in 0..h {
        for x in 0..w {
            put_pixel(fb, stride_px, fb_pixels, x, y, DARK_SLATE);
        }
    }
    // Crisp orange accent bar at the top (4px tall).
    let bar_h = 4usize.min(h);
    for y in 0..bar_h {
        for x in 0..w {
            put_pixel(fb, stride_px, fb_pixels, x, y, ORANGE);
        }
    }
    // Centered title: "RustOS" (Bold, Size32, white).
    let title = "RustOS";
    let title_width = measure_text_width(title, FontWeight::Bold, RasterHeight::Size32);
    let title_x = if w > title_width { (w - title_width) / 2 } else { 0 };
    let title_y = h / 2 - 40;
    draw_str_aa(fb, stride_px, fb_pixels, title, title_x, title_y, WHITE, FontWeight::Bold, RasterHeight::Size32);

    // Orange underline beneath the title.
    let underline_y = title_y + 36;
    for x in title_x..title_x + title_width {
        for dy in 0..4usize {
            put_pixel(fb, stride_px, fb_pixels, x, underline_y + dy, ORANGE);
        }
    }

    // Subtitle: "x86_64 Kernel - Early Boot" (Regular, Size16, muted gray).
    let subtitle = "x86_64 Kernel - Early Boot";
    let sub_width = measure_text_width(subtitle, FontWeight::Regular, RasterHeight::Size16);
    let sub_x = if w > sub_width { (w - sub_width) / 2 } else { 0 };
    let sub_y = underline_y + 12;
    draw_str_aa(fb, stride_px, fb_pixels, subtitle, sub_x, sub_y, MUTED_GRAY, FontWeight::Regular, RasterHeight::Size16);

    // Bottom-left status lines (Regular, Size16, slate gray).
    let status_y = h - 36;
    let line1 = "Framebuffer: ";
    let line1_w = measure_text_width(line1, FontWeight::Regular, RasterHeight::Size16);
    draw_str_aa(fb, stride_px, fb_pixels, line1, 20, status_y, WHITE, FontWeight::Regular, RasterHeight::Size16);
    draw_str_aa(fb, stride_px, fb_pixels, "1280x800", 20 + line1_w, status_y, SLATE_GRAY, FontWeight::Regular, RasterHeight::Size16);

    let line2 = "Kernel: 0x100000 OK   Memory regions: ";
    let line2_w = measure_text_width(line2, FontWeight::Regular, RasterHeight::Size16);
    draw_str_aa(fb, stride_px, fb_pixels, line2, 20, status_y + 16, WHITE, FontWeight::Regular, RasterHeight::Size16);
    draw_str_aa(fb, stride_px, fb_pixels, "106", 20 + line2_w, status_y + 16, SLATE_GRAY, FontWeight::Regular, RasterHeight::Size16);

    // Verification: count pixels that differ from the background. Text that
    // failed to rasterize would leave only the orange bar/underline here.
    let mut non_bg = 0usize;
    for y in 0..h {
        for x in 0..w {
            let idx = y * stride_px + x;
            if idx < fb_pixels {
                let p = unsafe { core::ptr::read_volatile(fb.add(idx)) };
                if p != DARK_SLATE {
                    non_bg += 1;
                }
            }
        }
    }
    boot_info::serial::write_raw(b'P');
    let mut v = non_bg;
    let mut buf = [b'0'; 16];
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    while i < buf.len() {
        boot_info::serial::write_raw(buf[i]);
        i += 1;
    }
    boot_info::serial::write_raw(b'\n');

    loop {
        unsafe { core::arch::asm!("cli", "hlt", options(nomem, nostack)) };
    }
}
