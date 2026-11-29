//! Measurements: behavior tests are instruments, not pins. A measurement states what it expected,
//! prints what it observed, and never fails; the invariants beside it still assert. See them with
//! `cargo test -p sim -- --nocapture 2>&1 | grep measure`.

use std::fmt::Display;

/// Reports one measurement: whether its expectation held this run, and what was observed.
pub fn measure(name: &str, held: bool, observed: impl Display) {
    let verdict = if held { "held " } else { "MOVED" };
    eprintln!("measure {verdict} {name}: {observed}");
}
