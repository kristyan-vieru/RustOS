use std::cmp::Ordering;
use std::path::{Component, Path, PathBuf};

use crate::app::FilesApp;
use time::OffsetDateTime;

// Pure data model and file operations shared between app logic and UI.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Size,
    Modified,
}

impl SortBy {
    pub fn label(self) -> &'static str {
        match self {
            SortBy::Name => "Name",
            SortBy::Size => "Size",
            SortBy::Modified => "Modified",
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified_secs: u64,
    pub item_count: u64,
}

pub enum ClipboardOp {
    Copy(Vec<PathBuf>),
    Cut(Vec<PathBuf>),
}

pub fn sort_file_entries(entries: &mut Vec<FileEntry>, sort_by: SortBy, sort_rev: bool) {
    entries.sort_by(|a, b| {
        let dir_order = b.is_dir.cmp(&a.is_dir);
        if dir_order != Ordering::Equal {
            return dir_order;
        }
        let field = match sort_by {
            SortBy::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortBy::Size => a.size.cmp(&b.size),
            SortBy::Modified => a.modified_secs.cmp(&b.modified_secs),
        };
        if sort_rev {
            field.reverse()
        } else {
            field
        }
    });
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut i = 0usize;
    while size >= 1024.0 && i < UNITS.len() - 1 {
        size /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{} {}", bytes, UNITS[0])
    } else {
        format!("{:.2} {}", size, UNITS[i])
    }
}

pub fn human_time(secs: u64) -> String {
    let dt = OffsetDateTime::from_unix_timestamp(secs as i64).unwrap_or(OffsetDateTime::UNIX_EPOCH);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        dt.year(),
        dt.month() as u8,
        dt.day(),
        dt.hour(),
        dt.minute()
    )
}

/// Short date portion of a Unix timestamp, e.g. "2026-12-16".
pub fn human_date(secs: u64) -> String {
    let dt = OffsetDateTime::from_unix_timestamp(secs as i64).unwrap_or(OffsetDateTime::UNIX_EPOCH);
    format!("{:04}-{:02}-{:02}", dt.year(), dt.month() as u8, dt.day())
}

// Extensions opened directly in rustos-pad instead of the default handler.
pub fn is_text_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some(
            "rs" | "toml"
                | "md"
                | "sh"
                | "json"
                | "txt"
                | "c"
                | "h"
                | "py"
                | "yml"
                | "yaml"
                | "conf"
        )
    )
}

/// Count the immediate children of a directory. Used to show folder "size" as
/// an item count instead of a byte count. Returns 0 when the directory cannot
/// be read.
pub fn count_dir_items(path: &Path) -> u64 {
    match std::fs::read_dir(path) {
        Ok(rd) => rd.count() as u64,
        Err(_) => 0,
    }
}

impl FilesApp {
    pub fn load_entries(&mut self) {
        self.entries.clear();
        let Ok(read_dir) = std::fs::read_dir(&self.cwd) else {
            return;
        };
        let mut entries: Vec<FileEntry> = Vec::new();
        for item in read_dir.flatten() {
            let path = item.path();
            let name = item.file_name().to_string_lossy().to_string();
            if !self.show_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(metadata) = item.metadata() else {
                continue;
            };
            if !metadata.is_file() && !metadata.is_dir() {
                continue;
            }
            let modified = metadata
                .modified()
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let item_count = if metadata.is_dir() {
                count_dir_items(&path)
            } else {
                0
            };
            entries.push(FileEntry {
                name,
                path,
                is_dir: metadata.is_dir(),
                size: metadata.len(),
                modified_secs: modified,
                item_count,
            });
        }
        sort_file_entries(&mut entries, self.sort_by, self.sort_rev);
        self.entries = entries;
    }

    pub fn cd(&mut self, path: &Path) {
        if !path.is_dir() {
            return;
        }
        if self.cwd != path {
            self.history.push(self.cwd.clone());
        }
        self.forward.clear();
        self.cwd = path.to_path_buf();
        self.selected = None;
        self.path_editing = false;
        self.load_entries();
    }

    pub fn up(&mut self) {
        let parent = self.cwd.parent().map(Path::to_path_buf);
        if let Some(parent) = parent {
            self.cd(&parent);
        }
    }

    pub fn go_back(&mut self) {
        if let Some(prev) = self.history.pop() {
            let cur = self.cwd.clone();
            self.forward.push(cur);
            self.cwd = prev;
            self.selected = None;
            self.path_editing = false;
            self.load_entries();
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(nxt) = self.forward.pop() {
            let cur = self.cwd.clone();
            self.history.push(cur);
            self.cwd = nxt;
            self.selected = None;
            self.path_editing = false;
            self.load_entries();
        }
    }

    pub fn open_selected(&mut self) {
        let Some(path) = self.selected.clone() else {
            return;
        };
        if path.is_dir() {
            self.cd(&path);
        } else if is_text_file(&path) {
            self.launch_pad(&path);
        } else {
            self.launch_default(&path);
        }
    }

    fn launch_pad(&mut self, path: &Path) {
        if let Err(e) = std::process::Command::new("rustos-pad").arg(path).spawn() {
            self.toasts.error(format!("rustos-pad launch failed: {e}"));
            eprintln!("rustos-files: rustos-pad failed for {:?}: {}", path, e);
        }
    }

    fn launch_default(&mut self, path: &Path) {
        if let Err(e) = std::process::Command::new("xdg-open").arg(path).spawn() {
            self.toasts.error(format!("xdg-open failed: {e}"));
            eprintln!("rustos-files: xdg-open failed for {:?}: {}", path, e);
        }
    }

    pub fn open_in_terminal(&mut self) {
        let target = self
            .selected
            .as_ref()
            .filter(|p| p.is_dir())
            .unwrap_or(&self.cwd);
        if let Err(e) = std::process::Command::new("rustos-term")
            .args(["--working-dir", target.to_string_lossy().as_ref()])
            .spawn()
        {
            self.toasts.error(format!("rustos-term launch failed: {e}"));
            eprintln!("rustos-files: rustos-term failed for {:?}: {}", target, e);
        } else {
            self.toasts
                .info(format!("Terminal opened at {}", target.display()));
        }
    }

    fn breadcrumb_for_path(cwd: &Path, home: &Path) -> Vec<(String, PathBuf)> {
        let mut out: Vec<(String, PathBuf)> = Vec::new();
        let mut prefix: Option<PathBuf> = None;
        for comp in cwd.components() {
            match comp {
                Component::Prefix(p) => {
                    let root = PathBuf::from(p.as_os_str());
                    prefix = Some(root.clone());
                    out.push((root.display().to_string(), root));
                }
                Component::RootDir => {
                    let root = prefix.clone().unwrap_or_else(|| PathBuf::from("/"));
                    if prefix.is_some() {
                        // Windows: turn "C:" into "C:\" for a single breadcrumb root.
                        let mut rooted = root.clone();
                        rooted.push(Component::RootDir);
                        if let Some(last) = out.last_mut() {
                            last.0 = rooted.display().to_string();
                            last.1 = rooted.clone();
                        }
                        prefix = Some(rooted);
                    } else {
                        if out.is_empty() {
                            out.push(("File System".to_string(), root.clone()));
                        }
                        prefix = Some(root);
                    }
                }
                Component::Normal(part) => {
                    let base = prefix.clone().unwrap_or_else(|| PathBuf::from("/"));
                    let acc = base.join(part);
                    let label = if acc == home {
                        "Home".to_string()
                    } else {
                        part.to_string_lossy().to_string()
                    };
                    out.push((label, acc.clone()));
                    prefix = Some(acc);
                }
                Component::CurDir | Component::ParentDir => {}
            }
        }
        if out.is_empty() {
            out.push(("File System".to_string(), cwd.to_path_buf()));
        }
        out
    }

    fn unique_dst(cwd: &Path, src: &Path) -> PathBuf {
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "copy".to_string());
        let ext = src
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let dst = src
            .file_name()
            .map(|n| cwd.join(n))
            .unwrap_or_else(|| cwd.join("copy"));
        if !dst.exists() {
            return dst;
        }
        let mut n = 1u32;
        loop {
            let cand = cwd.join(format!("{} - copy{}{}", stem, n, ext));
            if !cand.exists() {
                return cand;
            }
            n += 1;
        }
    }

    fn copy_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
        if src.is_dir() {
            std::fs::create_dir_all(dst)?;
            for item in std::fs::read_dir(src)? {
                let item = item?;
                Self::copy_recursive(&item.path(), &dst.join(item.file_name()))?;
            }
            Ok(())
        } else {
            std::fs::copy(src, dst)?;
            Ok(())
        }
    }

    pub(crate) fn do_paste(&mut self) {
        let Some(op) = self.clipboard.take() else {
            return;
        };
        let cwd = self.cwd.clone();
        let mut moved = 0usize;
        let mut failed = 0usize;
        match op {
            ClipboardOp::Copy(paths) => {
                for src in paths {
                    let dst = Self::unique_dst(&cwd, &src);
                    if Self::copy_recursive(&src, &dst).is_ok() {
                        moved += 1;
                    } else {
                        failed += 1;
                    }
                }
                self.toasts.success(format!(
                    "Copied {item} item{s}",
                    item = moved,
                    s = if moved == 1 { "" } else { "s" }
                ));
            }
            ClipboardOp::Cut(paths) => {
                for src in paths {
                    let dst = Self::unique_dst(&cwd, &src);
                    if std::fs::rename(&src, &dst).is_ok() {
                        moved += 1;
                    } else {
                        failed += 1;
                    }
                }
                self.toasts.success(format!(
                    "Moved {item} item{s}",
                    item = moved,
                    s = if moved == 1 { "" } else { "s" }
                ));
            }
        }
        if failed > 0 {
            self.toasts.error(format!("{item} failed", item = failed));
        }
        self.load_entries();
    }

    pub fn breadcrumb_paths(&self) -> Vec<(String, PathBuf)> {
        Self::breadcrumb_for_path(&self.cwd, &self.home)
    }

    pub fn bookmark_items(&self) -> Vec<(String, PathBuf)> {
        let mut items: Vec<(String, PathBuf)> = Vec::new();
        let list = [
            ("Home", self.home.clone()),
            ("Desktop", self.home.join("Desktop")),
            ("Documents", self.home.join("Documents")),
            ("Downloads", self.home.join("Downloads")),
            ("File System", PathBuf::from("/")),
        ];
        for (label, path) in list {
            if path.is_dir() {
                items.push((label.to_string(), path));
            }
        }
        items
    }

    pub fn drive_items(&self) -> Vec<(String, PathBuf)> {
        let mut items: Vec<(String, PathBuf)> = Vec::new();
        if let Ok(mounts) = std::fs::read_to_string("/proc/mounts") {
            let mut seen_devices = std::collections::HashSet::new();
            for line in mounts.lines() {
                let mut fields = line.split_whitespace();
                let device = fields.next().unwrap_or("");
                let mount = fields.next().unwrap_or("");
                if !device.starts_with("/dev/") || device.contains("loop") || device.contains("ram")
                {
                    continue;
                }
                if mount == "/" {
                    continue;
                }
                let dev = device.trim_start_matches("/dev/");
                if !seen_devices.insert(dev.to_string()) {
                    continue;
                }
                let path = PathBuf::from(mount);
                if !path.is_dir() {
                    continue;
                }
                let label = if mount.contains("live") {
                    format!("Live CD ({dev})")
                } else {
                    dev.to_string()
                };
                items.push((label, path));
            }
        }
        items
    }

    pub fn visible_entries(&self) -> Vec<FileEntry> {
        let f = self.filter.to_lowercase();
        self.entries
            .iter()
            .filter(|e| f.is_empty() || e.name.to_lowercase().contains(&f))
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn breadcrumb_unix_root_and_home() {
        let paths =
            FilesApp::breadcrumb_for_path(Path::new("/home/kv/Desktop"), Path::new("/home/kv"));
        assert_eq!(paths[0].0, "File System");
        assert_eq!(paths[0].1, PathBuf::from("/"));
        assert!(paths
            .iter()
            .any(|(label, p)| label == "Home" && p == Path::new("/home/kv")));
        assert_eq!(paths.last().unwrap().1, Path::new("/home/kv/Desktop"));
    }

    #[cfg(windows)]
    #[test]
    fn breadcrumb_windows_drive_and_backslashes() {
        let paths = FilesApp::breadcrumb_for_path(
            Path::new(r"C:\Users\KV\Desktop"),
            Path::new(r"C:\Users\KV"),
        );
        assert_eq!(paths[0].0, r"C:\");
        assert_eq!(paths[0].1, Path::new(r"C:\"));
        assert!(!paths.iter().any(|(label, _)| label == "File System"));
        assert!(paths
            .iter()
            .any(|(label, p)| label == "Users" && p == Path::new(r"C:\Users")));
        assert!(paths
            .iter()
            .any(|(label, p)| label == "Home" && p == Path::new(r"C:\Users\KV")));
        assert_eq!(paths.last().unwrap().1, Path::new(r"C:\Users\KV\Desktop"));
    }
}
