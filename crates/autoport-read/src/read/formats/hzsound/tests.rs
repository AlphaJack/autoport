use autoport_testkit::hzsound::{Over, RECORDINGS, VOLUME_AT, file};
use vicerpf_core::hash::joaat;

use super::{Error, read};
use autoport_ir::audio;
use autoport_ir::hash::name_hash;
use autoport_ir::ir::hzsound::{Piece, Stock};

const OBJECTS: &[u8] = b"the game's sound objects";
const RECORDS: &[u8] = b"the game's sound list";
const BANK: &[u8] = b"ADAT the game's bank";

fn made() -> Vec<u8> {
    file(
        "g87v",
        &Over {
            objects: OBJECTS,
            object_names: 3,
            records: RECORDS,
            record_names: 0,
            bank: BANK,
        },
    )
}

#[test]
fn reads_what_the_car_adds_to_each_file() {
    let s = read(&made()).unwrap();
    assert_eq!(s.objects.stock, Stock::of(OBJECTS));
    assert_eq!(s.objects.stock_names, 3);
    assert_eq!(s.objects.short[0].key, joaat("g87v"));
    assert_eq!(s.objects.long[0].key, name_hash("g87v"));
    assert_eq!(s.objects.places, [vec![], vec![], vec![8]]);
    assert_eq!(s.objects.names[0].hash, joaat("g87v_sounds"));
    assert_eq!(s.objects.named, [4]);
    assert_eq!(s.records.stock, Stock::of(RECORDS));
    assert_eq!(s.records.long.len(), 0);
    assert_eq!(s.records.places, [vec![], vec![12], vec![]]);
    assert_eq!(s.bank.stock, Stock::of(BANK));
    assert_eq!(
        s.bank.size,
        u32::try_from(BANK.len() + RECORDINGS.len()).unwrap()
    );
    assert_eq!(s.bank.pieces[1], Piece::New(RECORDINGS.to_vec()));
    assert_eq!(s.bank.pieces[2], Piece::Stock { at: 4, len: 16 });
    assert_eq!(s.volume, [VOLUME_AT]);
}

#[test]
fn refuses_a_file_that_is_not_whole() {
    let b = made();
    assert_eq!(read(b"HZSOUND2"), Err(Error::Magic));
    assert!(matches!(
        read(&b[..b.len() - 1]),
        Err(Error::Parts(audio::Error::Cut(_)))
    ));
    assert_eq!(
        read(&[b.as_slice(), &[0]].concat()),
        Err(Error::Parts(audio::Error::After(1)))
    );
    let mut wrong = b;
    let at = wrong.len() - 4;
    wrong[at..].copy_from_slice(&9u32.to_le_bytes());
    assert_eq!(read(&wrong), Err(Error::Volume(9)));
}
