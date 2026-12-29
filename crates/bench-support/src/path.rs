//! A path a bench counts: a function from an input size to the work it does on such an input, in
//! stages.

/// The work that a path does on one input. It is built ahead so that the building is not counted.
/// `None` when a stage gave nothing to go on with: the stages after it do not run.
pub type Work = Box<dyn FnMut() -> Option<()>>;

/// A path whose work runs in stages, each counted alone: a stage that grows too fast shows by name.
#[derive(Debug)]
pub struct Phased {
    /// The name a bench reports, and picks the path by on the command line.
    pub name: &'static str,
    /// The names of the stages, in the order the work runs them.
    pub phases: &'static [&'static str],
    /// Builds the input of `n` items and the work, which runs each stage in [`phase`]. When the
    /// input could not be built, the work returns `None` and runs no stage.
    pub prepare: fn(usize) -> Work,
}

/// Runs one stage of a [`Phased`] work and returns what it returns.
///
/// callgrind counts each stage
/// apart: each runs in `measured_phase`, whose exact name `--dump-after` expects (it accepts no
/// pattern). `None` only if `measured_phase` did not run it, which it always does.
#[must_use]
pub fn phase<T>(work: impl FnOnce() -> T) -> Option<T> {
    let mut work = Some(work);
    let mut out = None;
    measured_phase(&mut || out = work.take().map(|w| w()));
    out
}

/// The one function that every stage runs in. It is not generic, so callgrind knows it by one name
/// and dumps a count as it ends. It keeps a value across the call: as a tail call, `work` would end
/// it unseen and callgrind would dump once.
#[inline(never)]
fn measured_phase(work: &mut dyn FnMut()) -> u8 {
    let mark = std::hint::black_box(1);
    work();
    std::hint::black_box(mark)
}
