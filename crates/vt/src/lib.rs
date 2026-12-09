//! Moonship's terminal engine: bytes from a program go in, a screen comes out.
#![forbid(unsafe_code)]

/// The grid a program draws on by writing bytes to its terminal.
#[derive(Debug)]
pub struct Screen {
    grid: Vec<Vec<char>>,
    history: Vec<Vec<char>>,
    row: usize,
    col: usize,
}

impl Screen {
    pub fn new(cols: u16, rows: u16) -> Self {
        Self {
            grid: vec![vec![' '; cols as usize]; rows as usize],
            history: Vec::new(),
            row: 0,
            col: 0,
        }
    }

    /// Applies bytes written by the program.
    pub fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            match byte {
                b'\r' => self.col = 0,
                b'\n' => self.line_feed(),
                _ => {
                    // A Screen holds the cursor one past the last column after
                    // printing there, and wraps only when more text follows.
                    if self.col == self.grid[self.row].len() {
                        self.col = 0;
                        self.line_feed();
                    }
                    self.grid[self.row][self.col] = byte as char;
                    self.col += 1;
                }
            }
        }
    }

    fn line_feed(&mut self) {
        if self.row + 1 < self.grid.len() {
            self.row += 1;
        } else {
            let cols = self.grid[0].len();
            let top = self.grid.remove(0);
            self.history.push(top);
            self.grid.push(vec![' '; cols]);
        }
    }

    /// The text of each visible row, without trailing blanks.
    pub fn rows(&self) -> Vec<String> {
        self.grid.iter().map(|r| text(r)).collect()
    }

    /// The text of each row that has scrolled off the top, oldest first.
    pub fn history(&self) -> Vec<String> {
        self.history.iter().map(|r| text(r)).collect()
    }
}

fn text(row: &[char]) -> String {
    row.iter().collect::<String>().trim_end().to_owned()
}
