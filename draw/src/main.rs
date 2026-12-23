//! `moonship-draw`: one line of JSON in, one line of JSON out, until its
//! input ends. The window starts it with an empty environment, and ends it
//! when it takes too long.
use std::io::{BufRead, Read, Write};

/// The longest asking that is read: a text at its longest and the measures
/// of its letters.
const LONGEST: u64 = 1 << 20;

fn main() -> std::process::ExitCode {
    let drawing = std::thread::Builder::new().stack_size(moonship_draw::STACK).spawn(|| {
        // The gate: nothing is read before the program is shut off.
        std::thread::park();
        let mut input = std::io::stdin().lock();
        let mut output = std::io::stdout().lock();
        let mut line = String::new();
        loop {
            line.clear();
            match input.by_ref().take(LONGEST).read_line(&mut line) {
                Ok(0) | Err(_) => return,
                Ok(_) if !line.ends_with('\n') => return,
                Ok(_) => {}
            }
            let said = moonship_draw::answer(&line);
            if writeln!(output, "{said}").and_then(|()| output.flush()).is_err() {
                return;
            }
        }
    });
    let Ok(drawing) = drawing else { return std::process::ExitCode::FAILURE };
    if !moonship_draw::fence::close() {
        return std::process::ExitCode::FAILURE;
    }
    drawing.thread().unpark();
    let _ = drawing.join();
    std::process::ExitCode::SUCCESS
}
