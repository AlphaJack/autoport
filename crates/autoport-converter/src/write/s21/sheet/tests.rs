//! A donor's rows out of a made-up class sheet ([`made`]) as the piece s21build adds to the
//! compact class's sheet, and the sheets and rows that are refused.

use super::*;
use autoport_write::write::register::Error;

/// The parts of the made-up sheets, by block: the cars, the models, the car row's two lists,
/// the detail levels, their model names, the bytes, the sub-lists and their part, the wide rows,
/// the light points and the record list.
const PARTS: [u32; 12] = [
    CAR,
    MODEL,
    CAR_LISTS[0].2,
    CAR_LISTS[1].2,
    LODS.2,
    KEYS,
    BYTES.2,
    SUBS.2,
    SUB_PART,
    WIDE.2,
    LIGHTS.2,
    RECORDS,
];

/// A pointer to `at` of block `block`.
fn ptr(block: usize, at: usize) -> u64 {
    u64::try_from(block + 1).unwrap() | (u64::try_from(at).unwrap() << BLOCK_BITS)
}

/// A sheet of `parts` (type, block).
fn made(parts: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut d = MAGIC.to_vec();
    d.resize(ROWS, 0);
    for (k, (ty, b)) in parts.iter().enumerate() {
        d.extend_from_slice(&ty.to_le_bytes());
        d.extend_from_slice(&le32(b.len()));
        let fill = if k + 1 < parts.len() { FILL } else { END };
        d.extend_from_slice(&fill.to_le_bytes());
    }
    for (_, b) in parts {
        d.resize(d.len().next_multiple_of(ALIGN), 0);
        d.extend_from_slice(b);
    }
    d.resize(d.len().next_multiple_of(ALIGN), 0);
    d
}

/// A car row named `car` with list number `id`, its two lists empty.
fn car_row(car: &str, id: u32) -> Vec<u8> {
    let mut r = vec![0; CAR_ROW];
    put64(&mut r, NAME, h64(car)).unwrap();
    put32(&mut r, LIST_ON, 1).unwrap();
    put32(&mut r, LIST_ID, id).unwrap();
    r
}

/// The light points of the donor.
const LIGHT_POINTS: [f32; 4] = [1.3, 2.6, -0.7, 0.5];

/// The blocks of a sheet with the donor `fast`: its car row (list number 77, its two lists
/// filled) and model row (one detail level naming its three models, bytes, a sub-list, a wide
/// row and light points).
fn donor_blocks() -> Vec<Vec<u8>> {
    let mut car = car_row("fast", 77);
    for (k, (count, at, _, _)) in CAR_LISTS.iter().enumerate() {
        put32(&mut car, *count, u32::try_from(k + 1).unwrap()).unwrap();
        put64(&mut car, *at, ptr(2 + k, 0)).unwrap();
    }
    let mut model = vec![0; MODEL_ROW];
    put64(&mut model, NAME, h64("fast")).unwrap();
    for (count, at, n, block) in [
        (LODS.0, LODS.1, 1, 4),
        (BYTES.0, BYTES.1, 4, 6),
        (SUBS.0, SUBS.1, 1, 7),
        (WIDE.0, WIDE.1, 1, 9),
        (LIGHTS.0, LIGHTS.1, 1, 10),
    ] {
        put32(&mut model, count, n).unwrap();
        put64(&mut model, at, ptr(block, 0)).unwrap();
    }
    let mut lod = vec![0; LODS.3];
    put32(&mut lod, LOD_COUNT, 3).unwrap();
    put64(&mut lod, LOD_KEYS, ptr(5, 0)).unwrap();
    let keys: Vec<u8> = SUFFIXES
        .iter()
        .flat_map(|s| h64(&format!("fast{s}")).to_le_bytes())
        .collect();
    let mut subs = vec![0; SUBS.3];
    put32(&mut subs, 0, 3).unwrap();
    put64(&mut subs, SUB_AT, ptr(8, 0)).unwrap();
    let lights: Vec<u8> = LIGHT_POINTS.iter().flat_map(|v| v.to_le_bytes()).collect();
    vec![
        car,
        model,
        vec![0x1c; CAR_LISTS[0].3],
        vec![0x13; 2 * CAR_LISTS[1].3],
        lod,
        keys,
        vec![0x11; 4],
        subs,
        vec![1; 3],
        vec![0x10; WIDE.3],
        lights,
        vec![0; 8],
    ]
}

/// A sheet of `blocks` in the order of [`PARTS`].
fn sheet_of(blocks: Vec<Vec<u8>>) -> Sheet {
    let parts: Vec<(u32, Vec<u8>)> = PARTS.into_iter().zip(blocks).collect();
    Sheet::new(&made(&parts)).unwrap()
}

/// The compact class's sheet: `blista2` (list number 5) and another car with list number 6.
fn compact() -> Sheet {
    let mut blocks = vec![vec![0; 8]; PARTS.len()];
    blocks[0] = [car_row(FALLBACK, 5), car_row("other", 6)].concat();
    blocks[1] = vec![0; MODEL_ROW];
    sheet_of(blocks)
}

const MINE: Renaming<'static> = Renaming {
    donor: "fast",
    name: "mine",
};

/// A piece read back: its parts by block, its pointers to fix, and its items (block, offset).
struct Read {
    parts: BTreeMap<u32, Vec<u8>>,
    fixes: Vec<[u32; 4]>,
    items: Vec<(u32, u32)>,
}

fn word(b: &[u8], at: &mut usize) -> u32 {
    let w = u32_at(b, *at).unwrap();
    *at += 4;
    w
}

fn read(piece: &[u8]) -> Read {
    assert_eq!(&piece[..8], PIECE_MAGIC);
    let mut at = 8;
    let [parts, fixes, one, zero] = [(); 4].map(|()| word(piece, &mut at));
    assert_eq!((one, zero), (1, 0));
    let mut out = Read {
        parts: BTreeMap::new(),
        fixes: Vec::new(),
        items: Vec::new(),
    };
    for _ in 0..parts {
        let (b, len) = (word(piece, &mut at), word(piece, &mut at));
        let len = usize::try_from(len).unwrap();
        out.parts.insert(b, piece[at..at + len].to_vec());
        at += len;
    }
    for _ in 0..fixes {
        out.fixes.push([(); 4].map(|()| word(piece, &mut at)));
    }
    let head = [(); 4].map(|()| word(piece, &mut at));
    let records = u32::try_from(PARTS.len() - 1).unwrap();
    assert_eq!(head[..3], [records, RECORD_SIZE, RECORD_WORD]);
    at += KEY * usize::try_from(head[3]).unwrap();
    for _ in 0..head[3] {
        let [one, zero, b, o] = [(); 4].map(|()| word(piece, &mut at));
        assert_eq!((one, zero), (1, 0));
        out.items.push((b, o));
    }
    assert_eq!(at, piece.len());
    out
}

/// The donor's car and model rows under the new name, each list they point to after them with
/// a pointer to fix; its models renamed in its detail level, its light points rounded to the
/// grain, and a list number the compact sheet lacks taken from `blista2`.
#[test]
fn the_donor_s_rows_come_out_under_the_new_name() {
    let sheet = sheet_of(donor_blocks());
    assert!(sheet.has("fast").unwrap());
    assert!(!sheet.has("mine").unwrap());
    let piece = read(&sheet.piece(&compact(), MINE, 4).unwrap());
    let blocks: Vec<u32> = piece.parts.keys().copied().collect();
    assert_eq!(blocks, (0..11).collect::<Vec<_>>());
    let car = &piece.parts[&0];
    assert_eq!(u64_at(car, NAME), Ok(h64("mine")));
    assert_eq!(u32_at(car, LIST_ID), Ok(5));
    for (_, at, _, _) in CAR_LISTS {
        assert_eq!(u64_at(car, at), Ok(0));
    }
    let model = &piece.parts[&1];
    assert_eq!(u64_at(model, NAME), Ok(h64("mine")));
    let keys: Vec<u64> = (0..3)
        .map(|k| u64_at(&piece.parts[&5], 8 * k).unwrap())
        .collect();
    let mine: Vec<u64> = SUFFIXES.iter().map(|s| h64(&format!("mine{s}"))).collect();
    assert_eq!(keys, mine);
    let lights: Vec<f32> = piece.parts[&10]
        .chunks(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(lights, [1.25, 2.5, -0.75, 0.5]);
    assert_eq!(piece.parts[&8], [1; 3]);
    // the car's two lists, then the detail levels, their names, the bytes, the sub-lists and
    // their part, the wide rows and the light points
    assert_eq!(piece.fixes.len(), 9);
    assert_eq!(
        piece.fixes[0],
        [0, CAR_LISTS[0].1.try_into().unwrap(), 2, 0]
    );
    assert_eq!(piece.items, [(0, 0), (1, 0)]);
}

/// A list number the compact sheet lists stays; a donor with no car row gives its model row
/// alone.
#[test]
fn a_listed_number_stays_and_a_model_row_comes_alone() {
    let mut blocks = donor_blocks();
    put32(&mut blocks[0], LIST_ID, 6).unwrap();
    let piece = read(&sheet_of(blocks).piece(&compact(), MINE, 4).unwrap());
    assert_eq!(u32_at(&piece.parts[&0], LIST_ID), Ok(6));
    let mut blocks = donor_blocks();
    blocks[0] = car_row("someone", 1);
    let piece = read(&sheet_of(blocks).piece(&compact(), MINE, 4).unwrap());
    assert_eq!(piece.parts.keys().min(), Some(&1));
    assert_eq!(piece.fixes.len(), 7);
    assert_eq!(piece.items, [(1, 0)]);
}

/// Sheets that are no `PSIN` file or are cut short do not read.
#[test]
fn a_sheet_that_is_not_one_does_not_read() {
    assert_eq!(Sheet::new(b"PSIN").unwrap_err(), Refused::NotSheet);
    assert_eq!(Sheet::new(&[0; SMALLEST]).unwrap_err(), Refused::NotSheet);
    let mut cut_short = made(&[(CAR, vec![0; CAR_ROW])]);
    cut_short.truncate(SMALLEST + 8);
    assert_eq!(
        Sheet::new(&cut_short).unwrap_err(),
        Refused::Register(Error::CutShort)
    );
}

/// A donor whose rows are not as expected is refused, with why: not in the sheet, a part this
/// port does not know, a model name not one of its three, a list pointing into another part, a
/// list number the compact sheet lacks with no `blista2` there, and a part the compact sheet has
/// twice (its models).
#[test]
fn a_donor_with_rows_unlike_the_port_s_is_refused() {
    let refused = |change: &dyn Fn(&mut Vec<Vec<u8>>), into: &Sheet, car: Renaming<'_>| {
        let mut blocks = donor_blocks();
        change(&mut blocks);
        sheet_of(blocks).piece(into, car, 4).unwrap_err()
    };
    let into = compact();
    let none = |_: &mut Vec<Vec<u8>>| {};
    let other = Renaming {
        donor: "other",
        name: "mine",
    };
    assert_eq!(
        refused(&none, &into, other),
        Refused::NotInSheet("other".into())
    );
    let unknown = |b: &mut Vec<Vec<u8>>| put64(&mut b[1], UNKNOWN[0], 1).unwrap();
    assert_eq!(refused(&unknown, &into, MINE), Refused::UnknownPart);
    let stranger = |b: &mut Vec<Vec<u8>>| put64(&mut b[5], 0, h64("stranger")).unwrap();
    assert_eq!(refused(&stranger, &into, MINE), Refused::ManyModels);
    let elsewhere = |b: &mut Vec<Vec<u8>>| put64(&mut b[1], BYTES.1, ptr(0, 0)).unwrap();
    assert_eq!(refused(&elsewhere, &into, MINE), Refused::DonorRow);
    let mut blocks = vec![vec![0; 8]; PARTS.len()];
    blocks[0] = car_row("other", 6);
    let no_fallback = sheet_of(blocks);
    assert_eq!(
        refused(&none, &no_fallback, MINE),
        Refused::NotCompact(FALLBACK.into())
    );
    let mut twice: Vec<(u32, Vec<u8>)> = PARTS.into_iter().map(|t| (t, vec![0; 8])).collect();
    twice[0].1 = car_row(FALLBACK, 5);
    twice.push((MODEL, vec![0; 8]));
    let twice = Sheet::new(&made(&twice)).unwrap();
    assert_eq!(refused(&none, &twice, MINE), Refused::NoPart(MODEL));
}
