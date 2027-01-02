//! The new cars' shown names, in every language's text table.
//!
//! A vicerpf mod gives a language's labels as `data.rpf/data/lang/<language>_final.rpf/global.json`
//! (`car copy` writes only American English). Every language archive holds a table named `global`,
//! so a stream replacement by name could hit all of them: each language's table is staged through
//! its own path for vise-vfs's loose mount instead, with the labels of every car put in (a car's
//! own labels for that language, else its American English ones). The language archives are the
//! nested archives of `data.rpf` that hold a `global` text table; their names are tried from
//! `LANGUAGES` (the game stores only name keys).

use std::collections::BTreeMap;

use vicerpf_cars::texttable;
use vicerpf_core::rpf::Entry;

use super::{Game, Install, R, Stock, TEXT_TABLE};
use autoport_ir::hash::name_hash;
use autoport_ir::names::{FINAL, JSON, LANG};
/// A language archive's name as the game hashes it: `data/lang/<language>_final`.
const ARCHIVE_NAME: &str = "data/lang/";
const ARCHIVE_END: &str = "_final";
/// Why a mod's other text tables are left out.
pub(super) const ONLY_GLOBAL: &str = "only the `global` text tables are staged";
/// The language whose labels stand for those a car does not give.
const ENGLISH: &str = "american";
/// Names tried for the language archives found (RAGE games' language names; `brazilian` and
/// `chinesetrad` found by their name hashes in 1.0.2.1's `data.rpf`).
const LANGUAGES: [&str; 16] = [
    "american",
    "arabic",
    "brazilian",
    "chinese",
    "chinesesimp",
    "chinesetrad",
    "french",
    "german",
    "italian",
    "japanese",
    "korean",
    "mexican",
    "polish",
    "portuguese",
    "russian",
    "spanish",
];

/// The labels each car gives, by language, in the cars' order.
#[derive(Debug, Default)]
pub(super) struct Labels {
    cars: Vec<BTreeMap<String, Vec<(u32, String)>>>,
}

/// A car's labels in American English, the ones that stand for other languages' too: its files'
/// path of them.
#[must_use]
pub fn english() -> String {
    format!("{LANG}{ENGLISH}{FINAL}/{TEXT_TABLE}{JSON}")
}

/// The path a language's table is staged at in the package's `overrides/`, from its path as a
/// vicerpf mod names it.
pub(super) fn override_path(path: &str) -> Option<String> {
    let rest = path.strip_prefix(LANG)?;
    Some(format!("platform/{}{rest}", &LANG["data.rpf/".len()..]))
}

/// A language's text table (`ir::TableId::Text`).
#[derive(Clone, Copy)]
pub(super) struct Text<'a> {
    pub(super) language: &'a str,
    pub(super) table: &'a str,
}

impl Labels {
    /// Takes car `car`'s `labels` of the text table `of`; a table other than `global` is left out.
    pub(super) fn add(
        &mut self,
        car: usize,
        of: Text<'_>,
        labels: Vec<(u32, String)>,
        left_out: &mut Vec<String>,
    ) {
        let Text { language, table } = of;
        if table != TEXT_TABLE {
            left_out.push(format!(
                "{LANG}{language}{FINAL}/{table}{JSON}: {ONLY_GLOBAL}"
            ));
            return;
        }
        if self.cars.len() <= car {
            self.cars.resize_with(car + 1, BTreeMap::new);
        }
        self.cars[car]
            .entry(language.to_owned())
            .or_default()
            .extend(labels);
    }

    /// Puts every car's labels into each language's table of the game, as stock entries in
    /// `stock` by their paths (`data.rpf/data/lang/<language>_final.rpf/global.<ext>`). The later
    /// car's text wins when two give one label, as for the files they replace.
    pub(super) fn apply(
        self,
        game: &mut Game,
        stock: &mut BTreeMap<String, Stock>,
        out: &mut Install,
    ) -> R<()> {
        if self.cars.iter().all(BTreeMap::is_empty) {
            return Ok(());
        }
        let languages = game.languages()?;
        // an archive with no type column (German, 1.0.2.1) holds the same kind of table
        let typed = languages
            .iter()
            .find_map(|(_, e)| e.ty.and_then(|ty| game.archives.ext(ty)))
            .map(str::to_owned);
        for (archive, entry) in languages {
            let label = game.archives.label(archive).to_owned();
            let Some(language) = LANGUAGES.iter().find(|l| {
                label.ends_with(&format!(
                    "/{:016x}",
                    name_hash(&format!("{ARCHIVE_NAME}{l}{ARCHIVE_END}"))
                ))
            }) else {
                out.left_out.push(format!(
                    "{label}: a language archive whose name is not known, the cars' names are not put in"
                ));
                continue;
            };
            // the last edit of a label counts (`texttable::apply`)
            let edits: Vec<(u32, String)> = self
                .cars
                .iter()
                .filter_map(|c| c.get(*language).or_else(|| c.get(ENGLISH)))
                .flatten()
                .cloned()
                .collect();
            if edits.is_empty() {
                continue;
            }
            let Some(ext) = entry
                .ty
                .and_then(|ty| game.archives.ext(ty))
                .map(str::to_owned)
                .or_else(|| typed.clone())
            else {
                out.left_out.push(format!(
                    "{label}: its `global` table has no extension (type {:?}), the cars' names are not put in",
                    entry.ty
                ));
                continue;
            };
            let path = format!("{LANG}{language}{FINAL}/{TEXT_TABLE}.{ext}");
            let mut s = Stock::read(&game.archives, archive, &entry)?;
            let old = s.bytes.len();
            s.bytes = texttable::apply(&s.bytes, &edits)?;
            if s.virt == old as u64 {
                s.virt = s.bytes.len() as u64;
            }
            stock.insert(path, s);
        }
        Ok(())
    }
}

impl Game {
    /// The `global` text table of `language` (`american`), decoded; `None` when the game has no
    /// archive of that language.
    ///
    /// # Errors
    /// The game's archives do not read.
    pub fn language_table(&mut self, language: &str) -> R<Option<Vec<u8>>> {
        let want = format!(
            "/{:016x}",
            name_hash(&format!("{ARCHIVE_NAME}{language}{ARCHIVE_END}"))
        );
        for (archive, entry) in self.languages()? {
            if self.archives.label(archive).ends_with(&want) {
                return Ok(Some(Stock::read(&self.archives, archive, &entry)?.bytes));
            }
        }
        Ok(None)
    }

    /// The language archives: nested archives of `data.rpf` holding a `global` text table, with that
    /// table's entry.
    fn languages(&mut self) -> R<Vec<(usize, Entry)>> {
        let all = self.index.of(&mut self.archives, "data.rpf")?.to_vec();
        let key = name_hash(TEXT_TABLE);
        let mut out = Vec::new();
        for (a, e) in all {
            if e.name != key || !self.archives.label(a).contains('/') {
                continue;
            }
            let d = self.archives.read_entry(a, &e)?;
            if texttable::is_table(&d) {
                out.push((a, e));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_table_s_override_path_and_other_tables_left_out() {
        let mut labels = Labels::default();
        let mut left = Vec::new();
        labels.add(
            1,
            Text {
                language: "french",
                table: "other",
            },
            vec![(1, "x".into())],
            &mut left,
        );
        assert_eq!(
            left,
            [
                "data.rpf/data/lang/french_final.rpf/other.json: only the `global` text tables are staged"
            ]
        );
        labels.add(
            1,
            Text {
                language: "french",
                table: TEXT_TABLE,
            },
            vec![(1, "x".into())],
            &mut left,
        );
        assert_eq!(labels.cars.len(), 2);
        assert_eq!(left.len(), 1);
        assert_eq!(
            override_path("data.rpf/data/lang/french_final.rpf/global.zmt").as_deref(),
            Some("platform/data/lang/french_final.rpf/global.zmt")
        );
    }
}
