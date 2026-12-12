//! Feed the same output to a Screen and, optionally, tools/bench/ghostty-vt.c.
//! By default only the time to consume the bytes counts. `--read-120hz` and
//! `--read-256k` ask for the visible rows on the clock too. See docs/benchmarks.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use vt::Screen;

const COLS: u16 = 99;
const ROWS: u16 = 41;

/// A Screen keeps the complete lines it is given as bytes until something
/// asks for their cells, so a reader's asking is work that writes alone
/// leave out.
#[derive(Clone, Copy, PartialEq)]
enum Reads {
    None,
    /// Every visible row 120 times a second, as a display asks, and once
    /// after the last write.
    Frames,
    /// Every visible row after each 256 KiB: thousands of times a second.
    Each256k,
}

fn moonship(data: &[u8], chunk_size: usize, reads: Reads) {
    let mut screen = Screen::new(COLS, ROWS);
    screen.feed(b"\x1b[?2027h");
    let rows = |screen: &Screen| {
        for row in 0..usize::from(ROWS) {
            std::hint::black_box(screen.line(row));
        }
    };
    let start = Instant::now();
    let mut frame = start;
    for shown in data.chunks(256 << 10) {
        for chunk in shown.chunks(chunk_size) {
            screen.feed(chunk);
            if reads == Reads::Frames && frame.elapsed() >= Duration::from_nanos(1_000_000_000 / 120) {
                rows(&screen);
                frame = Instant::now();
            }
        }
        if reads == Reads::Each256k {
            rows(&screen);
        }
    }
    if reads == Reads::Frames {
        rows(&screen);
    }
    let elapsed = start.elapsed().as_secs_f64();
    std::hint::black_box(&screen);
    println!("moonship {:.1} MB/s  {} rows", data.len() as f64 / 1e6 / elapsed, screen.history_len());
}

/// Include the cost of asking for all the visible cells, from once at
/// the very end to once per 4 KiB write. Compare snapshots off the clock.
fn read_screen(data: &[u8]) {
    let mut expected = None;
    for every in [1, 4, 16, 64, data.len().div_ceil(4096)] {
        let mut screen = Screen::new(COLS, ROWS);
        screen.feed(b"\x1b[?2027h");
        let start = Instant::now();
        for batch in data.chunks(every * 4096) {
            for chunk in batch.chunks(4096) {
                screen.feed(chunk);
            }
            for row in 0..usize::from(ROWS) {
                std::hint::black_box(screen.line(row));
            }
        }
        let elapsed = start.elapsed().as_secs_f64();
        println!("read-{every}  moonship {:.1} MB/s  {} rows", data.len() as f64 / 1e6 / elapsed, screen.history_len());
        let snapshot = screen.snapshot();
        assert!(*expected.get_or_insert_with(|| snapshot.clone()) == snapshot);
    }
}

fn main() {
    let reference = std::env::args_os().nth(1);
    let mut mixed = String::new();
    for i in 0..1000 {
        let message = match i % 5 {
            0 => "\x1b[32m✓\x1b[0m test vt::screen succeeded",
            1 => "├── /Users/test/src/çalışma.rs",
            2 => "Compiling moonship v0.1.4 (crates/moonship)",
            3 => "進行中 👩🏽‍💻  変更を確認しています",
            _ => "Waiting for 2 other jobs to finish…",
        };
        mixed.push_str(&format!("[{i:03}] {message}\r\n"));
    }
    if reference.as_deref() == Some(std::ffi::OsStr::new("--read-screen")) {
        read_screen(mixed.repeat((16 << 20) / mixed.len()).as_bytes());
        return;
    }
    let reads = match reference.as_deref().and_then(|a| a.to_str()) {
        Some("--read-120hz") => Reads::Frames,
        Some("--read-256k") => Reads::Each256k,
        _ => Reads::None,
    };
    let reference = reference.filter(|_| reads == Reads::None);
    for (name, line) in [
        ("ascii", "The quick brown fox jumps over the lazy dog, 0123456789 ABCDEFGHIJKLMNOPQRSTUV\r\n".to_owned()),
        ("turkish", "İstanbul’da çalışıyor. Bağlantı kuruldu, değişiklikler kaydedildi.\r\n".to_owned()),
        ("boxes", format!("├{}┤\r\n", "─".repeat(74))),
        ("cjk", format!("{}\r\n", "日本語中文測試".repeat(5))),
        ("styled", "\x1b[32m✓\x1b[0m cargo test \x1b[1mvt\x1b[0m  ┃  çıktı hazır  ┃  42 passed\r\n".to_owned()),
        ("clusters", format!("{}\r\n", "e\u{301} 👩🏽‍💻 🇹🇷 ".repeat(8))),
        ("redraw", format!("\x1b[H\x1b[36m│{}│\x1b[0m", "─".repeat(74))),
        ("mixed", mixed.clone()),
        ("mixed-4k", mixed),
    ] {
        let chunk_size = if name == "mixed-4k" { 4 << 10 } else { 256 << 10 };
        let bytes = if name == "ascii" { 96 << 20 } else { 16 << 20 };
        let data = line.repeat(bytes / line.len());
        print!("{name}  ");
        if let Some(binary) = &reference {
            std::io::stdout().flush().unwrap();
            let mut child = Command::new(binary)
                .args([COLS as usize, ROWS as usize, chunk_size, vt::HISTORY_LINES, data.len()].map(|n| n.to_string()))
                .stdin(Stdio::piped())
                .spawn().unwrap();
            child.stdin.take().unwrap().write_all(data.as_bytes()).unwrap();
            assert!(child.wait().unwrap().success());
        } else {
            moonship(data.as_bytes(), chunk_size, reads);
        }
    }
}
