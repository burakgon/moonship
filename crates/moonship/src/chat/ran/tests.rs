use super::ends::{Own, Said, said};
use super::line::{End, Kind, Part, Why, apart};
use super::*;

const FOLDER: &str = "/home/ada/orbit";

fn parts(line: &str, end: End) -> Option<Vec<Part>> {
    apart(line, &end, &mut FOLDER.to_owned(), FOLDER, &[])
}

/// What a line is made of, in short: "tests + build", "other (cargo fmt)",
/// "unknown"; "nothing" where no command is worth a word, "whole" where it
/// is not taken apart.
fn made(line: &str) -> String {
    let Some(parts) = parts(line, End::With(0)) else { return "whole".into() };
    let one = |part: &Part| {
        let what = match part.check {
            Some((kind, _)) => kind.word(),
            None if part.unknown => "unknown",
            None => "other",
        };
        let writes = part.writes.as_ref().filter(|_| !part.away).map(|name| format!(" ({name})")).unwrap_or_default();
        format!("{what}{writes}")
    };
    let all: Vec<String> = parts.iter().filter(|part| !part.idle && (!part.follows || part.unknown)).map(one).collect();
    if all.is_empty() { "nothing".into() } else { all.join(" + ") }
}

#[test]
fn a_command_line_is_taken_apart_into_its_tests_its_checks_and_the_rest() {
    let table = [
        // Tests by their first words.
        ("cargo test", "tests"),
        ("cargo t -p engine", "tests"),
        ("cargo +nightly test --workspace -- --nocapture", "tests"),
        ("cargo nextest run", "tests"),
        ("go test ./...", "tests"),
        ("pytest -q tests/test_a.py::test_x", "tests"),
        ("tox -e py311", "tests"),
        ("python -m unittest discover", "tests"),
        ("python3.12 -m pytest", "tests"),
        ("npx jest src/a.test.ts", "tests"),
        ("npx --yes vitest@3 run", "tests"),
        ("pnpm exec vitest run", "tests"),
        ("./node_modules/.bin/mocha", "tests"),
        ("npx ava", "tests"),
        ("npx playwright test --project=chromium", "tests"),
        ("npx cypress run", "tests"),
        ("node --test tests/", "tests"),
        ("bun test", "tests"),
        ("deno test -A", "tests"),
        ("swift test --filter Orbit", "tests"),
        ("xcrun xcodebuild -scheme Orbit -destination 'platform=iOS Simulator,name=iPhone 17' test", "tests"),
        ("xcodebuild test-without-building -scheme Orbit", "tests"),
        ("./gradlew :app:testDebugUnitTest", "tests"),
        ("gradle check", "tests"),
        ("mvn -q verify", "tests"),
        ("dotnet test", "tests"),
        ("bundle exec rspec", "tests"),
        ("rake test", "tests"),
        ("vendor/bin/phpunit", "tests"),
        ("mix test", "tests"),
        ("ctest --test-dir build", "tests"),
        // Checks.
        ("cargo build --release", "build"),
        ("cargo test --no-run", "build"),
        ("go build ./cmd/orbit", "build"),
        ("swift build", "build"),
        ("xcodebuild -scheme Tests build", "build"),
        ("xcodebuild build-for-testing -scheme test", "build"),
        ("./gradlew assembleDebugAndroidTest", "build"),
        ("npx vite build", "build"),
        ("npx next build", "build"),
        ("cmake --build build", "build"),
        ("cargo check --all-features", "types"),
        ("npx tsc --noEmit", "types"),
        ("uv run mypy src", "types"),
        ("pyright", "types"),
        ("go vet ./...", "types"),
        ("cargo clippy --all-targets -- -D warnings", "lint"),
        ("npx eslint .", "lint"),
        ("npx eslint . --fix", "lint (eslint --fix)"),
        ("npx @biomejs/biome check", "lint"),
        ("ruff check .", "lint"),
        ("golangci-lint run", "lint"),
        ("swiftlint", "lint"),
        ("shellcheck install.sh", "lint"),
        ("cargo fmt --all -- --check", "format"),
        ("npx prettier --check .", "format"),
        ("black --check src", "format"),
        ("ruff format --check", "format"),
        // Those that write files are no checks.
        ("cargo fmt", "other (cargo fmt)"),
        ("npx prettier --write src", "other (prettier --write)"),
        ("gofmt -w .", "other (gofmt)"),
        // It ends with 0 whatever it finds.
        ("gofmt -l .", "other"),
        // By name.
        ("npm test", "tests"),
        ("npm run test:unit -- --watch=false", "tests"),
        ("pnpm --filter web e2e", "tests"),
        ("yarn workspace web test", "tests"),
        ("bun run build", "build"),
        ("npm run typecheck", "types"),
        ("npm run format:check", "format"),
        ("npm run format", "unknown (npm run format)"),
        ("corepack pnpm test", "tests"),
        ("npx -c 'vitest run'", "tests"),
        ("npm exec -c 'eslint . && vitest run'", "lint + tests"),
        ("dotnet vstest tests/bin/Orbit.Tests.dll", "tests"),
        ("dotnet bin/Orbit.Tests.dll", "unknown"),
        // Its name has the word, and it runs none.
        ("npm run test:types", "types"),
        ("npm run test:lint", "lint"),
        ("npm run e2e:install", "unknown"),
        ("make test-db-up", "unknown"),
        ("./scripts/test-setup.sh", "unknown"),
        ("make -j8 lint test", "lint + tests"),
        ("just test engine", "tests"),
        ("python3 tools/test-chromium.py", "tests"),
        ("bash -x ./test.sh", "tests"),
        ("./test", "tests"),
        // The tests, a linter or all of it: nobody knows.
        ("make check", "unknown"),
        ("npm run check", "unknown"),
        ("./check.sh -q", "unknown"),
        ("npm run dev", "unknown"),
        ("./scripts/run-all.sh", "unknown"),
        ("bin/tree", "unknown"),
        // What stands before a command, and around it.
        ("cd web && RUST_LOG=debug timeout -k 5 600 nice -n 10 cargo test", "tests"),
        ("env -u HOME CI=1 time npx vitest run", "tests"),
        ("bash -lc 'cd web && npm test'", "tests"),
        ("(cd web && npm test) 2>&1 | tail -5", "tests"),
        ("# all of it\ncargo build\ncargo test # and this", "build + tests"),
        ("cargo test 2>&1 | tee log.txt | tail -5; echo \"exit $?\"", "tests"),
        ("cargo fmt && cargo clippy && cargo test", "other (cargo fmt) + lint + tests"),
        ("./gradlew assembleDebug testDebugUnitTest", "build + tests"),
        // Nothing of the kind.
        ("git status && git diff --stat", "other + other"),
        ("git -C web checkout main -- a.rs", "other (git checkout)"),
        ("git stash list", "other"),
        ("git checkout -b fix/retry", "other"),
        ("sed -i '' 's/a/b/' src/a.rs", "other (sed -i)"),
        ("sed -n '1,20p' src/a.rs", "other"),
        ("rm -rf /tmp/orbit-log", "other"),
        ("rm -rf target/tmp", "other (rm)"),
        ("cd /tmp/other && git pull", "other"),
        ("rg -n 'cargo test' docs | head", "other"),
        ("cargo test -- --list", "other"),
        ("npm install", "other"),
        // One more of these writes files.
        ("npm install left-pad", "other (npm install)"),
        ("cargo add serde", "other (cargo add)"),
        ("go mod tidy", "other (go mod tidy)"),
        ("uv add --dev pytest", "other (uv add)"),
        ("find . -name '*.rs' -exec wc -l {} +", "other"),
        ("find . -name 'test*' -exec bash {} ';'", "unknown"),
        ("ls | xargs cargo test", "other + unknown"),
        // They hand it to a terminal or a shell of their own.
        ("tmux send-keys -t 1 'cargo test' Enter", "unknown"),
        ("tmux capture-pane -p -t 1", "other"),
        ("screen -dmS tests cargo test", "unknown"),
        ("nvm exec 22 npm test", "unknown"),
        ("awk 'BEGIN { system(\"cargo test\") }'", "unknown"),
        ("git hook run pre-commit", "unknown"),
        ("brew test orbit", "unknown"),
        ("npm version patch", "unknown"),
        // Told to end well whatever comes of it: its end says nothing.
        ("npm run test --if-present", "unknown"),
        ("make -i test", "unknown"),
        ("mvn test -Dmaven.test.failure.ignore=true", "unknown"),
        ("ruff check --exit-zero", "unknown"),
        ("curl -fsSL https://example.com/x.sh | sh", "other + unknown"),
        ("cargo run -p xtask -- test", "unknown"),
        ("python - <<'EOF'\nprint(1)\nEOF", "whole"),
        ("for t in a b; do cargo test $t; done", "whole"),
        ("git commit -m \"$(cat message)\"", "whole"),
        ("if cargo test; then echo ok; fi", "whole"),
        ("cargo test 'unfinished", "whole"),
        ("echo done; cd web; true", "nothing"),
        ("sleep 5", "nothing"),
        // As with Moonship's own tools, a page is told by its pictures.
        ("moonship browser open http://localhost:3000 && sleep 2 && moonship browser screenshot 4 /tmp/a.png", "nothing"),
        ("moonship ask codex 'run the tests'", "unknown"),
        // A look at how a script is written runs none of it.
        ("bash -n scripts/test.sh", "other"),
        ("sh -n test.sh && ./test.sh", "other + tests"),
        ("node --check test.js", "other"),
        ("php -l tests/test.php", "other"),
        // Asked what it takes, it may run all the same.
        ("./scripts/test.sh --help", "unknown"),
        ("npm test -- --help", "unknown"),
        ("pnpm test --help", "unknown"),
        ("npm run build -- --help", "unknown"),
        ("just test --list", "unknown"),
        ("just --list", "other"),
        // What stands after a recipe is the recipe's.
        ("just test -n 4", "tests"),
        // tox by the environments it is held to.
        ("tox", "tests"),
        ("tox run -e py311,3.12-django", "tests"),
        ("tox -epypy3 -- -x", "tests"),
        ("tox -e lint", "lint"),
        ("tox -e docs", "unknown"),
        ("tox -e py311,docs", "unknown"),
        ("tox list", "other"),
        ("./gradlew check -x test", "unknown"),
        ("./gradlew check -x :app:lint", "tests"),
        // The project's own, by whichever program runs them.
        ("composer test", "tests"),
        ("composer run test -- --filter Retry", "tests"),
        ("composer run-script test:unit", "tests"),
        ("composer exec phpunit", "tests"),
        ("composer serve", "unknown"),
        ("composer install --no-dev", "other"),
        ("pdm run test", "tests"),
        ("rye run test", "tests"),
        ("pipenv run test", "tests"),
        ("uv run test", "tests"),
        ("poetry run test --fast", "tests"),
        ("poetry run serve", "unknown"),
        ("rye test", "tests"),
        ("uv sync", "other"),
        ("uv tool run pytest", "unknown"),
        ("uv run --group dev pytest -q", "tests"),
        ("uv run -m pytest", "tests"),
        ("uv run timeout 60 pytest", "tests"),
        ("uv run python tools/run.py", "unknown"),
        ("uv run ruff format", "other (ruff format)"),
        ("uv --directory web run pytest", "tests"),
        ("poetry -C web run pytest", "tests"),
        ("bundle --gemfile web/Gemfile exec rspec", "tests"),
        ("bundle install", "other"),
        ("bundle outdated-tests", "unknown"),
        ("go -C web test ./...", "tests"),
        ("go -C web build ./...", "build"),
        ("go mod download", "other"),
        ("go one-of-next-year", "unknown"),
    ];
    let wrong: Vec<String> = table.iter().filter(|(line, says)| made(line) != *says).map(|(line, says)| format!("{line:?}: {:?}, not {says:?}", made(line))).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // One of the project's own is what the project says it is.
    let own = [("mobile/Scripts/ui.sh".to_owned(), Kind::Tests), ("cd web && ./check-all".to_owned(), Kind::Lint)];
    let kind = |line: &str| apart(line, &End::With(0), &mut FOLDER.to_owned(), FOLDER, &own).unwrap().iter().find_map(|part| part.check).map(|check| check.0);
    assert_eq!((kind("cd /home/ada/orbit && mobile/Scripts/ui.sh 2>&1 | tail"), kind("cd web && ./check-all"), kind("mobile/Scripts/ui.sh --fast")), (Some(Kind::Tests), Some(Kind::Lint), None));
}

/// How each test or check of a line ended, as the line's own end tells it.
fn ended(line: &str, end: End) -> Vec<End> {
    parts(line, end).unwrap().into_iter().filter(|part| part.check.is_some()).map(|part| part.end).collect()
}

#[test]
fn whose_the_exit_status_of_a_line_is() {
    let piped = |by: &str| End::Hidden(Why::Piped(by.into()));
    let joined = || End::Hidden(Why::Joined);
    let untold = || End::Hidden(Why::Untold);
    let table = [
        ("cargo test", End::With(101), vec![End::With(101)]),
        ("cd web && npm test", End::With(1), vec![End::With(1)]),
        ("cargo test && echo well", End::With(101), vec![End::With(101)]),
        ("cargo build && cargo test", End::With(0), vec![End::With(0), End::With(0)]),
        ("cargo build && cargo test", End::With(101), vec![joined(), joined()]),
        ("cargo test | tail -5", End::With(0), vec![piped("tail")]),
        ("cargo test 2>&1 | grep -v warning | tail -5", End::With(0), vec![piped("tail")]),
        ("set -o pipefail; cargo test | tail -5", End::With(0), vec![End::With(0)]),
        ("set -eo pipefail\ncargo test | tail -5", End::With(101), vec![End::With(101)]),
        ("set -o pipefail; cargo test | grep ok", End::With(1), vec![piped("grep")]),
        ("bash -o pipefail -c 'cargo test | tee log'", End::With(101), vec![End::With(101)]),
        ("cargo test; echo $?", End::With(0), vec![joined()]),
        ("cargo clippy; cargo test", End::With(0), vec![joined(), End::With(0)]),
        ("set -e; cargo clippy; cargo test", End::With(0), vec![End::With(0), End::With(0)]),
        ("set -e; cargo clippy; cargo test", End::With(101), vec![joined(), joined()]),
        ("set -e; cargo clippy; set +e; cargo test; echo $?", End::With(0), vec![End::With(0), joined()]),
        ("set -o pipefail; cargo clippy | tail; set +o pipefail; cargo test | tail", End::With(0), vec![piped("tail"), piped("tail")]),
        ("cargo test || true", End::With(0), vec![joined()]),
        ("cargo test || exit 1", End::With(0), vec![End::With(0)]),
        ("cargo test || exit 1", End::With(1), vec![End::Failed]),
        ("cargo test &", End::With(0), vec![joined()]),
        ("cargo test", untold(), vec![untold()]),
        ("cargo test | tail", untold(), vec![piped("tail")]),
        ("cargo build && cargo test", End::Cut, vec![joined(), End::Cut]),
        ("cargo test | tail", End::Cut, vec![End::Cut]),
        ("./gradlew assembleDebug testDebugUnitTest", End::With(1), vec![joined(), joined()]),
        ("[ -f x ] && cargo test", End::With(1), vec![joined()]),
        // The shell may have left before it came to them.
        ("[ -d web ] || exit 0; npm test", End::With(0), vec![joined()]),
        ("[ -d web ] && exit 0; npm test", End::With(0), vec![joined()]),
        ("[ -d web ] || exit 0; cd web && npm test", End::With(0), vec![joined()]),
        ("[ -d web ] || exit; npm test", End::With(0), vec![joined()]),
        ("command -v npm || return 0\nnpm test", End::With(0), vec![joined()]),
        ("cargo build || exit 1; cargo test", End::With(1), vec![joined(), joined()]),
        // Not with this status, not where that is a shell of its own, and
        // where a `cd` failed that says so itself.
        ("[ -d web ] || exit 0; npm test", End::With(1), vec![End::With(1)]),
        ("[ -d web ] || exit 1; npm test", End::With(0), vec![End::With(0)]),
        ("cargo build || exit 1; cargo test", End::With(101), vec![joined(), End::With(101)]),
        ("([ -d web ] || exit 0); npm test", End::With(0), vec![End::With(0)]),
        ("cd web || exit 1; npm test", End::With(1), vec![End::With(1)]),
    ];
    let wrong: Vec<String> = table.iter().filter(|(line, end, says)| ended(line, end.clone()) != *says).map(|(line, end, says)| format!("{line:?} with {end:?}: {:?}, not {says:?}", ended(line, end.clone()))).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_line_too_long_or_too_deep_is_one_nobody_knows() {
    let deep = |n: usize| format!("{}cargo test{}", "(".repeat(n), ")".repeat(n));
    let many = |n: usize| format!("{}cargo test", "export A=1;".repeat(n));
    // As far as it is read, any stack is enough for it.
    for line in [deep(64), format!("cargo test{}", " || true".repeat(64)), format!("cargo test{}", " && true || true".repeat(64)), many(200)] {
        assert_eq!(made(&line), "tests", "{} of {}", &line[..20], line.len());
    }
    for line in [deep(5_000), format!("cargo test{}", " || true".repeat(1_900)), many(1_000), deep(200_000), "ls;".repeat(100_000)] {
        assert_eq!(made(&line), "whole", "{} of {}", &line[..20], line.len());
    }
    assert_eq!(made(&format!("{}cargo test", "xargs ".repeat(2_600))), "unknown");
    assert_eq!(made(&format!("{}test", "pnpm ".repeat(3_000))), "unknown");
}

/// What the last lines of the one test or check of `line` say, whose exit
/// status is not known.
fn says(line: &str, text: &str) -> Said {
    let all = parts(line, End::Hidden(Why::Untold)).unwrap();
    said(all.iter().find(|part| part.check.is_some()).unwrap(), &ends::plain(text), false)
}

fn count(how: Own, passed: u64, failed: u64, skipped: u64) -> Said {
    let some = |n: u64| (n > 0).then_some(n);
    Said { how: Some(how), passed: some(passed), failed: some(failed), skipped: some(skipped) }
}

fn just(how: Own) -> Said {
    count(how, 0, 0, 0)
}

const CARGO: &str = "   Compiling orbit v0.1.0\n    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.31s\n     Running unittests src/lib.rs (target/debug/deps/orbit-1)\n\nrunning 40 tests\n........................................\ntest result: ok. 39 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.31s\n\n     Running tests/retry.rs\n\nrunning 3 tests\n...\ntest result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s\n\n   Doc-tests orbit\n\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";

#[test]
fn the_last_lines_of_each_tool_say_how_its_run_ended_and_how_many() {
    use Own::{Empty, Failed, Passed};
    let table: Vec<(&str, &str, Said)> = vec![
        ("cargo test", CARGO, count(Passed, 42, 0, 1)),
        ("cargo test", "running 42 tests\ntest result: FAILED. 41 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.3s\n\nerror: test failed, to rerun pass `--lib`\n", count(Failed, 41, 1, 0)),
        ("cargo test", "error[E0425]: cannot find value `x`\nerror: could not compile `orbit` (lib test) due to 1 previous error\n", just(Failed)),
        ("cargo test nothing", "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.00s\n", just(Empty)),
        // A program of the tests that fell over has no line of its own.
        ("cargo test", "running 3 tests\ntest result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\nrunning 9 tests\n", Said::default()),
        ("cargo test", "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\nerror: test failed, to rerun pass `--test b`\n\nCaused by:\n  process didn't exit successfully (signal: 11, SIGSEGV)\n", just(Failed)),
        ("cargo nextest run", "     Summary [   0.012s] 42 tests run: 42 passed (1 slow), 2 skipped\n", count(Passed, 42, 0, 2)),
        ("cargo nextest run", "     Summary [   0.012s] 1 test run: 1 passed, 0 skipped\n", count(Passed, 1, 0, 0)),
        ("cargo nextest run", "     Summary [   1.012s] 43/60 tests run: 41 passed, 2 failed, 0 skipped\nerror: test run failed\n", count(Failed, 41, 2, 0)),
        ("cargo nextest run", "     Summary [   1.012s] 43 tests run: 42 passed, 1 timed out, 0 skipped\n", just(Failed)),
        ("pytest", "============ 1 failed, 41 passed, 3 skipped, 2 warnings in 0.12s ============\n", count(Failed, 41, 1, 3)),
        ("pytest -q", ".....\n42 passed in 62.31s (0:01:02)\n", count(Passed, 42, 0, 0)),
        ("pytest", "==== 41 passed, 1 error in 0.52s ====", just(Failed)),
        ("pytest -k none", "==== 42 deselected in 0.02s ====", just(Empty)),
        ("pytest", "==== no tests ran in 0.02s ====", just(Empty)),
        ("python -m unittest", "Ran 42 tests in 0.012s\n\nOK (skipped=2)\n", count(Passed, 40, 0, 2)),
        ("python -m unittest", "Ran 42 tests in 0.012s\n\nFAILED (failures=1)\n", count(Failed, 41, 1, 0)),
        ("python -m unittest", "Ran 42 tests in 0.012s\n\nFAILED (failures=2, errors=1)\n", just(Failed)),
        ("python -m unittest", "Ran 0 tests in 0.000s\n\nNO TESTS RAN\n", just(Empty)),
        ("npx jest", "Test Suites: 1 failed, 4 passed, 5 total\nTests:       1 failed, 2 skipped, 41 passed, 44 total\nSnapshots:   0 total\nTime:        1.2 s\n", count(Failed, 41, 1, 2)),
        ("npx jest", "Test Suites: 5 passed, 5 total\nTests:       42 passed, 42 total\n", count(Passed, 42, 0, 0)),
        // A file that could not be loaded failed without a test.
        ("npx jest", "Test Suites: 1 failed, 4 passed, 5 total\nTests:       41 passed, 41 total\n", just(Failed)),
        ("npx jest nothing", "No tests found, exiting with code 1\n", just(Empty)),
        ("npx vitest run", "\u{1b}[2m Test Files \u{1b}[22m \u{1b}[1m\u{1b}[32m5 passed\u{1b}[39m\u{1b}[22m\u{1b}[90m (5)\u{1b}[39m\n\u{1b}[2m      Tests \u{1b}[22m \u{1b}[1m\u{1b}[32m42 passed\u{1b}[39m\u{1b}[22m\u{1b}[90m (42)\u{1b}[39m\n   Start at  10:00:00\n", count(Passed, 42, 0, 0)),
        ("npx vitest run", " Test Files  1 failed | 4 passed (5)\n      Tests  1 failed | 41 passed | 2 skipped (44)\n", count(Failed, 41, 1, 2)),
        ("npx vitest run", " Test Files  5 passed (5)\n      Tests  42 passed (42)\n     Errors  1 error\n", just(Failed)),
        ("npx vitest run", "No test files found, exiting with code 1\n", just(Empty)),
        ("npx playwright test", "Running 42 tests using 4 workers\n\n  1 failed\n    [chromium] › a.spec.ts:3:1 › x ───\n  3 skipped\n  38 passed (3.2s)\n", count(Failed, 38, 1, 3)),
        ("npx playwright test", "\n  41 passed (3.2s)\n", count(Passed, 41, 0, 0)),
        ("npx mocha", "\n  42 passing (15ms)\n  3 pending\n", count(Passed, 42, 0, 3)),
        ("npx mocha", "\n  41 passing (15ms)\n  1 failing\n\n  1) retry\n", count(Failed, 41, 1, 0)),
        ("bun test", " 42 pass\n 3 skip\n 0 fail\n 100 expect() calls\nRan 45 tests across 3 files. [15.00ms]\n", count(Passed, 42, 0, 3)),
        ("bun test", " 41 pass\n 1 fail\n", count(Failed, 41, 1, 0)),
        ("deno test", "ok | 42 passed (3 steps) | 0 failed | 2 ignored (15ms)\n", count(Passed, 42, 0, 2)),
        ("deno test", "FAILED | 41 passed | 1 failed (15ms)\n\nerror: Test failed\n", count(Failed, 41, 1, 0)),
        ("swift test", "Test Suite 'All tests' passed at 2026-12-23 10:00:00.000.\n\t Executed 12 tests, with 0 failures (0 unexpected) in 0.012 (0.015) seconds\n✔ Test run with 30 tests in 3 suites passed after 0.012 seconds.\n", count(Passed, 42, 0, 0)),
        ("swift test", "✘ Test run with 42 tests in 3 suites failed after 0.012 seconds with 1 issue.\n", just(Failed)),
        ("swift test", "Test Suite 'All tests' failed at 2026-12-23 10:00:00.000.\n\t Executed 42 tests, with 2 failures (0 unexpected) in 0.012 (0.015) seconds\n", just(Failed)),
        ("xcodebuild test", "Test Suite 'All tests' passed at 2026-12-23 10:00:00.000.\n\t Executed 42 tests, with 2 tests skipped and 0 failures (0 unexpected) in 0.012 (0.015) seconds\n\n** TEST SUCCEEDED **\n", count(Passed, 40, 0, 2)),
        ("xcodebuild test", "** TEST SUCCEEDED **\n", just(Passed)),
        ("xcodebuild test", "** TEST FAILED **\n", just(Failed)),
        ("xcodebuild test", "** BUILD SUCCEEDED **\n", Said::default()),
        ("go test ./...", "ok  \texample.com/a\t0.012s\n?   \texample.com/b\t[no test files]\n", just(Passed)),
        ("go test ./...", "ok  \texample.com/a\t0.012s\nFAIL\texample.com/b\t0.010s\nFAIL\n", just(Failed)),
        ("go test ./b", "?   \texample.com/b\t[no test files]\n", just(Empty)),
        ("./gradlew test", "> Task :test\nBUILD SUCCESSFUL in 3s\n", just(Passed)),
        ("./gradlew test", "> Task :test NO-SOURCE\nBUILD SUCCESSFUL in 3s\n", just(Empty)),
        ("./gradlew test", "> Task :compileKotlin FAILED\nBUILD FAILED in 3s\n", just(Failed)),
        ("mvn test", "[INFO] Tests run: 30, Failures: 0, Errors: 0, Skipped: 0, Time elapsed: 0.1 s -- in com.example.ATest\n[INFO] Results:\n[INFO] Tests run: 30, Failures: 0, Errors: 0, Skipped: 0\n[INFO] Tests run: 14, Failures: 0, Errors: 0, Skipped: 2\n[INFO] BUILD SUCCESS\n", count(Passed, 42, 0, 2)),
        ("cargo build", "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.05s\n", just(Passed)),
        ("cargo clippy", "error: could not compile `orbit` (lib) due to 2 previous errors\n", just(Failed)),
        ("npx tsc --noEmit", "src/a.ts(3,5): error TS2322: Type 'string' is not assignable to type 'number'.\n", just(Failed)),
        ("npx tsc --noEmit", "", Said::default()),
        ("mypy src", "Success: no issues found in 5 source files\n", just(Passed)),
        ("pyright", "2 errors, 0 warnings, 0 informations\n", just(Failed)),
        ("ruff check", "Found 3 errors.\n", just(Failed)),
        // By name whichever of them it runs.
        ("npm test", "> orbit@1.0.0 test\n> jest\n\nTest Suites: 5 passed, 5 total\nTests:       96 passed, 96 total\n", count(Passed, 96, 0, 0)),
        ("npm test", "Tests:       96 passed, 96 total\nTest Suites: 5 passed, 5 total\nnpm error code ELIFECYCLE\n", Said::default()),
        ("make test", "all done\n", Said::default()),
        // A folder is called so, and nothing ran.
        ("make test", "make: 'test' is up to date.\n", just(Empty)),
        ("make test", "make: Nothing to be done for 'test'.\n", just(Empty)),
        ("make test", "make[1]: Nothing to be done for 'all'.\n42 passed in 0.12s\n", count(Passed, 42, 0, 0)),
        // Of those whose exit status says how it ended, that there was none.
        ("rspec -e Nope", "Run options: include {:full_description=>/Nope/}\n\nAll examples were filtered out\n\nFinished in 0.0003 seconds\n0 examples, 0 failures\n", just(Empty)),
        ("rspec", "Finished in 0.3 seconds\n42 examples, 0 failures\n", count(Passed, 42, 0, 0)),
        ("bundle exec rspec", "42 examples, 1 failure, 2 pending\n\nFailed examples:\n\nrspec ./spec/retry_spec.rb:3 # Retry once\n", count(Failed, 39, 1, 2)),
        ("bundle exec rspec", "0 examples, 0 failures, 1 error occurred outside of examples\n", just(Failed)),
        ("ctest --test-dir build", "Test project /home/ada/orbit/build\nNo tests were found!!!\n", just(Empty)),
        ("ctest", "100% tests passed, 0 tests failed out of 42\n\nTotal Test time (real) =   0.01 sec\n", count(Passed, 42, 0, 0)),
        ("ctest", "100% tests passed out of 42\n\nTotal Test time (real) =   0.01 sec\n", count(Passed, 42, 0, 0)),
        ("ctest", "98% tests passed, 1 tests failed out of 42\n\nTotal Test time (real) =   0.01 sec\n\nThe following tests FAILED:\n\t  7 - retry (Failed)\nErrors while running CTest\n", count(Failed, 41, 1, 0)),
        // It counts those that are switched off among them.
        ("ctest", "100% tests passed, 0 tests failed out of 42\n\nTotal Test time (real) =   0.01 sec\n\nThe following tests did not run:\n\t  7 - retry (Disabled)\n", just(Passed)),
        ("mix test", "Finished in 0.02 seconds (0.00s async, 0.02s sync)\n2 doctests, 41 tests, 1 failure, 1 skipped\n\nRandomized with seed 1\n", count(Failed, 41, 1, 1)),
        ("mix test --only slow", "12 tests, 0 failures, 12 excluded\n", just(Empty)),
        ("mix test --only slow", "12 tests, 0 failures, 10 excluded\n", count(Passed, 2, 0, 10)),
        // Its later versions count those apart, and its last say it otherwise.
        ("mix test --only slow", "2 tests, 0 failures (10 excluded)\n", count(Passed, 2, 0, 0)),
        ("mix test", "Result: 455 passed (70 doctests, 385 tests), 1 skipped\n", just(Passed)),
        ("mix test", "Result: 447/455 passed (70/70 doctests, 377/385 tests)\n", just(Failed)),
        ("dotnet test --filter Nope", "No test matches the given testcase filter `Nope` in /home/ada/orbit/a.dll\n", just(Empty)),
        ("dotnet test --filter Retry", "No test matches the given testcase filter `Retry` in /home/ada/orbit/a.dll\nPassed!  - Failed:     0, Passed:    12, Skipped:     0, Total:    12, Duration: 1 s - b.dll (net8.0)\n", count(Passed, 12, 0, 0)),
        ("node --test", "\u{2139} tests 0\n\u{2139} suites 0\n\u{2139} pass 0\n\u{2139} fail 0\n", just(Empty)),
        ("node --test", "TAP version 13\n1..0\n# tests 0\n# suites 0\n# pass 0\n# fail 0\n", just(Empty)),
        ("node --test", "\u{2139} tests 44\n\u{2139} suites 3\n\u{2139} pass 41\n\u{2139} fail 1\n\u{2139} cancelled 0\n\u{2139} skipped 2\n\u{2139} todo 0\n\u{2139} duration_ms 41.2\n", count(Failed, 41, 1, 2)),
        ("dotnet test", "Failed!  - Failed:     1, Passed:    29, Skipped:     2, Total:    32, Duration: 1 s - a.dll (net8.0)\nPassed!  - Failed:     0, Passed:    12, Skipped:     0, Total:    12, Duration: 1 s - b.dll (net8.0)\n", count(Failed, 41, 1, 2)),
        ("dotnet test", "Test summary: total: 44, failed: 1, succeeded: 41, skipped: 2, duration: 1.1s\nBuild failed with 1 error(s) in 2.3s\n", count(Failed, 41, 1, 2)),
        ("dotnet test", "Test run summary: Passed! - bin/Debug/net9.0/a.dll (net9.0|x64)\n  total: 42\n  failed: 0\n  succeeded: 42\n  skipped: 0\n  duration: 31ms\n", count(Passed, 42, 0, 0)),
        ("dotnet test", "  Determining projects to restore...\n  All projects are up-to-date for restore.\n", just(Own::Unseen)),
        ("vendor/bin/phpunit --filter Nope", "PHPUnit 11.0.0\n\nNo tests executed!\n", just(Empty)),
        ("vendor/bin/phpunit", "OK (42 tests, 84 assertions)\n", count(Passed, 42, 0, 0)),
        ("vendor/bin/phpunit", "OK, but some tests were skipped!\nTests: 42, Assertions: 80, Skipped: 2.\n", count(Passed, 40, 0, 2)),
        // A setting of the project's says whether that ends well.
        ("vendor/bin/phpunit", "OK, but there were issues!\nTests: 42, Assertions: 84, Warnings: 1.\n", Said::default()),
        ("vendor/bin/phpunit", "FAILURES!\nTests: 43, Assertions: 80, Failures: 1, Incomplete: 1.\n", count(Failed, 41, 1, 1)),
        // By name, too, whichever of them it runs.
        ("rake test", "12 runs, 24 assertions, 1 failures, 0 errors, 1 skips\n", count(Failed, 10, 1, 1)),
        ("composer test", "\n  Tests:    1 failed, 1 skipped, 40 passed (84 assertions)\n  Duration: 0.12s\n", count(Failed, 40, 1, 1)),
        ("make test", "OK (42 tests, 84 assertions)\n", count(Passed, 42, 0, 0)),
        ("bin/rails test", "Running 12 tests in a single process\n\n............\n\nFinished in 0.312s, 32.05 runs/s, 64.10 assertions/s.\n12 runs, 24 assertions, 0 failures, 0 errors, 0 skips\n", count(Passed, 12, 0, 0)),
        ("php artisan test", "\n   PASS  Tests\\Unit\\RetryTest\n  ✓ once\n\n  Tests:    1 passed (1 assertions)\n  Duration: 0.12s\n", count(Passed, 1, 0, 0)),
        ("vendor/bin/pest", "\n  Tests:    1 failed, 2 passed (3 assertions)\n  Duration: 0.12s\n", count(Failed, 2, 1, 0)),
        ("python manage.py test", "Found 12 test(s).\nCreating test database for alias 'default'...\n............\nRan 12 tests in 0.312s\n\nOK\nDestroying test database for alias 'default'...\n", count(Passed, 12, 0, 0)),
        ("./manage.py test web --keepdb", "Ran 12 tests in 0.312s\n\nFAILED (failures=1)\nPreserving test database for alias 'default'...\n", count(Failed, 11, 1, 0)),
        // Its programs that make it short.
        ("xcodebuild test -scheme Orbit 2>&1 | xcbeautify", "Test Suite OrbitTests started\n    ✔ testA (0.012 seconds)\nExecuted 42 tests, with 0 failures (0 unexpected) in 3.4 (3.5) seconds\nTest Succeeded\n", just(Passed)),
        ("xcodebuild test -scheme Orbit | xcpretty", "▸ Test Succeeded\n\n\nExecuted 0 tests, with 0 failures (0 unexpected) in 0.0 (0.1) seconds\n", just(Own::Unseen)),
        ("xcodebuild test -scheme Orbit | xcbeautify", "    ✖ testA, XCTAssertEqual failed\n", Said::default()),
        ("make tests", "# TOTAL: 5\n# PASS:  3\n# SKIP:  1\n# XFAIL: 1\n# FAIL:  0\n# XPASS: 0\n# ERROR: 0\n", count(Passed, 4, 0, 1)),
        ("make tests", "# TOTAL: 5\n# PASS:  4\n# SKIP:  0\n# XFAIL: 0\n# FAIL:  0\n# XPASS: 1\n# ERROR: 0\n", count(Failed, 4, 1, 0)),
    ];
    let wrong: Vec<String> = table.iter().filter(|(line, text, told)| says(line, text) != *told).map(|(line, text, told)| format!("{line}: {text}\n  {:?}, not {told:?}", says(line, text))).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_number_is_told_only_where_what_is_in_sight_holds_all_of_them() {
    use Own::{Failed, Passed};
    // Cut by what it went through, by its agent, or before it was shown.
    assert_eq!(says("cargo test 2>&1 | tail -5", CARGO), just(Passed));
    assert_eq!(says("cargo test 2>&1 | tee log.txt", CARGO), count(Passed, 42, 0, 1));
    assert_eq!(says("cargo test", &format!("... [120 lines truncated] ...\n{CARGO}")), Said::default());
    assert_eq!(says("cargo test", &format!("{CARGO}\n\n[Showing lines 10-20 of 20. Full output: /tmp/x]")), just(Passed));
    // The last lines of most tools count all of them.
    assert_eq!(says("pytest", "1 failed, 41 passed in 0.12s\n\n[Showing lines 10-20 of 20. Full output: /tmp/x]"), count(Failed, 41, 1, 0));
    assert_eq!(says("pytest -q 2>&1 | tail -1", "41 passed in 0.12s"), count(Passed, 41, 0, 0));
    assert_eq!(says("npx vitest run 2>&1 | tail -6", " Test Files  5 passed (5)\n      Tests  42 passed (42)\n   Duration  312ms\n"), count(Passed, 42, 0, 0));
    assert_eq!(says("npm test 2>&1 | tail -6", " Test Files  5 passed (5)\n      Tests  42 passed (42)\n   Duration  312ms\n"), just(Passed));
    assert_eq!(says("cargo test > log.txt 2>&1; tail -5 log.txt", CARGO), just(Passed));
    assert_eq!(says("cargo test > log.txt 2>&1; cat log.txt", CARGO), count(Passed, 42, 0, 1));
    assert_eq!(says("cargo test > log.txt 2>&1", CARGO), Said::default());
    // A file that had more before, or is shown with another.
    assert_eq!(says("cargo test >> log.txt 2>&1; cat log.txt", CARGO), Said::default());
    assert_eq!(says("cargo test 2>&1 | tee -a log.txt >/dev/null; cat log.txt", CARGO), Said::default());
    assert_eq!(says("cargo test > log.txt 2>&1; cat old.txt log.txt", CARGO), Said::default());
    assert_eq!(says("cargo test 2>&1 | head -3 > log.txt; cat log.txt", CARGO), Said::default());
    // Another's words among them, or a second run of the same.
    assert_eq!(says("cat old.log; cargo test", CARGO), just(Passed));
    assert_eq!(says("cargo test; cat old.log", CARGO), Said::default());
    assert_eq!(says("cargo test -p a; cargo test -p b", CARGO), just(Passed));
    assert_eq!(says("git add -A && cargo test; git diff --stat; git log --oneline -3; grep -n retry src/a.rs", CARGO), count(Passed, 42, 0, 1));
}

#[test]
fn a_line_that_says_all_went_well_is_taken_only_where_nothing_out_of_sight_could_say_otherwise() {
    use Own::{Failed, Passed, Unseen};
    let ok = "test result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.3s\n";
    // The end of it is there: cargo tells of what failed after that.
    assert_eq!(says("cargo test 2>&1 | tail -3", ok), just(Passed));
    // Its last program had none, and what was asked for may be nowhere.
    let none = ok.replace("42 passed", "0 passed");
    assert_eq!(says("cargo test 2>&1 | tail -3", &none), just(Passed));
    assert_eq!(says("cargo test -p engine 2>&1 | tail -3", &none), just(Passed));
    assert_eq!(says("cargo test retry 2>&1 | tail -3", &none), just(Unseen));
    assert_eq!(says("cargo test 2>&1 | tail -3", &none.replace("0 filtered", "42 filtered")), just(Unseen));
    // Picked from the middle, one that fell over is not among them.
    assert_eq!(says("cargo test 2>&1 | grep 'test result'", ok), Said::default());
    assert_eq!(says("cargo test 2>&1 | grep -E '^error|test result'", ok), just(Passed));
    assert_eq!(says("cargo test 2>&1 | grep -E '^test result|FAILED|panicked|error(\\[|:)'", ok), just(Passed));
    assert_eq!(says("cargo test 2>&1 | grep -E 'test result:|error\\['", ok), Said::default());
    assert_eq!(says("cargo test 2>&1 | grep -v 'Compiling' | tail -3", ok), just(Passed));
    assert_eq!(says("cargo test 2>&1 | grep -v '^error' | tail -3", ok), Said::default());
    assert_eq!(says("cargo test 2>&1 | head -50", ok), Said::default());
    assert_eq!(says("cargo test 2>/dev/null | tail -3", ok), Said::default());
    assert_eq!(says("cargo test 2>&1 | grep 'test result'", &ok.replace("ok. 42 passed; 0", "FAILED. 41 passed; 1")), just(Failed));
    // One that began after it had not ended: something ended it all.
    let more = |of: &str| format!("{ok}\n{of}");
    assert_eq!(says("timeout 60 cargo test 2>&1 | tail -9", &more("     Running tests/retry.rs (target/debug/deps/retry-1)\n\nrunning 9 tests\ntest a ... ok\n")), Said::default());
    assert_eq!(says("timeout 60 cargo test 2>&1 | tail -9", &more("   Doc-tests orbit\n")), Said::default());
    assert_eq!(says("timeout 60 cargo test 2>&1 | tail -9", ok), just(Passed));
    // Of what was ended so without a word, what is picked says nothing.
    assert_eq!(says("timeout 60 cargo test 2>&1 | grep -E '^error|test result'", ok), Said::default());
    assert_eq!(says("go test ./... | tail -3", "ok  \ta\t0.1s\nok  \tb\t0.2s\n"), just(Passed));
    for line in ["timeout 60 go test ./... | tail -3", "timeout 60 bash -c 'go test ./...' | tail -3"] {
        assert_eq!(says(line, "ok  \ta\t0.1s\nok  \tb\t0.2s\n"), Said::default(), "{line}");
        assert_eq!(says(line, "ok  \ta\t0.1s\nFAIL\tb\t0.2s\nFAIL\n"), just(Failed), "{line}");
    }
    // Playwright says first what failed, then what passed.
    assert_eq!(says("npx playwright test | tail -1", "  41 passed (3.2s)\n"), Said::default());
    assert_eq!(says("npx playwright test | tail -3", "\n  3 skipped\n  41 passed (3.2s)\n"), just(Passed));
    // Of the files nothing is in sight.
    assert_eq!(says("npx jest 2>&1 | grep Tests:", "Tests:       42 passed, 42 total\n"), Said::default());
    let vitest = " Test Files  5 passed (5)\n      Tests  42 passed (42)\n";
    assert_eq!(says("npx vitest run | grep -E 'Tests|Files'", vitest), Said::default());
    assert_eq!(says("npx vitest run | grep -E 'Tests|Files|Errors'", vitest), just(Passed));
    // XCTest ran before it and may have failed.
    assert_eq!(says("swift test | tail -1", "✔ Test run with 42 tests in 3 suites passed after 0.012 seconds.\n"), Said::default());
    assert_eq!(says("npx mocha | grep passing", "  42 passing (15ms)\n"), Said::default());
    // Said once for all of it, wherever it was picked from.
    assert_eq!(says("xcodebuild test | grep -E 'SUCCEEDED|FAILED'", "** TEST SUCCEEDED **\n"), just(Passed));
    assert_eq!(says("pytest | grep passed", "41 passed in 0.12s"), just(Passed));
    // It tells of the tests, not of what else was asked for.
    assert_eq!(says("pytest | tail -2", "FAIL Required test coverage of 90% not reached. Total coverage: 45.00%\n41 passed in 0.12s"), Said::default());
}

/// A turn of steps, each `verb what` with more members: its record.
struct Turn {
    steps: Vec<Step>,
    asks: Vec<J>,
    end: &'static str,
    files: Option<u64>,
    look: Option<Look>,
    ended: Option<f64>,
    later: Vec<Step>,
    agent: &'static str,
    /// Where its agent's shell stands as the turn begins.
    stands: &'static str,
    tests: bool,
    repositories: Vec<Repository>,
    clips: Vec<J>,
    own: Vec<(String, String, Kind)>,
    /// What was asked about: did hooks run some as Git did these.
    asked: std::cell::RefCell<Vec<(String, String)>>,
}

/// An edit of `what` in a later turn, at this place in the order of all.
fn edits(at: f64, what: &str) -> Step {
    Step { item: J::obj().with("id", "e1").with("kind", "step").with("at", at).with("verb", "edit").with("what", what).with("state", "done"), ..Step::default() }
}

impl Turn {
    fn new() -> Turn {
        Turn { steps: Vec::new(), asks: Vec::new(), end: "done", files: None, look: None, ended: None, later: Vec::new(), agent: "pi", stands: FOLDER, tests: true, repositories: Vec::new(), clips: Vec::new(), own: Vec::new(), asked: Default::default() }
    }

    /// A step that ended at `s1`'s second, `s2`'s and so on.
    fn step(mut self, verb: &str, what: &str, more: &str) -> Turn {
        let n = self.steps.len() + 1;
        let mut item = J::obj().with("id", format!("s{n}")).with("kind", "step").with("at", n).with("verb", verb).with("what", what).with("state", "done");
        for (name, value) in J::parse(&format!("{{{more}}}")).unwrap().members() {
            item.set(name, value.clone());
        }
        self.steps.push(Step { item, ended: Some(n as f64 * 1000.0), ..Step::default() });
        self
    }

    /// A command that ended with `exit`, having printed `out`.
    fn ran(self, what: &str, exit: i64, out: &str) -> Turn {
        let state = if exit == 0 { "done" } else { "failed" };
        self.step("run", what, &format!(r#""state":"{state}","exit":{exit},"out":{}"#, J::from(out).text()))
    }

    fn edit(self) -> Turn {
        self.step("edit", "src/a.rs", "")
    }

    fn with(mut self, change: impl FnOnce(&mut Turn)) -> Turn {
        change(&mut self);
        self
    }

    /// The folder was looked at after the turn, `latest` its newest change.
    fn looked(self, files: u64, latest: f64) -> Turn {
        self.with(|turn| (turn.files, turn.look, turn.ended) = (Some(files), Some(Look { latest, whole: true }), Some(99_000.0)))
    }

    fn record(&self) -> Option<J> {
        self.ends_in().0
    }

    /// Its record, and where its agent's shell stands after it.
    fn ends_in(&self) -> (Option<J>, String) {
        let mut stands = self.stands.to_owned();
        let hooked = |git: &[Hooked]| {
            self.asked.replace(git.to_vec());
            false
        };
        let facts = Facts { agent: self.agent, end: self.end, files: self.files, look: self.look, ended: self.ended, steps: self.steps.clone(), asks: self.asks.clone(), later: self.later.clone(), folder: FOLDER, repositories: &|| &self.repositories, clips: self.clips.clone(), own: &self.own, tests: &|| self.tests, hooked: &hooked };
        (record(facts, &mut stands), stands)
    }

    /// Its line in short: "failed tests 1/43", "stale tests passed".
    fn line(&self) -> String {
        let Some(told) = self.record() else { return String::new() };
        let of = told.num("of").map(|of| format!("/{of}")).unwrap_or_default();
        let n = told.num("n").map(|n| format!("{n}{of}")).unwrap_or_default();
        [told.str("line").unwrap_or_default(), told.str("about").unwrap_or_default(), told.str("was").unwrap_or_default(), told.str("then").unwrap_or_default(), &n].iter().filter(|word| !word.is_empty()).copied().collect::<Vec<_>>().join(" ")
    }

    /// Its runs in short, in their order.
    fn runs(&self) -> Vec<String> {
        self.record().unwrap_or_default().arr("runs").iter().map(|run| format!("{}: {}{}", run.str("what").unwrap_or_default(), run.str("how").unwrap_or_default(), if run.flag("stale") { ", stale" } else { "" })).collect()
    }
}

fn passes(n: u64) -> String {
    format!("running {n} tests\ntest result: ok. {n} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.3s\n")
}

fn fails(n: u64, bad: u64) -> String {
    format!("running {n} tests\ntest result: FAILED. {} passed; {bad} failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.3s\n\nerror: test failed, to rerun pass `--lib`\n", n - bad)
}

/// Each of these turns has the line beside it; all that have another are
/// told at once.
fn hold(table: Vec<(Turn, &str)>) {
    let words = |turn: &Turn| turn.steps.iter().map(|step| step.item.str("what").unwrap_or_default().to_owned()).collect::<Vec<_>>();
    let wrong: Vec<String> = table.iter().filter(|(turn, says)| turn.line() != *says).map(|(turn, says)| format!("{:?}: {:?}, not {says:?}", words(turn), turn.line())).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// One that failed is over once every test it names passed later, by name,
/// though the later commands were put otherwise; else it counts on.
#[test]
fn a_run_that_failed_is_over_once_each_test_it_names_has_passed() {
    let cargo = |of: &[(&str, &str)]| {
        let bad: Vec<&str> = of.iter().filter(|(_, how)| *how == "FAILED").map(|(name, _)| *name).collect();
        let lines: String = of.iter().map(|(name, how)| format!("test {name} ... {how}\n")).collect();
        let how = if bad.is_empty() { "ok" } else { "FAILED" };
        format!("{lines}\ntest result: {how}. {} passed; {} failed; 0 ignored; 0 measured; 3 filtered out", of.len() - bad.len(), bad.len())
    };
    let (wakes, sleeps) = ("mail::idle::wakes", "mail::idle::sleeps");
    let fell = || Turn::new().ran("LIVE=1 cargo test -p orbit mail", 101, &cargo(&[(wakes, "FAILED"), (sleeps, "FAILED"), ("mail::reads", "ok")]));
    assert_eq!(fell().line(), "failed tests 2/3");
    assert_eq!(fell().ran("cargo test -p orbit idle", 0, &cargo(&[(wakes, "ok"), (sleeps, "ok")])).line(), "passed tests 2");
    // One after the other, also in a line nobody can take apart.
    assert_eq!(fell().ran("cargo test -p orbit wakes", 0, &cargo(&[(wakes, "ok")])).line(), "failed tests 2/3");
    assert_eq!(fell().ran("cargo test -p orbit wakes", 0, &cargo(&[(wakes, "ok")])).ran("for n in 1 2; do cargo test sleeps; done", 0, &cargo(&[(sleeps, "ok")])).line(), "passed tests 1");
    // One of several beside each other, that wrote to a file which was then
    // looked through.
    let aside = format!("exit 101\n{}\nweb build 0", cargo(&[(wakes, "FAILED"), ("mail::reads", "ok")]));
    let beside = Turn::new().ran("(LIVE=1 cargo test -p orbit mail > /tmp/o 2>&1; echo \"exit $?\"; grep -E '^test ' /tmp/o) & (npm run build > /tmp/w 2>&1; echo \"web build $?\") & wait", 0, &aside);
    assert_eq!(beside.line(), "failed tests");
    assert_eq!(beside.ran("cargo test -p orbit wakes", 0, &cargo(&[(wakes, "ok")])).line(), "passed tests 1");
    // A run that left it out says nothing of it, and neither does one of
    // which not every test that failed is in sight.
    assert_eq!(fell().ran("cargo test", 0, &cargo(&[("mail::reads", "ok"), ("mail::idle::wakes_late", "ok")])).line(), "failed tests 2/3");
    let some = cargo(&[(wakes, "FAILED"), (sleeps, "FAILED")]).replace(&format!("test {sleeps} ... FAILED\n"), "");
    assert_eq!(Turn::new().ran("LIVE=1 cargo test -p orbit mail", 101, &some).ran("cargo test -p orbit", 0, &cargo(&[(wakes, "ok")])).line(), "failed tests 2/2");
    // A short name is another test in another package.
    let short = |package: &str| Turn::new().ran("LIVE=1 cargo test -p orbit", 101, &cargo(&[("tests::reads", "FAILED")])).ran(&format!("cargo test -p {package} reads"), 0, &cargo(&[("tests::reads", "ok")])).line();
    assert_eq!([short("orbit"), short("moon")], ["passed tests 1", "failed tests 1/1"]);
    // As others name them, and as cargo lists them at its end.
    for (failed, passed, command) in [
        ("FAIL [   0.005s] (2/2) orbit mail::reads\n     Summary [   0.010s] 2 tests run: 1 passed, 1 failed, 0 skipped", "PASS [   0.004s] orbit mail::reads\n     Summary [   0.010s] 1 test run: 1 passed, 4 skipped", "cargo nextest run"),
        ("FAILED tests/test_mail.py::test_reads - assert 1 == 2\n========= 1 failed, 4 passed in 0.12s =========", "tests/test_mail.py::test_reads PASSED   [100%]\n========= 1 passed in 0.02s =========", "pytest"),
        ("---- mail::idle::wakes stdout ----\nfailures:\n    mail::idle::wakes\n\ntest result: FAILED. 3 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out", "test mail::idle::wakes ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out", "cargo test"),
    ] {
        let turn = Turn::new().ran(&format!("LIVE=1 {command}"), 1, failed).ran(&format!("{command} reads"), 0, passed);
        assert_eq!(turn.line(), "passed tests 1", "{command}");
    }
}

#[test]
fn the_line_says_the_worst_that_is_still_true() {
    hold(vec![
        (Turn::new().ran("cargo test", 0, &passes(42)), "passed tests 42"),
        (Turn::new().ran("cargo test", 0, "built elsewhere"), "passed tests"),
        (Turn::new().ran("cargo test", 101, &fails(43, 1)), "failed tests 1/43"),
        (Turn::new().ran("cargo test", 101, "error: could not compile `orbit`"), "failed tests"),
        (Turn::new().ran("cargo test", 0, &passes(42)).ran("cargo clippy", 101, "error: x"), "failed lint"),
        // Fixed and run again: the last of the same counts.
        (Turn::new().ran("cargo test", 101, &fails(43, 1)).edit().ran("cargo test", 0, &passes(43)), "passed tests 43"),
        // Another flag for the printing is the same run.
        (Turn::new().ran("cargo test", 101, &fails(43, 1)).edit().ran("cargo test -q -- --nocapture", 0, &passes(43)), "passed tests 43"),
        (Turn::new().ran("cargo test", 0, &passes(42)).edit(), "stale tests passed"),
        (Turn::new().ran("cargo test", 101, &fails(43, 1)).edit(), "stale tests failed"),
        // Only what had failed was run again.
        (Turn::new().ran("cargo test", 101, &fails(43, 1)).edit().ran("cargo test retry", 0, &passes(3)), "stale tests failed"),
        // One at least as wide makes up for it.
        (Turn::new().ran("cargo test retry", 101, &fails(3, 1)).edit().ran("cargo test", 0, &passes(43)), "passed tests 43"),
        (Turn::new().ran("cargo test -p engine", 101, &fails(3, 1)).edit().ran("cargo test --workspace", 0, &passes(43)), "passed tests 43"),
        (Turn::new().ran("cargo test --workspace", 101, &fails(3, 1)).edit().ran("cargo test", 0, &passes(43)), "stale tests failed"),
        (Turn::new().ran("pytest tests/a.py::test_x", 1, "1 failed in 0.1s").edit().ran("pytest tests/a.py", 0, "9 passed in 0.1s"), "passed tests 9"),
        (Turn::new().ran("go test ./b", 1, "FAIL").edit().ran("go test ./...", 0, "ok  \tb\t0.1s"), "passed tests"),
        // Without a word go tests one folder, and of one that is named not
        // those in it.
        (Turn::new().ran("go test ./b", 1, "FAIL").edit().ran("go test", 0, "ok  \torbit\t0.1s"), "stale tests failed"),
        (Turn::new().ran("go test ./b/c", 1, "FAIL").edit().ran("go test ./b", 0, "ok  \torbit/b\t0.1s"), "stale tests failed"),
        (Turn::new().ran("go test ./b/c", 1, "FAIL").edit().ran("go test ./b/...", 0, "ok  \torbit/b\t0.1s"), "passed tests"),
        (Turn::new().ran("go test", 1, "FAIL").edit().ran("go test .", 0, "ok  \torbit\t0.1s"), "passed tests"),
        // It is not where it was run with other features, in another folder,
        // of fewer files, or with something set for it.
        (Turn::new().ran("cargo test --all-features", 101, &fails(3, 1)).edit().ran("cargo test", 0, &passes(43)), "stale tests failed"),
        (Turn::new().ran("cd a && npm test", 1, "").edit().ran("cd b && npm test", 0, ""), "stale tests failed"),
        (Turn::new().ran("pytest tests/a.py tests/b.py", 1, "2 failed in 0.1s").edit().ran("pytest tests/a.py", 0, "9 passed in 0.1s"), "stale tests failed"),
        (Turn::new().ran("npm test", 1, "").edit().ran("SKIP_SLOW=1 npm test", 0, ""), "stale tests failed"),
        (Turn::new().ran("npm test", 1, "").edit().ran("export SKIP_SLOW=1; npm test", 0, ""), "stale tests failed"),
        (Turn::new().ran("npm test", 1, "").edit().ran("SKIP_SLOW=1 bash -c 'npm test'", 0, ""), "stale tests failed"),
        (Turn::new().ran("T=a; cargo test $T", 101, &fails(3, 1)).edit().ran("T=b; cargo test $T", 0, &passes(2)), "stale tests failed"),
        (Turn::new().ran("SKIP_SLOW=1 npm test", 1, "").edit().ran("export SKIP_SLOW=1; npm test", 0, ""), "passed tests"),
        (Turn::new().ran("cargo test", 101, &fails(3, 1)).edit().ran("cargo test -- --ignored", 0, &passes(1)), "stale tests failed"),
        // Two that are apart are added up, one within the other is not.
        (Turn::new().ran("cargo test -p a", 0, &passes(40)).ran("cargo test -p b", 0, &passes(2)), "passed tests 42"),
        (Turn::new().ran("cargo test", 0, &passes(42)).ran("cargo test -p b", 0, &passes(2)), "passed tests 42"),
        (Turn::new().ran("cargo test -p a", 0, &passes(40)).ran("npm test", 0, "fine"), "passed tests"),
        (Turn::new().ran("cargo test 2>&1 | tail -4", 0, "nothing to be read"), "unknown tests"),
        (Turn::new().ran("cargo test 2>&1 | tail -4", 0, &passes(42)), "passed tests"),
        (Turn::new().ran("cargo test nothing", 0, &passes(0)), "none tests"),
        (Turn::new().ran("pytest -k nothing", 5, "9 deselected in 0.1s"), "none tests"),
        (Turn::new().ran("cargo test", 143, "running 42 tests"), "unfinished tests"),
        (Turn::new().step("run", "cargo test", r#""state":"failed","out":"Command timed out after 2m 0.0s""#), "unfinished tests"),
        (Turn::new().step("run", "cargo test", r#""state":"failed","out":"Command killed by timeout (60s)""#), "unfinished tests"),
        (Turn::new().step("run", "cargo test", r#""state":"done""#), "unknown tests"),
        (Turn::new().step("run", "cargo test", r#""state":"failed""#), "unknown tests"),
        // Its agent says that it did not end well, or both, and nothing else
        // in the line can be meant.
        (Turn::new().step("run", "cargo test", r#""state":"failed","exit":0"#), "unknown tests"),
        (Turn::new().step("run", "cd web && pytest | tail -1", r#""state":"failed","out":"42 passed in 0.12s""#), "unknown tests"),
        (Turn::new().step("run", "pytest", r#""state":"failed","exit":0,"out":"42 passed in 0.12s""#), "unknown tests"),
        (Turn::new().step("run", "pytest", r#""state":"failed","out":"1 failed, 41 passed in 0.12s""#), "failed tests 1/42"),
        // Another one that came after it can be, where it says it went well.
        (Turn::new().step("run", "cargo test && git push", &format!(r#""state":"failed","out":{}"#, J::from(format!("{}fatal: the remote end hung up unexpectedly\n", passes(42))).text())), "passed tests 42"),
        (Turn::new().step("run", "cargo test", r#""state":"failed""#).with(|turn| turn.end = "stopped"), "unfinished tests"),
        (Turn::new().step("run", "cargo test", r#""state":"doing","background":true,"began":5"#), "running tests"),
        (Turn::new().ran("cargo build", 0, ""), "passed build"),
        (Turn::new().ran("cargo clippy", 0, "").ran("npx tsc", 0, ""), "passed checks"),
        (Turn::new().ran("cargo clippy", 0, "").edit(), "stale lint passed"),
        // How one of the checks ended nobody knows.
        (Turn::new().ran("cargo build", 0, "").ran("npx eslint . | tail", 0, ""), "commands 2"),
        (Turn::new().ran("ls", 0, "").ran("grep x y", 1, ""), "commands 2"),
        (Turn::new().ran("echo a", 0, "a").ran("sleep 2", 0, ""), ""),
        (Turn::new().step("tool", "lab · paint", r#""pictures":[{},{},{}]"#), "pictures"),
        // What it does to a page is no command of its own.
        (Turn::new().ran("moonship browser open http://localhost:3000", 0, "").step("run", "moonship browser screenshot 4 a.png", r#""exit":0,"pictures":[{}]"#), "pictures"),
        (Turn::new().ran("moonship browser record 4 stop a.mp4", 0, "").with(|turn| turn.clips = vec![J::obj().with("path", "/home/ada/orbit/a.mp4")]), "pictures"),
        (Turn::new().ran("moonship browser list", 0, ""), ""),
        (Turn::new().ran("moonship browser list", 0, "").ran("ls", 0, ""), "commands 1"),
        // A cargo that is not there ran nothing.
        (Turn::new().ran("cargo test", 127, "bash: cargo: command not found"), "commands 1"),
        (Turn::new().ran("cargo test | tail", 0, "bash: line 1: cargo: command not found"), "commands 1"),
        (Turn::new().ran("cd nowhere && cargo test", 1, "bash: line 1: cd: nowhere: No such file or directory"), "commands 1"),
        (Turn::new().step("run", "cargo test", r#""state":"refused""#), ""),
    ]);
}

#[test]
fn a_narrower_run_makes_up_for_none_that_failed_whichever_option_widened_that() {
    let again = |first: &str, then: &str, bad: &str, well: &str| Turn::new().ran(first, 101, bad).edit().ran(then, 0, well);
    let cargo = |first: &str, then: &str| again(first, then, "error: could not compile `orbit`", "    Finished `dev` profile [unoptimized] target(s) in 0.05s");
    let tests = |first: &str, then: &str| again(first, then, &fails(3, 1), &passes(43));
    hold(vec![
        // What cargo compiles without a word is less than with these.
        (cargo("cargo check --tests", "cargo check"), "stale types failed"),
        (cargo("cargo clippy --tests", "cargo clippy"), "stale lint failed"),
        (cargo("cargo clippy --test retry", "cargo clippy"), "stale lint failed"),
        (cargo("cargo build --examples", "cargo build"), "stale build failed"),
        (cargo("cargo build --example=orbit", "cargo build"), "stale build failed"),
        (cargo("cargo check --benches", "cargo check"), "stale types failed"),
        (cargo("cargo check --tests", "cargo check --tests"), "passed types"),
        // And more than with these.
        (cargo("cargo check --lib", "cargo check"), "passed types"),
        (cargo("cargo build --bin orbit", "cargo build"), "passed build"),
        // Of tests those of the examples are none that run without a word.
        (tests("cargo test --examples", "cargo test"), "stale tests failed"),
        (tests("cargo test --bench speed", "cargo test"), "stale tests failed"),
        (tests("cargo test --tests", "cargo test"), "passed tests 43"),
        (tests("cargo test --test retry", "cargo test"), "passed tests 43"),
        // What is left out says less the more of it there is.
        (tests("cargo test -- --skip retry::slow", "cargo test -- --skip retry"), "stale tests failed"),
        (tests("cargo test", "cargo test -- --skip retry"), "stale tests failed"),
        (tests("cargo test -- --skip retry", "cargo test"), "passed tests 43"),
        (tests("cargo test --workspace", "cargo test --workspace --exclude orbit"), "stale tests failed"),
        (again("pytest --ignore=tests/slow", "pytest", "1 failed in 0.1s", "43 passed in 0.1s"), "passed tests 43"),
        (again("pytest --deselect tests/a.py::test_x", "pytest --deselect tests/a.py", "1 failed in 0.1s", "43 passed in 0.1s"), "stale tests failed"),
        // Set for it in the line, whichever way.
        (again("make test SLOW=1", "make test", "", ""), "stale tests failed"),
        (again("make test SLOW=1", "make test SLOW=1", "", ""), "passed tests"),
        // Two folders are two, however the line names them.
        (again("env -C a npm test", "env -C b npm test", "", ""), "stale tests failed"),
        (again("env --chdir=a npm test", "cd a && npm test", "", ""), "passed tests"),
        (again("go -C a test ./...", "go -C b test ./...", "FAIL", "ok  \tb\t0.1s"), "stale tests failed"),
        (again("uv --directory a run pytest", "uv --directory b run pytest", "1 failed in 0.1s", "43 passed in 0.1s"), "stale tests failed"),
        (again("poetry -C a run pytest", "cd a && poetry run pytest", "1 failed in 0.1s", "43 passed in 0.1s"), "passed tests 43"),
        (again("pdm run test", "pdm run test", "", ""), "passed tests"),
        (again("pdm run test", "pdm run test-unit", "", ""), "stale tests failed"),
        (again("composer test", "composer run test", "", ""), "passed tests"),
    ]);
}

#[test]
fn a_later_run_makes_up_for_one_that_failed_by_what_it_ran_however_that_is_spelled() {
    let again = |first: &str, then: &str, bad: &str, well: &str| Turn::new().ran(first, 101, bad).edit().ran(then, 0, well);
    let py = |first: &str, then: &str| again(first, then, "1 failed, 41 passed in 0.1s", "42 passed in 0.1s");
    let go = |first: &str, then: &str| again(first, then, "FAIL", "ok  \ta\t0.1s");
    let cargo = |first: &str, then: &str| again(first, then, &fails(3, 1), &passes(5));
    let builds = |first: &str, then: &str| again(first, then, "error: could not compile `orbit`", &passes(5));
    hold(vec![
        (py("pytest -q", "pytest -q -n auto"), "passed tests 42"),
        (py("pytest", "PYTHONPATH=. pytest --cov=src --durations 5 -p no:cacheprovider"), "passed tests 42"),
        (py("pytest --cov=src", "pytest --cov=src --cov-report term"), "passed tests 42"),
        (py("pytest tests/a.py", "pytest tests/a.py tests/b.py"), "passed tests 42"),
        (py("pytest tests/a.py::test_x[1]", "pytest tests/a.py::test_x"), "passed tests 42"),
        (go("go test ./...", "go test -count=1 -timeout 60s ./..."), "passed tests"),
        (go("go test ./a", "go test ./a ./b"), "passed tests"),
        (cargo("cargo test -p a", "cargo test -p a --package b"), "passed tests 5"),
        (cargo("cargo test --lib", "cargo test --lib --bins"), "passed tests 5"),
        (cargo("cargo test --bin orbit", "cargo test --bins"), "passed tests 5"),
        (cargo("cargo nextest run", "cargo test"), "passed tests 5"),
        (again("mvn test", "mvn clean test", "[INFO] BUILD FAILURE", "[INFO] BUILD SUCCESS"), "passed tests"),
        (again("make lint test", "make -j4 lint test", "make: *** [Makefile:4: test] Error 1", ""), "passed tests"),
        // Cargo compiles what it tests, whichever of them it runs.
        (builds("cargo check", "cargo test"), "passed tests 5"),
        (builds("cargo build", "cargo test retry"), "passed tests 5"),
        (builds("cargo check -p a", "cargo clippy -p a"), "passed lint"),
        (builds("cargo check --all-targets", "cargo test"), "stale types failed"),
        (builds("cargo build --release", "cargo test"), "stale build failed"),
        (builds("cargo clippy", "cargo test"), "stale lint failed"),
        (builds("cargo check", "cargo test -p a"), "stale types failed"),
        (again("dotnet test --no-build", "dotnet test", "Failed!  - Failed:     1, Passed:     3, Skipped:     0, Total:     4, Duration: 3 ms - a.dll (net9.0)", ""), "passed tests"),
        // It ran less than that one did, or another thing.
        (again("dotnet test", "dotnet test --no-build", "a.cs(3,7): error CS1002: ; expected", ""), "stale tests failed"),
        (py("pytest --cov=src --cov-fail-under=90", "pytest"), "stale tests failed"),
        (go("go test -count=100 ./...", "go test ./..."), "stale tests failed"),
        (cargo("cargo +1.75 test", "cargo test"), "stale tests failed"),
        (cargo("cargo test --lib --bins", "cargo test --lib"), "stale tests failed"),
        (cargo("cargo test --lib --test retry", "cargo test --test retry"), "stale tests failed"),
        (cargo("cargo test", "cargo nextest run"), "stale tests failed"),
        (cargo("cargo test", "cargo test --tests"), "stale tests failed"),
        (py("pytest tests/a.py tests/b.py", "pytest tests/a.py"), "stale tests failed"),
        (again("./test.sh e2e", "./test.sh", "", ""), "stale tests failed"),
        (again("./test.sh e2e", "./test.sh e2e", "", ""), "passed tests"),
        (again("make lint test", "make lint test FAST=1", "make: *** [Makefile:4: test] Error 1", ""), "unknown tests"),
        (again("./gradlew :a:test :b:test", "./gradlew :a:test :b:test --tests RetryTest", "> Task :a:test FAILED\n\nBUILD FAILED in 3s\n", "BUILD SUCCESSFUL in 3s\n"), "stale tests failed"),
    ]);
    // One of which nobody knows how it went makes up for none that failed.
    let then = |line: &str| Turn::new().ran("cargo test", 101, &fails(3, 1)).ran(line, 0, "thread 'a' panicked at src/a.rs:1:1:\n");
    assert_eq!(then("cargo test 2>&1 | grep -A5 panicked").line(), "failed tests 1/3");
    assert_eq!(then("cargo test 2>&1 | grep -A5 panicked").runs(), ["cargo test: failed", "cargo test 2>&1 | grep -A5 panicked: unknown"]);
}

#[test]
fn numbers_are_added_up_only_where_no_test_can_be_counted_twice() {
    let two = |first: &str, one: &str, second: &str, other: &str| Turn::new().ran(first, 0, one).ran(second, 0, other);
    let cargo = |first: &str, second: &str| two(first, &passes(4), second, &passes(3));
    let py = |first: &str, second: &str| two(first, "4 passed in 0.1s", second, "3 passed in 0.1s");
    let web = "\n> web@1.0.0 test\n> vitest run\n\n Test Files  2 passed (2)\n      Tests  5 passed (5)\n";
    let none = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.00s\n";
    hold(vec![
        (two("cargo test", &passes(4), "pytest", "3 passed in 0.1s"), "passed tests 7"),
        (cargo("cargo test -p a", "cargo test -p b"), "passed tests 7"),
        (cargo("cargo test --lib", "cargo test --test retry"), "passed tests 7"),
        (py("pytest tests/a.py", "pytest tests/b.py"), "passed tests 7"),
        (two("cd web && npm test", web, "cd api && npm test", web), "passed tests 10"),
        // They may have run the same ones.
        (two("npx vitest run", web, "npm test", web), "passed tests"),
        (cargo("cargo test retry", "cargo test once"), "passed tests"),
        (cargo("cargo test --test retry", "cargo test --tests once"), "passed tests"),
        (py("pytest -k retry", "pytest -k once"), "passed tests"),
        (py("python3 -m unittest tests.test_a", "pytest tests/test_a.py"), "passed tests"),
        (two("python3 -m unittest tests", "Ran 4 tests in 0.1s\n\nOK", "python3 -m unittest tests.test_a.TestA", "Ran 3 tests in 0.1s\n\nOK"), "passed tests"),
        (two("rspec spec/a_spec.rb:12", "4 examples, 0 failures", "rspec spec/a_spec.rb:30", "1 example, 0 failures"), "passed tests"),
        (two("rspec spec/a_spec.rb:12", "4 examples, 0 failures", "rspec spec/b_spec.rb:30", "1 example, 0 failures"), "passed tests 5"),
        // One runs them all, the other some of these again.
        (cargo("cargo test retry", "cargo test"), "passed tests 3"),
        // Where one ran none, others did.
        (two("cargo test retry_onc", none, "cargo test retry_once", &passes(5)), "passed tests 5"),
        (two("cargo test retry_onc", none, "cargo test 2>&1 | grep panicked", ""), "unknown tests"),
        (two("cargo test retry_onc", none, "cargo test once", none), "none tests"),
    ]);
    // What its agent left out may stand in the middle of a line.
    for mark in ["…21371 chars truncated…", "[... omitted 120 of 400 lines ...]", "... [omitted 12 lines] ..."] {
        let out = format!("running 500 tests\ntest engine::a ... ok\ntest engine::b ..{mark} ok\n\n{}{}", passes(180), passes(5));
        assert_eq!(Turn::new().ran("cargo test", 0, &out).line(), "passed tests", "{mark}");
    }
}

#[test]
fn what_stands_after_the_tests_in_their_own_line_may_have_changed_files() {
    // One step that took 0.8 of its second, and the newest change at `latest`.
    let line = |what: &str, latest: f64, out: &str| Turn::new().step("run", what, &format!(r#""exit":0,"ms":800,"out":{}"#, J::from(out).text())).looked(2, latest);
    let cargo = passes(42);
    let sharp = |turn: Turn| turn.with(|turn| drop(turn.steps[0].item.remove("ms")));
    let codex = |turn: Turn| turn.with(|turn| {
        turn.agent = "codex";
        turn.steps[0].here = Some(FOLDER.to_owned());
        turn.steps[0].item.set("ms", 0.0);
    });
    hold(vec![
        (line("cargo test && cargo fmt", 900.0, &cargo), "then tests cargo fmt"),
        (line("npm test && npx prettier --write . && git commit -qam x", 900.0, "42 passed in 0.1s"), "then tests prettier --write"),
        (line("pytest; black .", 900.0, "42 passed in 0.1s"), "then tests black"),
        (line("cargo test && echo 1 > src/a.rs", 900.0, &cargo), "then tests echo > src/a.rs"),
        // Nobody knows whether this one changed any: something did, in that
        // line.
        (line("cargo test && ./tools/gen.sh", 900.0, &cargo), "then tests ./tools/gen.sh"),
        (line("cargo test && node tools/generate-all-of-the-tables.js --all --again", 900.0, &cargo), "then tests node tools/generate-all-of-the-tables.j…"),
        (line("cargo test && ./tools/gen.sh > /tmp/gen.log", 900.0, &cargo), "then tests ./tools/gen.sh > /tmp/gen.log"),
        // Nothing changed since the line began, or before it.
        (line("cargo test && cargo fmt", 100.0, &cargo), "passed tests 42"),
        (line("cargo test && ./tools/gen.sh", 100.0, &cargo), "passed tests"),
        (line("cargo fmt && cargo test", 900.0, &cargo), "passed tests 42"),
        (line("cargo test && git status", 900.0, &cargo), "passed tests 42"),
        // A file that is gone is not among those looked at.
        (line("cargo test && rm src/old.rs", 100.0, &cargo), "then tests rm"),
        // How long the line took is not told.
        (sharp(line("cargo test && cargo fmt", 100.0, &cargo)), "then tests cargo fmt"),
        (sharp(line("cargo test && ./tools/gen.sh", 100.0, &cargo)), "then tests ./tools/gen.sh"),
        // Nobody looked: what is known to write is named, as ever.
        (Turn::new().ran("cargo test && ./tools/gen.sh", 0, &cargo), "passed tests"),
        // One that ran beside them, in a step of its own.
        (line("cargo test", 900.0, &cargo).ran("./tools/gen.sh", 0, "").with(|turn| turn.steps[1].ended = Some(950.0)), "then tests ./tools/gen.sh"),
        (line("cargo test", 100.0, &cargo).ran("./tools/gen.sh", 0, "").with(|turn| turn.steps[1].ended = Some(950.0)), "passed tests 42"),
        // Codex tells of a short one as it ends.
        (codex(line("cargo test && cargo fmt", 900.0, &cargo)), "then tests cargo fmt"),
        (codex(line("cargo test && cargo fmt", -900.0, &cargo)), "passed tests 42"),
    ]);
}

#[test]
fn tests_of_which_none_is_seen_to_have_run_are_not_said_to_have_passed() {
    let none = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.00s\n";
    let line = |what: &str, out: &str| Turn::new().ran(what, 0, out);
    let part = |turn: Turn| turn.with(|turn| turn.steps[0].part = true);
    hold(vec![
        (line("set -o pipefail; cargo test retry 2>&1 | tail -3", none), "unknown tests"),
        (line("set -o pipefail; cargo test 2>&1 | tail -3", &passes(42)), "passed tests"),
        // Its agent kept a part of what it printed.
        (part(line("cargo test retry", none)), "unknown tests"),
        (part(line("cargo test retry", &passes(3))), "passed tests"),
        (line("cargo test retry", none), "none tests"),
        (line("set -o pipefail; go test -run Nope ./... | tail -3", "ok  \ta\t0.1s [no tests to run]\nok  \tb\t0.1s [no tests to run]\n"), "unknown tests"),
        (line("set -o pipefail; go test ./... | tail -3", "ok  \ta\t0.1s\n?   \tb\t[no test files]\n"), "passed tests"),
        (line("set -o pipefail; ./gradlew test | tail -5", "> Task :test NO-SOURCE\n\nBUILD SUCCESSFUL in 1s\n"), "unknown tests"),
        (line("set -o pipefail; swift test --filter Nope | tail -1", "\u{2714} Test run with 0 tests in 0 suites passed after 0.001 seconds.\n"), "unknown tests"),
        // The tests of the other kind ran before it.
        (line("set -o pipefail; swift test --skip-build | tail -1", "\u{2714} Test run with 0 tests in 0 suites passed after 0.001 seconds.\n"), "passed tests"),
        (line("xcodebuild test -scheme Orbit -only-testing:OrbitTests/Nope | tail -5", "Executed 0 tests, with 0 failures (0 unexpected) in 0.000 (0.001) seconds\n\n** TEST SUCCEEDED **\n"), "passed tests"),
        (line("set -o pipefail; make test | tail -3", none), "unknown tests"),
        (line("rspec -e Nope", "0 examples, 0 failures\n"), "none tests"),
        (line("ctest", "No tests were found!!!\n"), "none tests"),
        (line("dotnet test --filter Nope", "No test matches the given testcase filter `Nope` in /home/ada/orbit/a.dll\n"), "none tests"),
        (line("node --test", "\u{2139} tests 0\n\u{2139} pass 0\n"), "none tests"),
        (line("vendor/bin/phpunit --filter Nope", "No tests executed!\n"), "none tests"),
        // The shell may have left before it came to them.
        (line("[ -d web ] || exit 0; npm test", ""), "unknown tests"),
        (line("[ -d web ] || exit 0; npm test", "Tests:       96 passed, 96 total\nTest Suites: 5 passed, 5 total\n"), "passed tests 96"),
        // Which of its tools ran some a script does not say.
        (line("make test", "0 examples, 0 failures\n"), "unknown tests"),
        (line("make test", "0 examples, 0 failures\n42 passed in 0.1s\n"), "passed tests"),
        // Such a line of a run that did not go well does not make it well.
        (Turn::new().ran("cargo test retry", 101, none), "none tests"),
        (part(Turn::new().ran("cargo test retry", 101, none)), "failed tests"),
    ]);
}

#[test]
fn a_run_that_began_counts_whatever_else_of_it_was_not_there() {
    let ran = |what: &str, exit: i64, out: &str| Turn::new().edit().ran(what, exit, out);
    let bad = fails(4, 1);
    hold(vec![
        // A tool of its script, or one that a test asked for.
        (ran("./scripts/test.sh", 1, "12 passed in 0.10s\n./scripts/test.sh: line 12: jq: command not found\n1 of 2 suites failed\n"), "failed tests"),
        (ran("make test", 2, "pytest -q\n42 passed in 0.12s\nmake: shellcheck: No such file or directory\nmake: *** [Makefile:3: test] Error 127\n"), "failed tests"),
        (ran("npm test", 1, "> web@1.0.0 test\n> vitest run && npm run types\n\n Test Files  2 passed (2)\n      Tests  5 passed (5)\n\nnpm error Missing script: \"types\"\n"), "failed tests"),
        (ran("cargo test --test shell", 101, &format!("thread 'opens' panicked at tests/shell.rs:9:5:\nsh: line 1: cd: web: No such file or directory\n{bad}")), "failed tests 1/4"),
        (ran("cargo test --test shell 2>&1 | tail -20", 0, &format!("bash: line 1: cargo: command not found\n{bad}")), "failed tests 1/4"),
        // A folder that is not there does not hold up what `;` stands before.
        (ran("cd web; cargo test", 101, &format!("bash: line 1: cd: web: No such file or directory\n{bad}")), "failed tests 1/4"),
        (ran("cd web\n./gradlew test", 1, "bash: line 1: cd: web: No such file or directory\n> Task :test FAILED\n\nBUILD FAILED in 3s\n"), "failed tests"),
        // None of its tests is seen to have run, and something else may have.
        (ran("npm test", 127, "> web@1.0.0 test\n> node prepare.js && vitest run\n\nready\nsh: line 1: vitest: command not found\n"), "commands 1"),
        (ran("make test", 2, "./prepare\nmake: pytest: No such file or directory\nmake: *** [Makefile:3: test] Error 127\n"), "commands 1"),
    ]);
}

#[test]
fn what_never_began_is_no_run_of_tests() {
    let table = [
        // As each shell words it: zsh is that of every Mac.
        ("cd web && npm test", 1, "(eval):cd:1: no such file or directory: web\n"),
        ("cd web && npm test", 1, "bash: line 1: cd: web: No such file or directory\n"),
        ("cd web || exit 1; npm test", 1, "/bin/sh: 1: cd: can't cd to web\n"),
        ("cd $WEB && npm test 2>&1 | tail -20", 0, "(eval):cd:1: no such file or directory: /home/ada/web\n"),
        ("pytest -q", 127, "(eval):1: command not found: pytest\n"),
        ("timeout 60 npm test 2>&1 | tail -5", 0, "(eval):1: command not found: timeout\n"),
        ("npx vitest run src/**/*.spec.ts", 1, "(eval):1: no matches found: src/**/*.spec.ts\n"),
        ("./gradlew test", 126, "bash: line 1: ./gradlew: Permission denied\n"),
        ("python3 -m pytest", 1, "/usr/bin/python3: No module named pytest\n"),
        // As each tool does, asked for what is not there.
        ("cargo test --lib", 101, "error: could not find `Cargo.toml` in `/home/ada/orbit` or any parent directory\n"),
        ("cargo test -p nope", 101, "error: package ID specification `nope` did not match any packages\n"),
        ("cargo test --test nope 2>&1 | tail -5", 0, "error: no test target named `nope` in default-run packages\n"),
        ("swift test", 1, "error: Could not find Package.swift in this directory or any of its parent directories.\n"),
        ("xcodebuild test -scheme Nope", 65, "xcodebuild: error: The project named \"Orbit\" does not contain a scheme named \"Nope\".\n"),
        ("pytest --nope", 4, "ERROR: usage: pytest [options] [file_or_dir] [file_or_dir] [...]\npytest: error: unrecognized arguments: --nope\n"),
        ("npm test", 1, "npm error Missing script: \"test\"\nnpm error\nnpm error To see a list of scripts, run:\nnpm error   npm run\n"),
        ("pnpm test", 1, "\u{2009}ERR_PNPM_NO_SCRIPT\u{2009} Missing script: test\n"),
        ("make test", 2, "make: *** No rule to make target 'test'.  Stop.\n"),
    ];
    let first = |(what, exit, out): (&str, i64, &str)| Turn::new().edit().ran(what, exit, out);
    // Then none ran, and what ran after it speaks for itself.
    hold(table.into_iter().map(|row| (first(row), "untested")).collect());
    hold(table.into_iter().map(|row| (first(row).ran("cargo test", 0, &passes(5)), "passed tests 5")).collect());
}

#[test]
fn a_tool_that_ends_well_says_itself_that_none_ran_or_that_some_failed() {
    let none = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.00s\n";
    let maven = |tests: &str| format!("{tests}[INFO] ------------------------------------------------------------------------\n[INFO] BUILD SUCCESS\n[INFO] ------------------------------------------------------------------------\n");
    let ran = |what: &str, out: &str| Turn::new().ran(what, 0, out);
    hold(vec![
        (ran("mvn test", &maven("[INFO] No tests to run.\n")), "none tests"),
        (ran("mvn test", &maven("[ERROR] Tests run: 42, Failures: 1, Errors: 0, Skipped: 0\n[ERROR] There are test failures.\n")), "failed tests 1/42"),
        (ran("./gradlew check", "> Task :test NO-SOURCE\n> Task :check UP-TO-DATE\n\nBUILD SUCCESSFUL in 1s\n"), "none tests"),
        (ran("./gradlew test", "> Task :test\n\n42 tests completed, 1 failed\nThere were failing tests. See the report at: file:///home/ada/orbit/build/reports/tests/test/index.html\n\nBUILD SUCCESSFUL in 3s\n"), "failed tests"),
        (ran("npx jest --onlyChanged", "No tests found related to files changed since last commit.\n"), "none tests"),
        (ran("npx vitest run --changed", "No test files found, exiting with code 0\n"), "none tests"),
        (ran("swift test --filter Nope", "Test Suite 'Selected tests' passed at 2026-12-23 10:00:00.000.\n\t Executed 0 tests, with 0 failures (0 unexpected) in 0.000 (0.001) seconds\nwarning: No matching test cases were run\n"), "none tests"),
        (ran("dotnet test", "  Determining projects to restore...\n  All projects are up-to-date for restore.\n"), "unknown tests"),
        // One of a script alone: another of its may have run some.
        (ran("make test", "go test ./...\n?   \texample.com/orbit\t[no test files]\n"), "none tests"),
        (ran("make test", "42 examples, 1 failure\n"), "failed tests 1/42"),
        // What `npm init` writes for a project without tests.
        (Turn::new().ran("npm test", 1, "> web@1.0.0 test\n> echo \"Error: no test specified\" && exit 1\n\nError: no test specified\n"), "none tests"),
        // One of the tests ended the whole program, and that with 0.
        (ran("cargo test", "running 3 tests\ntest a ... ok\n"), "unknown tests"),
        // It is said beside another command, too.
        (ran("cargo test foo && git diff --stat", &format!("{none} src/a.rs | 4 +++-\n")), "none tests"),
        (ran("sed -n '1,20p' src/a.rs && cargo test foo", &format!("fn a() {{}}\n{none}")), "none tests"),
        (ran("cargo test foo && cargo test bar", &format!("{none}{none}")), "none tests"),
        (ran("cargo test foo && cargo test bar", &format!("{none}{}", passes(5))), "passed tests"),
    ]);
}

#[test]
fn others_in_its_line_hide_how_a_run_ended_only_where_their_words_may_be_its_own() {
    let ran = |line: &str, out: &str| Turn::new().edit().ran(line, 0, out);
    let (ok, stat) = ("42 passed in 0.12s\n", " src/a.rs | 4 +++-\n 1 file changed, 3 insertions(+), 1 deletion(-)\n");
    let bad = "FAILED tests/a.py::test_once\n1 failed, 41 passed in 0.12s\n";
    let vitest = "\n> web@1.0.0 test\n> vitest run\n\n Test Files  2 passed (2)\n      Tests  5 passed (5)\n   Duration  312ms\n";
    hold(vec![
        // Those of Git, of a search that numbers its lines and of a list of
        // files are like none of a tool's.
        (ran("git diff --stat; cargo test 2>&1 | tail -4", &format!("{stat}{}", passes(42))), "passed tests"),
        (ran("cargo test 2>&1 | tail -4; git log --oneline -3", &format!("{}1a2b3c4 Retry once\n", passes(42))), "passed tests"),
        (ran("grep -rn retry src | head -5; find . -name '*.py' | head; pytest -q 2>&1 | tail -3", &format!("src/a.py:1:def retry():\n./src/a.py\n{ok}")), "passed tests 42"),
        (ran("npm test 2>&1 | tail -9; git status --short", &format!("{vitest} M src/a.rs\n?? src/b.rs\n")), "passed tests"),
        (ran("pytest -q 2>&1 | tail -3; git diff --stat", &format!("{bad}{stat}")), "failed tests 1/42"),
        // What another printed before it, whatever that holds: its own words
        // come last.
        (ran("sed -n '1,40p' src/a.py && pytest -q 2>&1 | tail -3", &format!("def retry():\n    return 1\n{ok}")), "passed tests 42"),
        (ran("cat src/a.py; pytest -q 2>&1 | tail -3", &format!("def retry():\n    return 1\n{bad}")), "failed tests 1/42"),
        (ran("curl -s localhost:3000/health; npm test 2>&1 | tail -20", &format!("{{\"ok\":true}}{vitest}")), "passed tests 5"),
        (ran("cat old.log; cargo test 2>&1 | tail -4", &format!("{}error: test failed, to rerun pass `--lib`\n", passes(42))), "failed tests"),
        // Nothing of its own came after what the other said, or that is what
        // failed, or runs on beside it.
        (ran("cat old.log; pytest -q 2>&1 | tail -3", &format!("{ok}Fatal Python error: Segmentation fault\n")), "unknown tests"),
        (ran("cat old.log; pytest -q 2>&1 | tail -3", &format!("{bad}{ok}")), "unknown tests"),
        (ran("cat old.log; npm test 2>&1 | tail -20", ok), "unknown tests"),
        // Too few of its lines are in sight for all of these to be its own.
        (ran("cat old.log; python3 -m unittest 2>&1 | tail -1", "Ran 12 tests in 0.012s\n\nOK\nFAILED (failures=1)\n"), "unknown tests"),
        (ran("cat old.log; cargo test 2>&1 | tail -1", &passes(42)), "unknown tests"),
        (ran("cat old.log; npm test 2>&1 | tail -3", vitest), "unknown tests"),
        (ran("cat old.log; pytest -q > new.log 2>&1; tail -1 new.log", ok), "unknown tests"),
        // Go tells of each folder and not of all; none of these held a test.
        (ran("cat old.log; go test ./... 2>&1 | tail -5", "ok  \tweb/a\t0.1s\n?   \tweb/b\t[no test files]\n"), "unknown tests"),
        (ran("cat old.log; go test ./... 2>&1 | tail -5", "ok  \tweb/a\t0.1s\n?   \tweb/a\t[no test files]\nok  \tweb/b\t0.1s\n"), "passed tests"),
        (ran("cat old.log; cargo test 2>/dev/null | tail -3", &passes(42)), "unknown tests"),
        (ran("cat old.log; cargo test 2>&1 | grep 'test result'", &passes(42)), "unknown tests"),
        (ran("tail -f old.log & pytest -q 2>&1 | tail -3", ok), "unknown tests"),
        (ran("pytest a.py -q & pytest b.py -q", &format!("1 failed, 2 passed in 0.12s\n{ok}")), "unknown tests"),
        (ran("pytest -q 2>&1 | tail -3; cat old.log", ok), "unknown tests"),
        (ran("docker logs web; pytest -q 2>&1 | grep -i error", ok), "unknown tests"),
    ]);
}

#[test]
fn a_script_called_check_ran_tests_where_its_words_tell_of_them() {
    let ran = |line: &str, exit: i64, out: &str| Turn::new().edit().ran(line, exit, out);
    let summary = |fail: u64| format!("============\nTestsuite summary for orbit 1.0\n============\n# TOTAL: 42\n# PASS:  {}\n# SKIP:  0\n# XFAIL: 0\n# FAIL:  {fail}\n# XPASS: 0\n# ERROR: 0\n============\nmake[1]: Leaving directory '/home/ada/orbit'\n", 42 - fail);
    hold(vec![
        (ran("make check", 0, &summary(0)), "passed tests 42"),
        (ran("make check 2>&1 | tail -9", 0, &summary(0)), "passed tests"),
        (ran("make check 2>&1 | tail -9", 0, &format!("{}make: *** [Makefile:700: check] Error 1\n", summary(1))), "failed tests"),
        (ran("npm run check", 0, "> web@1.0.0 check\n> eslint . && vitest run\n\n Test Files  5 passed (5)\n      Tests  42 passed (42)\n"), "passed tests 42"),
        // It looks at the code alone, or that is what went wrong.
        (ran("make check", 0, "cargo clippy --all-targets\n    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.12s\n"), "commands 1"),
        (ran("make check", 2, "pytest -q\n42 passed in 0.12s\nruff check .\nFound 1 error.\nmake: *** [Makefile:4: check] Error 1\n"), "commands 1"),
        (ran("cat old.log; make check", 0, "42 passed in 0.12s\n"), "commands 1"),
        (ran("make check; pytest -q 2>&1 | tail -3", 0, "42 passed in 0.12s\n"), "passed tests 42"),
    ]);
}

#[test]
fn each_of_several_runs_of_one_tool_is_known_by_its_own_last_lines() {
    let ran = |line: &str, out: &str| Turn::new().edit().ran(line, 0, out);
    let py = |n: u64| format!("{n} passed in 0.12s\n");
    let two = "pytest a.py -q 2>&1 | tail -3; pytest b.py -q 2>&1 | tail -3";
    let cargo = "cargo test -p a 2>&1 | tail -4; cargo test -p b 2>&1 | tail -4";
    let some = |n: u64| format!("test x ... ok\n\n{}\n", passes(n));
    let both = format!("{}{}", some(4), some(3));
    assert_eq!(ran(two, &format!("{}1 failed, 2 passed in 0.12s\n", py(4))).runs(), ["pytest b.py -q 2>&1 | tail -3: failed", "pytest a.py -q 2>&1 | tail -3: passed"]);
    assert_eq!(ran(two, &format!("1 failed, 2 passed in 0.12s\n{}", py(4))).runs(), ["pytest a.py -q 2>&1 | tail -3: failed", "pytest b.py -q 2>&1 | tail -3: passed"]);
    hold(vec![
        (ran(two, &format!("{}{}", py(4), py(3))), "passed tests 7"),
        // One of them has none: which is not known.
        (ran(two, &format!("{}Segmentation fault\n", py(4))), "unknown tests"),
        // Cargo says so of each that does not go well.
        (ran(cargo, &both), "passed tests"),
        (ran("cargo test -p a\ncargo test -p b", &both), "passed tests"),
        (ran("cargo clippy -p a 2>&1 | tail -1; cargo clippy -p b 2>&1 | tail -1", "    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.12s\n    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.31s\n"), "untested"),
        (ran(cargo, &format!("\nCaused by:\n  process didn't exit successfully: `target/debug/deps/a-1` (signal: 6, SIGABRT: process abort signal)\n{}{}", some(3), some(2))), "unknown tests"),
        (ran(cargo, &format!("running 9 tests\ntest a ... ok\nrunning 3 tests\n{}{}", some(3), some(2))), "unknown tests"),
        (ran(cargo, &both.replace("ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered", "ok. 0 passed; 0 failed; 0 ignored; 0 measured; 4 filtered")), "unknown tests"),
        (ran("go test ./a | tail -2; go test ./b | tail -2", "ok  \tweb/a\t0.1s\nok  \tweb/b\t0.1s\n"), "passed tests"),
        (ran("go test ./a | tail -2; go test ./b | tail -2", "ok  \tweb/a\t0.1s\n?   \tweb/b\t[no test files]\n"), "unknown tests"),
    ]);
}

#[test]
fn what_a_line_prints_itself_between_two_runs_tells_their_words_apart() {
    let line = "echo '=== unit ==='; npm run test:unit 2>&1 | tail -4; echo '=== e2e ==='; npm run test:e2e 2>&1 | tail -4";
    let ran = |line: &str, out: &str| Turn::new().edit().ran(line, 0, out);
    let (unit, e2e) = (" Test Files  2 passed (2)\n      Tests  5 passed (5)\n   Duration  312ms\n", "\n  6 passed (3.2s)\n");
    let apart = |unit: &str, e2e: &str| format!("=== unit ===\n{unit}=== e2e ===\n{e2e}");
    assert_eq!(ran(line, &apart(unit, "\n  1 failed\n    a.spec.ts:3:1\n  6 passed (3.2s)\n")).runs(), ["npm run test:e2e 2>&1 | tail -4: failed", "npm run test:unit 2>&1 | tail -4: passed"]);
    assert_eq!(ran(line, &apart(unit, "npm error Missing script: \"test:e2e\"\n")).runs(), ["npm run test:unit 2>&1 | tail -4: passed"]);
    hold(vec![
        (ran(line, &apart(unit, e2e)), "passed tests"),
        // Said twice it parts nothing.
        (ran(&line.replace("unit ===", "e2e ==="), &apart(unit, e2e).replace("unit ===", "e2e ===")), "unknown tests"),
        // What each says of its errors stands elsewhere then.
        (ran(&line.replace(" 2>&1", ""), &apart(unit, e2e)), "unknown tests"),
        // A file that one wrote is shown under a title of its own.
        (ran("echo '== run'; cargo test > log.txt 2>&1; echo '== log'; tail -4 log.txt", &format!("== run\n== log\n{}", passes(42))), "passed tests"),
    ]);
}

#[test]
fn a_time_limit_struck_nothing_where_all_of_the_line_had_ended_before_it() {
    let ran = |line: &str, ms: u64| Turn::new().edit().step("run", line, &format!(r#""state":"done","exit":0,"ms":{ms},"out":"ok  \ta\t0.1s\n""#));
    hold(vec![
        (ran("timeout 60 go test ./... | tail -3", 9_000), "passed tests"),
        (ran("timeout -k 5 2m bash -c 'go test ./...' | tail -3", 90_000), "passed tests"),
        (ran("timeout 60 go test ./... | tail -3", 60_010), "unknown tests"),
        // Some tell of a command a little after it began.
        (ran("timeout 60 go test ./... | tail -3", 59_200), "unknown tests"),
        (ran("timeout 2m bash -c 'timeout 60 go test ./...' | tail -3", 90_000), "unknown tests"),
        (ran("timeout $T go test ./... | tail -3", 9_000), "unknown tests"),
        (ran("go test ./... | tail -3 &", 9_000), "unknown tests"),
    ]);
}

#[test]
fn a_status_that_the_line_itself_prints_tells_how_its_command_ended() {
    let ran = |what: &str, out: &str| Turn::new().ran(what, 0, out);
    let (well, bad) = (passes(5), fails(5, 1));
    hold(vec![
        (ran("cargo test --quiet; echo \"exit: $?\"", &format!("{bad}exit: 101\n")), "failed tests 1/5"),
        (ran("pytest -q > /dev/null 2>&1; echo $?", "0\n"), "passed tests"),
        (ran("pytest -q > /dev/null 2>&1; echo $?", "1\n"), "failed tests"),
        (ran("npm test 2>&1 | head -2; echo \"exit ${PIPESTATUS[0]}\"", "> web@1.0.0 test\n> vitest run\nexit 1\n"), "failed tests"),
        (ran("npm test > log.txt 2>&1; rc=$?; tail -1 log.txt; echo \"rc=$rc\"", "   Duration  300ms\nrc=1\n"), "failed tests"),
        (ran("cargo test 2>&1 | tail -3; echo \"exit ${PIPESTATUS[0]}\"", &format!("{well}exit 0\n")), "passed tests"),
        // It was ended at its time limit.
        (ran("timeout 5 cargo test; echo $?", "running 3 tests\n124\n"), "unfinished tests"),
        // That of the pipe is the last one's.
        (ran("npm test 2>&1 | tail -1; echo $?", "   Duration  300ms\n0\n"), "unknown tests"),
        // Which of them it was is not told apart, or it has another word.
        (ran("npm test; echo $?; ls | wc -l", "fine\n0\n0\n"), "unknown tests"),
        (ran("npm test; echo \"$USER $?\"", "fine\nada 0\n"), "unknown tests"),
    ]);
}

#[test]
fn what_runs_behind_its_line_may_not_have_ended() {
    let ok = "ok  \ta\t0.1s\n";
    hold(vec![
        (Turn::new().ran("go test ./... > log 2>&1 & sleep 60; tail log", 0, ok), "unknown tests"),
        (Turn::new().ran("go test ./... > log 2>&1 & sleep 60; tail log", 0, "ok  \ta\t0.1s\nFAIL\tb\t0.2s\n"), "failed tests"),
        (Turn::new().ran("make test > log 2>&1 & sleep 60; tail log", 0, "42 passed in 0.1s\n"), "unknown tests"),
        // Its last line is there, and nothing began after it.
        (Turn::new().ran("pytest > log 2>&1 & sleep 60; tail log", 0, "42 passed in 0.1s\n"), "passed tests 42"),
        (Turn::new().ran("cargo test > log 2>&1 & sleep 60; tail log", 0, &passes(42)), "passed tests"),
        // What comes after it in the line does not run behind.
        (Turn::new().ran("sleep 90 & go test ./... | tail -3", 0, ok), "passed tests"),
    ]);
}

#[test]
fn what_a_line_says_itself_is_no_word_of_its_tools() {
    hold(vec![
        (Turn::new().ran("pytest 2>&1 | grep -i error; echo \"42 passed in 1.2s\"", 0, "42 passed in 1.2s\n"), "unknown tests"),
        (Turn::new().ran("cargo test && echo \"test result: ok. 500 passed; 0 failed; 0 ignored\"", 0, &format!("{}test result: ok. 500 passed; 0 failed; 0 ignored\n", passes(42))), "passed tests"),
        (Turn::new().ran("npx jest 2>&1 | grep Tests:; echo 'Test Suites: 5 passed, 5 total'", 0, "Tests:       42 passed, 42 total\nTest Suites: 5 passed, 5 total\n"), "unknown tests"),
        (Turn::new().ran("pytest 2>&1 | head -3; printf 'done\\n5 passed in 0.1s\\n'", 0, "collected 5 items\ndone\n5 passed in 0.1s\n"), "unknown tests"),
        (Turn::new().ran("pytest 2>&1 | head -3; printf '%s\\n' done '5 passed in 0.1s'", 0, "collected 5 items\ndone\n5 passed in 0.1s\n"), "unknown tests"),
        (Turn::new().ran("ruff check . | head -3; echo 'All checks passed!'", 0, "All checks passed!\n"), "commands 1"),
        (Turn::new().ran("xcodebuild test | head -3; echo '** TEST SUCCEEDED **'", 0, "** TEST SUCCEEDED **\n"), "unknown tests"),
        (Turn::new().ran("python -m unittest 2>&1 | grep Ran; echo OK", 0, "Ran 42 tests in 0.1s\nOK\n"), "unknown tests"),
        (Turn::new().ran("npm test && echo OK", 0, "Tests:       96 passed, 96 total\nTest Suites: 5 passed, 5 total\nOK\n"), "passed tests 96"),
        // Any other of its words change nothing.
        (Turn::new().ran("cargo test; echo \"exit $?\"", 0, &format!("{}exit 0\n", passes(42))), "passed tests 42"),
        (Turn::new().ran("cargo test && echo \"All tests passed\"", 0, &format!("{}All tests passed\n", passes(42))), "passed tests 42"),
        (Turn::new().ran("echo \"=== 1. Tests ===\"; cargo test 2>&1 | tail -4", 0, &format!("=== 1. Tests ===\n{}", passes(42))), "passed tests"),
    ]);
}

#[test]
fn of_a_script_whose_end_alone_is_in_sight_no_run_is_known_to_have_passed_unless_it_says_so_when_one_failed() {
    let jest = "Tests:       96 passed, 96 total\nTest Suites: 5 passed, 5 total\n";
    hold(vec![
        (Turn::new().ran("./test.sh 2>&1 | tail -4", 0, jest), "unknown tests"),
        (Turn::new().ran("./test.sh 2>&1 | tail -4", 0, "Tests:       1 failed, 95 passed, 96 total\nTest Suites: 1 failed, 4 passed, 5 total\n"), "failed tests"),
        (Turn::new().ran("npm test --workspaces 2>&1 | tail -4", 0, jest), "unknown tests"),
        (Turn::new().ran("npm test -w web -w api 2>&1 | tail -4", 0, jest), "unknown tests"),
        (Turn::new().ran("npm test -w web -- --silent 2>&1 | tail -4", 0, jest), "passed tests"),
        (Turn::new().ran("npm run -s test | tail -4", 0, jest), "passed tests"),
        (Turn::new().ran("make -k test | tail -4", 0, jest), "unknown tests"),
        // These end with a word of what failed.
        (Turn::new().ran("npm test 2>&1 | tail -4", 0, jest), "passed tests"),
        (Turn::new().ran("make test 2>&1 | tail -4", 0, jest), "passed tests"),
        (Turn::new().ran("just test 2>&1 | tail -4", 0, jest), "passed tests"),
        (Turn::new().ran("npm test 2>&1 | tail -6", 0, &format!("{jest}npm error Test failed.\n")), "unknown tests"),
        // Its exit status says it, or all of it is there.
        (Turn::new().ran("set -o pipefail; ./test.sh 2>&1 | tail -4", 0, jest), "passed tests"),
        (Turn::new().ran("./test.sh; echo $?", 0, &format!("{jest}0\n")), "passed tests 96"),
        // npm says nothing at its end where a script failed: what else that
        // does stands in its first lines, and what came after the tests.
        (Turn::new().ran("npm test 2>&1 | tail -20", 0, &format!("> web@1.0.0 test\n> jest && tsc --noEmit\n\n{jest}src/a.ts(3,7): error TS2322: Type 'string' is not assignable to type 'number'.\n")), "unknown tests"),
        (Turn::new().ran("npm test 2>&1 | tail -4", 0, &format!("{jest}all good\n")), "unknown tests"),
        // Its first lines alone went through the pipe, and came last.
        (Turn::new().ran("npm test | tail -5", 0, &format!("{jest}\n> web@1.0.0 test\n> jest\n")), "passed tests"),
        (Turn::new().ran("npm test | tail -5", 0, &format!("{jest}\n> web@1.0.0 test\n> jest\n\n> web@1.0.0 types\n> tsc --noEmit\n")), "unknown tests"),
        // What make says at its end is out of sight; not where there were
        // fewer lines than are shown at most.
        (Turn::new().ran("make test 2>&1 | head -3", 0, "pytest -q\n42 passed in 0.12s\n./check.sh\n"), "unknown tests"),
        (Turn::new().ran("make test 2>&1 | head -20", 0, "pytest -q\n42 passed in 0.12s\n./check.sh\n"), "passed tests 42"),
        (Turn::new().ran("make test 2>&1 | grep -E 'passed|failed'", 0, "42 passed in 0.12s\n"), "unknown tests"),
        (Turn::new().ran("make test 2>/dev/null | tail -5", 0, "pytest -q\n42 passed in 0.12s\n./check.sh\n"), "unknown tests"),
    ]);
}

#[test]
fn a_line_that_writes_a_file_itself_is_named_where_nobody_looked() {
    let after = |what: &str, exit: i64| Turn::new().ran("cargo test", 0, &passes(42)).ran(what, exit, "");
    hold(vec![
        (after("echo 'pub mod a;' > src/a.rs", 0), "then tests echo > src/a.rs"),
        (after("printf x >> src/lib.rs", 0), "then tests printf > src/lib.rs"),
        (after("cat > src/a.rs <<'EOF'\nfn a() {}\nEOF", 0), "then tests cat > src/a.rs"),
        (after("cat <<EOF > src/a.rs && git status\nfn a() {}\nEOF\n", 0), "then tests cat > src/a.rs"),
        (after("cd web && jq .a package.json > b.json", 0), "then tests jq > b.json"),
        (after("./tools/gen.sh --all > src/a.rs", 0), "then tests gen.sh > src/a.rs"),
        (after("echo x > crates/orbit/src/harbor/lights/of/the/north/pier.rs", 0), "then tests echo > crates/orbit/src/harbor/lights/o…"),
        // None of the chat's folder, or no file at all.
        (after("echo x > /tmp/a.txt", 0), "passed tests 42"),
        (after("cd /tmp && cat > a.txt <<EOF\nx\nEOF", 0), "passed tests 42"),
        (after("./tools/gen.sh --all > /tmp/gen.log", 0), "passed tests 42"),
        (after("cat /tmp/x 2>/dev/null >/dev/null", 0), "passed tests 42"),
        (after("cat <<EOF\n> src/a.rs\nEOF", 0), "passed tests 42"),
        // What a run printed, kept in a file, changes nothing it was held to.
        (Turn::new().ran("cargo test > log.txt 2>&1; cat log.txt", 0, &passes(42)), "passed tests 42"),
        (Turn::new().ran("cargo test 2>&1 | grep -v x > log.txt", 0, ""), "unknown tests"),
        (Turn::new().ran("pytest 2>&1 | tee log.txt | tail -1", 0, "42 passed in 0.1s"), "passed tests 42"),
        (Turn::new().ran("pytest 2>&1 | ./tools/short.sh > log.txt; tail -1 log.txt", 0, "42 passed in 0.1s"), "unknown tests"),
        // The look after it says whether it did.
        (after("echo x > src/a.rs", 0).looked(1, 1500.0), "stale tests passed"),
        (after("echo x > src/a.rs", 0).looked(1, 500.0), "passed tests 42"),
    ]);
}

#[test]
fn what_git_did_that_hooks_run_with_is_asked_about_before_no_tests_ran_is_said() {
    let asked = |line: &str| {
        let turn = Turn::new().edit().ran(line, 0, "");
        assert_eq!(turn.line(), "untested", "{line}");
        turn.asked.take().into_iter().map(|(at, what)| format!("{what} in {at}")).collect::<Vec<_>>().join(", ")
    };
    for (line, git) in [
        ("git commit -qam Retry", "commit in /home/ada/orbit"),
        ("git add -A && git -c user.name=Ada commit -qm Retry && git push -q", "commit in /home/ada/orbit, push in /home/ada/orbit"),
        ("cd web && git commit -qam Retry", "commit in /home/ada/orbit/web"),
        ("git -C ../orbit-2 merge main", "merge in /home/ada/orbit-2"),
        ("git status -s; git log -3 --oneline", ""),
    ] {
        assert_eq!(asked(line), git, "{line}");
    }
    // Nobody knows what they printed where that was taken away.
    let commit = |part: bool, out: &str| Turn::new().edit().ran("git commit -qam Retry", 0, out).with(|turn| turn.steps[1].part = part).line();
    assert_eq!([commit(false, ""), commit(true, "[main 3f2c1aa] Retry\n"), commit(true, "")], ["untested", "untested", "commands 1"]);
    // What says itself how it ended is known all the same.
    assert_eq!(Turn::new().ran("cargo test", 0, "").with(|turn| turn.steps[0].part = true).line(), "passed tests");
}

#[test]
fn a_run_of_another_folder_says_which() {
    let what = |line: &str| Turn::new().ran(line, 0, "").record().unwrap().arr("runs").iter().map(|run| run.str("what").unwrap_or_default().to_owned()).collect::<Vec<_>>();
    let table = [
        ("cd /home/ada/orbit-2 && cargo test", "cd /home/ada/orbit-2 && cargo test"),
        ("cd ../orbit-2 && cargo test 2>&1 | tail -3", "cd /home/ada/orbit-2 && cargo test 2>&1 | tail -3"),
        ("cd .. && cargo test", "cd /home/ada && cargo test"),
        ("cd $COPY && cargo test", "cd $COPY && cargo test"),
        // It says so itself.
        ("env -C ../orbit-2 npm test", "env -C ../orbit-2 npm test"),
        // The chat's own folder, and one in it, are told as they were.
        ("cargo test", "cargo test"),
        ("cd /home/ada/orbit && cargo test", "cargo test"),
        ("cd web && npm test", "npm test"),
    ];
    let wrong: Vec<String> = table.iter().filter(|(line, says)| what(line) != [*says]).map(|(line, says)| format!("{line}: {:?}, not {says:?}", what(line))).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Where its agent sent it there.
    let told = Turn::new().ran("cargo test", 0, "").with(|turn| (turn.agent, turn.steps[0].here) = ("codex", Some("/home/ada/orbit-2".into())));
    assert_eq!(told.record().unwrap().arr("runs")[0].str("what"), Some("cd /home/ada/orbit-2 && cargo test"));
    // One nobody knows has no name to say.
    let went = Turn::new().step("agent", "Mend it", "").step("run", "cargo test", r#""exit":0,"in":"s1""#).with(|turn| (turn.agent, turn.steps[0].here) = ("claude", Some("?s1".into())));
    assert_eq!(went.record().unwrap().arr("runs")[0].str("what"), Some("cargo test"));
}

#[test]
fn a_run_says_of_which_repository_it_was_where_the_project_has_several() {
    // As the disk names them: /home is a link on a Mac.
    let place = |id: &str, name: &str, folder: &str| Repository { id: id.into(), name: name.into(), folder: real(std::path::Path::new(folder)) };
    let three = [place("a1", "orbit", FOLDER), place("b2", "server", "/home/ada/server"), place("c3", "engine", "/home/ada/orbit/engine")];
    let own = || vec![("Test".to_owned(), "make test && npm test".to_owned(), Kind::Tests), ("All".to_owned(), "npm test; cd ../server; npm test".to_owned(), Kind::Tests), ("Both".to_owned(), "npm test && make -C ../server test".to_owned(), Kind::Tests)];
    let turn = |line: &str, of: &[Repository]| Turn::new().ran(line, 0, "").with(|turn| (turn.own, turn.repositories) = (own(), of.to_vec()));
    let runs = |turn: Turn| turn.record().unwrap().arr("runs").to_vec();
    let at = |run: &J| run.get("at").map(|at| format!("{} {}: {}", at.str("id").unwrap(), at.str("name").unwrap(), at.str("what").unwrap())).unwrap_or_default();
    let table = [
        // Where the chat is, and where a `cd` went: without that.
        ("cargo test", "a1 orbit: cargo test"),
        ("cd ../server && cargo test 2>&1 | tail -3", "b2 server: cargo test 2>&1 | tail -3"),
        ("cd /home/ada/server/api && npm test", "b2 server: npm test"),
        ("cd engine/src && cargo test", "c3 engine: cargo test"),
        ("bash -c 'cd ../server && cargo clippy'", "b2 server: cargo clippy"),
        ("env -C ../server npm test", "b2 server: env -C ../server npm test"),
        ("make test && npm test", "a1 orbit: make test && npm test"),
        // An option of its own sends it there.
        ("npm --prefix ../server test", "b2 server: npm --prefix ../server test"),
        ("cargo test --manifest-path=/home/ada/server/Cargo.toml", "b2 server: cargo test --manifest-path=/home/ada/server/Cargo.toml"),
        ("make -C engine test", "c3 engine: make -C engine test"),
        ("go test -C ../server ./...", "b2 server: go test -C ../server ./..."),
        // These name nothing of another: a pattern, a test, where it builds.
        ("npx prettier --check 'src/**/*.ts' web/*.css", "a1 orbit: npx prettier --check 'src/**/*.ts' web/*.css"),
        ("cargo test ui::list -- --exact", "a1 orbit: cargo test ui::list -- --exact"),
        ("cargo test --target-dir ../server/target", "a1 orbit: cargo test --target-dir ../server/target"),
        ("pytest -q /home/ada/orbit/tests --junitxml=/tmp/out.xml", "a1 orbit: pytest -q /home/ada/orbit/tests --junitxml=/tmp/out.xml"),
        // Of another as well, or nobody knows of what.
        ("pytest ../server/tests", ""),
        ("pytest tests engine/tests", ""),
        ("ruff check ..", ""),
        ("eslint --config=../server/eslint.config.js src", ""),
        ("make test DIR=../server", ""),
        ("pytest ~/server/tests", ""),
        ("pytest $REPO/tests", ""),
        ("cargo test --manifest-path $REPO/Cargo.toml", ""),
        ("npm test; cd ../server; npm test", ""),
        ("npm test && make -C ../server test", ""),
        ("cd $COPY && cargo test", ""),
        // In none of them: above, beside, and one whose name begins as theirs.
        ("cd .. && cargo test", ""),
        ("cd /home/ada/orbit-2 && cargo test", ""),
        ("cd ../server-old && npm test", ""),
    ];
    let wrong: Vec<String> = table
        .iter()
        .filter_map(|(line, says)| {
            let told = runs(turn(line, &three));
            let of: Vec<String> = told.iter().map(&at).collect();
            // All else is as it is with one repository.
            let mut without = told.clone();
            without.iter_mut().for_each(|run| drop(run.remove("at")));
            let one = [runs(turn(line, &[])), runs(turn(line, &three[..1]))];
            (of != [*says] || one.iter().any(|one| *one != without)).then(|| format!("{line}: {of:?}, not {says:?}; {:?}", one[0]))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Where its agent sent it, and where nobody knows that it went.
    let sent = |here: &'static str| runs(turn("cargo test", &three).with(|turn| (turn.agent, turn.steps[0].here) = ("codex", Some(here.into()))));
    assert_eq!(at(&sent("/home/ada/server")[0]), "b2 server: cargo test");
    assert_eq!(at(&sent("?s1")[0]), "");
    // One of the project's own that Moonship ran is one of the chat's.
    let action = Turn::new().step("tool", "moonship · moonship_action_run", r#""out":"{\"name\":\"Test\",\"exit\":0,\"output\":\"\"}""#).with(|turn| (turn.own, turn.repositories) = (own(), three.to_vec()));
    assert_eq!(at(&runs(action)[0]), "a1 orbit: make test && npm test");
    // Of each target of one line.
    let both: Vec<String> = runs(turn("make -C ../server lint test", &three)).iter().map(&at).collect();
    assert_eq!(both, ["b2 server: make test", "b2 server: make lint"]);
}

/// As the windows' and the phones' own tests read it.
#[test]
fn the_runs_of_several_repositories_are_told_as_the_examples_have_them() {
    let example = include_str!("../../../tests/chat/several.json").split_once("\n  \"ran\": ").unwrap().1.lines().next().unwrap().trim_end_matches(',');
    let place = |id: u8, name: &str, folder: &str| Repository { id: format!("{id:032}"), name: name.into(), folder: real(std::path::Path::new(folder)) };
    let turn = Turn::new().ran("cargo test", 0, &passes(42)).ran("cd '/home/dev/Acme Work/server' && cargo test", 0, &passes(17)).ran("cd /home/dev && npm run build", 0, "");
    let told = turn.with(|turn| turn.repositories = vec![place(1, "web", FOLDER), place(2, "server", "/home/dev/Acme Work/server")]).record().unwrap();
    assert_eq!(told.text(), example);
}

/// A chat above its repositories, whose names on the disk may be others than
/// the ones in a line.
#[test]
fn a_run_says_its_repository_by_whichever_name_its_folder_has() {
    let dir = std::env::temp_dir().join(format!("ms-whose-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("acme/web/src")).unwrap();
    std::fs::create_dir_all(dir.join("acme/web/vendor/lib/.git")).unwrap();
    std::fs::create_dir_all(dir.join("acme/server")).unwrap();
    std::os::unix::fs::symlink(dir.join("acme"), dir.join("short")).unwrap();
    let places = ["web", "server"].map(|name| Repository { id: String::new(), name: name.into(), folder: real(&dir.join("acme").join(name)) });
    let of = |here: &str, line: &str| {
        let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
        whose::repository(&places, dir.join(here).to_str().unwrap(), &words, super::ends::Tool::Pytest).map(|of| of.name.clone()).unwrap_or_default()
    };
    let told = [("acme/web", "pytest"), ("short/web/src", "pytest"), ("short/server/gone/since", "pytest"), ("short/web", "pytest ../server"), ("acme", "pytest web/tests"), ("acme", "pytest --prefix web"), ("acme/web/vendor/lib", "pytest")].map(|(here, line)| of(here, line));
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(told, ["web", "web", "server", "", "", "web", ""]);
}

#[test]
fn files_changed_after_a_run_are_known_by_the_last_look_and_by_what_was_edited() {
    let tests = || Turn::new().ran("cargo test", 0, &passes(42));
    // The look found nothing newer than the run, whatever ran after it.
    assert_eq!(tests().ran("cargo fmt", 0, "").looked(2, 900.0).line(), "passed tests 42");
    // It did not see every file.
    let part = |turn: Turn| turn.with(|turn| turn.look = turn.look.map(|look| Look { whole: false, ..look }));
    assert_eq!(part(tests().ran("cargo fmt", 0, "").looked(2, 900.0)).line(), "then tests cargo fmt");
    assert_eq!(part(tests().looked(2, 900.0)).line(), "passed tests 42");
    // Something changed after it, whoever did it.
    assert_eq!(tests().ran("git pull", 0, "").looked(2, 1500.0).line(), "stale tests passed");
    // Without a look the command that may have done so is named.
    assert_eq!(tests().ran("cargo fmt", 0, "").line(), "then tests cargo fmt");
    assert_eq!(tests().ran("sed -i s/a/b/ src/a.rs", 0, "").line(), "then tests sed -i");
    assert_eq!(tests().ran("git stash pop", 0, "").line(), "then tests git stash");
    assert_eq!(tests().ran("cargo fmt -- --check", 0, "").ran("git status", 0, "").line(), "passed tests 42");
    assert_eq!(Turn::new().ran("cargo test && cargo fmt", 0, "").line(), "then tests cargo fmt");
    assert_eq!(Turn::new().ran("cargo fmt && cargo test", 0, &passes(42)).line(), "passed tests 42");
    // What was taken away is not seen by the look.
    assert_eq!(tests().ran("rm src/old.rs", 0, "").looked(2, 900.0).line(), "then tests rm");
    assert_eq!(tests().ran("git checkout main", 0, "").looked(2, 900.0).line(), "then tests git checkout");
    // One that goes on may have written already; one that failed did not.
    assert_eq!(tests().step("edit", "src/b.rs", r#""state":"doing""#).line(), "stale tests passed");
    assert_eq!(tests().step("edit", "src/b.rs", r#""state":"failed""#).line(), "passed tests 42");
    assert_eq!(tests().ran("rm /tmp/old.log", 0, "").looked(2, 900.0).line(), "passed tests 42");
    // An edit outside the folder is none of the project's.
    assert_eq!(tests().step("edit", "~/notes.md", "").line(), "passed tests 42");
    // One of a sub-agent is.
    assert_eq!(tests().step("edit", "src/b.rs", r#""in":"s9""#).line(), "stale tests passed");
    // Begun while the tests ran, it counts as after them.
    let behind = |end: f64| Turn::new().step("run", "cargo test", r#""exit":0,"background":true,"began":1"#).edit().looked(1, 2000.0).with(|turn| turn.steps[0].ended = Some(end));
    assert_eq!(behind(9000.0).line(), "stale tests passed");
    // So does one of a later turn, where the run went on past this one.
    let past = |later: f64, end: f64| Turn::new().step("run", "cargo test", r#""exit":0,"background":true,"began":1"#).looked(0, 500.0).with(|turn| (turn.steps[0].ended, turn.later) = (Some(end), vec![edits(later, "src/a.rs")]));
    assert_eq!(past(7.0, 120_000.0).line(), "stale tests passed");
    assert_eq!(past(7.0, 1000.0).line(), "passed tests");
    // One of no known end is held to the edits alone.
    assert_eq!(tests().looked(1, 1500.0).with(|turn| turn.steps[0].ended = None).line(), "passed tests 42");
}

#[test]
fn tests_that_may_be_of_another_folder_are_held_to_what_changed_anywhere() {
    let there = "/home/ada/orbit-2";
    let edit = |turn: Turn| turn.step("edit", "/home/ada/orbit-2/src/a.rs", "");
    for what in ["cd /home/ada/orbit-2 && cargo test", "cargo test --manifest-path=/home/ada/orbit-2/Cargo.toml", "cd ../orbit-2 && cargo test", "cd .. && cargo test", "cd $COPY && cargo test", "cargo test --manifest-path \"$COPY/Cargo.toml\"", "make -C ../orbit-2 test"] {
        let tests = || Turn::new().ran(what, 0, "");
        assert_eq!(tests().line(), "passed tests", "{what}");
        assert_eq!(edit(tests()).line(), "stale tests passed", "{what}");
        assert_eq!(edit(Turn::new()).ran(what, 0, "").line(), "passed tests", "{what}");
        // The look after the turn saw the chat's folder alone.
        assert_eq!(tests().ran(&format!("cd {there} && cargo fmt"), 0, "").looked(0, 900.0).line(), "then tests cargo fmt", "{what}");
        assert_eq!(tests().ran(&format!("rm {there}/src/old.rs"), 0, "").looked(0, 900.0).line(), "then tests rm", "{what}");
        // One in the background is held to those of later turns, too.
        let past = tests().with(|turn| (turn.steps[0].ended, turn.later) = (Some(120_000.0), vec![edits(7.0, "/home/ada/orbit-2/src/a.rs")])).looked(0, 500.0);
        assert_eq!(past.with(|turn| turn.steps[0].item.set("background", true)).line(), "stale tests passed", "{what}");
    }
    // Those of the chat's folder are none the worse for it.
    for what in ["cargo test", "cd /home/ada/orbit/web && npm test", "go test -run '^TestRetry$' ./...", "CARGO_TARGET_DIR=/tmp/x cargo test"] {
        let tests = || Turn::new().ran(what, 0, "");
        assert_eq!(edit(tests()).ran(&format!("cd {there} && cargo fmt && rm {there}/a.rs"), 0, "").line(), "passed tests", "{what}");
        assert_eq!(tests().ran("cargo fmt", 0, "").looked(1, 900.0).line(), "passed tests", "{what}");
    }
    // What changed elsewhere alone asks for no tests of the project.
    assert_eq!(edit(Turn::new()).ran("ls", 0, "").line(), "commands 1");
}

#[test]
fn a_sub_agent_sent_elsewhere_proves_nothing_of_the_chats_folder() {
    let claude = |turn: Turn| turn.with(|turn| turn.agent = "claude");
    let turn = |to: Option<&str>| {
        let turn = Turn::new().ran("cargo test", 101, &fails(43, 1)).step("agent", "Mend it", "").step("run", "cargo test", r#""exit":0,"in":"s2""#);
        claude(turn).with(|turn| turn.steps[1].here = to.map(str::to_owned))
    };
    assert_eq!(turn(None).line(), "passed tests");
    assert_eq!(turn(Some(FOLDER)).line(), "passed tests");
    for to in ["?s2", "/home/ada/orbit-2", "web"] {
        assert_eq!(turn(Some(to)).line(), "failed tests 1/43", "{to}");
        // Nor does one that it sent itself.
        let deeper = turn(Some(to)).with(|turn| turn.steps[2].item.set("state", "refused")).step("agent", "Look", r#""in":"s2""#).step("run", "cargo test", r#""exit":0,"in":"s4""#);
        assert_eq!(deeper.line(), "failed tests 1/43", "{to}");
    }
    // Nor does Claude Code itself, once it went on in another copy.
    let went = claude(Turn::new().ran("cargo test", 101, &fails(43, 1)).step("tool", "EnterWorktree", "").ran("cargo test", 0, &passes(43)));
    assert_eq!((went.line(), went.ends_in().1), ("failed tests 1/43".into(), "?s2".into()));
    let stayed = claude(Turn::new().ran("cargo test", 101, &fails(43, 1)).step("tool", "EnterWorktree", r#""state":"refused""#).ran("cargo test", 0, &passes(43)));
    assert_eq!((stayed.line(), stayed.ends_in().1), ("passed tests 43".into(), FOLDER.into()));
}

#[test]
fn no_tests_ran_is_said_only_where_nothing_could_have_run_them_unseen() {
    let turn = || Turn::new().edit().ran("git status", 0, "").ran("cargo build", 0, "");
    assert_eq!(turn().line(), "untested");
    assert_eq!(turn().looked(3, 1.0).line(), "untested");
    // Nothing changed, or the project has no tests, or it did not end by
    // itself.
    assert_eq!(turn().looked(0, 1.0).line(), "passed build");
    assert_eq!(turn().with(|turn| turn.tests = false).line(), "passed build");
    for end in ["stopped", "failed", "unknown"] {
        assert_eq!(turn().with(|turn| turn.end = end).line(), "passed build", "{end}");
    }
    // Something ran that may have been anything.
    for what in ["./deploy.sh", "make", "npm run build", "cargo run -- test", "for x in 1 2; do cargo test; done", "docker compose run web", "./gradlew build", "moonship ask codex 'run the tests'"] {
        assert_ne!(turn().ran(what, 0, "").line(), "untested", "{what}");
    }
    // Nobody says what it was.
    assert_eq!(turn().ran("", 0, "").line(), "passed build");
    // What a hook of Git's ran says so itself.
    assert_eq!(turn().ran("git commit -qm Retry", 0, "").line(), "untested");
    for out in ["Tests:       96 passed, 96 total\nTest Suites: 5 passed, 5 total\n[main 1a2b3c4] Retry\n 1 file changed\n", "ok  \torbit/engine\t0.31s\n[main 1a2b3c4] Retry\n"] {
        assert_eq!(turn().ran("git commit -m Retry", 0, out).line(), "passed build", "{out}");
    }
    // So may a tool, but for one whose name says what it does.
    let table = [
        ("claude", "TodoWrite", "", true),
        ("claude", "TaskOutput", "", true),
        ("claude", "Monitor", "", false),
        ("claude", "SendMessage", "", false),
        ("claude", "One of next year", "", false),
        ("claude", "Skill", r#""out":"Launching skill: release""#, true),
        ("claude", "Skill", r#""out":"Skill \"release\" completed (forked execution).\n\nResult:\nAll tests pass.""#, false),
        ("claude", "moonship · moonship_browser_screenshot", "", true),
        ("claude", "linear · get_issue", "", true),
        ("claude", "xcode · test_sim", "", false),
        ("claude", "xcode · test_sim", r#""state":"refused""#, true),
        ("claude", "lab · get_and_run_tests", "", false),
        ("claude", "moonship · moonship_tasks_run", "", false),
        // Only Claude Code's own are called so.
        ("pi", "TodoWrite", "", false),
        ("pi", "subagent", "", false),
        ("codex", "A fox", r#""title":"Made a picture""#, true),
        ("codex", "", r#""title":"Waited for sub-agents""#, true),
        ("codex", "check_it", r#""title":"Called""#, false),
        ("opencode", "Look into the retry", r#""title":"Used""#, false),
        ("qwen", "Look into the retry", r#""title":"Thought""#, false),
    ];
    for (agent, what, more, quiet) in table {
        assert_eq!(turn().step("tool", what, more).with(|turn| turn.agent = agent).line() == "untested", quiet, "{agent}: {what} {more}");
    }
    // Or one of which its agent's driver knows it.
    assert_eq!(turn().step("tool", "3 todos", "").with(|turn| (turn.agent, turn.steps[3].tame) = ("opencode", true)).line(), "untested");
    // The person ran them, or may have.
    assert_ne!(turn().step("run", "cargo test", r#""by":"you""#).line(), "untested");
    // A sub-agent worked out of sight; one in sight ran none.
    let unseen = turn().step("agent", "Look into it", "");
    assert_ne!(unseen.line(), "untested");
    assert!(unseen.record().unwrap().flag("unseen"));
    let seen = turn().step("agent", "Look into it", "").step("run", "ls", r#""exit":0,"in":"s4""#);
    assert_eq!((seen.line(), seen.record().unwrap().flag("unseen")), ("untested".into(), false));
    // One still at work may run them yet.
    let busy = turn().step("agent", "Look into it", r#""state":"doing","background":true"#).step("run", "ls", r#""exit":0,"in":"s4""#);
    assert_ne!(busy.line(), "untested");
    // Antigravity tells of its sub-agents' pictures alone.
    assert!(seen.with(|turn| turn.agent = "antigravity").record().unwrap().flag("unseen"));
}

#[test]
fn what_ran_lists_the_last_run_of_each_and_why_an_end_is_not_known() {
    let turn = Turn::new()
        .step("run", "cargo test -p orbit retry", &format!(r#""exit":101,"state":"failed","ms":20000,"out":{}"#, J::from(fails(12, 1)).text()))
        .edit()
        .step("run", "cargo test -p orbit retry", &format!(r#""exit":0,"ms":20000,"out":{}"#, J::from(passes(12)).text()))
        .step("run", "cd /home/ada/orbit && cargo test --workspace", &format!(r#""exit":0,"ms":148000,"out":{}"#, J::from(passes(418)).text()))
        .ran("cargo clippy --all-targets", 0, "")
        .ran("make test | tail -3", 0, "")
        .ran("npm test; echo done", 0, "")
        .ran("ls", 0, "")
        .ran("grep x y", 1, "");
    let told = turn.record().unwrap();
    let runs = told.arr("runs");
    assert_eq!(told.str("line"), Some("unknown"));
    assert_eq!(runs.iter().map(|run| run.str("what").unwrap()).collect::<Vec<_>>(), ["make test | tail -3", "cargo test -p orbit retry", "cargo test --workspace", "cargo clippy --all-targets", "npm test"]);
    assert_eq!(runs[0].text(), r#"{"step":"s6","kind":"tests","what":"make test | tail -3","how":"unknown","why":"piped","hid":"tail"}"#);
    assert_eq!(runs[1].text(), r#"{"step":"s3","kind":"tests","what":"cargo test -p orbit retry","how":"passed","passed":12,"exit":0,"ms":20000,"times":2}"#);
    assert_eq!(runs[2].text(), r#"{"step":"s4","kind":"tests","what":"cargo test --workspace","how":"passed","passed":418,"exit":0,"ms":148000}"#);
    assert_eq!(runs[4].text(), r#"{"step":"s7","kind":"tests","what":"npm test","how":"unknown","why":"joined"}"#);
    assert_eq!((told.num("others"), told.num("othersFailed")), (Some(2.0), Some(1.0)));
    // A failed one that a wider made up for is told no more.
    assert_eq!(Turn::new().ran("cargo test retry", 101, &fails(3, 1)).edit().ran("cargo test", 0, &passes(43)).runs(), ["cargo test: passed"]);
    // In one line what `&&` holds to a failed one never ran.
    assert_eq!(Turn::new().ran("cargo test && npx vitest run", 101, &fails(3, 1)).runs(), ["cargo test: failed"]);
    // Whose words they are is not known where the other may run the same.
    assert_eq!(Turn::new().ran("cargo test && npm test", 101, &fails(3, 1)).runs(), ["cargo test: unknown", "npm test: unknown"]);
    assert_eq!(Turn::new().ran("cargo clippy && cargo test", 101, &fails(3, 1)).runs(), ["cargo test: failed", "cargo clippy: unknown"]);
    // One that was not allowed never ran.
    let refused = Turn::new().step("run", "cargo test", r#""state":"refused""#).ran("ls", 0, "");
    assert_eq!((refused.line(), refused.runs()), ("commands 1".into(), vec!["cargo test: refused".into()]));
    // No more than twelve.
    let many = (0..15).fold(Turn::new(), |turn, n| turn.ran(&format!("cargo test -p a{n}"), 0, ""));
    assert_eq!((many.record().unwrap().arr("runs").len(), many.record().unwrap().num("more")), (12, Some(3.0)));
}

#[test]
fn how_long_a_run_took_is_told_only_where_nothing_else_took_any_of_it() {
    for (line, told) in [
        ("cargo test", true),
        ("cd web && CI=1 cargo test 2>&1 | tail -4", true),
        ("echo go; cargo test", true),
        ("cargo test && cargo clippy", false),
        ("git status; cargo test", false),
        ("sleep 30; cargo test", false),
        ("moonship browser wait 4 load && cargo test", false),
    ] {
        let turn = Turn::new().step("run", line, &format!(r#""exit":0,"ms":9000,"out":{}"#, J::from(passes(42)).text()));
        assert_eq!(turn.record().unwrap().arr("runs")[0].num("ms"), told.then_some(9000.0), "{line}");
    }
}

#[test]
fn the_same_words_in_another_folder_are_another_command() {
    // Claude Code's shell stays in the folder a command went to.
    let turn = |agent: &'static str, between: &str, exit: i64, out: &str| Turn::new().ran("npm test", 1, "").ran(between, exit, out).ran("npm test", 0, "").with(|turn| turn.agent = agent);
    assert_eq!(turn("claude", "cd web && ls", 0, "").line(), "failed tests");
    assert_eq!(turn("claude", "ls web", 0, "").line(), "passed tests");
    assert_eq!(turn("pi", "cd web && ls", 0, "").line(), "passed tests");
    // Not where that did not end well, nor where it was taken back.
    assert_eq!(turn("claude", "cd web && false", 1, "").line(), "passed tests");
    assert_eq!(turn("claude", "cd /tmp && ls", 0, "a\nShell cwd was reset to /home/ada/orbit").line(), "passed tests");
    // What cannot be taken apart may have gone anywhere.
    assert_eq!(turn("claude", "for d in a b; do cd $d; done", 0, "").line(), "failed tests");
    assert_eq!(turn("claude", "for d in a b; do ls $d; done", 0, "").line(), "passed tests");
    // It stands there in the next turn, too.
    assert_eq!(turn("claude", "cd web && ls", 0, "").ends_in().1, "/home/ada/orbit/web");
    let next = Turn::new().ran("npm test", 1, "").ran("cd /home/ada/orbit/web && npm test", 0, "").with(|turn| (turn.agent, turn.stands) = ("claude", "/home/ada/orbit/web"));
    assert_eq!(next.line(), "passed tests");
    // A sub-agent's begin in the chat's folder.
    let inside = Turn::new().ran("cd web && ls", 0, "").step("agent", "Look", "").step("run", "npm test", r#""exit":1,"in":"s2""#).step("run", "cd /home/ada/orbit && npm test", r#""exit":0,"in":"s2""#).with(|turn| turn.agent = "claude");
    assert_eq!(inside.line(), "passed tests");
    // Others say with each command where it ran; one that does not is the
    // same as no other.
    let told = |first: Option<&str>, second: Option<&str>| {
        let here = [first.map(str::to_owned), second.map(str::to_owned)];
        Turn::new().ran("npm test", 1, "").ran("npm test", 0, "").with(|turn| {
            turn.agent = "codex";
            turn.steps.iter_mut().zip(here).for_each(|(step, here)| step.here = here);
        })
    };
    assert_eq!(told(Some("/home/ada/orbit"), Some("")).line(), "passed tests");
    assert_eq!(told(Some("web"), Some("/home/ada/orbit/web/")).line(), "passed tests");
    assert_eq!(told(Some("web"), Some("")).line(), "failed tests");
    assert_eq!(told(None, None).line(), "failed tests");
    // Whether Droid's shell stays where a command went is not known: then
    // one that says nothing of its folder is the same as no other.
    let droid = |between: &str| turn("droid", between, 0, "").with(|turn| turn.steps.iter_mut().for_each(|step| step.here = Some(String::new())));
    assert_eq!(droid("ls web").line(), "passed tests");
    assert_eq!(droid("cd web && ls").line(), "failed tests");
    assert_eq!(droid("for d in a b; do cd $d; done").line(), "failed tests");
}

#[test]
fn what_a_person_did_not_allow_never_ran_whatever_its_agent_calls_it() {
    let turn = |choice: &str, state: &str| {
        let card = format!(r#"{{"id":"a1","kind":"ask","of":"allow","state":"answered","step":"s1","code":"cargo test","choices":[{{"id":"y","name":"Allow"}},{{"id":"n","name":"Reject","no":true}}],"answer":{{"by":"x","choice":"{choice}"}}}}"#);
        Turn::new().step("run", "cargo test", &format!(r#""state":"{state}""#)).with(|turn| turn.asks = vec![J::parse(&card).unwrap()])
    };
    assert_eq!((turn("n", "failed").line(), turn("n", "failed").runs()), ("answers".into(), vec!["cargo test: refused".into()]));
    assert_eq!(turn("y", "failed").line(), "unknown tests");
    // It ran all the same.
    assert_eq!(turn("n", "done").line(), "unknown tests");
}

#[test]
fn several_commands_that_share_one_exit_status_are_not_told_apart_by_it() {
    let turn = |exit: i64| Turn::new().ran("cargo test\nnpx eslint .", exit, "").with(|turn| turn.agent = "cline");
    assert_eq!(turn(1).runs(), ["cargo test: unknown", "npx eslint .: unknown"]);
    assert_eq!(turn(0).runs(), ["cargo test: passed", "npx eslint .: passed"]);
    // In a shell of one it is the last one's.
    assert_eq!(turn(1).with(|turn| turn.agent = "pi").runs(), ["npx eslint .: failed", "cargo test: unknown"]);
}

#[test]
fn a_picture_or_recording_saved_of_a_page_is_found_by_its_command() {
    let left = |line: &str| line::left(line, "/home/ada/orbit/web", FOLDER, Some("/home/ada")).into_iter().map(|left| (left.path.display().to_string(), left.clip)).collect::<Vec<_>>();
    let one = |path: &str, clip: bool| vec![(path.to_owned(), clip)];
    assert_eq!(left("moonship browser screenshot 4 /tmp/a.png"), one("/tmp/a.png", false));
    assert_eq!(left("/usr/local/bin/moonship browser fullpage 4 '~/a b.png' && echo done"), one("/home/ada/a b.png", false));
    assert_eq!(left("cd .. && moonship browser screenshot 4 ./out/a.png"), one("/home/ada/orbit/out/a.png", false));
    assert_eq!(left("moonship browser attachment 4 x1 a.png; moonship browser attachment 4 x2 b.MP4"), [("/home/ada/orbit/web/a.png".into(), false), ("/home/ada/orbit/web/b.MP4".into(), true)]);
    assert_eq!(left("moonship browser record 4 start && sleep 5 && moonship browser record 4 stop /tmp/clip.mp4"), one("/tmp/clip.mp4", true));
    for line in ["moonship browser screenshot 4 -", "moonship browser screenshot 4 \"$OUT\"", "moonship browser record 4 start", "echo moonship browser screenshot 4 /tmp/a.png", "cd $X && moonship browser screenshot 4 a.png", "moonship browser list"] {
        assert_eq!(left(line), [], "{line}");
    }
}

#[test]
fn an_action_of_the_project_run_by_moonship_counts_as_what_it_runs() {
    let turn = |out: &str| Turn::new().step("tool", "moonship · moonship_action_run", &format!(r#""out":{}"#, J::from(out).text())).with(|turn| turn.own = vec![("Test".into(), "cargo test".into(), Kind::Tests)]);
    let passed = turn(&J::obj().with("version", 1.0).with("terminal", 5.0).with("name", "Test").with("exit", 0.0).with("output", passes(42)).text());
    assert_eq!((passed.line(), passed.runs()), ("passed tests".into(), vec!["cargo test: passed".into()]));
    assert_eq!(turn(r#"{"version":1,"terminal":5,"name":"Test","exit":101,"output":""}"#).line(), "failed tests");
    assert_eq!(turn(r#"{"version":1,"terminal":5,"name":"Test","stopped":true,"output":""}"#).line(), "unfinished tests");
    // One that was only begun.
    assert_eq!(turn(r#"{"version":1,"terminal":5,"name":"Test"}"#).edit().line(), "");
}

#[test]
fn what_was_allowed_is_told_with_who_and_a_standing_yes_in_its_own_words() {
    let card = |id: &str, choice: &str, by: &str| J::parse(&format!(r#"{{"id":"{id}","kind":"ask","of":"allow","state":"answered","title":"Run this command?","code":"npm test\n","choices":[{{"id":"y","name":"Allow"}},{{"id":"a","name":"Always allow npm test in this chat","standing":true}},{{"id":"n","name":"Don’t Allow","no":true}}],"answer":{{"by":"{by}","choice":"{choice}"}}}}"#)).unwrap();
    let turn = Turn::new().with(|turn| turn.asks = vec![card("a1", "y", "Ada's iPhone"), card("a2", "a", "Ada's iPhone"), card("a3", "n", "Lab"), J::parse(r#"{"id":"a4","kind":"ask","of":"allow","state":"answered","answer":{"by":"Terminal"}}"#).unwrap()]);
    let told = turn.record().unwrap();
    assert_eq!((told.str("line"), told.num("allowed"), told.num("refused")), (Some("answers"), Some(2.0), Some(1.0)));
    assert_eq!(told.arr("answers").iter().map(J::text).collect::<Vec<_>>(), [
        r#"{"ask":"a1","said":"yes","what":"npm test","by":"Ada's iPhone"}"#,
        r#"{"ask":"a2","said":"always","what":"Always allow npm test in this chat","by":"Ada's iPhone"}"#,
        r#"{"ask":"a3","said":"no","what":"npm test","by":"Lab"}"#,
    ]);
    // The last five; all of them are counted.
    let many = Turn::new().with(|turn| turn.asks = (0..7).map(|n| card(&format!("a{n}"), "y", "Lab")).collect()).record().unwrap();
    assert_eq!((many.arr("answers").len(), many.arr("answers")[0].str("ask"), many.num("allowed")), (5, Some("a2"), Some(7.0)));
    // Beside commands they are told, but not at rest.
    assert_eq!(Turn::new().ran("npm test", 0, "").with(|turn| turn.asks = vec![card("a1", "y", "Lab")]).line(), "passed tests");
}

#[test]
fn an_answer_names_the_file_the_command_or_the_tool_and_a_plan_started_on_is_none() {
    let allowed = |more: &str| {
        let card = J::parse(&format!(r#"{{"id":"a1","kind":"ask","of":"allow","state":"answered","choices":[{{"id":"y","name":"Allow"}}],"answer":{{"by":"Lab","choice":"y"}},{more}}}"#)).unwrap();
        let told = Turn::new().step("run", "git push", r#""exit":0"#).with(|turn| turn.asks = vec![card]).record().unwrap();
        (told.num("allowed"), told.arr("answers").first().and_then(|answer| answer.str("what")).map(str::to_owned))
    };
    let one = |what: &str| (Some(1.0), Some(what.to_owned()));
    assert_eq!(allowed(r#""title":"Run this command?","code":"cd /w && git push","short":"git push""#), one("git push"));
    let diff = J::from("--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1 +1 @@\n-a\n+b\n").text();
    assert_eq!(allowed(&format!(r#""title":"Make this edit?","what":"src/lib.rs","code":{diff},"diff":{diff}"#)), one("src/lib.rs"));
    assert_eq!(allowed(r#""title":"Allow linear · create_issue?","code":"{\n  \"title\": \"x\"\n}""#), one("linear · create_issue"));
    // Where the card could not say the command, its step does.
    assert_eq!(allowed(r#""title":"Run this command?","partial":"Not all of it.","step":"s1""#), one("git push"));
    // None of these allowed anything the agent did.
    for other in [r#""title":"Start on this plan?","step":"toolu_1""#, r#""title":"Send these answers?","why":"Which? The first""#, r#""title":"Do you trust this folder?","trust":true,"what":"/home/ada/orbit""#] {
        assert_eq!(allowed(other), (None, None), "{other}");
    }
}

#[test]
fn a_run_of_a_sub_agent_says_whose_it_is() {
    let turn = Turn::new().step("agent", "Look into it", "").step("run", "cargo test", r#""exit":0,"in":"s1""#);
    assert_eq!(turn.record().unwrap().arr("runs")[0].str("in"), Some("s1"));
}
