//! One pack's rows of the tables vise-vfs merges, for the pack's own package.
//!
//! [`tables`](super::tables) decides over every pack's cars which tables vise-vfs merges and which
//! Autoport stages whole; [`Tables::of_pack`] then gives a pack's rows of those for its own
//! `tables/tables.json`, so the pack's package stands alone. vise-vfs merges the packages in
//! `(load_order, id)` order and takes a part or a car name that two packages give once, so the
//! packs' manifests together give what one manifest of all their cars gave. A pack's diff of an
//! entry goes in only when it is the one chosen for that entry (the first car's): vise-vfs would
//! apply another on top of it.

use super::{Car, Given, Manifest, REGISTER, TABLES, Tables, manifest_into, put_diff, put_rows};
use crate::ir::RowSet;

impl Tables {
    /// The rows of `cars` (one pack's, priority order) in the tables `self` hands vise-vfs, as the
    /// files of the pack's package ([`Tables::files`]).
    ///
    /// Its [`Tables::register`] holds the cars' register fragments when vise-vfs merges the
    /// register (after [`Tables::hand_register`] on `self`): the caller makes them one and hands
    /// it ([`Tables::hand_register`]), then carries the pack's clone rows
    /// ([`Tables::carry_clones`]). No line for the log: `self` has them.
    #[must_use]
    pub fn of_pack(&self, cars: &[&Car]) -> Self {
        let mut given = Given::default();
        for car in cars {
            given.add(car);
        }
        let mut out = Self {
            keys: (self.keys.iter().copied())
                .filter(|&k| k != REGISTER)
                .collect(),
            whole: self.whole.clone(),
            register: self.keys.contains(&REGISTER).then(|| given.frags.clone()),
            ..Self::default()
        };
        let mut manifest = Manifest::default();
        for t in TABLES.iter().filter(|t| self.keys.contains(&t.key)) {
            put_rows(&given, t, &mut manifest, &mut out);
        }
        for c in &self.chosen {
            if let Some(rows @ RowSet::Diff { diff, .. }) = given.entries.get(&c.at)
                && *rows == c.rows
            {
                put_diff(c, diff.encode(), &mut manifest, &mut out);
            }
        }
        manifest_into(manifest, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{car, one_byte, part, rows};
    use super::*;
    use crate::ir::s21::Fragment;
    use crate::ir::{TableId, TableRows};
    use crate::names::PartKind;

    fn manifest(t: &Tables) -> serde_json::Value {
        serde_json::from_slice(&t.files["tables/tables.json"]).unwrap()
    }

    /// Each pack's package takes its own cars' names and parts of the tables vise-vfs merges, the
    /// same part in both; a diff only in the pack whose car gave the one chosen.
    #[test]
    fn each_pack_takes_its_own_rows() {
        let mut a = car("aaa");
        a.shared
            .push(rows(TableId::Content, RowSet::Names(vec!["aaa".into()])));
        a.shared.push(part(PartKind::Rims, b"rim".to_vec()));
        let diff = |n| TableRows {
            table: TableId::Entry {
                file: "x.rpf".into(),
                archive: 0,
                key: 0x42,
            },
            rows: RowSet::Diff {
                diff: one_byte(n),
                virt: 0,
            },
        };
        a.shared.push(diff(1));
        let mut b = car("bbb");
        b.shared
            .push(rows(TableId::Content, RowSet::Names(vec!["bbb".into()])));
        b.shared.push(part(PartKind::Rims, b"rim".to_vec()));
        b.shared.push(diff(2));
        let mut all = super::super::tables(&[a.clone(), b.clone()], &mut |_| Some("ymt".into()));
        all.hand_register(Some(&Fragment::default()));
        let of_a = all.of_pack(&[&a]);
        let of_b = all.of_pack(&[&b]);
        assert_eq!(manifest(&of_a)["vehicles"], serde_json::json!(["aaa"]));
        assert_eq!(manifest(&of_b)["vehicles"], serde_json::json!(["bbb"]));
        let rim = "tables/parts/rims-0.bin";
        assert_eq!(of_a.files[rim], all.files[rim]);
        assert_eq!(of_b.files[rim], all.files[rim]);
        assert_eq!(manifest(&of_a)["diffs"].as_array().map(Vec::len), Some(1));
        assert_eq!(manifest(&of_b).get("diffs"), None);
        assert_eq!(of_a.register, Some(Vec::new()));
        assert!(of_a.merges(0x42) && !of_a.merges(REGISTER));
    }
}
