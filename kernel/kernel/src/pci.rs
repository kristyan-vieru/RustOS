use alloc::vec::Vec;

const CONFIG_ADDRESS: u16 = 0xCF8;
const CONFIG_DATA: u16 = 0xCFC;

#[derive(Copy, Clone)]
pub struct PciDevice {
    pub bus: u8,
    pub slot: u8,
    pub func: u8,
    pub vendor_id: u16,
    pub device_id: u16,
    pub class_code: u8,
    pub subclass: u8,
}

static mut DEVICES: Option<Vec<PciDevice>> = None;

unsafe fn outl(port: u16, value: u32) {
    core::arch::asm!("out dx, eax",
        in("dx") port,
        in("eax") value,
        options(nomem, nostack, preserves_flags));
}

unsafe fn inl(port: u16) -> u32 {
    let value: u32;
    core::arch::asm!("in eax, dx",
        out("eax") value,
        in("dx") port,
        options(nomem, nostack, preserves_flags));
    value
}

pub fn config_read_u32(bus: u8, slot: u8, func: u8, offset: u8) -> u32 {
    let address: u32 = 0x8000_0000
        | ((bus as u32) << 16)
        | ((slot as u32) << 11)
        | ((func as u32) << 8)
        | ((offset as u32) & 0xFC);
    unsafe {
        outl(CONFIG_ADDRESS, address);
        inl(CONFIG_DATA)
    }
}

fn devices() -> &'static mut Vec<PciDevice> {
    unsafe { DEVICES.as_mut().unwrap() }
}

pub fn init() {
    unsafe { DEVICES = Some(Vec::new()); }
    let devs = devices();
    for bus in 0u8..=7 {
        for slot in 0u8..32 {
            // check function 0 first
            let mut nfuncs = 1usize;
            // read header type at offset 0x0E
            let ht = (config_read_u32(bus, slot, 0, 0x0E) >> 16) as u8;
            let multi = (ht & 0x80) != 0;
            if multi {
                nfuncs = 8;
            }
            for fi in 0..nfuncs {
                let func = fi as u8;
                let id = config_read_u32(bus, slot, func, 0x00);
                let vendor_id = (id & 0xFFFF) as u16;
                if vendor_id == 0xFFFF {
                    continue;
                }
                let device_id = ((id >> 16) & 0xFFFF) as u16;
                let class_reg = config_read_u32(bus, slot, func, 0x08);
                let class_code = ((class_reg >> 24) & 0xFF) as u8;
                let subclass = ((class_reg >> 16) & 0xFF) as u8;
                devs.push(PciDevice {
                    bus,
                    slot,
                    func,
                    vendor_id,
                    device_id,
                    class_code,
                    subclass,
                });
            }
        }
    }
}

pub fn device_list() -> &'static [PciDevice] {
    unsafe {
        DEVICES.as_ref().map(|v| v.as_slice()).unwrap_or(&[])
    }
}

pub fn count() -> usize {
    unsafe { DEVICES.as_ref().map(|v| v.len()).unwrap_or(0) }
}

pub fn class_name(code: u8) -> &'static str {
    match code {
        0x00 => "Unclassified",
        0x01 => "Mass Storage",
        0x02 => "Network",
        0x03 => "Display",
        0x04 => "Multimedia",
        0x05 => "Memory",
        0x06 => "Bridge",
        0x07 => "Simple Comm",
        0x08 => "Base System",
        0x09 => "Input",
        0x0A => "Docking",
        0x0B => "Processor",
        0x0C => "Serial Bus/USB",
        _ => "Unknown",
    }
}
