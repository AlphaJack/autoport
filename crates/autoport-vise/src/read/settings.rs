//! `settings.json` in the data folder: the user's choices, edited by hand or from VISE Menu
//! (`menu.rs`).
//!
//! Each pack's keys (`plan::setting_key`), plus `title_dir`. New packs are added with their
//! defaults so the file shows what can be changed.

use std::fs;
use std::path::{Path, PathBuf};

use autoport_core::model::Pack;
use autoport_core::names::SettingKey;
use autoport_core::plan::{self, Order};
use serde_json::{Map, Value};

pub const FILE: &str = "settings.json";
/// Highest priority, as on PengVIn; packs start at 0.
pub const MOST_PRIORITY: i64 = 100;
const TITLE_DIR: &str = "title_dir";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Settings {
    map: Map<String, Value>,
    /// Why the file was not used, when it could not be read.
    pub error: Option<String>,
}

impl Settings {
    /// The file in `data`; empty when missing. A broken file is reported and left untouched.
    #[must_use]
    #[expect(clippy::disallowed_methods, reason = "the host: the settings file")]
    pub fn load(data: &Path) -> Self {
        let file = data.join(FILE);
        match fs::read_to_string(&file) {
            Err(_) => Self::default(),
            Ok(t) => match serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')) {
                Ok(Value::Object(map)) => Self { map, error: None },
                Ok(_) => Self::broken(format!("{}: not a JSON object", file.display())),
                Err(e) => Self::broken(format!("{}: {e}", file.display())),
            },
        }
    }

    fn broken(error: String) -> Self {
        Self {
            map: Map::new(),
            error: Some(error),
        }
    }

    #[must_use]
    pub fn title_dir(&self) -> Option<PathBuf> {
        self.map
            .get(TITLE_DIR)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    }

    /// Each pack's `(id, on, priority)`, defaults (on, 0) for packs not in the file.
    #[must_use]
    pub fn packs(&self, packs: &[Pack]) -> Vec<(String, bool, i64)> {
        packs
            .iter()
            .map(|p| {
                let on = self
                    .map
                    .get(&plan::setting_key(&p.id, SettingKey::On))
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let priority = self
                    .map
                    .get(&plan::setting_key(&p.id, SettingKey::Priority))
                    .and_then(Value::as_i64)
                    .unwrap_or(0)
                    .clamp(0, MOST_PRIORITY);
                (p.id.clone(), on, priority)
            })
            .collect()
    }

    #[must_use]
    pub fn order(&self, packs: &[Pack]) -> Order {
        Order::from_settings(&self.packs(packs))
    }

    /// Sets pack `pack`'s `on` and writes the file.
    ///
    /// # Errors
    /// As [`Settings::save`].
    pub fn set_on(&mut self, data: &Path, pack: &str, on: bool) -> std::io::Result<()> {
        self.map
            .insert(plan::setting_key(pack, SettingKey::On), Value::Bool(on));
        self.save(data)
    }

    /// Sets pack `pack`'s priority (clamped) and writes the file.
    ///
    /// # Errors
    /// As [`Settings::save`].
    pub fn set_priority(&mut self, data: &Path, pack: &str, priority: i64) -> std::io::Result<()> {
        self.map.insert(
            plan::setting_key(pack, SettingKey::Priority),
            Value::from(priority.clamp(0, MOST_PRIORITY)),
        );
        self.save(data)
    }

    /// Writes the file.
    ///
    /// # Errors
    /// A disk error, or the file was broken when read: it is never overwritten.
    #[expect(clippy::disallowed_methods, reason = "the host: the settings file")]
    pub fn save(&self, data: &Path) -> std::io::Result<()> {
        if let Some(e) = &self.error {
            return Err(std::io::Error::other(e.clone()));
        }
        let text = serde_json::to_string_pretty(&Value::Object(self.map.clone()))?;
        fs::write(data.join(FILE), text + "\n")
    }

    /// Adds `title_dir` and every pack's keys that are missing, and writes the file when that
    /// changed it. Values already there are kept, also for packs that are gone.
    ///
    /// # Errors
    /// A disk error. A broken file is never overwritten: `Ok(false)`.
    pub fn save_new_keys(&mut self, data: &Path, packs: &[Pack]) -> std::io::Result<bool> {
        if self.error.is_some() {
            return Ok(false);
        }
        let mut changed = false;
        let mut add = |k: String, v: Value| {
            if !self.map.contains_key(&k) {
                self.map.insert(k, v);
                changed = true;
            }
        };
        add(TITLE_DIR.to_owned(), Value::String(String::new()));
        for p in packs {
            add(plan::setting_key(&p.id, SettingKey::On), Value::Bool(true));
            add(
                plan::setting_key(&p.id, SettingKey::Priority),
                Value::from(0),
            );
        }
        if changed {
            self.save(data)?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "tests write their fixtures to the disk"
    )]
    use super::*;
    use autoport_core::read::scan::scan;

    fn pack(id: &str) -> Pack {
        let dir = std::env::temp_dir().join("autoport-settings-empty");
        fs::create_dir_all(&dir).ok();
        scan(&autoport_io::Disk, id, &dir)
    }

    #[test]
    fn reads_adds_and_keeps() {
        let dir = std::env::temp_dir().join(format!("autoport-settings-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        let packs = [pack("m4.zip"), pack("Celta 2014")];

        let mut s = Settings::load(&dir);
        assert_eq!(
            s.packs(&packs),
            vec![("m4.zip".into(), true, 0), ("Celta 2014".into(), true, 0)]
        );
        assert!(s.save_new_keys(&dir, &packs).unwrap());
        assert!(!s.save_new_keys(&dir, &packs).unwrap());

        let on = plan::setting_key("m4.zip", SettingKey::On);
        let prio = plan::setting_key("Celta 2014", SettingKey::Priority);
        let text = fs::read_to_string(dir.join(FILE)).unwrap();
        let edited = text
            .replace(&format!("\"{on}\": true"), &format!("\"{on}\": false"))
            .replace(&format!("\"{prio}\": 0"), &format!("\"{prio}\": 900"))
            .replace("\"title_dir\": \"\"", "\"title_dir\": \"D:\\\\VI\"");
        assert_ne!(edited, text);
        fs::write(dir.join(FILE), edited).unwrap();

        let s = Settings::load(&dir);
        assert_eq!(s.title_dir(), Some(PathBuf::from("D:\\VI")));
        assert_eq!(
            s.packs(&packs),
            vec![
                ("m4.zip".into(), false, 0),
                ("Celta 2014".into(), true, 100)
            ]
        );
        assert_eq!(s.order(&packs).off, vec!["m4.zip".to_owned()]);

        // as VISE Menu sets them
        let mut s = Settings::load(&dir);
        s.set_on(&dir, "m4.zip", true).unwrap();
        s.set_priority(&dir, "m4.zip", 7).unwrap();
        assert_eq!(
            Settings::load(&dir).packs(&packs)[0],
            ("m4.zip".into(), true, 7)
        );

        fs::write(dir.join(FILE), "{ broken").unwrap();
        let mut s = Settings::load(&dir);
        assert!(s.error.is_some());
        assert!(!s.save_new_keys(&dir, &packs).unwrap());
        assert!(s.set_on(&dir, "m4.zip", false).is_err());
        assert_eq!(fs::read_to_string(dir.join(FILE)).unwrap(), "{ broken");
        fs::remove_dir_all(&dir).unwrap();
    }
}
