use autoport_testkit::hzsound::{Over, file};

use super::line;
use autoport_ir::files::Memory;
use autoport_ir::hash::name_hash;
use autoport_ir::ir::hzsound::Reference;
use autoport_read::read::formats::hzsound::read;
use autoport_read::read::s21cars::{Error, Native};
use autoport_testkit::fixture::{self, TestGame as _};
use autoport_write::write::carcopy::Game;

/// The sound of `bcps` over `objects`, `records` and `bank`, as `native_sound` names it in the
/// test game.
fn sound(objects: &[u8], records: &[u8], bank: &[u8]) -> (Reference, Native) {
    let over = Over {
        objects,
        object_names: 0,
        records,
        record_names: 0,
        bank,
    };
    let s = read(&file("bcps", &over)).unwrap();
    let r = Reference {
        path: "bcps.hzsound".to_owned(),
        archive: format!("{:016x}", name_hash(fixture::BANK_ARCHIVE)),
        bank: format!("{:016x}", name_hash(fixture::BANK)),
        name: "bcps".to_owned(),
    };
    (r, Native::Read(Box::new(s)))
}

#[test]
fn a_sound_for_the_game_is_left_out_for_its_bank() {
    let host = Memory::new();
    let dir = fixture::native_sound_game(&host, "native_sound").unwrap();
    let mut game = Game::fixture(&host, &dir);
    let [objects, records, bank] = fixture::native_stock().unwrap();
    let got = line(&mut game, "bcps", &sound(&objects, &records, &bank));
    let bank = format!(
        "audio.rpf/{:016x}/{:016x} (29 -> 53 bytes)",
        name_hash(fixture::BANK_ARCHIVE),
        name_hash(fixture::BANK)
    );
    assert!(
        got.starts_with("bcps: own sound in the game's audio (bcps.hzsound): left out; "),
        "{got}"
    );
    assert!(got.contains(&bank), "{got}");
    assert!(
        got.contains("1 sound object(s) and 1 sound record(s)"),
        "{got}"
    );
}

#[test]
fn a_sound_for_another_game_version_is_refused() {
    let host = Memory::new();
    let dir = fixture::native_sound_game(&host, "native_sound_other").unwrap();
    let mut game = Game::fixture(&host, &dir);
    let [objects, _, bank] = fixture::native_stock().unwrap();
    let got = line(&mut game, "bcps", &sound(&objects, b"another list", &bank));
    assert!(
        got.contains(
            "refused; made for another game version: the game's audio.rpf/config/sounds_common.dat166.rel is"
        ),
        "{got}"
    );
    let (mut r, n) = sound(&objects, b"another list", &bank);
    r.archive = "sfx".to_owned();
    let got = line(&mut game, "bcps", &(r, n));
    assert!(
        got.ends_with("refused; native_sound's archive \"sfx\" is not a hex key"),
        "{got}"
    );
}

#[test]
fn a_sound_switched_off_or_unread_is_said() {
    let host = Memory::new();
    let dir = fixture::native_sound_game(&host, "native_sound_off").unwrap();
    let mut game = Game::fixture(&host, &dir);
    let (r, _) = sound(b"objects", b"records", b"ADAT bank");
    let off = line(&mut game, "bcps", &(r.clone(), Native::Off));
    assert!(off.ends_with("switched off (native-sound-off); its donor's engine sound plays"));
    let outside = Error::NotInCar("../bcps.hzsound".to_owned());
    let unread = line(&mut game, "bcps", &(r, Native::Unread(outside)));
    assert!(
        unread.ends_with("left out; ../bcps.hzsound: not a file of the car"),
        "{unread}"
    );
}
