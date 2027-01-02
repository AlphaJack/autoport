use super::*;
use autoport_ir::ir::s21::APPEND_MAGIC;
use autoport_read::read::formats::s21::append;

const MODEL: u64 = 0xfdd5_73ab_679c_0cc6;
pub(crate) const HEAD: u32 = 0x6b56_6513;
const TAIL: u32 = 0x5e03_6f5c;
/// The rest of a fragment after its fix-ups: one appended array of one pointer (to block 11), as
/// s21 cars'.
const REST: [u32; 10] = [5, 0x28, 8, 1, 0, 0, 1, 0, 11, 0];

/// A synthetic models fragment: the model item (block 3), its points (block 11, `after` bytes
/// after them) and one lamp group (block 12) with a slot per lamp `(code, first, count)`.
pub(crate) fn fragment(points: &[[f32; 4]], lamps: &[(u32, u16, u16)], after: usize) -> Vec<u8> {
    let n = u32::try_from(points.len()).unwrap();
    let mut item = vec![0u8; ITEM];
    item[ITEM_MODEL..ITEM_MODEL + 8].copy_from_slice(&MODEL.to_le_bytes());
    item[POINTS_AT..POINTS_AT + 4].copy_from_slice(&n.to_le_bytes());
    item[POINTS_AT + 4..POINTS_AT + 8].copy_from_slice(&n.to_le_bytes());
    item[GROUPS_AT..GROUPS_AT + 4].copy_from_slice(&1u32.to_le_bytes());
    item[GROUPS_AT + 4..GROUPS_AT + 8].copy_from_slice(&2u32.to_le_bytes());
    let mut pts: Vec<u8> = points
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    pts.resize(pts.len() + after, 0xee);
    let mut group = vec![FREE; SLOTS];
    group.resize(GROUP, 0);
    for (s, (code, first, count)) in lamps.iter().enumerate() {
        group[s] = 0x11 + u8::try_from(s).unwrap();
        let at = SLOTS + s * SLOT;
        group[at..at + 4].copy_from_slice(&code.to_le_bytes());
        group[at + 8..at + 10].copy_from_slice(&first.to_le_bytes());
        group[at + 10..at + 12].copy_from_slice(&count.to_le_bytes());
    }
    let mut f = APPEND_MAGIC.to_vec();
    for w in [3u32, 2, 1, 0] {
        f.extend(w.to_le_bytes());
    }
    for (block, bytes) in [(3u32, &item), (11, &pts), (12, &group)] {
        f.extend(block.to_le_bytes());
        f.extend(u32::try_from(bytes.len()).unwrap().to_le_bytes());
        f.extend(bytes);
    }
    for w in [3u32, 0x78, 11, 0, 3, 0xa8, 12, 0].into_iter().chain(REST) {
        f.extend(w.to_le_bytes());
    }
    f
}

/// `glow` applied to the fragment `f`, decoded, and the result encoded.
fn run(f: &[u8], glow: &Glow) -> Result<Option<Vec<u8>>, Refused> {
    let got = apply(&append(f).unwrap(), glow)?;
    Ok(got.map(|a| a.encode()))
}

pub(crate) fn glow(points: Vec<[f32; 4]>, bars: Vec<Bar>) -> Glow {
    Glow {
        model: MODEL,
        points,
        bars,
    }
}

pub(crate) const fn bar(lamp: u32, first: u16, count: u16) -> Bar {
    Bar { lamp, first, count }
}

pub(crate) const OWN: [[f32; 4]; 2] = [[0.13, -1.7, 0.25, 0.5], [-0.13, -1.7, 0.25, 0.5]];
pub(crate) const ADDED: [[f32; 4]; 3] = [
    [1.0, 2.0, 3.0, 0.0],
    [1.0, 2.0, 3.0, 0.5],
    [1.0, 2.0, 3.0, 1.0],
];

/// The added points go after the item's own, which end their part; each bar's lamp takes its
/// range among them; a lamp no bar names keeps its own.
#[test]
fn points_go_after_the_item_s_own_and_bars_point_at_them() {
    let stock = fragment(&OWN, &[(HEAD, 0, 1), (TAIL, 1, 1)], 0);
    let g = glow(ADDED.to_vec(), vec![bar(TAIL, 1, 2)]);
    let got = run(&stock, &g).unwrap().unwrap();
    let all: Vec<[f32; 4]> = OWN.iter().chain(&ADDED).copied().collect();
    let want = fragment(&all, &[(HEAD, 0, 1), (TAIL, 3, 2)], 0);
    assert_eq!(got, want);
    let other = Glow { model: 1, ..g };
    assert_eq!(run(&stock, &other).unwrap(), None);
}

/// Points that do not end their part are copied to its end at the same alignment, and the
/// item's reference follows them; the bytes after them and the rest stay as they are.
#[test]
fn points_inside_their_part_move_to_its_end() {
    let stock = fragment(&OWN, &[(HEAD, 0, 2)], 4);
    let g = glow(ADDED[..1].to_vec(), vec![bar(HEAD, 0, 1)]);
    let got = run(&stock, &g).unwrap().unwrap();
    let fr = append(&got).unwrap();
    let points = &fr.parts[1].bytes;
    let own = OWN.len() * POINT;
    // 32 own bytes and 4 after them, padded to 48, then the three points
    assert_eq!(points.len(), 48 + 3 * POINT);
    let own_bytes: Vec<u8> = OWN.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
    assert_eq!(&points[48..48 + own], own_bytes);
    assert_eq!(&points[..own], own_bytes);
    assert_eq!(&points[own..own + 4], &[0xee; 4]);
    assert_eq!(fr.fixes[0].to.at, 48);
    assert_eq!(u32_at(&fr.parts[0].bytes, POINTS_AT).unwrap(), 3);
    assert_eq!(u16_at(&fr.parts[2].bytes, SLOTS + SLOT_RANGE).unwrap(), 2);
    let rest: Vec<u8> = REST.iter().flat_map(|w| w.to_le_bytes()).collect();
    assert!(got.ends_with(&rest));
}

#[test]
fn what_valet_refuses_leaves_the_fragment_alone() {
    let stock = fragment(&OWN, &[(HEAD, 0, 1), (TAIL, 1, 2)], 0);
    let added = || ADDED.to_vec();
    let refused = |g: &Glow| run(&stock, g).unwrap_err();
    assert_eq!(
        refused(&glow(added(), vec![bar(7, 0, 1)])),
        Refused::NoSlot(7)
    );
    assert_eq!(
        refused(&glow(added(), vec![bar(TAIL, 0, 1)])),
        Refused::PastPoints(TAIL)
    );
    let many = vec![[0.0; 4]; MOST_POINTS - 1];
    assert_eq!(
        refused(&glow(many, vec![bar(HEAD, 0, 1)])),
        Refused::TooMany(MOST_POINTS + 1)
    );
    let none = fragment(&[], &[(HEAD, 0, 0)], 0);
    assert_eq!(
        run(&none, &glow(added(), vec![bar(HEAD, 0, 1)])).unwrap_err(),
        Refused::Points {
            count: 0,
            capacity: 0
        }
    );
    assert!(Refused::NoSlot(7).to_string().contains("00000007"));
}
