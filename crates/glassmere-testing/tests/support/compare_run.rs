//! `assert_snapshot` writes instead of comparing while `UPDATE_SNAPSHOTS` is
//! set, and a test cannot clear the variable in its own process: the workspace
//! forbids the `unsafe` that `std::env::remove_var` needs. A test of the
//! comparison runs again in a copy of the test binary that does not have it,
//! so that `UPDATE_SNAPSHOTS=1 cargo test` passes like any other run.
use std::process::Command;

/// When the variable is set, runs `test` in a child without it, checks that it
/// passed and returns true: the caller returns. Otherwise returns false.
pub fn in_a_child_without_updating(test: &str) -> bool {
    if std::env::var_os("UPDATE_SNAPSHOTS").is_none() {
        return false;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--test-threads=1"])
        .env_remove("UPDATE_SNAPSHOTS")
        .output()
        .unwrap();
    // A name that matches no test also exits cleanly.
    let (out, err) = (
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(
        output.status.success() && out.contains("1 passed"),
        "{test} without UPDATE_SNAPSHOTS:\n{out}{err}"
    );
    true
}
