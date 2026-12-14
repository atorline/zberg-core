//! Internal counters for tests and devtools. Not a stability guarantee.

/// Live counts for each arena. Useful for leak checks and diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    pub signals: usize,
    pub memos: usize,
    pub effects: usize,
    pub nodes: usize,
}

pub fn stats() -> Stats {
    crate::reactive::runtime::with_rt(|rt| rt.stats())
}
