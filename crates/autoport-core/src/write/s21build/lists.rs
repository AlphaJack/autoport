//! The lists every s21 car is in.
//!
//! The car list (`vehiclecontent`, a `PSIN` file) and the shared lists built from the cars' parts
//! (`S21PSIN1` fragments, XML tints, the `RBF0` rig set manager): s21build `vc.rs` (s21carloader
//! 1.3, MIT, Copyright (c) 2026 S21).
//!
//! A `PSIN` file: `"PSIN"`, its length (`u32` BE), a head of 16-byte block rows (size at 4, the
//! filler `0xAA..` at 8 while more follow), then the blocks at multiples of 16, then the rest
//! (`CHKS`). A list in a block is `{count: u32, capacity: u32, reference: u64}`; a reference is
//! `offset << 20 | block` (1-based); a text item is 16 bytes: inline (up to 15 bytes, the last byte
//! `0x80 | length`) or a reference and a length.

#![expect(
    clippy::many_single_char_names,
    reason = "the names s21build gives, so the port reads side by side with it"
)]

use vicerpf_core::hash::joaat;

use super::bytes::{
    ALIGN, Error, R, U32, U64, bytes_at, list_check, pad, put, rd32, rd64, rdn, span, u32_of, us,
};

const MAGIC: &[u8] = b"PSIN";
/// The file's length (`u32` BE) after the magic; the block rows from there.
const LENGTH_AT: usize = 4;
const ROWS_AT: usize = 8;
/// A block row: its size at 4, the filler at 8.
const ROW: usize = 16;
const ROW_SIZE: usize = 4;
const ROW_FILLER: usize = 8;
const FILLER: u64 = 0xAAAA_AAAA_AAAA_AAAA;
/// What pads the head before the first block, and what ends the rows when it follows one.
const HEAD_PAD: u8 = 0x70;
/// The checksum section: tag, its size (`u32` BE, 20), the file's length and the checksum.
const CHKS: &[u8] = b"CHKS";
const CHKS_SIZE: u32 = 20;

/// A reference's block bits and the offset's shift.
pub(super) const REF_BLOCK: u64 = 0xf_ffff;
pub(super) const REF_SHIFT: u32 = 20;
/// A list: count, capacity (`u32`), reference.
pub(super) const LIST_REF: usize = 2 * U32;
/// A text item: 16 bytes; inline when its last byte has [`INLINE`], the length in the low bits.
const TEXT: usize = 16;
const INLINE: u8 = 0x80;
const INLINE_MAX: usize = TEXT - 1;
const TEXT_LENGTH: usize = U64;

/// The car list's lists (s21build `vc.rs` `merge`): the cars (block 5 at 64), the lights and
/// sheets (block 2 at 32), the name hashes (block 1 at 8).
const CARS: (usize, usize) = (5, 64);
const LIGHTS: (usize, usize) = (2, 32);
const HASHES: (usize, usize) = (1, 8);

/// `S21PSIN1`: magic, block parts, fix-ups, appended arrays, moved arrays (`u32` each), then each.
pub(super) const FRAGMENT_MAGIC: &[u8] = b"S21PSIN1";
const FRAGMENT_HEAD: usize = 24;
/// A moved array's reference (`u64`), count and capacity (`u16`).
pub(super) const MOVED: usize = U64 + 2 * size_of::<u16>();

/// The rig set manager's magic and end marker.
const RIG_MAGIC: &[u8] = b"RBF0";
const RIG_END: [u8; 4] = [0xff; 4];

/// A `PSIN` file: its head, blocks and what follows them.
pub(super) struct Psin {
    pub(super) head: Vec<u8>,
    pub(super) blocks: Vec<Vec<u8>>,
    pub(super) rest: Vec<u8>,
}

fn be32(d: &[u8], at: usize) -> R<u32> {
    Ok(u32::from_be_bytes(bytes_at(d, at)?))
}

/// s21build `parse`.
pub(super) fn parse(d: &[u8]) -> R<Psin> {
    list_check(d.len() > ALIGN && d.starts_with(MAGIC), "not a PSIN file")?;
    let size = be32(d, LENGTH_AT)?;
    let size = us(size)?;
    list_check(size <= d.len(), "PSIN size")?;
    let mut at = ROWS_AT;
    let mut sizes = Vec::new();
    loop {
        sizes.push(rdn(d, at + ROW_SIZE)?);
        let filler = rd64(d, at + ROW_FILLER)?;
        at += ROW;
        if bytes_at::<U64>(d, at)? == [HEAD_PAD; U64] || filler != FILLER {
            break;
        }
    }
    let head = span(d, 0..at)?.to_vec();
    let mut blocks = Vec::new();
    for s in sizes {
        let start = at.next_multiple_of(ALIGN);
        list_check(start + s <= size, "PSIN block")?;
        blocks.push(span(d, start..start + s)?.to_vec());
        at = start + s;
    }
    Ok(Psin {
        head,
        blocks,
        rest: span(d, size..d.len())?.to_vec(),
    })
}

/// s21build `build`: the blocks' sizes in the head, the length and the checksum rewritten.
pub(super) fn build(p: &Psin) -> R<Vec<u8>> {
    let mut out = p.head.clone();
    for (k, b) in p.blocks.iter().enumerate() {
        put(
            &mut out,
            ROWS_AT + ROW * k + ROW_SIZE,
            &u32_of(b.len())?.to_le_bytes(),
        )?;
    }
    for (k, b) in p.blocks.iter().enumerate() {
        let n = out.len().next_multiple_of(ALIGN) - out.len();
        out.extend(std::iter::repeat_n(if k == 0 { HEAD_PAD } else { 0 }, n));
        out.extend(b);
    }
    pad(&mut out, ALIGN);
    let n = u32_of(out.len())?;
    put(&mut out, LENGTH_AT, &n.to_be_bytes())?;
    out.extend(&p.rest);
    let c = out
        .windows(CHKS.len())
        .rposition(|w| w == CHKS)
        .ok_or(Error::List("no CHKS"))?;
    let chks_size = be32(&out, c + CHKS.len())?;
    list_check(chks_size == CHKS_SIZE, "CHKS size")?;
    crate::write::gameconfig::checksum(&mut out);
    Ok(out)
}

/// The list at `o` of block `bi` (1-based): count, its block (0-based), its offset.
fn list(p: &Psin, (bi, o): (usize, usize)) -> R<(usize, usize, usize)> {
    let b = p.blocks.get(bi - 1).ok_or(Error::List("no such block"))?;
    let n = rdn(b, o)?;
    let q = rd64(b, o + LIST_REF)?;
    let block = us(q & REF_BLOCK)?
        .checked_sub(1)
        .ok_or(Error::List("a null list"))?;
    Ok((n, block, us(q >> REF_SHIFT)?))
}

/// The list's items of `size` bytes.
fn items(p: &Psin, at: (usize, usize), size: usize) -> R<Vec<Vec<u8>>> {
    let (n, tb, to) = list(p, at)?;
    let b = p.blocks.get(tb).ok_or(Error::List("no such block"))?;
    (0..n)
        .map(|i| Ok(span(b, to + size * i..to + size * (i + 1))?.to_vec()))
        .collect()
}

fn text(p: &Psin, raw: &[u8]) -> R<String> {
    let last = *raw.get(INLINE_MAX).ok_or(Error::Short { at: INLINE_MAX })?;
    if last >= INLINE {
        let n = usize::from(last & !INLINE);
        return Ok(String::from_utf8_lossy(span(raw, 0..n)?).into_owned());
    }
    let v = rd64(raw, 0)?;
    let l = usize::from(u16::from_le_bytes(bytes_at(raw, TEXT_LENGTH)?));
    let b = us(v & REF_BLOCK)?
        .checked_sub(1)
        .ok_or(Error::List("a null text"))?;
    let o = us(v >> REF_SHIFT)?;
    let block = p.blocks.get(b).ok_or(Error::List("no such block"))?;
    Ok(String::from_utf8_lossy(span(block, o..o + l)?).into_owned())
}

/// Puts the list's items and `new` at the end of its item block (s21build `grow`).
fn grow(p: &mut Psin, at: (usize, usize), size: usize, new: &[Vec<u8>]) -> R<()> {
    if new.is_empty() {
        return Ok(());
    }
    let (n, tb, _) = list(p, at)?;
    let old = items(p, at, size)?;
    let z = p.blocks.get_mut(tb).ok_or(Error::List("no such block"))?;
    pad(z, ALIGN);
    let start = z.len();
    for x in old.iter().chain(new) {
        z.extend(x);
    }
    let m = u32_of(n + new.len())?;
    let (bi, o) = at;
    let b = &mut p.blocks[bi - 1];
    put(b, o, &m.to_le_bytes())?;
    put(b, o + U32, &m.to_le_bytes())?;
    let r = u64::try_from(tb + 1).map_err(|_| Error::Size)?
        | u64::try_from(start).map_err(|_| Error::Size)? << REF_SHIFT;
    put(b, o + LIST_REF, &r.to_le_bytes())
}

/// An inline text item (s21build `inline`).
fn inline(s: &str) -> R<Vec<u8>> {
    let e = s.as_bytes();
    if e.is_empty() || e.len() > INLINE_MAX {
        return Err(Error::CarName(s.to_owned()));
    }
    let mut v = e.to_vec();
    v.resize(INLINE_MAX, 0);
    v.push(INLINE | u8::try_from(e.len()).map_err(|_| Error::Size)?);
    Ok(v)
}

fn texts(p: &Psin, at: (usize, usize)) -> R<Vec<String>> {
    items(p, at, TEXT)?.iter().map(|r| text(p, r)).collect()
}

/// The car list `data` with `cars` added; those it names already are left alone (s21build `vc.rs`
/// `merge`).
///
/// # Errors
/// Not the game's car list, or a name of more than 15 bytes.
pub fn merge(data: &[u8], cars: &[String]) -> R<Vec<u8>> {
    let mut p = parse(data)?;
    let have = texts(&p, CARS)?;
    let cars: Vec<&String> = cars.iter().filter(|c| !have.contains(c)).collect();
    if cars.is_empty() {
        return Ok(data.to_vec());
    }
    let lights = texts(&p, LIGHTS)?;
    let hashes: Vec<u32> = items(&p, HASHES, U32)?
        .iter()
        .map(|r| rd32(r, 0))
        .collect::<R<_>>()?;
    let a = cars.iter().map(|c| inline(c)).collect::<R<Vec<_>>>()?;
    let b = cars
        .iter()
        .filter(|c| !lights.contains(c))
        .map(|c| inline(c))
        .collect::<R<Vec<_>>>()?;
    let h: Vec<Vec<u8>> = cars
        .iter()
        .map(|c| joaat(c))
        .filter(|h| !hashes.contains(h))
        .map(|h| h.to_le_bytes().to_vec())
        .collect();
    grow(&mut p, CARS, TEXT, &a)?;
    grow(&mut p, LIGHTS, TEXT, &b)?;
    grow(&mut p, HASHES, U32, &h)?;
    build(&p)
}

/// The cars a car list names (s21build `names`).
///
/// # Errors
/// Not the game's car list.
pub fn names(data: &[u8]) -> R<Vec<String>> {
    texts(&parse(data)?, CARS)
}

/// `count` items of `size` bytes each.
#[derive(Clone, Copy)]
struct Items {
    size: usize,
    count: usize,
}

/// A fragment's reader: its bytes and where it is.
pub(super) struct Reader<'a> {
    pub(super) f: &'a [u8],
    pub(super) at: usize,
}

impl Reader<'_> {
    pub(super) fn u32(&mut self) -> R<usize> {
        let v = rdn(self.f, self.at)?;
        self.at += U32;
        Ok(v)
    }

    pub(super) fn words<const N: usize>(&mut self) -> R<[usize; N]> {
        let mut out = [0; N];
        for w in &mut out {
            *w = self.u32()?;
        }
        Ok(out)
    }

    pub(super) fn take(&mut self, n: usize) -> R<Vec<u8>> {
        let end = self.at.checked_add(n).ok_or(Error::Size)?;
        let b = span(self.f, self.at..end)
            .map_err(|_| Error::List("a fragment cut short"))?
            .to_vec();
        self.at = end;
        Ok(b)
    }

    /// The items, each followed by its fix-ups `{offset, block, offset in it}`.
    fn fixed_items(&mut self, items: Items, r: &impl Fn(usize, usize) -> R<u64>) -> R<Vec<u8>> {
        let Items { size, count: n } = items;
        let len = size.checked_mul(n).ok_or(Error::Size)?;
        let mut it = self.take(len)?;
        for i in 0..n {
            for _ in 0..self.u32()? {
                let o = self.u32()?;
                let tb = self.u32()?;
                let to = self.u32()?;
                let v = r(tb, to)?;
                put(&mut it, i * size + o, &v.to_le_bytes())?;
            }
        }
        Ok(it)
    }
}

/// A `PSIN` file with `S21PSIN1` fragments added (s21build `psin_append`).
///
/// Each fragment's block parts go at their blocks' ends, its arrays' items after their arrays
/// (which must end their blocks), and arrays it moves to their block's end with its items.
///
/// # Errors
/// Not a `PSIN` file, or a fragment that does not fit it.
pub fn psin_append(data: &[u8], frags: &[Vec<u8>]) -> R<Vec<u8>> {
    let mut p = parse(data)?;
    for f in frags {
        list_check(
            f.len() >= FRAGMENT_HEAD && f.starts_with(FRAGMENT_MAGIC),
            "not a PSIN fragment",
        )?;
        let mut rd = Reader {
            f,
            at: FRAGMENT_MAGIC.len(),
        };
        let [nb, nf, na, nm] = rd.words()?;
        let mut parts: Vec<(usize, Vec<u8>)> = Vec::new();
        for _ in 0..nb {
            let blk = rd.u32()?;
            let n = rd.u32()?;
            list_check(blk < p.blocks.len(), "a fragment block")?;
            parts.push((blk, rd.take(n)?));
        }
        let base: Vec<(usize, usize)> = parts
            .iter()
            .map(|(b, _)| (*b, p.blocks[*b].len()))
            .collect();
        let r = |tb: usize, to: usize| -> R<u64> {
            let start = base
                .iter()
                .find(|(b, _)| *b == tb)
                .ok_or(Error::List("a fix-up to a block not given"))?
                .1;
            let block = u64::try_from(tb + 1).map_err(|_| Error::Size)?;
            let at = u64::try_from(start + to).map_err(|_| Error::Size)?;
            Ok(block | at << REF_SHIFT)
        };
        for _ in 0..nf {
            let [blk, o, tb, to] = rd.words()?;
            let v = r(tb, to)?;
            let z = parts
                .iter_mut()
                .find(|x| x.0 == blk)
                .ok_or(Error::List("a fix-up in a block not given"))?;
            put(&mut z.1, o, &v.to_le_bytes())?;
        }
        for (blk, z) in &parts {
            p.blocks[*blk].extend(z);
        }
        for _ in 0..na {
            let [ab, ao, size, n] = rd.words()?;
            let it = rd.fixed_items(Items { size, count: n }, &r)?;
            let (c, tb, to) = list(&p, (ab + 1, ao))?;
            let block = p.blocks.get_mut(tb).ok_or(Error::List("no such block"))?;
            list_check(
                to + c * size == block.len(),
                "the array is not at its block's end",
            )?;
            block.extend(&it);
            let m = u32_of(c + n)?;
            let b = p.blocks.get_mut(ab).ok_or(Error::List("no such block"))?;
            put(b, ao, &m.to_le_bytes())?;
            put(b, ao + U32, &m.to_le_bytes())?;
        }
        for _ in 0..nm {
            let [rb, ro, size, n, align] = rd.words()?;
            list_check(
                rb < p.blocks.len() && ro + MOVED <= p.blocks[rb].len() && align > 0,
                "a fragment moving an array",
            )?;
            let items = Items { size, count: n };
            let it = rd.fixed_items(items, &r)?;
            move_array(&mut p, (rb, ro), items, &it, align)?;
        }
        list_check(rd.at == f.len(), "a fragment of the wrong length")?;
    }
    build(&p)
}

/// The array (`u64` reference, `u16` count and capacity) at `ro` of block `rb` moved to its block's
/// end with `it` (the bytes of `items`) after it; left where it is when another car moved it there.
fn move_array(
    p: &mut Psin,
    (rb, ro): (usize, usize),
    items: Items,
    it: &[u8],
    align: usize,
) -> R<()> {
    let Items { size, count: n } = items;
    let q = rd64(&p.blocks[rb], ro)?;
    let c = usize::from(u16::from_le_bytes(bytes_at(&p.blocks[rb], ro + U64)?));
    let tb = us(q & REF_BLOCK)?
        .checked_sub(1)
        .ok_or(Error::List("a null array"))?;
    let mut to = us(q >> REF_SHIFT)?;
    let block = p.blocks.get_mut(tb).ok_or(Error::List("no such block"))?;
    list_check(
        to + c * size <= block.len(),
        "moving an array outside its block",
    )?;
    // else already moved by another car
    if to + c * size != block.len() {
        let old = span(block, to..to + c * size)?.to_vec();
        block.resize(block.len().next_multiple_of(align), 0);
        to = block.len();
        block.extend(&old);
    }
    block.extend(it);
    let m = u16::try_from(c + n).map_err(|_| Error::Size)?;
    let r = u64::try_from(tb + 1).map_err(|_| Error::Size)?
        | u64::try_from(to).map_err(|_| Error::Size)? << REF_SHIFT;
    let b = &mut p.blocks[rb];
    put(b, ro, &r.to_le_bytes())?;
    put(b, ro + U64, &m.to_le_bytes())?;
    put(b, ro + U64 + size_of::<u16>(), &m.to_le_bytes())
}

/// The end of the last top-level `<Item>` of the XML list after `<data>`, with its line end
/// (s21build `last_item_end`).
fn last_item_end(d: &[u8]) -> R<usize> {
    const DATA: &[u8] = b"<data>";
    const EMPTY: &[u8] = b"<Item />";
    const OPEN: &[u8] = b"<Item>";
    const CLOSE: &[u8] = b"</Item>";
    const CRLF: &[u8] = b"\r\n";
    let s0 = d
        .windows(DATA.len())
        .position(|w| w == DATA)
        .ok_or(Error::List("no <data>"))?
        + DATA.len();
    let (mut depth, mut end, mut i) = (0i32, None, s0);
    while i < d.len() {
        let rest = &d[i..];
        if rest.starts_with(EMPTY) {
            i += EMPTY.len();
        } else if rest.starts_with(OPEN) {
            depth += 1;
            i += OPEN.len();
        } else if rest.starts_with(CLOSE) {
            depth -= 1;
            i += CLOSE.len();
            if depth == 0 {
                end = Some(if d[i..].starts_with(CRLF) {
                    i + CRLF.len()
                } else {
                    i
                });
            }
            if depth < 0 {
                break;
            }
        } else if depth == 0 && rest.starts_with(b"</") {
            break;
        } else {
            i += 1;
        }
    }
    end.ok_or(Error::List("no item in the list"))
}

/// The tints (XML) with the cars' items after the last one (s21build `tints_merge`).
///
/// # Errors
/// No item list in `base`.
pub fn tints_merge(base: &[u8], parts: &[Vec<u8>]) -> R<Vec<u8>> {
    let z = last_item_end(base)?;
    let mut out = base[..z].to_vec();
    out.extend(parts.iter().flatten());
    out.extend(&base[z..]);
    Ok(out)
}

/// The game's tints without each line's indentation: room for the cars in the same size
/// (s21build `main.rs`).
#[must_use]
pub fn tints_unindented(own: &[u8]) -> Vec<u8> {
    own.split(|b| *b == b'\n')
        .map(|l| {
            let k = l
                .iter()
                .position(|c| *c != b' ' && *c != b'\t')
                .unwrap_or(l.len());
            &l[k..]
        })
        .collect::<Vec<_>>()
        .join(&b'\n')
}

/// The rig set manager (`RBF0`) with the cars' items before its last 4 bytes (s21build
/// `rig_merge`).
///
/// # Errors
/// Not the rig set manager.
pub fn rig_merge(base: &[u8], parts: &[Vec<u8>]) -> R<Vec<u8>> {
    list_check(
        base.len() > 2 * RIG_END.len() && base.starts_with(RIG_MAGIC) && base.ends_with(&RIG_END),
        "not the rig set manager",
    )?;
    let n = base.len() - RIG_END.len();
    let mut out = base[..n].to_vec();
    out.extend(parts.iter().flatten());
    out.extend(&base[n..]);
    Ok(out)
}

#[cfg(test)]
#[path = "lists_tests.rs"]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the made-up car list, for the s21 cars' tests"
)]
pub(crate) mod tests;
