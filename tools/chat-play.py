#!/usr/bin/env python3
"""Writes the two scripts `moonship chat --play` plays for windows and phones:

  orbit.jsonl  the conversation of the drawings: a finished turn with files, a second at work with words,
               steps, a diff and output, a message in the queue, then an approval, a question and a limit
  long.jsonl   3,000 items of every kind: long words, Turkish, emoji, wide tables, 300-line code

usage: tools/chat-play.py [FOLDER]   (default crates/moonship/tests/chat/play)
The same input gives the same bytes: run it again and commit what changed."""
import json, os, random, sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "crates", "moonship", "tests", "chat", "play")


def line(**v):
    return json.dumps(v, ensure_ascii=False, separators=(",", ":"))


OPTIONS = [
    {"id": "model", "name": "Model", "value": "opus", "shown": "Opus 5.5", "choices": [
        {"id": "opus", "name": "Opus 5.5", "about": "The most capable"},
        {"id": "sonnet", "name": "Sonnet 5", "about": "Fast and capable"},
        {"id": "haiku", "name": "Haiku 4.5", "about": "The fastest"}]},
    {"id": "effort", "name": "Effort", "value": "high", "shown": "High", "choices": [
        {"id": "low", "name": "Low"}, {"id": "medium", "name": "Medium"}, {"id": "high", "name": "High"}, {"id": "max", "name": "Max"}]},
    {"id": "mode", "name": "Mode", "value": "default", "shown": "Ask before edits", "choices": [
        {"id": "default", "name": "Ask before edits"}, {"id": "acceptEdits", "name": "Edit automatically"},
        {"id": "plan", "name": "Plan first"}, {"id": "bypassPermissions", "name": "Bypass permissions"}]},
]
CAN = ["images", "steer", "queue", "terminal", "compact", "clear", "stop"]

DIFF_RENDER = """--- a/src/render.rs
+++ b/src/render.rs
@@ -114,6 +114,13 @@ impl Renderer {

     pub fn draw(&mut self) -> Frame {
+        let mut dirty = false;
+        for pane in &mut self.panes {
+            dirty |= pane.take_dirty();
+        }
+        if !dirty {
+            return self.last.clone();
+        }
         let frame = self.compose();
         self.last = frame.clone();
         frame
"""

DIFF_PANE = """--- a/src/pane.rs
+++ b/src/pane.rs
@@ -45,8 +45,24 @@ pub struct Pane {
     cells: Grid,
-    shown: bool,
+    shown: bool,
+    /// Something changed since the last frame was drawn.
+    dirty: bool,
 }

 impl Pane {
+    /// Whether it changed since this was last asked, and from now on not.
+    pub fn take_dirty(&mut self) -> bool {
+        std::mem::take(&mut self.dirty)
+    }
"""


def orbit():
    out = [line(agent="claude", name="Claude Code")]
    say = lambda after, **v: out.append(line(after=after, **v))
    say(0, state={"options": OPTIONS, "can": CAN, "context": {"used": 84000, "of": 1000000}, "form": "chat"})
    # What "/" offers, as Claude Code names its commands.
    say(0, commands=[
        {"name": "/review", "about": "Review a pull request", "hint": "[pr]"},
        {"name": "/compact", "about": "Clear the conversation but keep a summary of it in context", "hint": "<optional instructions>"},
        {"name": "/init", "about": "Write a CLAUDE.md file with what the codebase holds", "hint": ""},
        {"name": "/security-review", "about": "Review the changes on this branch for security", "hint": ""},
        {"name": "/bench", "about": "Run the frame benchmarks and compare them with main (project)", "hint": "[name]"},
    ])
    say(0, set=[
        {"id": "i1", "kind": "user", "text": "Skip the frames nothing changed in", "files": [], "state": "sent"},
        {"id": "i2", "kind": "turn", "began": -420000, "ms": 72000, "end": "done", "files": 4, "add": 42, "del": 7},
        {"id": "i3", "kind": "thought", "turn": "i2", "text": "The renderer draws every pane each frame, changed or not. A flag per pane lets draw return early.", "ms": 4200},
        {"id": "i4", "kind": "step", "turn": "i2", "verb": "read", "title": "Read", "what": "src/render.rs", "state": "done"},
        {"id": "i5", "kind": "step", "turn": "i2", "verb": "search", "title": "Searched", "what": "fn draw", "state": "done", "out": "src/render.rs:117\nsrc/pane.rs:48\nsrc/app.rs:302\n"},
        {"id": "i6", "kind": "step", "turn": "i2", "verb": "edit", "title": "Edited", "what": "src/pane.rs", "state": "done", "add": 18, "del": 2, "diff": DIFF_PANE},
        {"id": "i7", "kind": "step", "turn": "i2", "verb": "edit", "title": "Edited", "what": "src/render.rs", "state": "done", "add": 14, "del": 3, "diff": DIFF_RENDER},
        {"id": "i8", "kind": "step", "turn": "i2", "verb": "edit", "title": "Edited", "what": "src/app.rs", "state": "done", "add": 6, "del": 1},
        {"id": "i9", "kind": "step", "turn": "i2", "verb": "edit", "title": "Edited", "what": "tests/render.rs", "state": "done", "add": 4, "del": 1},
        {"id": "i10", "kind": "step", "turn": "i2", "verb": "run", "title": "Ran", "what": "cargo test render", "state": "done", "exit": 0, "ms": 8400,
         "out": "running 29 tests\n" + "".join(f"test render::case_{n:02} ... ok\n" for n in range(29)) + "\ntest result: ok. 29 passed; 0 failed; 0 ignored\n"},
        {"id": "i11", "kind": "text", "turn": "i2", "text": "Idle frames cost nothing now. Each pane keeps a `dirty` flag, and `draw` returns early when none is set.\n\nA pane that is hidden keeps its last frame, so it comes back without a flash. The 29 render tests pass."},
    ])
    # The second turn, at work.
    say(1500, set=[{"id": "i12", "kind": "user", "text": "Does a hidden pane wake up then? Measure it.", "files": [], "state": "sending"}])
    say(300, sent="i12")
    say(0, set=[{"id": "i13", "kind": "turn", "began": 0}])
    say(300, set=[{"id": "i14", "kind": "plan", "turn": "i13", "steps": [
        {"text": "Measure the frames a hidden pane draws", "state": "doing"},
        {"text": "Compare both builds", "state": "next"},
        {"text": "Write it into the changelog", "state": "next"}]}])
    say(200, set=[{"id": "i15", "kind": "thought", "turn": "i13", "text": "", "open": True}])
    for words in ["A hidden pane ", "gets no input, ", "but its timer may ", "still mark it dirty."]:
        say(250, grow={"id": "i15", "text": words})
    say(300, set=[{"id": "i15", "kind": "thought", "turn": "i13", "text": "A hidden pane gets no input, but its timer may still mark it dirty.", "ms": 1300}])
    say(200, set=[{"id": "i16", "kind": "text", "turn": "i13", "text": "", "open": True}])
    # A character outside the BMP first: a client that counts `from` in bytes or code points goes wrong at once.
    for words in ["📏 I’ll measure ", "the frames a hidden pane draws, ", "then compare ", "both builds."]:
        say(220, grow={"id": "i16", "text": words})
    say(200, set=[{"id": "i16", "kind": "text", "turn": "i13", "text": "📏 I’ll measure the frames a hidden pane draws, then compare both builds."}])
    say(400, set=[{"id": "i17", "kind": "step", "turn": "i13", "verb": "read", "title": "Reading", "what": "src/render.rs", "state": "doing"}])
    say(500, set=[{"id": "i17", "kind": "step", "turn": "i13", "verb": "read", "title": "Read", "what": "src/render.rs", "state": "done"}])
    say(300, set=[{"id": "i18", "kind": "step", "turn": "i13", "verb": "edit", "title": "Edited", "what": "src/render.rs", "state": "done", "add": 7, "del": 0, "diff": DIFF_RENDER}])
    say(300, set=[{"id": "i19", "kind": "step", "turn": "i13", "verb": "run", "title": "Running", "what": "cargo test render", "state": "doing", "out": ""}])
    for n in range(0, 29, 4):
        say(150, grow={"id": "i19", "out": "".join(f"test render::case_{k:02} ... ok\n" for k in range(n, min(n + 4, 29)))})
    say(200, set=[{"id": "i19", "kind": "step", "turn": "i13", "verb": "run", "title": "Ran", "what": "cargo test render", "state": "done", "exit": 0, "ms": 1900,
                   "out": "".join(f"test render::case_{k:02} ... ok\n" for k in range(29)) + "\ntest result: ok. 29 passed; 0 failed\n"}])
    say(300, set=[{"id": "i20", "kind": "step", "turn": "i13", "verb": "run", "title": "Running", "what": "cargo bench idle_frames", "state": "doing", "out": ""}])
    for n, row in enumerate(["   Compiling orbit v0.4.0", "    Finished `bench` profile [optimized] in 41.2s", "     Running benches/idle.rs",
                             "idle_frames/visible      time:   [2.4102 ms 2.4187 ms 2.4290 ms]", "idle_frames/hidden       time:   [8.1104 µs 8.1371 µs 8.1702 µs]"]):
        say(700, grow={"id": "i20", "out": row + "\n"})
    # Someone queued a message meanwhile, from another window.
    say(500, set=[{"id": "i21", "kind": "user", "text": "Then write it into the changelog", "files": [], "state": "waiting"}])
    say(1200, set=[{"id": "i20", "kind": "step", "turn": "i13", "verb": "run", "title": "Ran", "what": "cargo bench idle_frames", "state": "done", "exit": 0, "ms": 48000,
                    "out": "   Compiling orbit v0.4.0\n    Finished `bench` profile [optimized] in 41.2s\n     Running benches/idle.rs\nidle_frames/visible      time:   [2.4102 ms 2.4187 ms 2.4290 ms]\nidle_frames/hidden       time:   [8.1104 µs 8.1371 µs 8.1702 µs]\n"}])
    say(200, set=[{"id": "i14", "kind": "plan", "turn": "i13", "steps": [
        {"text": "Measure the frames a hidden pane draws", "state": "done"},
        {"text": "Compare both builds", "state": "doing"},
        {"text": "Write it into the changelog", "state": "next"}]}])
    # An approval: the agent's own answers, one of them standing.
    say(600, hold=True, set=[{"id": "i22", "kind": "ask", "turn": "i13", "of": "allow", "title": "Run this command?", "what": "in ms/skip-idle-frames",
                              "code": "cargo bench idle_frames -- --save-baseline hidden", "why": "To keep this build's numbers for the comparison.",
                              "choices": [{"id": "allow", "name": "Allow", "main": True}, {"id": "always", "name": "Always allow cargo bench", "standing": True},
                                          {"id": "deny", "name": "Don’t Allow", "no": True}], "state": "open"}])
    say(300, set=[{"id": "i23", "kind": "step", "turn": "i13", "verb": "run", "title": "Running", "what": "cargo bench idle_frames -- --save-baseline hidden", "state": "doing", "out": ""}])
    say(900, grow={"id": "i23", "out": "idle_frames/hidden       time:   [8.0981 µs 8.1240 µs 8.1544 µs]\n"})
    say(600, set=[{"id": "i23", "kind": "step", "turn": "i13", "verb": "run", "title": "Ran", "what": "cargo bench idle_frames -- --save-baseline hidden", "state": "done", "exit": 0, "ms": 1500,
                   "out": "idle_frames/hidden       time:   [8.0981 µs 8.1240 µs 8.1544 µs]\n"}])
    # A question: two of them, one at a time.
    say(500, hold=True, set=[{"id": "i24", "kind": "ask", "turn": "i13", "of": "choose", "title": "How should a hidden pane behave?", "questions": [
        {"id": "q1", "title": "How should a hidden pane behave?", "own": True, "choices": [
            {"id": "keep", "name": "Keep its last frame", "about": "Comes back at once and costs its memory"},
            {"id": "drop", "name": "Drop its frame", "about": "Draws anew when it is shown"}]},
        {"id": "q2", "title": "Which panes count as hidden?", "many": True, "choices": [
            {"id": "tabs", "name": "Tabs in the background"}, {"id": "min", "name": "Minimized windows"}, {"id": "split", "name": "Panes scrolled out of a split"}]}],
        "state": "open"}])
    say(300, set=[{"id": "i25", "kind": "text", "turn": "i13", "text": "", "open": True}])
    for words in ["A hidden pane now draws ", "**0 frames** while idle, ", "against 414 a second before."]:
        say(250, grow={"id": "i25", "text": words})
    say(200, set=[{"id": "i25", "kind": "text", "turn": "i13", "text": "A hidden pane now draws **0 frames** while idle, against 414 a second before."}])
    # And then the limit: the turn fails, the queue is held.
    say(800, set=[{"id": "i26", "kind": "note", "turn": "i13", "tone": "warn", "text": "Your 5-hour limit is used up until 18:00.",
                   "action": {"id": "continue-at-reset", "name": "Go On at 18:00"}}],
        state={"limit": {"until": 10800000, "name": "5-hour limit"}})
    say(0, end="failed")
    return out


TURKISH = [
    "Çalışma alanındaki değişiklikleri gözden geçirdim; ığdır, şöyle, güç, öğle ve ılık sözcükleri doğru sıralanıyor.",
    "İstanbul’daki sunucuya bağlanırken ŞİFRE değil anahtar kullanılmalı: “ı” ile “i” büyük harfte İ ve I olur.",
    "Lütfen şu dosyayı açıp düzelt: `src/çeviri.rs` — üçüncü satırdaki öğe yanlış.",
]
EMOJI = ["🌙", "🚀", "👩‍💻", "🇹🇷", "🧑🏽‍🔬", "✅", "⚠️", "🫠", "🏳️‍🌈", "👨‍👩‍👧‍👦"]
LONG = ["Pneumonoultramicroscopicsilicovolcanoconiosis", "Muvaffakiyetsizleştiricileştiriveremeyebileceklerimizdenmişsinizcesine",
        "https://example.com/" + "a-very-long-path-segment/" * 12 + "index.html?query=" + "x" * 80, "x" * 300]


def code(rng, rows):
    body = ["use std::collections::HashMap;", "", "/// A cache that forgets the oldest first.", "pub struct Cache<K, V> {", "    map: HashMap<K, V>,", "    order: Vec<K>,", "}", ""]
    while len(body) < rows - 2:
        n = len(body)
        body += [f"pub fn step_{n}(input: &[u8]) -> Result<usize, String> {{",
                 f"    let total = input.iter().map(|&b| usize::from(b) * {rng.randint(2, 99)}).sum::<usize>();",
                 f"    if total > {rng.randint(1000, 99999)} {{ return Err(format!(\"too large: {{total}}\")); }}",
                 "    Ok(total)", "}", ""]
    body = body[:rows - 2]
    return "```rust\n" + "\n".join(body) + "\n```"


def table(rng, cols, rows):
    head = "| " + " | ".join(f"Column {c} with a long heading" for c in range(cols)) + " |"
    rule = "|" + "|".join("---" for _ in range(cols)) + "|"
    lines = [head, rule]
    for r in range(rows):
        lines.append("| " + " | ".join(f"{rng.random() * 1000:.2f} ms" if c else f"row {r} {rng.choice(EMOJI)}" for c in range(cols)) + " |")
    return "\n".join(lines)


def long_script():
    rng = random.Random(18)
    out = [line(agent="claude", name="Claude Code")]
    out.append(line(after=0, state={"options": OPTIONS, "can": CAN, "context": {"used": 812000, "of": 1000000}, "form": "chat"}))
    items, n = [], 0

    def new(kind, **v):
        nonlocal n
        n += 1
        item = {"id": f"i{n}", "kind": kind, **v}
        items.append(item)
        return item

    turn_no = 0
    while n < 3000:
        turn_no += 1
        words = rng.choice([
            "Fix the flaky test in the renderer.", TURKISH[turn_no % 3], f"Can you explain {rng.choice(LONG)}?",
            "Make it faster " + rng.choice(EMOJI) + " and keep the numbers.", "Line one\nline two\n\nand a third paragraph."])
        new("user", text=words, files=[{"name": "screenshot.png", "type": "image/png", "bytes": 182733, "path": "/tmp/screenshot.png"}] if turn_no % 9 == 0 else [], state="sent")
        end = ["done", "done", "done", "stopped", "failed", "unknown"][turn_no % 6]
        turn = new("turn", began=-(4000 - turn_no) * 60000, **({} if end == "unknown" else {"ms": rng.randint(800, 600000)}), end=end,
                   **({"files": 3, "add": 120, "del": 14} if turn_no % 4 == 0 else {}))
        tid = turn["id"]
        new("thought", turn=tid, text=rng.choice(TURKISH + ["Let me look at the code first.", "The failure is a race between the two threads."]), ms=rng.randint(300, 9000))
        new("plan", turn=tid, steps=[{"text": "Read the code", "state": "done"}, {"text": "Change it", "state": "done" if end == "done" else "doing"}, {"text": "Run the tests", "state": "next"}])
        for verb, title, what in [("read", "Read", "src/main.rs"), ("search", "Searched", "fn render"), ("fetch", "Fetched", "https://docs.rs/vt"), ("tool", "Called", "github · list_pull_requests")]:
            new("step", turn=tid, verb=verb, title=title, what=what, state=rng.choice(["done", "done", "failed"]), ms=rng.randint(10, 3000))
        new("step", turn=tid, verb="edit", title="Edited", what="src/çeviri.rs", state="done", add=7, **{"del": 2}, diff=DIFF_RENDER)
        out_text = "".join(f"line {k} of output {rng.choice(EMOJI)}\n" for k in range(rng.randint(3, 400)))
        new("step", turn=tid, verb="run", title="Ran", what="cargo test --workspace", state="done" if end == "done" else "stopped", exit=0 if end == "done" else 101, ms=rng.randint(100, 90000), out=out_text[-4000:], **({"cut": len(out_text) - 4000} if len(out_text) > 4000 else {}))
        sub = new("step", turn=tid, verb="agent", title="Asked a sub-agent", what="Find every caller of draw()", state="done", ms=40000)
        new("step", turn=tid, **{"in": sub["id"]}, verb="search", title="Searched", what="draw(", state="done")
        new("text", turn=tid, **{"in": sub["id"]}, text="Found 14 callers in 6 files.")
        if turn_no % 3 == 0:
            new("ask", turn=tid, of="allow", title="Run this command?", code="rm -rf target/ && cargo build --release",
                choices=[{"id": "allow", "name": "Allow", "main": True}, {"id": "deny", "name": "Don’t Allow", "no": True}],
                answer={"by": rng.choice(["Burak’s iPhone", "MacBook Pro", "Pixel 9"]), "choice": "allow"}, state="answered")
        if turn_no % 5 == 0:
            new("ask", turn=tid, of="choose", title="Which way?", questions=[{"id": "q1", "title": "Which way?", "choices": [{"id": "a", "name": "The short way"}, {"id": "b", "name": "The long way", "about": "Safer"}]}],
                answer={"by": "Burak’s iPhone", "answers": {"q1": ["b"]}}, state="answered")
        if turn_no % 7 == 0:
            new("ask", turn=tid, of="allow", title="Edit this file?", what="src/lib.rs", choices=[{"id": "allow", "name": "Allow"}], state="gone")
        body = rng.choice([
            "Done. " + " ".join(TURKISH) + " " + " ".join(rng.choice(EMOJI) for _ in range(8)),
            "Here is the table:\n\n" + table(rng, 12, 6),
            "The whole file:\n\n" + code(rng, 300),
            "A word that does not break: " + rng.choice(LONG) + "\n\n- a list\n  - nested\n1. numbered\n- [x] a box\n\n> a quote\n\n---\n\n~~struck~~ *italic* **bold** [a link](https://example.com)",
            "# Heading\n\n## Smaller\n\nPlain paragraph with `code` and <b>raw HTML shown as text</b>.",
        ])
        new("text", turn=tid, text=body)
        if end == "failed":
            new("note", turn=tid, tone="bad", text="Claude Code stopped: the API answered 529 Overloaded.", more="Request id req_011CRb… · retried 10 times")
        elif end == "unknown":
            new("note", turn=tid, tone="warn", text="Claude Code was lost unseen; this turn may be incomplete.")
        if turn_no % 11 == 0:
            new("note", tone="plain", text="Context compacted: 812,000 → 41,000 tokens.")
        if turn_no % 13 == 0:
            new("note", tone="warn", text="Your weekly limit is used up until Monday 09:00.", action={"id": "continue-at-reset", "name": "Go On on Monday"})
        if turn_no % 8 == 0:
            new("shelf", title="A kind this version does not know, with a title")
            new("shelf", payload={"no": "title"})
    items = items[:3000]
    for at in range(0, len(items), 100):
        out.append(line(after=0, set=items[at:at + 100]))
    return out


os.makedirs(OUT, exist_ok=True)
for name, lines in [("orbit.jsonl", orbit()), ("long.jsonl", long_script())]:
    with open(os.path.join(OUT, name), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print(name, len(lines), "lines", os.path.getsize(os.path.join(OUT, name)), "bytes")
