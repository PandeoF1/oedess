//! Where the time goes, for whoever asks. Started with `OEDESS_TRACE=1` the program notes how often it does what, and for how long;
//! `REPORT` has it written to the log. Otherwise nothing is noted, and asking costs one look at a flag.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

struct Part {
    what: String,
    times: u32,
    took: Duration,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static PARTS: RefCell<Vec<Part>> = const { RefCell::new(Vec::new()) };
}

/// Lasts as long as what it stands for. One may hold others: each says the whole of what it took.
pub struct Span(String, Instant);

impl Drop for Span {
    fn drop(&mut self) {
        let took = self.1.elapsed();
        PARTS.with_borrow_mut(|all| match all.iter_mut().find(|p| p.what == self.0) {
            Some(p) => (p.times, p.took) = (p.times + 1, p.took + took),
            None => all.push(Part { what: std::mem::take(&mut self.0), times: 1, took }),
        });
    }
}

pub fn start() {
    ON.set(std::env::var_os("OEDESS_TRACE").is_some());
}

pub fn span(what: impl FnOnce() -> String) -> Option<Span> {
    ON.get().then(|| Span(what(), Instant::now()))
}

/// Starts over, once what there was is written if somebody wants it.
pub fn report(write: bool) {
    let mut all = PARTS.take();
    if !write || !ON.get() {
        return;
    }
    all.sort_by_key(|p| std::cmp::Reverse(p.took));
    let all: Vec<String> = all.iter().map(|p| format!("{} x{} {:.1} ms", p.what, p.times, p.took.as_secs_f32() * 1e3)).collect();
    crate::log(&format!("trace: {}", all.join(", ")));
}
