//! Which source model each donor level of detail is written from, and the names written.
//!
//! A car is three files in both games: `<name>_hi` (close up), `<name>_mid` (VI only) and
//! `<name>`. A donor `_hi` file takes the source `_hi` file; the others take the source file
//! without the suffix, the first source when there is no such file.

const HIGH: &str = "_hi";
const MIDDLE: &str = "_mid";
/// A VI texture dictionary's extension (Xbox Series builds' letters, as stock files have).
pub const DICTIONARY: &str = "ztd";

fn stem(name: &str) -> &str {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    file.rsplit_once('.').map_or(file, |(s, _)| s)
}

/// The car's name: the donor's stem without its level suffix.
#[must_use]
pub fn car(donor: &str) -> &str {
    let s = stem(donor);
    s.strip_suffix(HIGH)
        .or_else(|| s.strip_suffix(MIDDLE))
        .unwrap_or(s)
}

/// The source level of detail a donor file starts from: V's `<name>.yft` holds its high,
/// medium, low and very low levels; VI's `<name>_mid` takes the high one, `<name>` the medium.
#[must_use]
pub fn detail(donor: &str) -> usize {
    let s = stem(donor);
    usize::from(!s.ends_with(HIGH) && !s.ends_with(MIDDLE))
}

/// The index in `sources` of the model to write over `donor`; `None` when `sources` is empty.
#[must_use]
pub fn source_for(donor: &str, sources: &[&str]) -> Option<usize> {
    let high = stem(donor).ends_with(HIGH);
    sources
        .iter()
        .position(|s| stem(s).ends_with(HIGH) == high)
        .or_else(|| (!sources.is_empty()).then_some(0))
}

#[cfg(test)]
mod tests {
    use super::{car, detail, source_for};

    #[test]
    fn levels_pair_by_suffix() {
        let sources = ["mods/elegy2.yft", "mods/elegy2_hi.yft"];
        assert_eq!(source_for("akane_hi.zft", &sources), Some(1));
        assert_eq!(source_for("akane_mid.zft", &sources), Some(0));
        assert_eq!(source_for("x/akane.zft", &sources), Some(0));
        assert_eq!(source_for("akane.zft", &["elegy2_hi.yft"]), Some(0));
        assert_eq!(source_for("akane.zft", &[]), None);
        assert_eq!(car("d/akane_mid.zft"), "akane");
        assert_eq!(car("akane_hi.zft"), "akane");
        assert_eq!(
            ["akane_hi.zft", "akane_mid.zft", "akane.zft"].map(detail),
            [0, 0, 1]
        );
    }
}
