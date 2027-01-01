//! Whatever a program prints, the window that shows it goes on. The Terminal
//! in front comes in front again at each start, with what it shows: one that
//! ended the window once would end it at every start.
use super::*;
use std::fs;

struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 9) as usize % n.max(1)
    }

    fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len())]
    }

    fn number(&mut self) -> String {
        match self.below(8) {
            0 => String::new(),
            1 => "0".into(),
            2 => self.of(&["65535", "65536", "4294967295", "4294967296", "99999999999999999999", "2147483647", "-1"]).into(),
            3 => self.below(400).to_string(),
            _ => self.below(90).to_string(),
        }
    }
}

const WORDS: &[&str] = &[
    "a", "ab cd", "é", "e\u{301}", "日本", "한", "ก็", "👩\u{200d}👩\u{200d}👧", "🇹🇷", "🇹", "✌️", "✌\u{fe0e}", "👍🏽", "\u{200d}", "\u{fe0f}", "\u{301}\u{302}\u{303}", "ﷺ", "שלום", "عربي", "\u{202e}abc", "\u{feff}", "\u{ad}", "\u{2028}", "\u{10ffff}", "\u{e0b0}", "\u{f0000}", "┌─┐│└┘", "█▓▒░", "▀▄▌▐", "⣿⠿", "🬀🬞", "𝒳", "𓀀", "fi", "-->", "!=", "https://example.com/a_(b)", "src/app.rs:42:7", "/a b/c.rs", "file:///x", "\u{0}", "\u{7f}", "\u{80}", "\u{9b}", "\u{1a}",
];

/// One thing a program may print.
fn prints(dice: &mut Dice, out: &mut Vec<u8>) {
    let text = match dice.below(22) {
        0..=3 => {
            let most = if dice.below(20) == 0 { 400 } else { 6 };
            dice.of(WORDS).repeat(1 + dice.below(most))
        }
        4 => dice.of(&["\r\n", "\n", "\r", "\t", "\u{8}", "\u{7}", "\u{b}", "\u{c}", "\u{e}", "\u{f}", "\u{1b}7", "\u{1b}8", "\u{1b}D", "\u{1b}M", "\u{1b}E", "\u{1b}H", "\u{1b}c", "\u{1b}=", "\u{1b}>", "\u{1b}#8", "\u{1b}#6", "\u{1b}#3", "\u{1b}(0", "\u{1b}(B"]).repeat(1 + dice.below(4)),
        5 | 6 => {
            let (a, b) = (dice.number(), dice.number());
            format!("\u{1b}[{a};{b}{}", dice.of(&["H", "f", "r", "s", "t", "T", "S", "A", "B", "C", "D", "E", "F", "G", "J", "K", "L", "M", "P", "X", "@", "b", "d", "e", "`", "g", "I", "Z", "q", "u", "n", "c", "x"]))
        }
        7 => format!("\u{1b}[{} q", dice.number()),
        8 | 9 => {
            let (r, g, b) = (dice.number(), dice.number(), dice.number());
            let (at, line) = (dice.of(&["38", "48", "58"]), dice.below(7));
            match dice.below(4) {
                0 => format!("\u{1b}[{at};2;{r};{g};{b}m"),
                1 => format!("\u{1b}[{at}:5:{r}m"),
                2 => format!("\u{1b}[4:{line};{r}m"),
                _ => format!("\u{1b}[{r};{g};{b}m"),
            }
        }
        10 => {
            let mode = dice.of(&["1", "3", "5", "6", "7", "12", "25", "40", "47", "66", "69", "80", "1000", "1002", "1003", "1004", "1006", "1016", "1047", "1048", "1049", "2004", "2026", "2027", "2031", "2048"]);
            format!("\u{1b}[?{mode}{}", dice.of(&["h", "l", "s", "r", "$p"]))
        }
        11 => format!("\u{1b}]8;{};{}\u{1b}\\", dice.of(&["", "id=1", "id=\u{301}"]), dice.of(&["", "https://example.com", "file://host/a%20b#L3", "x:", "é", "javascript:1", "http://[::1"])),
        12 => format!("\u{1b}]{};{}\u{7}", dice.of(&["0", "1", "2", "4", "7", "9", "10", "11", "12", "17", "22", "52", "104", "110", "133", "633", "777", "1337", "7501", "99999999999"]), dice.of(&["", "?", "A", "B", "C", "D;1", "4;3;80", "4;1;-5", "1;#fff;2;rgb:ff/00", "file:///a", "notify;a;b", "c;aGk=", "rgb:1/2/3", "#12", "é\u{301}", "CurrentDir=/", "title \u{202e}"])),
        13 | 14 => {
            let (w, h) = (1 + dice.below(40), 1 + dice.below(40));
            let keys = match dice.below(6) {
                0 => format!("a=T,f=32,s={w},v={h},c={},r={},z={}", dice.number(), dice.number(), dice.of(&["-1", "0", "5", "-2147483648", "2147483647"])),
                1 => format!("a=T,f=24,s={w},v={h},x={},y={},w={},h={}", dice.number(), dice.number(), dice.number(), dice.number()),
                2 => format!("a=t,i={},f=32,s={w},v={h}", 1 + dice.below(5)),
                3 => format!("a=p,i={},p={},X={},Y={},c={},C=1", 1 + dice.below(5), dice.below(3), dice.number(), dice.number(), dice.number()),
                4 => format!("a=T,U=1,i={},f=32,s={w},v={h},c=3,r=2", 1 + dice.below(5)),
                _ => format!("a=d,d={},i={}", dice.of(&["a", "A", "i", "c", "z", "x", "q"]), dice.below(5)),
            };
            let each = if keys.contains("f=24") { 3 } else { 4 };
            let bytes = if keys.contains("f=") { each * w * h } else { 0 };
            // "/" is six bits that are on: four of them are three bytes.
            format!("\u{1b}_G{keys};{}{}\u{1b}\\", "/".repeat(bytes / 3 * 4), ["", "/w==", "//8="][bytes % 3])
        }
        15 => format!("\u{1b}[38;5;{}m\u{10eeee}{}{}", dice.below(6), dice.of(&["\u{305}", "\u{30d}", "\u{1d244}", "a"]), dice.of(&["\u{305}", "\u{30e}", ""])).repeat(1 + dice.below(5)),
        16 => format!("\u{1b}P{}q#0;2;{};{};{}#0{}-{}\u{1b}\\", dice.number(), dice.number(), dice.number(), dice.number(), "~".repeat(dice.below(60)), dice.of(&["!99999999?", "$", "\"1;1;9999;9999", "@@@"])),
        17 => format!("\u{1b}]1337;File=inline=1;width={};height={}:{}\u{7}", dice.number(), dice.of(&["100%", "auto", "3px", "0", "-4"]), dice.of(&["", "AAAA", "iVBORw0KGgo="])),
        18 => format!("\u{1b}[{}", dice.of(&[">1u", "<u", "=5;2u", "?u", ">4;2m", "!p", "?5n", "14t", "18t", "22;0t", "8;3;9t", ">q", "\"q", "1;1;4;4$r", "1;1;9;9$z", "2*x"])),
        19 => dice.of(&["\u{1b}[", "\u{1b}]0;never ends", "\u{1b}P", "\u{1b}_G", "\u{1b}", "\u{1b}[1;2;3;4;5;6;7;8;9;10;11;12;13;14;15;16;17;18;19;20;21;22;23;24;25;26;27;28;29;30;31;32;33;34m"]).into(),
        20 => "\u{1b}[?1049h\u{1b}[2J\u{1b}[H".into(),
        _ => {
            out.extend((0..1 + dice.below(12)).map(|_| dice.below(256) as u8));
            return;
        }
    };
    out.extend(text.as_bytes());
}

/// For some seconds, with other bytes each time: it prints its number, and
/// `DICE=N` has the program print the same again.
#[test]
fn nothing_a_program_prints_ends_the_window() {
    let ms = Moonship::new();
    let at = ms.dir.join("printed");
    fs::create_dir_all(&at).unwrap();
    // It prints each file once that is there, and says so.
    let script = format!("stty raw -echo; cat > /dev/null < /dev/tty & i=0; while :; do while [ ! -e {0}/$i ]; do sleep 0.01; done; cat {0}/$i; : > {0}/$i.done; i=$((i+1)); done", at.display());
    let id = ms.open(&["sh", "-c", &script]);
    let mut app = AppWindow::attend(ms.command(&["app", &id, "--control"]).stderr(Stdio::piped()));
    let errors = app.child.stderr.take().unwrap();
    let heard = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let told = heard.clone();
    std::thread::spawn(move || BufReader::new(errors).lines().map_while(Result::ok).for_each(|line| told.lock().unwrap().push_str(&format!("{line}\n"))));
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_micros() as u64 % 1_000_000_000;
    let (seed, lasts) = (number("DICE").unwrap_or(now), number("DICE_SECONDS").unwrap_or(8));
    println!("DICE={seed}");
    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let (began, mut round, mut drawn) = (Instant::now(), 0, 0);
    let mut last: Vec<Vec<u8>> = Vec::new();
    while began.elapsed() < Duration::from_secs(lasts) {
        let mut bytes = Vec::new();
        for _ in 0..1 + dice.below(160) {
            prints(&mut dice, &mut bytes);
        }
        fs::write(at.join("next"), &bytes).unwrap();
        fs::rename(at.join("next"), at.join(round.to_string())).unwrap();
        last.push(bytes);
        let printed = at.join(format!("{round}.done"));
        let until = Instant::now() + Duration::from_secs(20);
        while !printed.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut asks = vec![match dice.below(9) {
            0 => format!("resize {} {}", 300 + dice.below(700), 200 + dice.below(500)),
            1 => "select-all".into(),
            2 => "copy".into(),
            3 => format!("wheel 400 200 {}", dice.below(60) as i32 - 30),
            4 => (if dice.below(2) == 0 { "bigger" } else { "smaller" }).into(),
            5 => format!("appearance {}", if dice.below(2) == 0 { "light" } else { "dark" }),
            6 => "scroll-to-top".into(),
            7 => "scroll-to-bottom".into(),
            _ => "find-next".into(),
        }];
        asks.push(format!("frame {}", ms.dir.join("window.png").display()));
        asks.push("describe".into());
        for ask in asks {
            let sent = writeln!(app.child.stdin.as_mut().unwrap(), "{ask}").is_ok();
            let answered = sent && app.replies.recv_timeout(Duration::from_secs(30)).is_ok();
            drawn += usize::from(ask.starts_with("frame ") && answered);
            if !answered {
                std::thread::sleep(Duration::from_millis(500));
                let ended = app.child.try_wait().unwrap();
                let why = heard.lock().unwrap().clone();
                panic!("round {round} of DICE={seed}, after {ask:?}: the window {}; stderr: {why}\nthe last bytes: {}", ended.map_or("does not answer".to_owned(), |how| format!("ended: {how}")), String::from_utf8_lossy(&last[round]).escape_debug().take(1500).collect::<String>());
            }
        }
        let _ = (fs::remove_file(at.join(round.to_string())), fs::remove_file(&printed));
        round += 1;
    }
    let _ = app.child.kill();
    println!("DICE={seed}: {round} rounds, {drawn} of them drawn");
    // The Core reads the same bytes.
    let core = fs::read_to_string(ms.dir.join("run/core.log")).unwrap_or_default();
    assert!(!core.contains("panicked"), "the Core: {core}");
    assert!(drawn > 10, "only {drawn} frames were drawn: this shows nothing");
}
