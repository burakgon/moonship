//! A reader of SQLite database files, as far as reading the cookies of
//! another browser takes: the tables of a file and their rows, with the
//! pages its write-ahead log holds over those of the file. It reads bytes
//! taken from the disk at one moment and never writes. Any file may be
//! given: what does not read as the format says is an error, never a panic,
//! and every walk is bounded. The format is that of
//! <https://www.sqlite.org/fileformat2.html>.
use std::collections::{HashMap, HashSet};

/// A value of a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Value {
    pub fn int(&self) -> i64 {
        match self {
            Value::Int(n) => *n,
            Value::Real(f) => *f as i64,
            Value::Text(t) => t.trim().parse().unwrap_or(0),
            _ => 0,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Value::Text(t) => t,
            _ => "",
        }
    }

    pub fn bytes(&self) -> &[u8] {
        match self {
            Value::Blob(b) => b,
            Value::Text(t) => t.as_bytes(),
            _ => &[],
        }
    }
}

/// Far more rows than any browser keeps cookies.
const MOST_ROWS: usize = 2_000_000;
/// SQLite's own most columns of a table.
const MOST_COLUMNS: usize = 2_000;
/// What a reader ends with where a file makes it read far more than the
/// file holds: cells of other cells, pages that lead back to themselves.
pub const SPENT: &str = "This browser's cookie store could not be read";

pub struct Database {
    pages: Vec<u8>,
    size: usize,
    usable: usize,
    count: usize,
    /// Pages the log holds newer than the file's, by number.
    logged: HashMap<u32, Vec<u8>>,
    pub user_version: u32,
    /// The bytes of cells it may still read: four times the file and its
    /// log, which a store as browsers write one never comes near.
    budget: std::cell::Cell<usize>,
}

impl Database {
    /// The database of `file`, with the pages of `log` (its `-wal` file)
    /// that were committed.
    pub fn read(file: Vec<u8>, log: Option<&[u8]>) -> Result<Database, String> {
        if file.len() < 100 || &file[..16] != b"SQLite format 3\0" {
            return Err("not an SQLite database".into());
        }
        let size = match u16::from_be_bytes([file[16], file[17]]) {
            1 => 65536,
            n if n >= 512 && n.is_power_of_two() => usize::from(n),
            _ => return Err("an SQLite page size that is not one".into()),
        };
        let reserved = usize::from(file[20]);
        if size <= reserved + 480 {
            return Err("an SQLite page too small".into());
        }
        if u32::from_be_bytes([file[56], file[57], file[58], file[59]]) > 1 {
            return Err("a database not in UTF-8".into());
        }
        let user_version = u32::from_be_bytes([file[60], file[61], file[62], file[63]]);
        let count = file.len() / size;
        let budget = std::cell::Cell::new(file.len().saturating_add(log.map_or(0, <[u8]>::len)).saturating_mul(4));
        let mut db = Database { pages: file, size, usable: size - reserved, count, logged: HashMap::new(), user_version, budget };
        if let Some(log) = log {
            db.take_log(log);
        }
        Ok(db)
    }

    /// The pages of the log up to its last commit whose checksums hold, as
    /// SQLite itself takes them when it opens the database.
    fn take_log(&mut self, log: &[u8]) {
        if log.len() < 32 {
            return;
        }
        let be = |at: usize| u32::from_be_bytes([log[at], log[at + 1], log[at + 2], log[at + 3]]);
        let magic = be(0);
        if magic & !1 != 0x377f0682 || be(8) as usize != self.size {
            return;
        }
        let big = magic & 1 == 1;
        let (salt1, salt2) = (be(16), be(20));
        let mut sums = checksum(&log[..24], big, (0, 0));
        if sums != (be(24), be(28)) {
            return;
        }
        let frame = 24 + self.size;
        let mut pending: Vec<(u32, usize)> = Vec::new();
        let mut taken: HashMap<u32, usize> = HashMap::new();
        let mut at = 32;
        let mut last_count = None;
        while at + frame <= log.len() {
            let (page, commit) = (be(at), be(at + 4));
            if be(at + 8) != salt1 || be(at + 12) != salt2 || page == 0 {
                break;
            }
            sums = checksum(&log[at..at + 8], big, sums);
            sums = checksum(&log[at + 24..at + frame], big, sums);
            if sums != (be(at + 16), be(at + 20)) {
                break;
            }
            pending.push((page, at + 24));
            if commit != 0 {
                taken.extend(pending.drain(..));
                last_count = Some(commit as usize);
            }
            at += frame;
        }
        for (page, start) in taken {
            self.logged.insert(page, log[start..start + self.size].to_vec());
        }
        if let Some(count) = last_count {
            self.count = count;
        }
    }

    /// Page `n`, counted from 1.
    fn page(&self, n: u32) -> Result<&[u8], String> {
        if n == 0 || n as usize > self.count {
            return Err(format!("page {n} is past the database's end"));
        }
        if let Some(page) = self.logged.get(&n) {
            return Ok(page);
        }
        let start = (n as usize - 1) * self.size;
        self.pages.get(start..start + self.size).ok_or_else(|| format!("page {n} is past the file's end"))
    }

    /// The tables of the schema: their names, root pages and columns.
    pub fn tables(&self) -> Result<Vec<Table>, String> {
        let mut tables = Vec::new();
        self.walk(1, &mut |row| {
            if row.first().map(Value::text) == Some("table")
                && let (Some(name), Some(root), Some(sql)) = (row.get(1), row.get(3), row.get(4))
            {
                tables.push(Table { name: name.text().to_owned(), root: root.int().clamp(0, u32::MAX as i64) as u32, columns: columns(sql.text()) });
            }
        })?;
        Ok(tables)
    }

    pub fn table(&self, name: &str) -> Result<Table, String> {
        self.tables()?.into_iter().find(|table| table.name.eq_ignore_ascii_case(name)).ok_or_else(|| format!("no table {name}"))
    }

    /// Each row of a table, its values by the table's columns: a value a row
    /// was written without, as a column was added after it, is null.
    pub fn rows(&self, table: &Table, each: &mut dyn FnMut(&[Value])) -> Result<(), String> {
        let width = table.columns.len();
        self.walk(table.root, &mut |row| {
            if row.len() >= width {
                each(&row[..width]);
            } else {
                let mut whole = row.to_vec();
                whole.resize(width, Value::Null);
                each(&whole);
            }
        })
    }

    /// The rows of the table b-tree at `root`, in order: interior pages
    /// lead to their children, each page is read once.
    fn walk(&self, root: u32, each: &mut dyn FnMut(&[Value])) -> Result<(), String> {
        let mut seen = HashSet::new();
        let mut to_read = vec![root];
        let mut rows = 0usize;
        while let Some(n) = to_read.pop() {
            if !seen.insert(n) || seen.len() > self.count {
                return Err("an SQLite tree that loops".into());
            }
            let page = self.page(n)?;
            let header = if n == 1 { 100 } else { 0 };
            let kind = *page.get(header).ok_or("a short page")?;
            let cells = usize::from(u16::from_be_bytes([page[header + 3], page[header + 4]]));
            let (pointers, interior) = match kind {
                0x0d => (header + 8, false),
                0x05 => (header + 12, true),
                _ => return Err(format!("page {n} is not of a table")),
            };
            if pointers + cells * 2 > self.usable {
                return Err("an SQLite page with more cells than room".into());
            }
            let mut children = Vec::new();
            for i in 0..cells {
                let at = usize::from(u16::from_be_bytes([page[pointers + 2 * i], page[pointers + 2 * i + 1]]));
                if at >= self.usable {
                    return Err("an SQLite cell outside its page".into());
                }
                if interior {
                    let child = page.get(at..at + 4).ok_or("a short cell")?;
                    children.push(u32::from_be_bytes([child[0], child[1], child[2], child[3]]));
                } else {
                    rows += 1;
                    if rows > MOST_ROWS {
                        return Err("more rows than any browser keeps".into());
                    }
                    let (row, rowid) = self.cell(page, at)?;
                    let mut values = record(&row)?;
                    // An INTEGER PRIMARY KEY is kept as the rowid.
                    if let Some(first) = values.first_mut()
                        && *first == Value::Null
                    {
                        *first = Value::Int(rowid);
                    }
                    each(&values);
                }
            }
            if interior {
                let right = page.get(header + 8..header + 12).ok_or("a short page")?;
                children.push(u32::from_be_bytes([right[0], right[1], right[2], right[3]]));
                // Popped last first: the leftmost is read first.
                to_read.extend(children.into_iter().rev());
            }
        }
        Ok(())
    }

    /// Charges `bytes` read against the budget: past it, or once whoever
    /// asked has gone, the reading ends.
    fn spend(&self, bytes: usize) -> Result<(), String> {
        let left = self.budget.get().checked_sub(bytes).ok_or(SPENT)?;
        self.budget.set(left);
        if super::stopped() {
            return Err("no longer wanted".into());
        }
        Ok(())
    }

    /// The payload of the leaf cell at `at` of `page`, with what overflows
    /// into other pages, and its rowid.
    fn cell(&self, page: &[u8], at: usize) -> Result<(Vec<u8>, i64), String> {
        let usable = &page[..self.usable];
        let (length, a) = varint(usable, at)?;
        let (rowid, b) = varint(usable, at + a)?;
        let length = usize::try_from(length).map_err(|_| "a cell too long")?;
        if length > 64 << 20 {
            return Err("a cell too long".into());
        }
        self.spend(length.max(1))?;
        let start = at + a + b;
        let u = self.usable;
        let x = u - 35;
        let local = if length <= x {
            length
        } else {
            let m = ((u - 12) * 32 / 255) - 23;
            let k = m + (length - m) % (u - 4);
            if k <= x { k } else { m }
        };
        let mut payload = usable.get(start..start + local).ok_or("a cell past its page")?.to_vec();
        if local < length {
            let next = usable.get(start + local..start + local + 4).ok_or("a cell past its page")?;
            let mut next = u32::from_be_bytes([next[0], next[1], next[2], next[3]]);
            let mut hops = 0;
            while payload.len() < length {
                hops += 1;
                if next == 0 || hops > self.count {
                    return Err("a cell whose overflow ends early".into());
                }
                let page = self.page(next)?;
                let take = (length - payload.len()).min(u - 4);
                payload.extend_from_slice(page.get(4..4 + take).ok_or("a short overflow page")?);
                next = u32::from_be_bytes([page[0], page[1], page[2], page[3]]);
            }
        }
        Ok((payload, rowid as i64))
    }
}

pub struct Table {
    pub name: String,
    root: u32,
    pub columns: Vec<String>,
}

impl Table {
    /// Where the column of `name` is, if the table has it.
    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|column| column.eq_ignore_ascii_case(name))
    }
}

/// A varint at `at`: its value and how many bytes it takes.
fn varint(bytes: &[u8], at: usize) -> Result<(u64, usize), String> {
    let mut value = 0u64;
    for i in 0..9 {
        let byte = *bytes.get(at + i).ok_or("a number past its page")?;
        if i == 8 {
            return Ok(((value << 8) | u64::from(byte), 9));
        }
        value = (value << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Ok((value, i + 1));
        }
    }
    unreachable!("nine bytes at most")
}

/// The values of a record.
fn record(bytes: &[u8]) -> Result<Vec<Value>, String> {
    let (header, mut at) = varint(bytes, 0)?;
    let header = usize::try_from(header).map_err(|_| "a record header too long")?;
    if header > bytes.len() {
        return Err("a record header past its record".into());
    }
    let mut types = Vec::new();
    while at < header {
        if types.len() >= MOST_COLUMNS {
            return Err("a record of more columns than SQLite keeps".into());
        }
        let (kind, n) = varint(bytes, at)?;
        types.push(kind);
        at += n;
    }
    let mut body = header;
    let mut values = Vec::with_capacity(types.len());
    for kind in types {
        let take = |n: usize, body: &mut usize| -> Result<&[u8], String> {
            let slice = bytes.get(*body..*body + n).ok_or("a value past its record")?;
            *body += n;
            Ok(slice)
        };
        let int = |slice: &[u8]| {
            let mut n = if slice.first().is_some_and(|b| b & 0x80 != 0) { -1i64 } else { 0 };
            for &b in slice {
                n = (n << 8) | i64::from(b);
            }
            n
        };
        values.push(match kind {
            0 => Value::Null,
            1 => Value::Int(int(take(1, &mut body)?)),
            2 => Value::Int(int(take(2, &mut body)?)),
            3 => Value::Int(int(take(3, &mut body)?)),
            4 => Value::Int(int(take(4, &mut body)?)),
            5 => Value::Int(int(take(6, &mut body)?)),
            6 => Value::Int(int(take(8, &mut body)?)),
            7 => {
                let b = take(8, &mut body)?;
                Value::Real(f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
            }
            8 => Value::Int(0),
            9 => Value::Int(1),
            10 | 11 => return Err("a record of a kind SQLite keeps to itself".into()),
            n if n % 2 == 0 => Value::Blob(take(((n - 12) / 2) as usize, &mut body)?.to_vec()),
            n => Value::Text(String::from_utf8_lossy(take(((n - 13) / 2) as usize, &mut body)?).into_owned()),
        });
    }
    Ok(values)
}

/// The cumulative checksum of the log over `data`, eight bytes at a time.
fn checksum(data: &[u8], big: bool, (mut s0, mut s1): (u32, u32)) -> (u32, u32) {
    for pair in data.as_chunks::<8>().0 {
        let word = |b: &[u8]| if big { u32::from_be_bytes([b[0], b[1], b[2], b[3]]) } else { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) };
        s0 = s0.wrapping_add(word(&pair[..4])).wrapping_add(s1);
        s1 = s1.wrapping_add(word(&pair[4..])).wrapping_add(s0);
    }
    (s0, s1)
}

/// The names of the columns a `CREATE TABLE` gives, in order: constraints
/// of the table are no columns. None for more columns than SQLite keeps.
fn columns(sql: &str) -> Vec<String> {
    let (Some(open), Some(close)) = (sql.find('('), sql.rfind(')')) else { return Vec::new() };
    if close <= open {
        return Vec::new();
    }
    let body = &sql[open + 1..close];
    let mut parts = Vec::new();
    let (mut depth, mut start, mut quote) = (0i32, 0, None);
    for (i, c) in body.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"' | '`') => quote = Some(c),
            (None, '[') => quote = Some(']'),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, ',') if depth == 0 => {
                // More than SQLite keeps is no table of a browser's: none
                // is read, rather than rows padded to its width.
                if parts.len() >= MOST_COLUMNS {
                    return Vec::new();
                }
                parts.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&body[start..]);
    parts
        .into_iter()
        .filter_map(|part| {
            let part = part.trim();
            let word = part.split_whitespace().next()?;
            let upper = word.to_ascii_uppercase();
            if ["PRIMARY", "UNIQUE", "CHECK", "FOREIGN", "CONSTRAINT"].contains(&upper.as_str()) {
                return None;
            }
            let name = match part.chars().next()? {
                q @ ('"' | '`' | '[') => {
                    let end = if q == '[' { ']' } else { q };
                    part[1..].split(end).next()?.to_owned()
                }
                _ => word.to_owned(),
            };
            Some(name)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_are_read_from_the_schema_as_sqlite_wrote_it() {
        let sql = "CREATE TABLE cookies(creation_utc INTEGER NOT NULL,host_key TEXT NOT NULL,\"top frame\" TEXT DEFAULT '',[value] TEXT, n INTEGER DEFAULT (1+2),UNIQUE (host_key, name))";
        assert_eq!(columns(sql), ["creation_utc", "host_key", "top frame", "value", "n"]);
        assert!(columns("CREATE TABLE x").is_empty());
    }

    #[test]
    fn any_bytes_are_an_error_or_rows_never_a_panic() {
        assert!(Database::read(Vec::new(), None).is_err());
        let mut file = b"SQLite format 3\0".to_vec();
        file.resize(4096, 0);
        assert!(Database::read(file.clone(), None).is_err());
        file[16] = 2;
        file[17] = 0;
        file[100] = 0x0d;
        // Pages of every kind of noise: a tree that points at itself, cells
        // and varints past their ends, overflow chains that loop.
        let mut seed = 0x2545f491u32;
        for round in 0..3000 {
            let mut bytes = file.clone();
            bytes.resize(512 * (1 + round % 5), 0);
            for byte in bytes.iter_mut().skip(100) {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                if seed.is_multiple_of(7) {
                    *byte = seed as u8;
                }
            }
            bytes[100] = [0x0d, 0x05, 0x0a, 0x02][round % 4];
            if let Ok(db) = Database::read(bytes.clone(), Some(&bytes)) {
                let _ = db.tables();
                let _ = db.walk(1 + (round % 5) as u32, &mut |_| {});
            }
        }
    }
}
