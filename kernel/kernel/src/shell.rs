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
    line_height: usize,
    cursor_x: usize,
    cursor_y: usize,
}

impl Screen {
    fn new(fb: *mut u32, stride: usize, fb_pixels: usize, w: usize, h: usize) -> Self {
        Self { fb, stride, fb_pixels, w, h, line_height: 30, cursor_x: 16, cursor_y: 24 }
    }

    fn clear_cell(&self, x: usize, y: usize) {
        for dy in 0..self.line_height {
            for dx in 0..CELL_W {
                put_pixel(self.fb, self.stride, self.fb_pixels, x + dx, y + dy, DARK_SLATE);
            }
        }
    }

    fn newline(&mut self) {
        self.cursor_x = 16;
        self.cursor_y += 24 + 6;
        if self.cursor_y + 24 + 6 > self.h {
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
        if let Some(raster) = get_raster(c as char, FontWeight::Regular, RasterHeight::Size24) {
            let rw = raster.width() as usize;
            let rh = raster.height() as usize;
            for py in 0..rh {
                for px in 0..rw {
                    let alpha = raster.raster()[py][px];
                    if alpha == 0 { continue; }
                    let x = self.cursor_x + px;
                    let y = self.cursor_y + py;
                    // blend
                    let bg = DARK_SLATE;
                    let fg = color;
                    let inv = 255u32 - alpha as u32;
                    let bg_b = bg & 0xFF; let bg_g = (bg>>8)&0xFF; let bg_r=(bg>>16)&0xFF;
                    let fg_b = fg & 0xFF; let fg_g = (fg>>8)&0xFF; let fg_r=(fg>>16)&0xFF;
                    let out_b = (bg_b*inv + fg_b*alpha as u32)/255;
                    let out_g = (bg_g*inv + fg_g*alpha as u32)/255;
                    let out_r = (bg_r*inv + fg_r*alpha as u32)/255;
                    let res = out_b | (out_g<<8) | (out_r<<16);
                    put_pixel(self.fb, self.stride, self.fb_pixels, x, y, res);
                }
            }
            self.cursor_x += rw;
        } else {
            self.cursor_x += 8;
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

fn demo_entry() {
    boot_info::serial::write_str("[demo] background task running\r\n");
    loop {
        crate::task::demo_tick();
        crate::task::yield_now();
    }
}

fn handle_cmd(cmd: &[u8], screen: &mut Screen, boot_info: &'static BootInfo) {
    if cmd == b"help" {
        screen.write_line(b"Commands: help clear mem ticks echo about heaptest ls touch write cat rm paging ps spawn preempt lspci gui diskinfo diskread", FG);
    } else if cmd == b"clear" {
        clear_region(screen.fb, screen.stride, screen.fb_pixels, screen.w, screen.h);
        screen.cursor_x = 16;
        screen.cursor_y = 24;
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
    } else if cmd == b"ls" {
        for f in crate::ramfs::file_list() {
            screen.write_str(&f.name, FG);
            screen.write_str(b" (", FG);
            screen.write_u64(f.content.len() as u64, FG);
            screen.write_str(b" bytes)", FG);
            screen.newline();
        }
    } else if cmd.starts_with(b"touch ") {
        let name = &cmd[6..];
        match crate::ramfs::create(name) {
            Ok(()) => screen.write_line(b"created", FG),
            Err(e) => { screen.write_str(e.as_bytes(), FG); screen.newline(); }
        }
    } else if cmd.starts_with(b"write ") {
        let rest = &cmd[6..];
        // split name and text at first space
        let mut split = rest.len();
        for (i, &b) in rest.iter().enumerate() {
            if b == b' ' { split = i; break; }
        }
        if split == rest.len() {
            screen.write_line(b"usage: write <name> <text>", FG);
        } else {
            let name = &rest[..split];
            let text = &rest[split+1..];
            let _ = crate::ramfs::write(name, text);
            screen.write_line(b"ok", FG);
        }
    } else if cmd.starts_with(b"cat ") {
        let name = &cmd[4..];
        match crate::ramfs::read(name) {
            Some(data) => { screen.write_str(data, FG); screen.newline(); }
            None => screen.write_line(b"File not found", FG),
        }
    } else if cmd.starts_with(b"rm ") {
        let name = &cmd[3..];
        match crate::ramfs::remove(name) {
            Ok(()) => screen.write_line(b"removed", FG),
            Err(_) => screen.write_line(b"File not found", FG),
        }
    } else if cmd == b"paging" || cmd == b"vmem" {
        let mut buf = [0u8; 16];
        let mut v = crate::paging::cr3();
        let mut i = buf.len();
        if v == 0 { i -= 1; buf[i] = b'0'; }
        else { while v > 0 { i -= 1; let d = (v & 0xF) as u8; buf[i] = if d < 10 { b'0'+d } else { b'a'+(d-10) }; v >>= 4; } }
        screen.write_str(b"CR3: 0x", FG);
        screen.write_str(&buf[i..], FG);
        screen.newline();
        screen.write_str(b"Page tables allocated: ", FG);
        screen.write_u64(crate::paging::page_tables_allocated(), FG);
        screen.newline();
        screen.write_str(b"Mapped regions: ", FG);
        screen.write_u64(crate::paging::mapped_regions_count(), FG);
        screen.newline();
    } else if cmd == b"ps" {
        for (id, name, state) in crate::task::tasks() {
            screen.write_str(b"  ", FG);
            screen.write_u64(id, FG);
            screen.write_str(b"  ", FG);
            screen.write_str(name, FG);
            screen.write_str(b"  ", FG);
            screen.write_line(state.as_bytes(), FG);
        }
        screen.write_str(b"preempt: ", FG);
        screen.write_str(if crate::task::is_preempt_enabled() { b"on" } else { b"off" }, FG);
        screen.newline();
        screen.write_str(b"demo_ticks: ", FG);
        screen.write_u64(crate::task::demo_ticks(), FG);
        screen.newline();
    } else if cmd == b"spawn" {
        crate::task::spawn(b"demo", demo_entry as fn());
        screen.write_line(b"spawned demo task", FG);
        crate::task::yield_now();
    } else if cmd == b"preempt on" {
        crate::task::set_preempt(true);
        screen.write_line(b"preempt: on", FG);
    } else if cmd == b"preempt off" {
        crate::task::set_preempt(false);
        screen.write_line(b"preempt: off", FG);
    } else if cmd == b"preempt" {
        screen.write_str(b"preempt: ", FG);
        screen.write_str(if crate::task::is_preempt_enabled() { b"on" } else { b"off" }, FG);
        screen.newline();
    } else if cmd == b"lspci" {
        for d in crate::pci::device_list() {
            let hex = b"0123456789abcdef";
            let mut buf = [0u8; 2];
            buf[0] = hex[(d.bus >> 4) as usize];
            buf[1] = hex[(d.bus & 0xF) as usize];
            screen.write_str(&buf, FG);
            screen.write_str(b":", FG);
            let mut buf = [0u8; 2];
            buf[0] = hex[(d.slot >> 4) as usize];
            buf[1] = hex[(d.slot & 0xF) as usize];
            screen.write_str(&buf, FG);
            screen.write_str(b".", FG);
            let mut buf = [0u8; 1];
            buf[0] = hex[d.func as usize];
            screen.write_str(&buf, FG);
            screen.write_str(b"  ", FG);
            let mut buf = [0u8; 4];
            let v = d.vendor_id as u32;
            for i in 0..4 { buf[3-i] = hex[((v >> (i*4)) & 0xF) as usize]; }
            screen.write_str(&buf, FG);
            screen.write_str(b":", FG);
            let mut buf = [0u8; 4];
            let dv = d.device_id as u32;
            for i in 0..4 { buf[3-i] = hex[((dv >> (i*4)) & 0xF) as usize]; }
            screen.write_str(&buf, FG);
            screen.write_str(b"  ", FG);
            screen.write_str(crate::pci::class_name(d.class_code).as_bytes(), FG);
            screen.newline();
        }
            screen.write_str(b"Total: ", FG);
            screen.write_u64(crate::pci::count() as u64, FG);
            screen.newline();
        } else if cmd == b"diskinfo" {
        if crate::ata::is_present() {
            screen.write_str(b"ATA drive: present, sectors: ", FG);
            screen.write_u64(crate::ata::sector_count(), FG);
            screen.write_str(b" (", FG);
            screen.write_u64(crate::ata::sector_count() * 512 / (1024*1024), FG);
            screen.write_str(b" MiB)", FG);
            screen.newline();
        } else {
            screen.write_line(b"ATA drive: not detected", FG);
        }
    } else if cmd.starts_with(b"diskread ") {
        let arg = &cmd[9..];
        let mut lba: u32 = 0;
        let mut ok = arg.len() > 0;
        for &b in arg {
            if b >= b'0' && b <= b'9' {
                lba = lba * 10 + (b - b'0') as u32;
            } else { ok = false; break; }
        }
        if !ok || !crate::ata::is_present() {
            screen.write_line(b"usage: diskread <lba> (drive must be present)", FG);
        } else {
            let mut buf = [0u8; 512];
            if crate::ata::read_sector(lba, &mut buf) {
                let hex = b"0123456789abcdef";
                for i in 0..64usize {
                    let byte = buf[i];
                    let mut h = [0u8; 2];
                    h[0] = hex[(byte >> 4) as usize];
                    h[1] = hex[(byte & 0xF) as usize];
                    screen.write_str(&h, FG);
                    screen.write_str(b" ", FG);
                }
                screen.newline();
                for i in 0..64usize {
                    let c = buf[i];
                    let ch = if c >= 0x20 && c <= 0x7E { c } else { b'.' };
                    let mut arr = [0u8; 1];
                    arr[0] = ch;
                    screen.write_str(&arr, FG);
                }
                screen.newline();
            } else {
                screen.write_line(b"read failed", FG);
            }
        }
    } else if cmd == b"gui" {
            crate::gui::desktop(boot_info);
            // restore the accent bar and clear the text area, then let run()
            // repaint the "rustos> " prompt at the home position.
            for y in 0..4usize.min(screen.h) {
                let mut x = 0usize;
                while x < screen.w {
                    put_pixel(screen.fb, screen.stride, screen.fb_pixels, x, y, ORANGE);
                    x += 1;
                }
            }
            clear_region(screen.fb, screen.stride, screen.fb_pixels, screen.w, screen.h);
            screen.cursor_x = 16;
            screen.cursor_y = 24;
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
    let line_height = 30usize;

    // initial prompt
screen.write_str(b"rustos> ", PROMPT);
                    let mut prompt_end_x = screen.cursor_x;

    // background demo task: keeps incrementing demo_ticks while the shell is idle
    crate::task::spawn(b"demo", demo_entry as fn());

    loop {
        if let Some(k) = crate::idt::pop_key() {
            match k {
                b'\n' => {
                    let cmd = &line_buf[..line_len];
                    screen.newline();
                    handle_cmd(cmd, &mut screen, boot_info);
                    // new prompt on the current output line
screen.write_str(b"rustos> ", PROMPT);
                    prompt_end_x = screen.cursor_x;
                    line_len = 0;
                }
                0x08 => {
                    if line_len == 0 {
                        continue;
                    }
                    line_len -= 1;
                    for y in screen.cursor_y..screen.cursor_y + line_height {
                        for x in prompt_end_x..w {
                            put_pixel(screen.fb, screen.stride, screen.fb_pixels, x, y, DARK_SLATE);
                        }
                    }
                    screen.cursor_x = prompt_end_x;
                    screen.write_str(&line_buf[..line_len], FG);
                }
                c if c >= 0x20 && c <= 0x7E => {
                    if line_len < line_buf.len() {
                        line_buf[line_len] = c;
                        line_len += 1;
                        screen.clear_cell(screen.cursor_x, screen.cursor_y);
                        screen.write_char(c, FG);
                    }
                }
                _ => {}
            }
        }
        crate::task::yield_now();
        unsafe { core::arch::asm!("hlt", options(nomem, nostack)); }
    }
}
