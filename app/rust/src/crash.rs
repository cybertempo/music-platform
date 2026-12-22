//! Writes a Rust panic to `<data>/crash/rust-last.txt` for the in-app crash
//! report, then lets the previous hook (flutter_rust_bridge's) run as before.
//! The file stays on the device; the listener decides whether to share it.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Once;

const MAX_BYTES: usize = 16 * 1024;

pub(crate) fn record_panics(data_dir: PathBuf) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let file = data_dir.join("crash").join("rust-last.txt");
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let text = describe(info);
            // Never let the recorder hide the panic: errors are ignored.
            let _ = write(&file, &text);
            previous(info);
        }));
    });
}

fn describe(info: &std::panic::PanicHookInfo<'_>) -> String {
    let message = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic".to_owned());
    let at = info
        .location()
        .map(|l| format!("{}:{}", l.file(), l.line()))
        .unwrap_or_default();
    let thread = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_owned();
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let bt = std::backtrace::Backtrace::force_capture();
    let mut s = format!("time={time}\nthread={thread}\nat={at}\n{message}\n{bt}");
    if s.len() > MAX_BYTES {
        let mut cut = MAX_BYTES;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
    }
    s
}

fn write(file: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::File::create(file)?;
    f.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_is_written_and_still_panics() {
        let dir = tempfile::tempdir().expect("tempdir");
        record_panics(dir.path().to_path_buf());
        let r = std::thread::Builder::new()
            .name("crash-test".into())
            .spawn(|| panic!("boom for the report"))
            .expect("spawn")
            .join();
        assert!(r.is_err(), "the panic still happens");
        let text =
            std::fs::read_to_string(dir.path().join("crash/rust-last.txt")).expect("written");
        assert!(text.contains("boom for the report"));
        assert!(text.contains("thread=crash-test"));
        assert!(text.contains("crash.rs"));
    }
}
