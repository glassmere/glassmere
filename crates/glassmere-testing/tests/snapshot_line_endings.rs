//! `assert_snapshot` on text that differs from the snapshot only in how its
//! lines end must fail, and say so, rather than look for a differing line that
//! does not exist.
use glassmere_testing::assert_snapshot;
use std::panic::catch_unwind;

fn dir(name: &str) -> std::path::PathBuf {
    let dir =
        std::env::temp_dir().join(format!("glassmere-snapshot-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn message(result: std::thread::Result<()>) -> String {
    let payload = result.expect_err("the snapshot must not match");
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| {
            payload
                .downcast_ref::<&str>()
                .map(|text| (*text).to_owned())
        })
        .unwrap_or_default()
}

#[test]
fn a_missing_final_newline_is_a_mismatch() {
    let dir = dir("final-newline");
    std::fs::write(dir.join("a.snap"), "one\ntwo\n").unwrap();
    let text = message(catch_unwind(|| {
        assert_snapshot(&dir, "a", "one\ntwo");
    }));
    assert!(text.contains("line endings"), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_carriage_return_in_the_text_is_a_mismatch() {
    let dir = dir("carriage-return");
    std::fs::write(dir.join("a.snap"), "one\ntwo\n").unwrap();
    let text = message(catch_unwind(|| {
        assert_snapshot(&dir, "a", "one\r\ntwo\r\n");
    }));
    assert!(text.contains("line endings"), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_differing_line_is_named() {
    let dir = dir("line");
    std::fs::write(dir.join("a.snap"), "one\ntwo\n").unwrap();
    let text = message(catch_unwind(|| {
        assert_snapshot(&dir, "a", "one\n2\n");
    }));
    assert!(text.contains("mismatch at line 2"), "{text}");
    assert!(text.contains("expected: two"), "{text}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_snapshot_file_with_crlf_line_endings_matches() {
    let dir = dir("crlf-file");
    std::fs::write(dir.join("a.snap"), "one\r\ntwo\r\n").unwrap();
    assert_snapshot(&dir, "a", "one\ntwo\n");
    std::fs::remove_dir_all(&dir).unwrap();
}
