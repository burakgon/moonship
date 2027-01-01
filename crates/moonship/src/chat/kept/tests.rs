use super::*;
use crate::chat::checkpoint::Sums;

const HERE: &str = "/work/orbit";

/// A tree, by a letter.
fn tree(letter: char) -> String {
    letter.to_string().repeat(40)
}

/// A stretch from second `from` to second `to`, its files kept as tree `a`
/// before and `b` after it.
fn stretch(from: f64, to: f64, a: char, b: char) -> Stretch {
    Stretch { terminal: 3, folder: HERE.into(), from: from * 1000.0, to: Some(to * 1000.0), before: Some(tree(a)), head: Some(tree('f')), after: Some(tree(b)), then: Some(tree('f')), last: to * 1000.0, counts: Some((2, 5, 1).into()), ..Stretch::default() }
}

/// Turns by their beginning and end in seconds.
fn told(turns: &[(f64, f64)]) -> Told {
    let turns = turns.iter().enumerate().map(|(n, (began, ended))| Turn { id: format!("t-{n}"), began: began * 1000.0, ended: Some(ended * 1000.0), ran: false }).collect();
    Told { turns, ..Told::default() }
}

fn read(agent: &str, session: &str) -> Record {
    super::read(agent, session).unwrap()
}

/// The one repository there is, the folder a conversation is in.
fn alone(folder: &str) -> Vec<Part> {
    vec![Part { place: None, folder: folder.to_owned() }]
}

fn of(stretches: &[Stretch]) -> Record {
    let (others, stretches) = stretches.iter().cloned().partition(|stretch| stretch.other);
    Record { stretches, others, ..Record::default() }
}

fn files_of(told: &Told, stretches: &[Stretch], folder: &str) -> Vec<Option<Files>> {
    super::files_of(told, &of(stretches), &alone(folder))
}

fn works(told: &Told, stretches: &[Stretch], folder: &str, first: usize) -> Result<Vec<Work>, String> {
    super::works(told, &of(stretches), &alone(folder)[0], first)
}

/// What each turn is told: its `before` or, with a `!`, why it has none, its
/// `base` and `after` by their letters, and how many files it changed.
fn said(told: &Told, stretches: &[Stretch]) -> Vec<String> {
    let letter = |checkpoint: &J, key: &str| checkpoint.str(key).map_or("-", |tree| &tree[..1]).to_owned();
    let files = files_of(told, stretches, HERE);
    let line = |files: &Option<Files>| {
        let Some(Files { checkpoint, counts, .. }) = files else { return "nothing".to_owned() };
        let before = checkpoint.str("why").map_or_else(|| letter(checkpoint, "before"), |why| format!("!{why}"));
        format!("{before} {} {} {}", letter(checkpoint, "base"), letter(checkpoint, "after"), counts.as_ref().map_or(0, |counts| counts.files))
    };
    files.iter().map(line).collect()
}

#[test]
fn each_turn_is_told_the_files_of_the_stretch_it_ran_in() {
    // What the Terminal says comes a little before or after what the agent's
    // record does; the third turn is the one that runs.
    let mut told = told(&[(10.0, 20.0), (21.0, 21.2), (30.0, 40.0)]);
    told.turns[2].ended = None;
    let mut running = stretch(30.1, 0.0, 'c', 'c');
    running = Stretch { to: None, after: None, then: None, counts: None, ..running };
    let kept = [stretch(9.9, 20.3, 'a', 'b'), stretch(21.05, 21.4, 'b', 'c'), running];
    assert_eq!(said(&told, &kept), ["a - b 2", "b - c 2", "c - - 0"]);
    // Nothing is known of what ran before anything was kept, nor of a turn
    // nobody saw at work.
    assert_eq!(said(&told, &kept[1..]), ["nothing", "b - c 2", "c - - 0"]);
    assert_eq!(said(&told, &[]), ["nothing"; 3]);
    // A slash command, over at once: seen at work only after its record says
    // it was over.
    assert_eq!(said(&self::told(&[(10.0, 20.0), (22.0, 22.0)]), &[stretch(10.0, 20.1, 'a', 'b'), stretch(22.4, 23.0, 'b', 'c')]), ["a - b 2", "b - c 2"]);
}

/// Pi says that it works as it takes a message, and has the turn in its record
/// only once the files are kept: the time between is accounted for.
#[test]
fn a_turn_whose_message_was_held_first_has_its_files() {
    let kept = [stretch(10.0, 20.1, 'a', 'b')];
    let told = told(&[(14.6, 20.0)]);
    assert_eq!(said(&told, &kept), [format!("!{NO_END} a b 2")]);
    assert_eq!(said(&Told { held: 4_500.0, ..told }, &kept), ["a - b 2"]);
}

/// Where a conversation goes back and stays the one it is, what the turns that
/// went had changed is kept still: one that begins right after has none of it.
#[test]
fn a_turn_that_just_began_has_nothing_of_one_that_was_taken_back() {
    let mut told = told(&[(10.0, 20.0), (22.0, 0.0)]);
    told.turns[1].ended = None;
    let running = Stretch { to: None, after: None, then: None, counts: None, ..stretch(22.1, 0.0, 'b', 'b') };
    let kept = [stretch(10.0, 20.1, 'a', 'b'), stretch(20.5, 21.0, 'b', 'c'), running];
    assert_eq!(said(&told, &kept[..2]), ["a - b 2", "nothing"]);
    assert_eq!(said(&told, &kept), ["a - b 2", "b - - 0"]);
}

/// A record that tells times by the second may have a turn begin before its
/// stretch did, or after it ended. What a later turn changed is never told
/// of an earlier one.
#[test]
fn a_turn_has_no_stretch_that_ran_after_the_one_of_a_later_turn() {
    let two = told(&[(10.0, 10.0), (11.0, 11.0)]);
    let kept = [stretch(10.98, 11.1, 'a', 'b'), stretch(11.6, 11.7, 'b', 'c')];
    assert_eq!(said(&two, &kept), ["nothing", "a - b 2"]);
    // In their order both have theirs.
    assert_eq!(said(&two, &[stretch(10.3, 10.6, 'a', 'b'), stretch(11.2, 11.7, 'b', 'c')]), ["a - b 2", "b - c 2"]);
}

#[test]
fn turns_that_ran_as_one_and_a_turn_that_rested_have_what_is_known_of_their_ends() {
    // The second began as the first ended, with a message that waited.
    let two = told(&[(10.0, 20.0), (20.1, 30.0)]);
    assert_eq!(said(&two, &[stretch(10.0, 30.1, 'a', 'b')]), ["a - - 0", "!its files were not yet kept when it began. - b 0"]);
    // What the look after it found of when its files changed is of the last
    // of the two alone, and of none whose files after it were not kept.
    let look = Some(Look { latest: 29_000.0, whole: true });
    let looks = |stretch: Stretch| files_of(&two, &[stretch], HERE).into_iter().map(|files| files.and_then(|files| files.look)).collect::<Vec<_>>();
    let both = Stretch { look, ..stretch(10.0, 30.1, 'a', 'b') };
    assert_eq!(looks(both.clone()), [None, look]);
    assert_eq!(looks(Stretch { after: None, ..both }), [None, None]);
    // Work that paused in the middle of a turn.
    let one = told(&[(10.0, 30.0)]);
    assert_eq!(said(&one, &[stretch(10.0, 15.0, 'a', 'b'), stretch(20.0, 30.2, 'c', 'd')]), ["a - d 0"]);
}

#[test]
fn a_turn_seen_at_work_late_has_a_before_only_where_nothing_changed_since_it_began() {
    let one = told(&[(10.0, 60.0)]);
    let mut late = stretch(25.0, 60.1, 'a', 'b');
    late.still = 9_000.0;
    assert_eq!(said(&one, std::slice::from_ref(&late)), ["a - b 2"]);
    late.still = 24_000.0;
    assert_eq!(said(&one, &[late]), ["!its files were not kept when it began, and some had changed since they last were. a b 2"]);
}

#[test]
fn a_turn_whose_changes_may_be_somebody_elses_says_whose_and_shows_them_all_the_same() {
    let one = told(&[(10.0, 20.0)]);
    let kept = stretch(10.0, 20.1, 'a', 'b');
    let shared = Stretch { shared: true, ..kept.clone() };
    assert_eq!(said(&one, &[shared]), ["!another agent worked in this folder at the same time. a b 2"]);
    // A command of the person's, between its turns or in one.
    assert_eq!(said(&Told { ran: vec![15_000.0], ..one.clone() }, std::slice::from_ref(&kept)), ["!you ran a command while it worked. a b 2"]);
    assert_eq!(said(&Told { ran: vec![9_000.0, 21_000.0], ..one.clone() }, std::slice::from_ref(&kept)), ["a - b 2"]);
    let mut ran = one.clone();
    ran.turns[0].ran = true;
    assert_eq!(said(&ran, std::slice::from_ref(&kept)), ["!you ran a command while it worked. a b 2"]);
    // Its end was not seen, and files changed since.
    let unseen = Stretch { to: Some(90_000.0), last: 80_000.0, ..kept.clone() };
    assert_eq!(said(&one, std::slice::from_ref(&unseen)), ["!its files were not kept when it ended. a b 2"]);
    assert_eq!(said(&one, &[Stretch { last: 20_500.0, ..unseen.clone() }]), ["a - b 2"]);
    let two = told(&[(10.0, 20.0), (80.0, 90.0)]);
    assert_eq!(said(&two, &[unseen]), ["!its files were not kept when it ended. a - 0", "!its files were not yet kept when it began. - b 0"]);
    // In a folder that is not the conversation's, none of it can be shown.
    let elsewhere = Stretch { folder: "/work/other".into(), ..kept };
    assert_eq!(said(&one, &[elsewhere]), ["!it worked in another folder. - - 0"]);
    // Why none were kept, as it was told then.
    let none = Stretch { before: None, why: Some("the disk is full.".into()), ..stretch(10.0, 20.0, 'a', 'b') };
    assert_eq!(said(&one, &[none]), ["!the disk is full. - b 2"]);
}

const THERE: &str = "/work/server";

/// A project of two repositories, as a conversation in the first has them.
fn two() -> Vec<Part> {
    let part = |id: &str, name: &str, folder: &str| Part { place: Some(several::tests::place(id, name, Path::new(folder))), folder: folder.to_owned() };
    vec![part("a1", "orbit", HERE), part("b2", "server", THERE)]
}

/// The same work in the second, its files kept as tree `a` before and `b`
/// after it.
fn beside(of: &Stretch, a: char, b: char) -> Stretch {
    Stretch { folder: THERE.into(), before: Some(tree(a)), after: Some(tree(b)), counts: Some((1, 48, 8).into()), other: true, ..of.clone() }
}

/// The second joined the project after the first turn, and another agent
/// worked there in the third.
#[test]
fn a_turn_is_told_what_it_changed_in_every_repository_the_project_had() {
    let all = told(&[(10.0, 20.0), (30.0, 40.0), (50.0, 60.0)]);
    let look = |latest: f64| Some(Look { latest, whole: true });
    let own = [stretch(10.0, 20.0, 'a', 'b'), Stretch { look: look(39_000.0), ..stretch(30.0, 40.0, 'b', 'c') }, Stretch { look: look(59_000.0), ..stretch(50.0, 60.0, 'c', 'd') }];
    let others = [beside(&own[1], '1', '2'), Stretch { shared: true, look: None, ..beside(&own[2], '2', '3') }];
    let kept = of(&[&own[..], &others[..]].concat());
    let files: Vec<Files> = super::files_of(&all, &kept, &two()).into_iter().map(Option::unwrap).collect();
    // As in a project with one repository.
    assert_eq!(files[0], files_of(&all, &own, HERE)[0].clone().unwrap());
    let trees = |a, b| format!(r#""before":"{}","head":"{f}","after":"{}","then":"{f}""#, tree(a), tree(b), f = tree('f'));
    let server = r#""id":"b2","name":"server","folder":"/work/server""#;
    assert_eq!(files[1].checkpoint.text(), format!(r#"{{"id":"a1","name":"orbit","folder":"/work/orbit",{},"others":[{{{server},{},"files":1,"add":48,"del":8}}]}}"#, trees('b', 'c'), trees('1', '2')));
    // The counts of the turn itself are the first's, as ever.
    assert_eq!((files[1].counts.sums(), files[1].look), (Some((2, 5, 1)), look(39_000.0)));
    let third = files[2].checkpoint.arr("others")[0].clone();
    assert_eq!((third.str("why"), third.str("before"), third.str("base"), third.num("files")), (Some("another agent worked in it at the same time."), None, Some(tree('2').as_str()), Some(1.0)));
    assert_eq!((files[2].checkpoint.str("why"), files[2].look), (None, Some(Look { latest: 59_000.0, whole: false })), "nobody looked at the second then");
    // Told of a project that has it no more, or of another first one.
    assert_eq!(super::files_of(&all, &kept, &two()[..1])[1].as_ref().unwrap().checkpoint, files_of(&all, &own, HERE)[1].as_ref().unwrap().checkpoint);
    let turned: Vec<Part> = two().into_iter().rev().collect();
    let first = super::files_of(&all, &kept, &turned)[1].clone().unwrap();
    assert_eq!((first.checkpoint.str("name"), first.counts.sums(), first.checkpoint.arr("others")[0].num("files")), (Some("server"), Some((1, 48, 8)), Some(2.0)));
}

/// What a turn that rested in its middle changed is counted in each.
#[test]
fn a_turn_that_rested_is_counted_in_every_repository() {
    let one = told(&[(10.0, 30.0)]);
    let own = [stretch(10.0, 15.0, 'a', 'b'), stretch(20.0, 30.2, 'c', 'd')];
    let kept = of(&[&own[..], &[beside(&own[0], '1', '2'), beside(&own[1], '3', '4')]].concat());
    let mut files = super::files_of(&one, &kept, &two()).pop().unwrap().unwrap();
    let all = std::mem::take(&mut files.all);
    assert_eq!(all.iter().map(|(n, all)| (*n, all.folder.as_str(), &all.before[..1], &all.after[..1])).collect::<Vec<_>>(), [(0, HERE, "a", "d"), (1, THERE, "1", "4")]);
    files.counted(0, &all[0].1, &tree('a'), (3, 9, 0).into());
    files.counted(1, &all[1].1, &tree('9'), (2, 7, 1).into());
    let server = &files.checkpoint.arr("others")[0];
    assert_eq!((files.counts.sums(), files.checkpoint.get("base"), server.str("base"), server.num("add")), (Some((3, 9, 0)), None, Some(tree('9').as_str()), Some(7.0)));
}

#[test]
fn what_goes_back_in_another_repository_begins_where_it_joined_the_project() {
    let all = told(&[(10.0, 20.0), (30.0, 40.0), (50.0, 60.0)]);
    let own = [stretch(10.0, 20.0, 'a', 'b'), stretch(30.0, 40.0, 'b', 'c'), stretch(50.0, 60.0, 'c', 'd')];
    let kept = of(&[&own[..], &[beside(&own[1], '1', '2'), beside(&own[2], '2', '3')]].concat());
    let trees = |part: &Part| super::works(&all, &kept, part, 0).unwrap().iter().map(|work| [&work.before, &work.after].map(|tree| tree.as_ref().map_or("-", |tree| &tree[..1]).to_owned()).concat()).collect::<Vec<_>>();
    let [orbit, server] = <[Part; 2]>::try_from(two()).unwrap();
    assert_eq!((trees(&orbit), trees(&server)), (vec!["ab".to_owned(), "bc".into(), "cd".into()], vec!["12".to_owned(), "23".into()]));
    // Why it cannot, for whoever says of which that is.
    let shared = of(&[&own[..], &[Stretch { shared: true, ..beside(&own[1], '1', '2') }]].concat());
    assert_eq!(super::works(&all, &shared, &server, 0).unwrap_err(), "another agent worked in this folder at the same time.");
}

/// Nothing goes back, and no record of what ran is made, before the files of
/// the last turn are kept in each.
#[test]
fn the_last_turn_is_whole_once_it_is_kept_in_every_repository() {
    let began = now_ms() - 5_000.0;
    let own = Stretch { from: began, to: Some(began + 4_000.0), ..stretch(0.0, 0.0, 'a', 'b') };
    let told = Told { turns: vec![Turn { id: "t-1".into(), began, ended: own.to, ran: false }], ..Told::default() };
    let of = |others: &[Stretch]| Record { stretches: vec![own.clone()], others: others.to_vec(), ..Record::default() };
    let server = beside(&own, '1', '2');
    let known = |record: &Record, parts: &[Part]| (whole(&told, record, parts), late(&told, record, parts));
    let waits = (false, Some("t-1".to_owned()));
    // Its end is on its way there, or nobody looked at it yet at all.
    assert_eq!(known(&of(&[Stretch { to: None, ..server.clone() }]), &two()), waits);
    assert_eq!(known(&of(&[]), &two()), waits);
    assert_eq!(known(&of(&[server]), &two()), (true, None));
    assert_eq!(known(&of(&[]), &alone(HERE)), (true, None));
    // One that is not there a while later was not when the turn ran.
    let earlier = |at: f64| at - LATE;
    let own = Stretch { from: earlier(began), to: own.to.map(earlier), ..own };
    let told = Told { turns: vec![Turn { began: earlier(began), ended: own.to, ..told.turns[0].clone() }], ..Told::default() };
    assert!(whole(&told, &Record { stretches: vec![own], ..Record::default() }, &two()));
}

/// The conversation's own folder comes first, and of the others all that is
/// theirs; by the names the disk has.
#[test]
fn the_folders_that_are_kept_are_those_of_the_projects_repositories() {
    use crate::chat::checkpoint::tests::Lab;
    let (web, server) = (Lab::new("kept-parts-web"), Lab::new("kept-parts-server"));
    let named = |folder: &Path| real(folder).unwrap();
    let folders = |folder: &Path| parts(folder.to_str().unwrap()).into_iter().map(|part| (part.place.map(|place| place.name), part.folder)).collect::<Vec<_>>();
    let sub = web.dir.join("src");
    assert_eq!(folders(&sub), [(None, named(&sub))]);
    several::tests::tell(&[several::tests::place("a1", "web", Path::new(&named(&web.dir))), several::tests::place("b2", "server", Path::new(&named(&server.dir)))]);
    let (web_is, server_is) = (Some("web".to_owned()), Some("server".to_owned()));
    assert_eq!(folders(&sub), [(web_is.clone(), named(&sub)), (server_is.clone(), named(&server.dir))]);
    assert_eq!(folders(&server.dir), [(server_is.clone(), named(&server.dir)), (web_is.clone(), named(&web.dir))]);
    // By another name than the disk has for it.
    let link = web.dir.with_extension("link");
    std::os::unix::fs::symlink(&web.dir, &link).unwrap();
    assert_eq!(folders(&link)[0], (web_is.clone(), named(&web.dir)));
    std::fs::remove_file(&link).unwrap();
    // Above them all.
    assert_eq!(folders(web.dir.parent().unwrap()), [(web_is, named(&web.dir)), (server_is, named(&server.dir))]);
}

#[test]
fn what_goes_back_is_every_stretch_of_the_turns_that_go_in_their_order() {
    let all = told(&[(10.0, 20.0), (30.0, 40.0), (50.0, 60.0), (70.0, 80.0)]);
    let mut kept = vec![stretch(10.0, 20.0, 'a', 'b'), stretch(30.0, 40.0, 'b', 'c'), stretch(45.0, 47.0, 'c', 'd'), stretch(70.0, 80.0, 'd', 'e')];
    kept[1].unsure = vec!["README".into()];
    kept[1].base = Some(tree('9'));
    kept[3].shared = true;
    let work = |began, before, after| Work { began, before: Some(tree(before)), after: Some(tree(after)), ..Work::default() };
    // The third has no turn: what the person, or a command, changed between
    // two. Of the third turn nothing is known, and that is known.
    assert_eq!(works(&all, &kept, HERE, 1).unwrap(), [Work { base: Some(tree('9')), unsure: vec!["README".into()], ..work(30_000.0, 'b', 'c') }, Work { began: 50_000.0, ..Work::default() }, Work { mixed: true, ..work(70_000.0, 'd', 'e') }]);
    assert_eq!(works(&all, &kept, HERE, 0).unwrap().len(), 4);
    let refused = |first| works(&all, &kept, HERE, first).unwrap_err();
    assert_eq!(refused(2), "This turn has no checkpoint of its files.");
    assert_eq!(refused(3), "The files cannot be taken back: another agent worked in this folder at the same time.");
    // Never from the middle of a stretch, whose beginning is another turn's.
    let two = told(&[(10.0, 20.0), (20.1, 30.0)]);
    assert_eq!(works(&two, &[stretch(10.0, 30.0, 'a', 'b')], HERE, 1).unwrap_err(), "The files cannot be taken back: its files were not yet kept when it began.");
}

#[test]
fn a_later_turn_seen_late_or_elsewhere_or_without_an_end_is_known_to_have_changed_files_nobody_knows() {
    let all = told(&[(10.0, 20.0), (30.0, 60.0), (70.0, 80.0)]);
    let mut kept = vec![stretch(10.0, 20.0, 'a', 'b'), stretch(45.0, 60.0, 'b', 'c'), stretch(70.0, 80.0, 'c', 'd')];
    kept[1].still = 44_000.0;
    let known = |kept: &[Stretch]| works(&all, kept, HERE, 0).unwrap()[1..].iter().map(|work| (work.before.is_some(), work.after.is_some())).collect::<Vec<_>>();
    assert_eq!(known(&kept), [(false, true), (true, true)]);
    kept[2].folder = "/work/other".into();
    assert_eq!(known(&kept), [(false, true), (false, false)]);
    // The Core ended as it worked, and no other came: over by the next.
    kept[2] = Stretch { to: None, after: None, ..stretch(70.0, 80.0, 'c', 'd') };
    assert_eq!(known(&kept), [(false, true), (true, false)]);
}

#[test]
fn what_is_kept_is_read_again_as_it_was_and_is_no_more_than_two_hundred_stretches() {
    let session = format!("kept-{}", std::process::id());
    assert_eq!(read("codex", &session), Record::default());
    let whole = Stretch { still: 9_000.0, base: Some(tree('9')), why: Some("“why”".into()), unsure: vec!["a b".into(), "c\"d\n".into()], shared: true, look: Some(Look { latest: 19_000.5, whole: true }), ..stretch(10.0, 20.0, 'a', 'b') };
    let open = Stretch { to: None, after: None, then: None, counts: None, last: 0.0, ..stretch(30.0, 40.0, 'b', 'c') };
    let held = Held { folder: "/repo".into(), tree: tree('d'), head: Some(tree('e')), from: 1.0, to: 2.0 };
    let record = Record { stretches: vec![whole.clone(), open.clone()], held: vec![held], rest: 5.0, off: Some("too many".into()), ..Record::default() };
    change("codex", &session, |kept| *kept = record.clone()).unwrap();
    assert_eq!(read("codex", &session), record);
    change("codex", &session, |kept| kept.stretches.extend((0..250).map(|n| stretch(100.0 + f64::from(n), 100.5, 'a', 'b')))).unwrap();
    let kept = read("codex", &session).stretches;
    assert_eq!((kept.len(), kept[199].from), (200, 349_000.0));
    // For its owner alone, and none for what is no conversation's name.
    use std::os::unix::fs::PermissionsExt;
    let path = path("codex", &session).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(change("codex", "../../etc", |_| {}).is_err() && self::path("codex", "a/b").is_none());
    // A file cut short, or another's, is nothing kept.
    std::fs::write(&path, "{\"stretches\":[{\"terminal\":3").unwrap();
    assert_eq!(read("codex", &session), Record::default());
    std::fs::remove_file(path).unwrap();
}

/// A reader of an earlier version finds the first repository where it was
/// ever told, and with one there is not a word more in the file.
#[test]
fn what_is_kept_of_the_other_repositories_stands_beside_the_first_and_goes_with_it() {
    let own = [stretch(10.0, 20.0, 'a', 'b'), stretch(30.0, 40.0, 'b', 'c')];
    let held = |folder: &str| Held { folder: folder.into(), tree: tree('d'), head: None, from: 1.0, to: 2.0 };
    let one = Record { held: vec![held(HERE)], ..of(&own) };
    let members = |record: &Record| J::parse(&record.text()).unwrap().members().iter().map(|(key, _)| key.clone()).collect::<Vec<_>>();
    assert_eq!((members(&one), one.text().contains("other")), (vec!["stretches".to_owned(), "held".into()], false));
    let both = Record { others: vec![beside(&own[1], '1', '2')], held: vec![held(HERE), held(THERE)], ..one.clone() };
    let text = both.text();
    assert_eq!((members(&both), Record::parse(&text)), (vec!["stretches".to_owned(), "others".into(), "held".into()], both.clone()));
    let told = J::parse(&text).unwrap();
    assert_eq!((told.get("stretches"), told.get("held").unwrap().str("folder")), (J::parse(&one.text()).unwrap().get("stretches"), Some(HERE)));
    // Of the oldest stretches none is left of either.
    let many: Vec<Stretch> = (0..250).map(|n| stretch(100.0 + f64::from(n), 100.5 + f64::from(n), 'a', 'b')).collect();
    let others = many.iter().map(|own| beside(own, '1', '2')).collect();
    let kept = Record::parse(&Record { stretches: many, others, ..Record::default() }.text());
    assert_eq!((kept.stretches.len(), kept.others.len(), kept.others[0].at() == kept.stretches[0].at()), (MOST, MOST, true));
}

#[test]
fn what_no_agent_worked_in_for_thirty_days_goes_with_its_checkpoints_and_nothing_else_does() {
    let lab = crate::chat::checkpoint::tests::Lab::new("kept-swept");
    let (repo, files) = (Repo::of(&lab.dir).unwrap(), lab.dir.with_extension("files"));
    std::fs::create_dir_all(&files).unwrap();
    let worked = |session: &str, days: u64| {
        let taken = repo.take(&name("codex", session).unwrap(), "before").unwrap();
        let stretch = Stretch { folder: lab.dir.to_str().unwrap().into(), before: Some(taken.tree), ..stretch(10.0, 20.0, 'a', 'b') };
        let path = files.join(format!("codex-{session}.json"));
        std::fs::write(&path, Record { stretches: vec![stretch], ..Record::default() }.text()).unwrap();
        aged(&path, days);
    };
    let aged_mark = |days: u64| aged(&files.join(".swept"), days);
    let kept = || {
        let chains = lab.git(&["for-each-ref", "--format=%(refname:lstrip=3)", "refs/moonship/checkpoints/"]);
        let mut records: Vec<String> = std::fs::read_dir(&files).unwrap().flatten().filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| !name.starts_with('.')).collect();
        records.sort();
        (chains, records.join(" "))
    };
    worked("left", 31);
    worked("lately", 29);
    // The files themselves, what the person committed, and another program's
    // chain are no business of it.
    lab.write("src/a.rs", "fn a() { mine }\n");
    lab.git(&["update-ref", "refs/moonship/checkpoints/77", "HEAD"]);
    sweep_in(&files);
    assert_eq!(kept(), ("77\ncodex-lately".into(), "codex-lately.json".into()));
    assert_eq!((lab.read("src/a.rs").as_deref(), lab.git(&["log", "--format=%s"])), (Some("fn a() { mine }\n"), "first".into()));
    // Looked for once a day.
    worked("left", 31);
    sweep_in(&files);
    assert_eq!(kept().1, "codex-lately.json codex-left.json");
    aged_mark(2);
    sweep_in(&files);
    assert_eq!(kept(), ("77\ncodex-lately".into(), "codex-lately.json".into()));
    // What cannot be read goes too, and no other conversation's checkpoints
    // with it; a repository that is gone is no reason to keep its record.
    std::fs::write(files.join("codex-torn.json"), "{\"stretches\":[{\"folder\"").unwrap();
    aged(&files.join("codex-torn.json"), 40);
    let gone = Stretch { folder: lab.dir.with_extension("gone").to_str().unwrap().into(), ..stretch(10.0, 20.0, 'a', 'b') };
    std::fs::write(files.join("codex-moved.json"), Record { stretches: vec![gone], ..Record::default() }.text()).unwrap();
    aged(&files.join("codex-moved.json"), 40);
    aged_mark(2);
    sweep_in(&files);
    assert_eq!(kept(), ("77\ncodex-lately".into(), "codex-lately.json".into()));
    // Where nothing was ever kept there is nothing to look for, and no
    // folder is made for it.
    let none = lab.dir.with_extension("none");
    sweep_in(&none);
    assert!(!none.exists());
}

/// File `path` was last written `days` days ago.
fn aged(path: &Path, days: u64) {
    let then = std::time::SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(then).unwrap();
}

/// As 0.38.0 wrote it, with one tree at a time.
#[test]
fn what_0_38_kept_of_the_files_of_an_agent_in_a_terminal_reads() {
    let file = concat!(
        r#"{"stretches":[{"terminal":7,"folder":"/work/app","from":1,"to":2,"files":1,"add":2,"del":0}],"#,
        r#""held":{"folder":"/work/app","tree":"abcdef0123456789abcdef0123456789abcdef01","from":3,"to":4}}"#
    );
    let record = Record::parse(file);
    let counts = record.stretches[0].counts.as_ref().unwrap();
    assert_eq!((counts.files, counts.add, counts.del), (1, 2, 0));
    assert_eq!(record.held[0].folder, "/work/app");
}

#[test]
fn a_copy_goes_on_with_what_the_turns_that_stay_changed() {
    let (old, new) = (format!("copied-{}", std::process::id()), format!("copy-{}", std::process::id()));
    // The second turn began in the stretch of the first, and goes.
    let kept = [stretch(1.0, 2.0, 'a', 'b'), stretch(10.0, 40.0, 'c', 'd'), stretch(50.0, 60.0, 'd', 'e')];
    change("codex", &old, |record| record.stretches = kept.to_vec()).unwrap();
    let stay = told(&[(1.0, 2.0), (10.0, 20.0)]);
    hand_on("codex", &old, &new, &stay).unwrap();
    let copied = read("codex", &new).stretches;
    assert_eq!((copied.len(), &copied[0]), (2, &kept[0]));
    assert_eq!((copied[1].to, copied[1].before.is_some(), copied[1].after.is_some(), copied[1].counts.sums()), (Some(20_000.0), true, false, None));
    assert_eq!(said(&stay, &copied), ["a - b 2", "c - - 0"]);
    // And in the other repositories of the project, by the same turns.
    let (two, there) = (two(), format!("{new}-two"));
    let all: Vec<Stretch> = kept.iter().map(|own| beside(own, '1', '2')).chain(kept.clone()).collect();
    put("codex", &old, all);
    hand_on("codex", &old, &there, &stay).unwrap();
    let copied = read("codex", &there);
    assert_eq!((copied.stretches, copied.others.iter().map(Stretch::at).collect::<Vec<_>>()), (read("codex", &new).stretches, vec![(3, 1_000.0), (3, 10_000.0)]));
    let server = super::files_of(&stay, &read("codex", &there), &two).pop().unwrap().unwrap().checkpoint.arr("others")[0].clone();
    assert_eq!((server.str("before"), server.str("after"), server.num("files")), (Some(tree('1').as_str()), None, None));
    std::fs::remove_file(path("codex", &there).unwrap()).unwrap();
    // Said again it is the same, and what the copy keeps of its own stays.
    change("codex", &new, |record| record.stretches.push(stretch(70.0, 80.0, 'e', 'f'))).unwrap();
    hand_on("codex", &old, &new, &stay).unwrap();
    assert_eq!(read("codex", &new).stretches.len(), 3);
    assert_eq!(read("codex", &old).stretches.len(), 3);
    for session in [&old, &new] {
        std::fs::remove_file(path("codex", session).unwrap()).unwrap();
    }
}

/// The record of its turns stays as it is where it cannot be read as the next
/// message goes, and what that had kept is in it once it can be again.
#[test]
fn a_record_that_cannot_be_read_as_a_message_goes_keeps_the_turns_it_has() {
    use std::os::unix::fs::PermissionsExt;
    let session = "kept-unread";
    let lab = crate::chat::checkpoint::tests::Lab::new("kept-unread");
    let folder = lab.dir.to_str().unwrap().to_owned();
    let previous = Stretch { folder: folder.clone(), ..stretch(10.0, 20.0, 'a', 'b') };
    put("codex", session, vec![previous.clone()]);
    let path = path("codex", session).unwrap();
    std::fs::File::open(&path).unwrap().set_modified(std::time::SystemTime::now() - KEPT - Duration::from_secs(10)).unwrap();
    let shut = |mode: u32| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    let message = || keep_ahead(vec![(folder.clone(), Repo::of(&lab.dir).unwrap())], "codex", session);
    shut(0o000);
    let why = super::read("codex", session).unwrap_err();
    assert!(why.starts_with("What is known of the files of its turns cannot be read now: "), "{why}");
    message();
    // Nor does it go for its age as long as nobody can tell what it has.
    let _ = std::fs::remove_file(path.with_file_name(".swept"));
    sweep_in(path.parent().unwrap());
    shut(0o600);
    assert_eq!((read("codex", session).stretches, read("codex", session).held.len()), (vec![previous.clone()], 0));
    message();
    assert_eq!((read("codex", session).stretches, read("codex", session).held.len()), (vec![previous], 1));
}
