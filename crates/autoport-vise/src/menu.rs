//! Autoport's page in VISE Menu: each pack's on and priority, saved to `settings.json`
//! (`read/settings.rs`), and a Rescan that does the launch's work again.
//!
//! This file is the page's logic; `menu/ffi.rs` puts it in VISE Menu through its extension ABI
//! (`vise_menu_ext_v1`, `plugins/vise-menu/src/plugin_menu_registry.hpp`).

pub mod ffi;
#[cfg(not(windows))]
mod other;
#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
use other as system;
#[cfg(windows)]
use windows as system;

use std::path::PathBuf;

use crate::read::settings::Settings;
use crate::write::run::Choice;

pub const PAGE: &str = "autoport";
pub const HEADING: &str = "Autoport";
pub const ABOUT: &str = "Car packs: turn each on or off and set its priority (saved to settings.json; applies at the next start or after Rescan)";
pub const RESCAN: &str = "Rescan car packs";
pub const RESCAN_ABOUT: &str = "Read the car packs and settings.json again and rewrite the VISE package, then ask vise-vfs to read it";
pub const STATUS: &str = "Autoport";

/// The page's state: the packs as the launch saw them.
#[derive(Debug)]
pub struct Page {
    data: PathBuf,
    pub packs: Vec<Choice>,
    /// The pack whose turning off was warned about; turning it off again goes ahead.
    warned: Option<usize>,
}

/// What a row's change did: the info row's text, and the toggle's state to show when the change
/// was not made.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    pub toggle: Option<bool>,
}

impl Page {
    #[must_use]
    pub const fn new(data: PathBuf, packs: Vec<Choice>) -> Self {
        Self {
            data,
            packs,
            warned: None,
        }
    }

    #[must_use]
    pub fn on_label(&self, i: usize) -> String {
        self.packs.get(i).map_or_else(String::new, |p| p.id.clone())
    }

    #[must_use]
    pub fn priority_label(&self, i: usize) -> String {
        format!("{} priority", self.on_label(i))
    }

    /// Pack `i` turned on or off. Turning off a pack that adds an owned car is warned about
    /// first: the toggle goes back on until it is turned off again.
    pub fn toggle(&mut self, i: usize, on: bool) -> Answer {
        let Some(p) = self.packs.get(i) else {
            return Answer {
                text: String::new(),
                toggle: None,
            };
        };
        if !on && !p.owned.is_empty() && self.warned != Some(i) {
            self.warned = Some(i);
            return Answer {
                text: format!(
                    "{}: you own {}; turned off, it stays loaded so saves holding it still load, hidden from the spawn menus: turn it off again to do so",
                    p.id,
                    p.owned.join(", ")
                ),
                toggle: Some(true),
            };
        }
        self.warned = None;
        let id = p.id.clone();
        let mut s = Settings::load(&self.data);
        match s.set_on(&self.data, &id, on) {
            Ok(()) => {
                if let Some(p) = self.packs.get_mut(i) {
                    p.on = on;
                }
                Answer {
                    text: format!(
                        "{id}: {} at the next start or Rescan",
                        if on { "on" } else { "off" }
                    ),
                    toggle: None,
                }
            }
            Err(e) => Answer {
                text: format!("{id}: not saved: {e}"),
                toggle: Some(!on),
            },
        }
    }

    pub fn priority(&mut self, i: usize, priority: i64) -> String {
        let Some(id) = self.packs.get(i).map(|p| p.id.clone()) else {
            return String::new();
        };
        let mut s = Settings::load(&self.data);
        match s.set_priority(&self.data, &id, priority) {
            Ok(()) => {
                if let Some(p) = self.packs.get_mut(i) {
                    p.priority = priority;
                }
                format!("{id}: priority {priority} at the next start or Rescan")
            }
            Err(e) => format!("{id}: not saved: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "tests write their fixtures to the disk"
    )]
    use std::fs;

    use autoport_core::names::SettingKey;
    use autoport_core::plan::setting_key;

    use super::*;
    use crate::read::settings::FILE;

    fn choice(id: &str, owned: &[&str]) -> Choice {
        Choice {
            id: id.into(),
            on: true,
            priority: 0,
            owned: owned.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    #[test]
    fn warns_once_before_turning_off_an_owned_car_s_pack() {
        let dir = std::env::temp_dir().join(format!("autoport-menu-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        let mut page = Page::new(
            dir.clone(),
            vec![choice("m4.zip", &[]), choice("leon.zip", &["leon"])],
        );
        assert_eq!(page.priority_label(1), "leon.zip priority");

        let a = page.toggle(1, false);
        assert_eq!(a.toggle, Some(true));
        assert!(a.text.contains("you own leon"));
        assert!(!dir.join(FILE).exists());
        assert_eq!(page.toggle(1, false).toggle, None);
        assert!(!page.packs[1].on);

        assert_eq!(page.toggle(0, false).toggle, None);
        assert!(page.priority(0, 7).contains("priority 7"));
        let saved: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(dir.join(FILE)).unwrap()).unwrap();
        assert_eq!(saved[setting_key("m4.zip", SettingKey::Priority)], 7);
        assert_eq!(saved[setting_key("m4.zip", SettingKey::On)], false);
        assert_eq!(saved[setting_key("leon.zip", SettingKey::On)], false);

        fs::write(dir.join(FILE), "{ broken").unwrap();
        assert_eq!(page.toggle(0, true).toggle, Some(false));
        fs::remove_dir_all(&dir).unwrap();
    }
}
