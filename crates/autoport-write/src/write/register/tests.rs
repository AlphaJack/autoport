//! The register reader, [`Reg::own`], [`Reg::piece`] and [`Identity`], on made-up registers
//! ([`Made`]).

use super::*;
use crate::write::s21build::register::merge;
use autoport_testkit::register as made_up;

#[test]
fn a_pack_s_own_records_out_as_the_piece_s21carloader_merges() {
    let stock = made_up::synthetic();
    let piece = made_up::fragment(0x33);
    let pack = merge(&stock, std::slice::from_ref(&piece)).unwrap();
    let (stock, pack) = (Reg::new(stock).unwrap(), Reg::new(pack).unwrap());
    let own = pack.own(&stock).unwrap();
    assert_eq!(
        (own.added.len(), own.changed.len(), own.foreign.len()),
        (1, 0, 0)
    );
    assert_eq!(pack.piece(&own.added).unwrap(), piece);
    assert_eq!(stock.own(&stock).unwrap(), Own::default());
}

/// Types of the made-up registers' blocks and structures.
const RECORD_LIST: u32 = 0x0000_1157;
const SUB: u32 = 0x0000_5ab0;
const IN: u32 = 0x0000_1a51;
const TXT: u32 = 0x0000_7e57;
const HASHES: u32 = 0x0000_4a54;
const OUTER: u32 = 0x0000_0e7e;
const WORDS: u32 = 0x0000_3030;
const SHARED: u32 = 0x0000_5101;
const KIT: u32 = 0x0000_5102;
const REF: u32 = 0x0000_5103;
const LABEL: u32 = 0x0000_5104;
const UNNAMED: u32 = 0x0000_5105;
const FOREIGN: u32 = 0x0000_5106;
/// A scalar list kind of 4-byte elements.
const U32S: u32 = 0x14;

/// A made-up register's writer: blocks of one type each, laid out after the head in the order
/// first written to (the root's and its record list's first), then the block table, the
/// structure table and the field rows.
#[derive(Debug, Default)]
struct Made {
    blocks: Vec<(u32, Vec<u8>)>,
    structs: Vec<(u32, u32, Vec<[u32; 4]>)>,
    recs: Vec<u64>,
}

/// A block pointer to `at` of block `block`.
fn pointer(block: usize, at: usize) -> u64 {
    u64::try_from(block + 1).unwrap() | (u64::try_from(at).unwrap() << BLOCK_BITS)
}

fn base(at: usize) -> u64 {
    BASE + u64::try_from(at).unwrap()
}

impl Made {
    fn new() -> Self {
        Self {
            blocks: vec![(ROOT, vec![0; 0x40]), (RECORD_LIST, Vec::new())],
            ..Self::default()
        }
    }

    /// Structure `hash` of `size` bytes with `fields` (hash, offset, kind, extra).
    fn structure(&mut self, hash: u32, size: u32, fields: &[[u32; 4]]) {
        self.structs.push((hash, size, fields.to_vec()));
    }

    /// `bytes` at the end of the block of type `ty` (made when new), 8-aligned: a pointer to
    /// them.
    fn put(&mut self, ty: u32, bytes: &[u8]) -> u64 {
        let block = if let Some(b) = self.blocks.iter().position(|(t, _)| *t == ty) {
            b
        } else {
            self.blocks.push((ty, Vec::new()));
            self.blocks.len() - 1
        };
        let data = &mut self.blocks[block].1;
        data.resize(data.len().next_multiple_of(W64), 0);
        let at = data.len();
        data.extend_from_slice(bytes);
        pointer(block, at)
    }

    /// A record of structure `ty`, listed in the root: a pointer to it.
    fn record(&mut self, ty: u32, bytes: &[u8]) -> u64 {
        let p = self.put(ty, bytes);
        self.recs.push(p);
        p
    }

    fn bytes(&self) -> Vec<u8> {
        let mut blocks = self.blocks.clone();
        let count = u32::try_from(self.recs.len()).unwrap();
        put32(&mut blocks[0].1, ROOT_COUNT, count).unwrap();
        put64(&mut blocks[0].1, ROOT_LIST, pointer(1, 0)).unwrap();
        blocks[1].1 = self.recs.iter().flat_map(|r| r.to_le_bytes()).collect();
        let mut d = vec![0u8; HEAD];
        let mut rows = Vec::new();
        for (ty, b) in &blocks {
            d.resize(d.len().next_multiple_of(ALIGN), 0);
            rows.push((*ty, b.len(), d.len()));
            d.extend_from_slice(b);
        }
        d.resize(d.len().next_multiple_of(ALIGN), 0);
        let table = base(d.len());
        put64(&mut d, BLOCK_TABLE, table).unwrap();
        let n = u16::try_from(rows.len()).unwrap();
        d[BLOCK_COUNT..BLOCK_COUNT + 2].copy_from_slice(&n.to_le_bytes());
        for (ty, size, at) in rows {
            let row = d.len();
            d.resize(row + BLOCK_ROW, 0);
            put32(&mut d, row, ty).unwrap();
            put32(&mut d, row + BLOCK_SIZE, u32::try_from(size).unwrap()).unwrap();
            put64(&mut d, row + BLOCK_AT, base(at)).unwrap();
        }
        let table = d.len();
        let structs = base(table);
        put64(&mut d, STRUCT_TABLE, structs).unwrap();
        let n = u16::try_from(self.structs.len()).unwrap();
        d[STRUCT_COUNT..STRUCT_COUNT + 2].copy_from_slice(&n.to_le_bytes());
        let fields_at = table + STRUCT_ROW * self.structs.len();
        d.resize(fields_at, 0);
        let mut field_rows = Vec::new();
        for (k, (hash, size, fields)) in self.structs.iter().enumerate() {
            let row = table + STRUCT_ROW * k;
            put32(&mut d, row, *hash).unwrap();
            let first = fields_at + FIELD_ROW * field_rows.len();
            put64(&mut d, row + STRUCT_FIELDS, base(first)).unwrap();
            put32(&mut d, row + STRUCT_SIZE, *size).unwrap();
            let n = u32::try_from(fields.len()).unwrap();
            put32(&mut d, row + STRUCT_COUNTS, n << HIGH_HALF).unwrap();
            field_rows.extend(fields.iter().copied());
        }
        for f in field_rows {
            for w in f {
                d.extend_from_slice(&w.to_le_bytes());
            }
        }
        // a structure with no fields still points into the register
        d.extend_from_slice(&[0; FIELD_ROW]);
        d
    }
}

/// `size` bytes with `words` (offset, bytes) in them.
fn rec(size: usize, words: &[(usize, &[u8])]) -> Vec<u8> {
    let mut b = vec![0; size];
    for (at, w) in words {
        b[*at..*at + w.len()].copy_from_slice(w);
    }
    b
}

fn name(n: &str) -> [u8; 4] {
    h32(n).to_le_bytes()
}

/// The layouts of the made-up structures. The car: its name, a handling name, the files it
/// loads (a list of names), its name as text, a 64-bit name, a structure pointed to and one
/// inside. A shared record with a short list of words; a kit naming a handling and holding a
/// list of structures; a record naming the kit, with a list of lists of names; a label with a
/// text; a record with no name.
fn layouts(m: &mut Made) {
    let named = [NAME_FIELD, 0, HASH32, 0];
    m.structure(
        CAR,
        0x40,
        &[
            named,
            [0x1001, 4, HASH32, 0],
            [ELEMENT, 0, HASH32, 0],
            [0x1002, 8, LIST, 0],
            [0x1003, 0x18, TEXT, 0],
            [0x1004, 0x20, HASH64, 0],
            [0x1005, 0x28, POINTED, 0],
            [0x1006, 0x30, INSIDE, IN],
        ],
    );
    m.structure(SUB, 0x10, &[[0x2001, 0, HASH32, 0]]);
    m.structure(IN, 0x10, &[[0x3001, 0, HASH32, 0], [0x3002, 8, HASH64, 0]]);
    m.structure(
        SHARED,
        0x20,
        &[named, [ELEMENT, 0, U32S, 0], [0x4001, 8, SHORT_LISTS[0], 0]],
    );
    m.structure(
        KIT,
        0x20,
        &[
            named,
            [0x5001, 4, HASH32, 0],
            [ELEMENT, 0, INSIDE, IN],
            [0x5002, 8, LIST, 0],
        ],
    );
    m.structure(
        REF,
        0x20,
        &[
            named,
            [0x6001, 4, HASH32, 0],
            [ELEMENT, 0, HASH32, 0],
            [ELEMENT, 0, LIST, 0],
            [0x6002, 8, LIST, 0],
        ],
    );
    m.structure(LABEL, 0x10, &[named, [0x7001, 8, TEXT, 0]]);
    m.structure(UNNAMED, 0x10, &[[0x8001, 0, HASH32, 0]]);
}

/// The donor of the made-up car.
const DONOR: &str = "fast";
/// The files the donor's car record loads.
const LOADS: &[&str] = &["vehicleinfostr", "hullinfo", "handlinginfo"];

/// The donor's car record, loading `files`: a pointer to its name text.
fn car(m: &mut Made, files: &[&str]) -> u64 {
    let loads: Vec<u8> = files
        .iter()
        .flat_map(|f| name(&format!("{DONOR}/{f}")))
        .collect();
    let list = m.put(HASHES, &loads);
    let text = m.put(TXT, b"fast\0\0\0\0");
    let sub = m.put(SUB, &rec(0x10, &[(0, &name("fast/lights"))]));
    let count = u32::try_from(files.len()).unwrap();
    m.record(
        CAR,
        &rec(
            0x40,
            &[
                (0, &name("fast_info")),
                (4, &name(DONOR)),
                (8, &count.to_le_bytes()),
                (0x10, &list.to_le_bytes()),
                (0x18, &text.to_le_bytes()),
                (0x20, &h64(DONOR).to_le_bytes()),
                (0x28, &sub.to_le_bytes()),
                (0x30, &0x1234u32.to_le_bytes()),
            ],
        ),
    );
    text
}

/// What a made-up `vehicleinfo` holds besides the records both it and the game's register have
/// (a shared record, a kit named `kit` naming the donor's handling, a record naming the kit).
#[derive(Debug, Clone, Copy)]
struct Spec {
    /// The car's record and the files it loads.
    car: Option<&'static [&'static str]>,
    kit: &'static str,
    /// A label sharing the car's name text.
    label: bool,
    /// A record with no name, naming the donor's handling.
    unnamed: bool,
}

const CAR_SPEC: Spec = Spec {
    car: Some(LOADS),
    kit: "fast_kit",
    label: false,
    unnamed: false,
};

/// The made-up `vehicleinfo` of `spec` (`info`), or the game's register it is checked against.
fn register(spec: Spec, info: bool) -> Vec<u8> {
    let mut m = Made::new();
    layouts(&mut m);
    let text = match spec.car.filter(|_| info) {
        Some(files) => car(&mut m, files),
        None => m.put(TXT, b"fast\0\0\0\0"),
    };
    let words = m.put(WORDS, &[1, 0, 0, 0, 2, 0, 0, 0]);
    m.record(
        SHARED,
        &rec(
            0x20,
            &[
                (0, &name("common")),
                (8, &words.to_le_bytes()),
                (0x10, &2u16.to_le_bytes()),
            ],
        ),
    );
    let ins = m.put(
        IN,
        &rec(
            0x20,
            &[(0, &0x51u32.to_le_bytes()), (0x10, &0x52u32.to_le_bytes())],
        ),
    );
    m.record(
        KIT,
        &rec(
            0x20,
            &[
                (0, &name(spec.kit)),
                (4, &name(DONOR)),
                (8, &2u32.to_le_bytes()),
                (0x10, &ins.to_le_bytes()),
            ],
        ),
    );
    let inner = m.put(HASHES, &[0xaa, 0, 0, 0, 0xbb, 0, 0, 0]);
    let outer = m.put(
        OUTER,
        &rec(16, &[(0, &2u32.to_le_bytes()), (8, &inner.to_le_bytes())]),
    );
    m.record(
        REF,
        &rec(
            0x20,
            &[
                (0, &name("fast_ref")),
                (4, &name(spec.kit)),
                (8, &1u32.to_le_bytes()),
                (0x10, &outer.to_le_bytes()),
            ],
        ),
    );
    if spec.label {
        let at: &[(usize, &[u8])] = &[(0, &name("fast_label")), (8, &text.to_le_bytes())];
        m.record(LABEL, &rec(0x10, at));
    }
    if spec.unnamed {
        m.record(UNNAMED, &rec(0x10, &[(0, &name(DONOR))]));
    }
    m.bytes()
}

/// The made-up car of `spec` named `new` over the donor, checked against the game's register.
fn identity(spec: Spec, new: &str, handling: HandlingRow) -> Result<Identity, Error> {
    let stock = Reg::new(register(spec, false))?;
    let car = Renaming {
        donor: DONOR,
        name: new,
    };
    Identity::new(&register(spec, true), &stock, car, handling)
}

/// The 32-bit word at `at` of record `k` of `d`.
fn word(d: &[u8], k: usize, at: usize) -> u32 {
    let reg = Reg::new(d).unwrap();
    u32_at(d, reg.recs[k].at + at).unwrap()
}

/// A new car over the donor's records: the car, the kit naming the donor's handling and the
/// record naming the kit become its own, under new names, with the car's files, 64-bit name
/// and text renamed; the shared record stays the game's. The donor's handling stays named
/// unless the car has its own row.
#[test]
fn a_new_car_s_records_get_names_of_their_own() {
    let made = identity(CAR_SPEC, "mine", HandlingRow::Donor).unwrap();
    assert_eq!(made.counts, (3, 1, 10));
    let before = ["fast_info", "fast_kit", "fast_ref"].map(h32);
    assert_eq!(
        made.renamed.keys().copied().collect::<BTreeSet<_>>(),
        BTreeSet::from(before)
    );
    for old in before {
        assert_eq!(made.renamed[&old], format!("mine_{old:08x}"));
    }
    let new = |old: &str| h32(&made.renamed[&h32(old)]);
    let names: Vec<u32> = Reg::new(made.info.as_slice())
        .unwrap()
        .recs
        .iter()
        .map(|r| r.name)
        .collect();
    assert_eq!(
        names,
        [
            new("fast_info"),
            h32("common"),
            new("fast_kit"),
            new("fast_ref")
        ]
    );
    // the record naming the kit names its new name; the donor's handling is still named
    assert_eq!(word(&made.info, 3, 4), new("fast_kit"));
    assert_eq!(word(&made.info, 0, 4), h32(DONOR));
    assert_eq!(word(&made.info, 2, 4), h32(DONOR));
    assert!(made.info.windows(5).any(|w| w == b"mine\0"));
    assert!(!made.info.windows(5).any(|w| w == b"fast\0"));
    let h64s = made
        .info
        .windows(8)
        .filter(|w| *w == h64("mine").to_le_bytes());
    assert_eq!(h64s.count(), 1);
    // its own records as a piece: three of them
    assert_eq!(made.register.records.len(), 3);
    // with a handling row of its own, its records name that
    let own = identity(CAR_SPEC, "mine", HandlingRow::Own).unwrap();
    assert_eq!(own.counts, (3, 1, 12));
    assert_eq!(word(&own.info, 0, 4), h32("mine"));
    assert_eq!(word(&own.info, 2, 4), h32("mine"));
}

/// A new car is refused, with the reason, when the donor has no car record, one of its records
/// has the donor's name, the name is the game's already or longer than the donor's, the car
/// record does not load its files, a record of its own keeps the game's name, or a record it
/// shares changes.
#[test]
fn a_new_car_that_can_t_be_made_is_refused() {
    let cases = [
        (
            Spec {
                car: None,
                ..CAR_SPEC
            },
            "mine",
            Error::NoCar,
        ),
        (
            Spec {
                kit: DONOR,
                ..CAR_SPEC
            },
            "mine",
            Error::DonorNamed,
        ),
        (CAR_SPEC, "common", Error::NameUsed("common".into())),
        (CAR_SPEC, "longer", Error::NameTooLong),
        (
            Spec {
                car: Some(&["vehicleinfostr", "handlinginfo"]),
                ..CAR_SPEC
            },
            "mine",
            Error::NotLoaded("hullinfo"),
        ),
        (
            Spec {
                unnamed: true,
                ..CAR_SPEC
            },
            "mine",
            Error::GameName,
        ),
        (
            Spec {
                label: true,
                ..CAR_SPEC
            },
            "mine",
            Error::SharedChanged,
        ),
    ];
    for (spec, new, error) in cases {
        let e = identity(spec, new, HandlingRow::Donor).unwrap_err();
        assert_eq!(e, error, "{spec:?} {new}");
    }
    assert_eq!(
        Error::NameUsed("common".into()).to_string(),
        "the name common is already used in the game: pick another"
    );
    assert_eq!(
        Error::NotLoaded("hullinfo").to_string(),
        "the donor's record does not load its own hullinfo: pick another donor"
    );
}

/// A pack's register against the game's: a named record that says otherwise is changed, an
/// unnamed one that says otherwise is added, one of a structure the game has no layout for is
/// foreign; one that says the same is none of them. The changed record goes in a piece with
/// what it points to.
#[test]
fn a_pack_s_records_are_added_changed_or_foreign() {
    let records = |m: &mut Made, mark: u32| {
        layouts(m);
        m.record(SHARED, &rec(0x20, &[(0, &name("common"))]));
        let ins = m.put(IN, &rec(0x20, &[(0, &mark.to_le_bytes())]));
        let kit: &[(usize, &[u8])] = &[
            (0, &name("kit")),
            (8, &2u32.to_le_bytes()),
            (0x10, &ins.to_le_bytes()),
        ];
        m.record(KIT, &rec(0x20, kit));
        m.record(UNNAMED, &rec(0x10, &[(0, &mark.to_le_bytes())]));
    };
    let mut stock = Made::new();
    records(&mut stock, 1);
    let mut pack = Made::new();
    records(&mut pack, 2);
    pack.structure(FOREIGN, 0x10, &[[NAME_FIELD, 0, HASH32, 0]]);
    pack.record(FOREIGN, &rec(0x10, &[(0, &name("alien"))]));
    let (stock, pack) = (stock.bytes(), pack.bytes());
    let (stock, pack) = (Reg::new(stock).unwrap(), Reg::new(pack).unwrap());
    let own = pack.own(&stock).unwrap();
    let types = |r: &[Rec]| r.iter().map(|r| r.ty).collect::<Vec<_>>();
    assert_eq!(types(&own.added), [UNNAMED]);
    assert_eq!(types(&own.changed), [KIT]);
    assert_eq!(types(&own.foreign), [FOREIGN]);
    let piece = pack.piece(&own.changed).unwrap();
    // two blocks (the kit, its structures), one record, one pointer to fix
    let counts = (piece.blocks.len(), piece.records.len(), piece.fixes.len());
    assert_eq!(counts, (2, 1, 1));
}

/// A register that is not laid out as expected does not read: too short, no block table, no
/// root, a record outside its blocks.
#[test]
fn a_register_not_laid_out_as_expected_does_not_read() {
    assert_eq!(Reg::new(vec![0; HEAD - 1]).unwrap_err(), Error::TooShort);
    assert_eq!(Reg::new(vec![0; HEAD]).unwrap_err(), Error::Unlaid);
    let mut d = Made::new().bytes();
    let table = usize::try_from(u64_at(&d, BLOCK_TABLE).unwrap() - BASE).unwrap();
    put32(&mut d, table, 0).unwrap();
    assert_eq!(Reg::new(d).unwrap_err(), Error::NoRoot);
    let mut m = Made::new();
    m.recs.push(pointer(40, 0));
    assert_eq!(Reg::new(m.bytes()).unwrap_err(), Error::Outside);
    assert_eq!(
        u32_at(&[0; 3], 0).map_err(Error::from),
        Err(Error::CutShort)
    );
    assert_eq!(u16_at(&[1, 2], 0), Ok(0x0201));
    // past the end: an error, nothing written
    let mut short = [0u8; 4];
    assert_eq!(
        put64(&mut short, 0, u64::MAX).map_err(Error::from),
        Err(Error::CutShort)
    );
    assert_eq!(short, [0; 4]);
}

/// Records whose lists are not as their layout says can't be copied out: a list with no
/// element kind, of structures in a block of another type, of an unknown kind or past the
/// register's end; a record of a structure with no layout.
#[test]
fn records_with_lists_unlike_their_layout_are_not_copied_out() {
    let piece = |ty: u32, fields: &[[u32; 4]], to: (u32, u32)| {
        let mut m = Made::new();
        m.structure(ty, 0x10, fields);
        let (block, count) = to;
        let list = m.put(block, &[0; 0x10]);
        m.record(
            ty,
            &rec(0x10, &[(0, &count.to_le_bytes()), (8, &list.to_le_bytes())]),
        );
        let reg = Reg::new(m.bytes()).unwrap();
        reg.piece(&reg.recs).unwrap_err()
    };
    let list = [0x9001, 0, LIST, 0];
    assert_eq!(piece(0x9100, &[list], (WORDS, 1)), Error::ListElement);
    let of_in = [ELEMENT, 0, INSIDE, IN];
    assert_eq!(
        piece(0x9200, &[of_in, list], (WORDS, 1)),
        Error::ListInOtherBlock
    );
    let unknown = [ELEMENT, 0, 0x99, 0];
    let e = piece(0x9300, &[unknown, list], (WORDS, 1));
    assert_eq!(e, Error::ListKind(0x99));
    assert_eq!(e.to_string(), "a register list of an unknown kind (99)");
    let words = [ELEMENT, 0, U32S, 0];
    assert_eq!(
        piece(0x9400, &[words, list], (WORDS, 1 << 20)),
        Error::PiecePastEnd
    );
    let mut m = Made::new();
    m.record(0x9500, &[0; 0x10]);
    let reg = Reg::new(m.bytes()).unwrap();
    let e = reg.piece(&reg.recs).unwrap_err();
    assert_eq!(e, Error::NoStructure(0x9500));
    assert_eq!(e.to_string(), "a register has no structure 00009500");
    assert_eq!(scalar_size(0x34), Ok(VECTOR));
}
