//! A run of bytes in a buffer or a file: where it starts and how long it is. As two numbers side
//! by side a call could swap them and still compile; as named fields it can't.

/// A run of `len` bytes from `at`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span<T = usize> {
    pub at: T,
    pub len: T,
}

impl Span {
    /// Where it ends: the first byte after it.
    #[must_use]
    pub const fn end(self) -> usize {
        self.at + self.len
    }

    /// Its bytes of `d`, if `d` holds them all.
    #[must_use]
    pub fn of(self, d: &[u8]) -> Option<&[u8]> {
        d.get(self.at..self.at.checked_add(self.len)?)
    }

    /// Its bytes of `d` to change, if `d` holds them all.
    #[must_use]
    pub fn of_mut(self, d: &mut [u8]) -> Option<&mut [u8]> {
        d.get_mut(self.at..self.at.checked_add(self.len)?)
    }
}

impl Span<u64> {
    /// Where it ends: the first byte after it.
    #[must_use]
    pub const fn end(self) -> u64 {
        self.at.saturating_add(self.len)
    }
}
