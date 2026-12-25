use super::*;
use crate::{
    layout::{Node, Sidebar},
    review::tests::Repo,
    wire::{Facts, Reply},
};

fn exchange(repo: &Repo, call: Call) -> Result<Answer> {
    let (left, mut right) = UnixStream::pair().unwrap();
    let folder = repo.0.to_str().unwrap().to_owned();
    let host = std::thread::spawn(move || {
        let bytes = wire::receive(&mut right, REQUEST_LIMIT).unwrap();
        let Some(Request::Record(call)) = Request::decode(&bytes) else { panic!("bad frame") };
        assert_eq!(call.terminal, 2);
        let (core, mut host) = UnixStream::pair().unwrap();
        serve(core, right, *call);
        assert_eq!(Request::decode(&wire::receive(&mut host, 32).unwrap()), Some(Request::Sidebar));
        let mut resp = Reply::Sidebar(Box::new(Sidebar { rows: vec![Node::Terminal(2)], ..Sidebar::default() })).encode();
        resp.extend(Reply::Facts(Facts { id: 2, folder, ..Facts::default() }).encode());
        wire::send(&mut host, &resp).unwrap();
    });
    let result = run(left, true, call);
    host.join().unwrap();
    result
}

#[test]
fn a_preview_cannot_authorize_a_later_index_or_a_second_commit() {
    crate::review::ship::tests::isolated(|repo, _| {
        let call = || Call::preview(2, repo.0.to_str().unwrap());
        repo.save("İstanbul.md", "one");
        repo.git(&["add", "."]);
        let Answer::Ready(before) = exchange(repo, call()).unwrap() else { panic!() };
        assert_eq!(before.paths, ["İstanbul.md"]);
        assert_eq!(before.branch, "topic");
        assert!(before.head.is_empty());
        repo.save("İstanbul.md", "two");
        repo.git(&["add", "."]);
        assert_eq!(exchange(repo, call().confirm(before.token, "Earlier".into())).unwrap_err().code, 1);
        assert_eq!(exchange(repo, Call::preview(2, "/different")).unwrap_err().code, 1);
        let Answer::Ready(next) = exchange(repo, call()).unwrap() else { panic!() };
        repo.save("İstanbul.md", "later edits");
        let confirm = call().confirm(next.token, "Keep the staged version".into());
        assert!(matches!(exchange(repo, confirm.clone()), Ok(Answer::Committed(_))));
        assert!(exchange(repo, confirm).is_err());
        assert_eq!(repo.git(&["show", "HEAD:İstanbul.md"]), "two");
        assert_eq!(repo.git(&["rev-list", "--count", "HEAD"]).trim(), "1");
        assert_eq!(repo.git(&["log", "-1", "--format=%s"]).trim(), "Keep the staged version");
    });
}

#[test]
fn commit_frames_reject_unknown_operations_and_wrong_receipts() {
    let valid = Request::Record(Box::new(Call::preview(2, "/test").confirm([1; 32], "Hi".into()))).encode();
    for len in 4..valid.len() {
        assert!(Request::decode(&valid[4..len]).is_none());
    }
    let mut extra = valid[4..].to_vec();
    extra.push(0);
    assert!(Request::decode(&extra).is_none());
    for frame in [
        Writer::default().tag(57).u32(2).bytes(&[1; 32]).u32(2).finish(),
        Writer::default().tag(57).u32(0).bytes(&[1; 32]).u32(0).finish(),
        Writer::default().tag(57).u32(2).bytes(&[1; 32]).u32(1).bytes(&[1; 31]).str("Hi").finish(),
    ] {
        assert!(Request::decode(&frame[4..]).is_none());
    }
    let bad = Writer::default().tag(2).str("all good").finish();
    assert!(decode(&bad[4..], false).is_none());
    let data = Writer::default().tag(1).bytes(&[0; 32]).str("topic").str("").u32(0).strs(&["../etc".into()]).finish();
    assert!(decode(&data[4..], false).is_none());
}
