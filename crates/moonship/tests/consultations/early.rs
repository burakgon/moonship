//! A Helper on a computer so busy that the Keeper gets its next turn long
//! after what it began has had its own.
use super::*;

/// Has the program whose number stands in the file LATE sleep for a second
/// once it has begun another, and takes that file away.
const SLEEPS: &str = r#"#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
pid_t fork(void) {
    pid_t (*real)(void) = dlsym(RTLD_NEXT, "fork");
    pid_t begun = real();
    const char *at = begun > 0 ? getenv("LATE") : NULL;
    FILE *file = at ? fopen(at, "r") : NULL;
    int late = 0;
    if (file && fscanf(file, "%d", &late) != 1) late = 0;
    if (file) fclose(file);
    if (late == getpid() && !unlink(at)) sleep(1);
    return begun;
}
"#;

/// It asks what it is to do as soon as it runs. The Core knew it by the
/// number that the Keeper tells only then, and refused it for good.
#[test]
fn a_helper_that_asks_before_the_keeper_has_told_of_it_gets_its_question() {
    let ms = Moonship::with_agents();
    std::fs::write(ms.dir.join("bin/codex"), "#!/bin/sh\ncat > /dev/null\necho 'Use a single transaction.'\n").unwrap();
    crate::versions::stand_ins::ready_to_run(&ms.dir.join("bin/codex"));
    let late = ms.dir.join("late");
    std::fs::write(late.with_extension("c"), SLEEPS).unwrap();
    let made = Command::new("cc").args(["-shared", "-fPIC", "-o"]).arg(late.with_extension("so")).arg(late.with_extension("c")).arg("-ldl").output().unwrap();
    assert!(made.status.success(), "{made:?}");
    let opened = ms.command(&["open", "--", "cat"]).env("LD_PRELOAD", late.with_extension("so")).env("LATE", &late).output().unwrap();
    assert!(opened.status.success(), "{opened:?}");
    let parent = String::from_utf8(opened.stdout).unwrap().trim().to_owned();
    // The Keeper began the Core: its parent stands after the name and the state.
    let core = std::fs::read_to_string(format!("/proc/{}/stat", ms.core_pid().trim())).unwrap();
    std::fs::write(&late, core.rsplit(") ").next().unwrap().split(' ').nth(1).unwrap()).unwrap();
    assert_eq!(ms.ok(&["ask", "--parent", &parent, "codex", "How are both written?"]), "Use a single transaction.\n");
    assert!(!late.exists(), "the Keeper was not late");
}
