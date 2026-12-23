use alloc::vec::Vec;

pub struct File {
    pub name: Vec<u8>,
    pub content: Vec<u8>,
}

static mut FILES: Option<Vec<File>> = None;

fn files() -> &'static mut Vec<File> {
    unsafe { FILES.as_mut().unwrap() }
}

pub fn init() {
    unsafe { FILES = Some(Vec::new()); }
    let _ = write(b"readme.txt", b"Welcome to RustOS ramfs!\n");
}

pub fn file_list() -> &'static [File] {
    unsafe {
        FILES
            .as_ref()
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }
}

pub fn create(name: &[u8]) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("empty name");
    }
    let f = files();
    for file in f.iter() {
        if file.name == name {
            return Err("duplicate");
        }
    }
    f.push(File { name: name.to_vec(), content: Vec::new() });
    Ok(())
}

pub fn write(name: &[u8], data: &[u8]) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("empty name");
    }
    let f = files();
    for file in f.iter_mut() {
        if file.name == name {
            file.content.clear();
            file.content.extend_from_slice(data);
            return Ok(());
        }
    }
    f.push(File { name: name.to_vec(), content: data.to_vec() });
    Ok(())
}

pub fn read(name: &[u8]) -> Option<&'static [u8]> {
    let f = unsafe { FILES.as_ref().unwrap() };
    for file in f.iter() {
        if file.name == name {
            // leak lifetime via static? content lives in static FILES, safe single-threaded
            return Some(unsafe { core::slice::from_raw_parts(file.content.as_ptr(), file.content.len()) });
        }
    }
    None
}

pub fn remove(name: &[u8]) -> Result<(), &'static str> {
    let f = files();
    let mut idx = None;
    for (i, file) in f.iter().enumerate() {
        if file.name == name {
            idx = Some(i);
            break;
        }
    }
    match idx {
        Some(i) => { f.remove(i); Ok(()) }
        None => Err("not found"),
    }
}
