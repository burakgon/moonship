//! The characters Moonship draws itself rather than taking them from a
//! font, so that they fill their cells exactly and meet the next cell's
//! without a seam: box drawing, U+2500 to U+257F, and block elements,
//! U+2580 to U+259F.

use super::boxes::BOXES;

/// The coverage of a character drawn here, in a cell `width` by `height`
/// pixels: a byte a pixel, rows top to bottom. `light` is a light line's
/// thickness in pixels; a heavy line is twice as thick, and a double line is
/// two light ones around a light gap. None for any other character.
pub fn sprite(c: char, width: usize, height: usize, light: usize) -> Option<Vec<u8>> {
    let code = u32::from(c);
    if !(0x2500..=0x259f).contains(&code) {
        return None;
    }
    let mut cell = Cell { width, height, light: light.max(1), pixels: vec![0; width * height] };
    if code < 0x2580 {
        cell.box_drawing(BOXES[(code - 0x2500) as usize]);
    } else {
        cell.block(code);
    }
    Some(cell.pixels)
}

struct Cell {
    width: usize,
    height: usize,
    light: usize,
    pixels: Vec<u8>,
}

/// A band `thick` pixels thick around the middle of `n`: where it starts,
/// and where it ends. Bands of every thickness share their middle, so a line
/// meets the next cell's line of any weight.
fn band(n: usize, thick: usize) -> (usize, usize) {
    let start = (n / 2).saturating_sub(thick / 2);
    (start, start + thick)
}

impl Cell {
    /// Sets the pixels from `(x0, y0)` up to `(x1, y1)`.
    fn fill(&mut self, (x0, y0): (usize, usize), (x1, y1): (usize, usize), value: u8) {
        for y in y0..y1.min(self.height) {
            for x in x0..x1.min(self.width) {
                self.pixels[y * self.width + x] = value;
            }
        }
    }

    /// Inks the pixels within half a light line of a path, antialiased: the
    /// path is given as the distance to it from a point. A pixel a line
    /// covers whole is inked whole, so a straight stretch of a path is
    /// exactly a line drawn by `fill`.
    fn stroke(&mut self, distance: impl Fn(f64, f64) -> f64) {
        let half = self.light as f64 / 2.0;
        for y in 0..self.height {
            for x in 0..self.width {
                let coverage = (half + 0.5 - distance(x as f64 + 0.5, y as f64 + 0.5)).clamp(0.0, 1.0);
                let pixel = &mut self.pixels[y * self.width + x];
                *pixel = (*pixel).max((coverage * 255.0).round() as u8);
            }
        }
    }

    fn box_drawing(&mut self, entry: u16) {
        let arms = [0, 1, 2, 3].map(|side| entry >> (2 * side) & 3);
        let extra = usize::from(entry >> 11 & 3);
        match entry >> 8 & 7 {
            1 => self.dashes(arms, extra + 2),
            2 => self.arc(arms[1] != 0, arms[3] != 0),
            3 => self.diagonals(extra),
            _ => self.lines(arms),
        }
    }

    /// Arms from the middle to the edges, left, right, up and down, each of
    /// a weight: 0 none, 1 light, 2 heavy, 3 double.
    fn lines(&mut self, [left, right, up, down]: [u16; 4]) {
        let (w, h, t) = (self.width, self.height, self.light);
        let thick = |weight: u16| t * usize::from(weight);
        let (across, along) = (left.max(right), up.max(down));
        // How far into the middle an arm reaches, along `n` pixels, where it
        // meets lines of weight `other`: across them, or across its own
        // thickness if there are none; a single line meeting a double one
        // reaches its far line. The arm on the low side (left or up) ends
        // where the first number says, the arm on the high side starts where
        // the second does.
        let reach = |n: usize, own: u16, other: u16| -> (usize, usize) {
            let (start, end) = band(n, thick(if other == 0 { own } else { other }));
            (end, start)
        };
        let horizontal = |own| reach(w, own, along);
        let vertical = |own| reach(h, own, across);
        if left > 0 {
            let rows = band(h, thick(left));
            self.fill((0, rows.0), (horizontal(left).0, rows.1), 255);
        }
        if right > 0 {
            let rows = band(h, thick(right));
            self.fill((horizontal(right).1, rows.0), (w, rows.1), 255);
        }
        if up > 0 {
            let cols = band(w, thick(up));
            self.fill((cols.0, 0), (cols.1, vertical(up).0), 255);
        }
        if down > 0 {
            let cols = band(w, thick(down));
            self.fill((cols.0, vertical(down).1), (cols.1, h), 255);
        }
        // A double line is drawn three lines thick, then its middle cleared:
        // up to the lines across it that go through, cutting the near one of
        // a double line across, so that its lines turn corners. A single line
        // goes through unless it only leaves a double line going on both
        // ways: then it stops at the line nearer to it.
        let gap = |n: usize, other: u16, passes: bool| -> (usize, usize) {
            match other {
                3 => (band(n, t).1, band(n, t).0),
                1 | 2 if passes => (band(n, thick(other)).0, band(n, thick(other)).1),
                _ => (n, 0),
            }
        };
        let (rows, (low, high)) = (band(h, t), gap(w, along, (up > 0 && down > 0) || !(left == 3 && right == 3)));
        if left == 3 {
            self.fill((0, rows.0), (low, rows.1), 0);
        }
        if right == 3 {
            self.fill((high, rows.0), (w, rows.1), 0);
        }
        let (cols, (low, high)) = (band(w, t), gap(h, across, (left > 0 && right > 0) || !(up == 3 && down == 3)));
        if up == 3 {
            self.fill((cols.0, 0), (cols.1, low), 0);
        }
        if down == 3 {
            self.fill((cols.0, high), (cols.1, h), 0);
        }
    }

    /// A line of `count` dashes, with half a gap at each end: dashes in a
    /// row of cells keep one rhythm.
    fn dashes(&mut self, [left, _, up, _]: [u16; 4], count: usize) {
        let horizontal = left != 0;
        let (length, across) = if horizontal { (self.width, self.height) } else { (self.height, self.width) };
        let line = band(across, self.light * usize::from(if horizontal { left } else { up }));
        let gap = (length / count / 2).max(2);
        for i in 0..count {
            let (start, end) = (i * length / count + gap / 2, ((i + 1) * length / count).saturating_sub(gap - gap / 2));
            if horizontal {
                self.fill((start, line.0), (end, line.1), 255);
            } else {
                self.fill((line.0, start), (line.1, end), 255);
            }
        }
    }

    /// A light line turning a rounded corner, from the right or the left edge
    /// to the bottom or the top one. Its last pixel at each edge is straight,
    /// so it meets the next cell's line exactly.
    fn arc(&mut self, right: bool, down: bool) {
        let (w, h, t) = (self.width as f64, self.height as f64, self.light as f64);
        let (x, y) = (band(self.width, self.light).0 as f64 + t / 2.0, band(self.height, self.light).0 as f64 + t / 2.0);
        let (edge_x, edge_y) = (if right { w } else { 0.0 }, if down { h } else { 0.0 });
        let radius = ((edge_x - x).abs().min((edge_y - y).abs()) - 1.0).floor();
        if radius < 1.0 {
            return self.lines([u16::from(!right), u16::from(right), u16::from(!down), u16::from(down)]);
        }
        let (dx, dy) = (if right { 1.0 } else { -1.0 }, if down { 1.0 } else { -1.0 });
        let (cx, cy) = (x + dx * radius, y + dy * radius);
        self.stroke(|px, py| {
            let across = segment((px, py), (cx, y), (edge_x, y));
            let along = segment((px, py), (x, cy), (x, edge_y));
            let quarter = (px - cx) * dx <= 0.0 && (py - cy) * dy <= 0.0;
            let turn = if quarter { ((px - cx).hypot(py - cy) - radius).abs() } else { f64::INFINITY };
            across.min(along).min(turn)
        });
    }

    /// Light lines from corner to corner: 1 rising, 2 falling, 3 both.
    fn diagonals(&mut self, which: usize) {
        let (w, h) = (self.width as f64, self.height as f64);
        // The distance to a line through two corners, wherever it goes on.
        let line = |(px, py): (f64, f64), (ax, ay): (f64, f64), (bx, by): (f64, f64)| ((bx - ax) * (ay - py) - (ax - px) * (by - ay)).abs() / (bx - ax).hypot(by - ay);
        self.stroke(|px, py| {
            let rising = if which & 1 != 0 { line((px, py), (w, 0.0), (0.0, h)) } else { f64::INFINITY };
            let falling = if which & 2 != 0 { line((px, py), (0.0, 0.0), (w, h)) } else { f64::INFINITY };
            rising.min(falling)
        });
    }

    fn block(&mut self, code: u32) {
        let (width, height) = (self.width, self.height);
        let eighths = |n: u32, of: usize| (of as f64 * f64::from(n) / 8.0).round() as usize;
        let (half_w, half_h) = (width / 2, height / 2);
        match code {
            0x2580 => self.fill((0, 0), (width, half_h), 255),
            0x2581..=0x2587 => self.fill((0, height - eighths(code - 0x2580, height)), (width, height), 255),
            0x2588 => self.fill((0, 0), (width, height), 255),
            0x2589..=0x258f => self.fill((0, 0), (eighths(0x2590 - code, width), height), 255),
            0x2590 => self.fill((half_w, 0), (width, height), 255),
            0x2591 => self.fill((0, 0), (width, height), 64),
            0x2592 => self.fill((0, 0), (width, height), 128),
            0x2593 => self.fill((0, 0), (width, height), 191),
            0x2594 => self.fill((0, 0), (width, eighths(1, height)), 255),
            0x2595 => self.fill((width - eighths(1, width), 0), (width, height), 255),
            _ => {
                // Upper left, upper right, lower left, lower right.
                let quadrants = [0b0010, 0b0001, 0b1000, 0b1011, 0b1001, 0b1110, 0b1101, 0b0100, 0b0110, 0b0111][(code - 0x2596) as usize];
                let corners = [((0, 0), (half_w, half_h)), ((half_w, 0), (width, half_h)), ((0, half_h), (half_w, height)), ((half_w, half_h), (width, height))];
                for (bit, &(from, to)) in corners.iter().enumerate() {
                    if quadrants & (0b1000 >> bit) != 0 {
                        self.fill(from, to, 255);
                    }
                }
            }
        }
    }
}

/// The distance from a point to a line segment.
fn segment((px, py): (f64, f64), (ax, ay): (f64, f64), (bx, by): (f64, f64)) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx * dx + dy * dy;
    let k = if length == 0.0 { 0.0 } else { (((px - ax) * dx + (py - ay) * dy) / length).clamp(0.0, 1.0) };
    (px - ax - k * dx).hypot(py - ay - k * dy)
}

#[test]
fn box_drawing_fits_even_the_smallest_scaled_cells() {
    for c in '\u{2500}'..='\u{259f}' {
        for width in 1..=3 {
            for height in 1..=5 {
                let coverage = sprite(c, width, height, 1).unwrap();
                assert_eq!(coverage.len(), width * height);
            }
        }
    }
}
