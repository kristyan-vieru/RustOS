use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Instant;

use eframe::egui;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize};

/// Maximum bytes the reader thread pulls from the PTY in a single `read`.
const READ_BUFFER: usize = 4096;

/// `FORGE_TRACE=1` opt-in runtime trace. Zero overhead and zero output when unset.
static FORGE_TRACE: OnceLock<bool> = OnceLock::new();
/// Clock origin for trace timestamps (millisecond offset from program start).
static FORGE_TRACE_START: OnceLock<Instant> = OnceLock::new();

/// Returns true when the `FORGE_TRACE=1` environment variable is set.
pub(crate) fn forge_trace_enabled() -> bool {
    *FORGE_TRACE.get_or_init(|| std::env::var("FORGE_TRACE").ok().as_deref() == Some("1"))
}

/// Milliseconds elapsed since tracing was first touched.
pub(crate) fn forge_trace_ms() -> u128 {
    FORGE_TRACE_START
        .get_or_init(Instant::now)
        .elapsed()
        .as_millis()
}

/// A live PTY plus its reader channel.
///
/// The reader thread owns the master reader and pushes raw output chunks into a
/// mpsc channel. The UI drains it with [`Self::poll`].
pub struct PtySession {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn Child + Send>,
    rx: Receiver<Vec<u8>>,
    error: Arc<Mutex<Option<String>>>,
    pub exited: bool,
    pub exit_code: Option<i32>,
}

/// Read loop for the PTY master.
///
/// Pulls raw bytes straight into a stack buffer on every `read` (no line or
/// buffer-fill buffering), forwards each non-empty chunk as its own message and
/// asks egui to repaint immediately. Nothing waits for a newline or for the
/// buffer to fill, so a single echoed character is delivered on its own.
fn reader_loop<R, F>(
    mut reader: R,
    tx: mpsc::Sender<Vec<u8>>,
    repaint: F,
    error_slot: Arc<Mutex<Option<String>>>,
) where
    R: Read + Send + 'static,
    F: Fn() + Send + Sync + 'static,
{
    let mut buf = [0u8; READ_BUFFER];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => {
                if let Ok(mut slot) = error_slot.lock() {
                    *slot = Some("PTY output stream reached EOF".to_string());
                }
                break;
            }
            Ok(n) => {
                if forge_trace_enabled() {
                    eprintln!("[FORGE +{}ms] rx={:?}", forge_trace_ms(), &buf[..n]);
                }
                if tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
                repaint();
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                if let Ok(mut slot) = error_slot.lock() {
                    *slot = Some(format!("PTY read error: {e}"));
                }
                break;
            }
        }
    }
}

/// Drain every chunk currently queued on `rx` and return them concatenated.
///
/// `PtySession::poll` delegates here so a single poll pass never stops at the
/// first chunk: whatever is queued when the UI polls is all consumed in that
/// one call.
pub(crate) fn drain_chunks(rx: &Receiver<Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(chunk) => out.extend_from_slice(&chunk),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => break,
        }
    }
    out
}

impl PtySession {
    pub fn spawn(
        shell: &str,
        cwd: &Path,
        cols: u16,
        rows: u16,
        ctx: egui::Context,
    ) -> std::io::Result<Self> {
        let system = portable_pty::native_pty_system();
        let size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        let pair = system
            .openpty(size)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

        let mut cmd = CommandBuilder::new(shell);
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("LANG", "en_US.UTF-8");
        cmd.env("LC_ALL", "en_US.UTF-8");

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let error_slot = Arc::new(Mutex::new(None));
        let reader_error_slot = Arc::clone(&error_slot);
        // The repaint hook is invoked once per non-empty chunk, immediately
        // after the chunk is handed to the UI channel, so the UI wakes up even
        // when it has been idle and no keystroke is pending.
        let repaint = move || ctx.request_repaint();
        thread::spawn(move || {
            reader_loop(reader, tx, repaint, reader_error_slot);
        });

        Ok(Self {
            master: pair.master,
            writer,
            child,
            rx,
            error: error_slot,
            exited: false,
            exit_code: None,
        })
    }

    pub fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        if forge_trace_enabled() {
            eprintln!("[FORGE +{}ms] tx={:?}", forge_trace_ms(), data);
        }
        self.writer.write_all(data)?;
        self.writer.flush()
    }

    /// Take any non-fatal reader error recorded by the reader thread.
    pub fn take_error(&mut self) -> Option<String> {
        self.error
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    }

    /// Drain every pending output chunk and return them concatenated.
    pub fn poll(&mut self) -> Vec<u8> {
        let out = drain_chunks(&self.rx);
        if forge_trace_enabled() && !out.is_empty() {
            eprintln!("[FORGE +{}ms] rx={:?}", forge_trace_ms(), &out);
        }
        if !self.exited {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    self.exited = true;
                    self.exit_code = Some(status.exit_code() as i32);
                }
                Ok(None) => {}
                Err(_) => self.exited = true,
            }
        }
        out
    }

    pub fn resize(&mut self, cols: u16, rows: u16) -> std::io::Result<()> {
        self.master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))
    }

    pub fn close(&mut self) {
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::{drain_chunks, reader_loop};
    use std::io::Read;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    /// Yields one pre-split chunk per `read` call, then EOF, exactly like a
    /// PTY would hand over a partial escape sequence or a single character.
    struct ChunkReader {
        chunks: Vec<Vec<u8>>,
        index: usize,
    }

    impl Read for ChunkReader {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let Some(chunk) = self.chunks.get(self.index) else {
                return Ok(0);
            };
            self.index += 1;
            let n = chunk.len().min(buf.len());
            buf[..n].copy_from_slice(&chunk[..n]);
            Ok(n)
        }
    }

    #[test]
    fn reader_forwards_every_chunk_and_requests_repaint_per_chunk() {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let repaints = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&repaints);
        let reader = ChunkReader {
            chunks: vec![b"ab".to_vec(), b"c".to_vec(), b"d".to_vec()],
            index: 0,
        };
        let handle = std::thread::spawn(move || {
            reader_loop(
                reader,
                tx,
                move || {
                    counter.fetch_add(1, Ordering::Relaxed);
                },
                Arc::new(Mutex::new(None)),
            );
        });

        let mut seen = Vec::new();
        for chunk in rx {
            seen.extend_from_slice(&chunk);
        }
        handle.join().expect("reader thread should finish");

        assert_eq!(
            seen, b"abcd",
            "no byte may be held back for a newline or a full buffer"
        );
        assert_eq!(
            repaints.load(Ordering::Relaxed),
            3,
            "the reader must request a repaint for every non-empty chunk"
        );
    }

    #[test]
    fn drain_collects_every_queued_chunk_in_one_pass() {
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        tx.send(b"ab".to_vec()).expect("queue first chunk");
        tx.send(b"c".to_vec()).expect("queue second chunk");
        tx.send(b"d".to_vec()).expect("queue third chunk");
        drop(tx);

        let data = drain_chunks(&rx);
        assert_eq!(
            data, b"abcd",
            "one drain pass must return every queued chunk, not just the first"
        );
    }
}
