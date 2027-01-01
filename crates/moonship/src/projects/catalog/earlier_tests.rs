//! The list of projects and what is kept beside it, as earlier versions wrote
//! them (`crate::earlier`).
use super::*;

const FIRST: &str = "0123456789abcdef0123456789abcdef";
const NEXT: &str = "fedcba9876543210fedcba9876543210";
const ROOT: &str = "/work/app";

/// The second file had the names, and each work in a folder that had one.
#[test]
fn both_files_of_0_25_give_every_work_with_its_name() {
    let mut list = Writer::default();
    list.tag(1).u32(1).str(FIRST).str(ROOT).str("doing").str("").u32(0);
    let mut names = Writer::default();
    names.tag(1).u32(1).str(FIRST).str("Main");
    names.u32(1).str(NEXT).str(ROOT).str("doing").str("").str("Other").u32(0);
    let mut data = Data::default();
    assert!(data.decode(&list.finish()).is_some() && data.decode_names(&names.finish()).is_some());
    let rows = data.workspaces.iter().map(|row| (row.id.as_str(), row.title.as_str())).collect::<Vec<_>>();
    assert_eq!(rows, [(FIRST, "Main"), (NEXT, "Other")]);
}

#[test]
fn the_order_in_groups_and_the_ports_of_0_38_read() {
    let mut order = Writer::default();
    order.tag(1).u32(1).u32(1).str("abcdabcdabcdabcdabcdabcdabcdabcd").str("Test").str("blue");
    order.u32(1).str(ROOT).u32(2).str(NEXT).str(FIRST);
    let order = Order::decode(&order.finish()).unwrap();
    assert_eq!(order.rows().collect::<Vec<_>>(), [(NEXT, ROOT), (FIRST, ROOT)]);
    let mut ports = Writer::default();
    ports.tag(1).u32(1).str(ROOT).u32(20000).u32(1).u32(20010);
    assert!(crate::projects::ports::reads(&ports.finish()));
}

#[test]
fn another_repository_of_a_project_of_0_42_reads_and_is_written_as_it_was() {
    let mut file = Writer::default();
    file.tag(1).u32(1).str(ROOT).u32(1).str(NEXT).str("/work/app/lib").u32(0).u32(0);
    let file = file.finish();
    assert_eq!(Kept::decode(&file).unwrap().encode(), file);
}

/// It made one for every Terminal there. They are one now, and the tabs of the
/// second go by the first.
#[test]
fn two_works_without_a_project_in_one_folder_of_0_50_are_one() {
    let mut file = Writer::default();
    file.tag(1).u32(2).str(FIRST).str("/tmp/work").str("work").str(NEXT).str("/tmp/work").str("work 2");
    let (rows, others) = temps::one_each(temps::decode(&file.finish()).unwrap());
    assert_eq!(rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), [FIRST]);
    assert_eq!(others.iter().map(|(row, first)| (row.id.as_str(), first.as_str())).collect::<Vec<_>>(), [(NEXT, FIRST)]);
}
