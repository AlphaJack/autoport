//! An `S21PSIN1` fragment from a `PSIN` table and the same table with rows appended: the encoder
//! of [`lists::psin_append`].
//!
//! A pack that ships a whole table (Czft's `vehiclehandling.zmt` and class files, made by its
//! installer's `merge.cs`) has the game's blocks with the car's rows at their ends, and the lists
//! that name them either grown in place or moved to their block's end. Read back here:
//! - the bytes past the end of a game block are a part of that block;
//! - a list the game's has (`{count: u32, capacity: u32, reference}`) whose count grew, its items
//!   at its block's end, is an appended array;
//! - an array (`{reference, count: u16, capacity: u16}`) whose reference now points past the game
//!   block's end, at its old items and then new ones, is a moved array.
//!
//! A reference into the added bytes is a fix-up. References are found by value: an 8-byte word,
//! at a multiple of 8 in its block, whose block number is one of the table's and whose offset
//! falls in that block's added bytes.
//!
//! [`lists::psin_append`] puts a block's part first and a moved array after it; a pack may have
//! them the other way round (the Fusion's handling list comes before its row's records). The
//! fragment is checked to give the pack's table back over the game's, laid out that way, with
//! each reference into the added bytes moved with them; any other change is refused.

use super::bytes::{Error, R, U32, U64, list_check, rdn, span, u32_of, us};
use super::lists::{self, LIST_REF, MOVED, Psin, REF_BLOCK, REF_SHIFT};
use autoport_ir::ir::s21::{self, Append};
use autoport_ir::le::{u16_at, u64_at};

/// The alignments a moved array's new place is given, largest first; and the item sizes tried.
const ALIGNS: [usize; 5] = [16, 8, 4, 2, 1];

/// A table as the game has it and as a pack ships it, or one block of each.
#[derive(Debug, Clone, Copy)]
pub struct Against<'a> {
    pub stock: &'a [u8],
    pub pack: &'a [u8],
}

/// A byte of a table: its block, and its offset in the block.
#[derive(Debug, Clone, Copy)]
struct Place {
    block: usize,
    at: usize,
}

/// Items of the pack's table: where the first is, their size and how many.
#[derive(Debug, Clone, Copy)]
struct Items {
    from: Place,
    size: usize,
    count: usize,
}

/// An array moved to its block's added bytes: where its reference is (block, offset), where its
/// items are now (block, offset), its old and new count, its item size and alignment.
struct Moved {
    block: usize,
    at: usize,
    tb: usize,
    to: usize,
    was: usize,
    now: usize,
    size: usize,
    align: usize,
}

impl Moved {
    const fn end(&self) -> usize {
        self.to + self.now * self.size
    }
}

/// A list grown in place: where it is (block, offset), the block of its items, their size and how
/// many were added (all of that block's added bytes).
struct Appended {
    block: usize,
    at: usize,
    tb: usize,
    size: usize,
    added: usize,
}

/// The pack's table read against the game's.
struct Plan {
    /// The game's block lengths.
    stock: Vec<usize>,
    pack: Vec<Vec<u8>>,
    moved: Vec<Moved>,
    appended: Vec<Appended>,
}

impl Plan {
    /// The moved array whose items are in block `k`.
    fn region(&self, k: usize) -> Option<&Moved> {
        self.moved.iter().find(|m| m.tb == k)
    }

    /// The part of block `k`: its added bytes but a moved array's and a grown list's items.
    fn part(&self, k: usize) -> Vec<u8> {
        let (start, b) = (self.stock[k], &self.pack[k]);
        if self.appended.iter().any(|x| x.tb == k) {
            return Vec::new();
        }
        match self.region(k) {
            Some(m) => [&b[start..m.to], &b[m.end()..]].concat(),
            None => b[start..].to_vec(),
        }
    }

    /// Where a moved array's items go: after its block's part, aligned.
    fn place(&self, m: &Moved) -> usize {
        (self.stock[m.tb] + self.part(m.tb).len()).next_multiple_of(m.align)
    }

    /// Where the byte `byte` of the pack's table is once the fragment is applied.
    fn map(&self, byte: Place) -> usize {
        let Place { block: k, at: o } = byte;
        match self.region(k) {
            Some(m) if (m.to..m.end()).contains(&o) => self.place(m) + (o - m.to),
            Some(m) if o >= m.end() => o - (m.end() - m.to),
            _ => o,
        }
    }

    /// The word `w` as a fix-up, when it points into a block's added bytes: (block, offset from
    /// the end of the game's block, once applied).
    fn target(&self, w: u64) -> Option<[usize; 2]> {
        let block = us(w & REF_BLOCK).ok()?.checked_sub(1)?;
        let to = us(w >> REF_SHIFT).ok()?;
        let (start, end) = (*self.stock.get(block)?, self.pack.get(block)?.len());
        (start <= to && to < end).then(|| [block, self.map(Place { block, at: to }) - start])
    }

    /// The fix-ups of the 8-byte words of `bytes`, which are at `from` of their block.
    fn fixes(&self, bytes: &[u8], from: usize) -> Vec<[usize; 3]> {
        let first = from.next_multiple_of(U64) - from;
        (first..bytes.len().saturating_sub(U64 - 1))
            .step_by(U64)
            .filter_map(|o| {
                let w = u64_at(bytes, o).ok()?;
                self.target(w).map(|[b, t]| [o, b, t])
            })
            .collect()
    }

    /// The fix-ups of block `k`'s part, by their place in it.
    fn part_fixes(&self, k: usize) -> Vec<[usize; 3]> {
        let (start, b) = (self.stock[k], &self.pack[k]);
        match self.region(k) {
            Some(m) => {
                let mut f = self.fixes(&b[start..m.to], start);
                let shift = m.to - start;
                f.extend(
                    self.fixes(&b[m.end()..], m.end())
                        .into_iter()
                        .map(|[o, tb, to]| [o + shift, tb, to]),
                );
                f
            }
            None => self.fixes(&b[start..], start),
        }
    }

    /// The pack's items `items`, as a fragment writes them.
    fn items(&self, array: s21::Place, items: Items) -> R<s21::Items> {
        let Items {
            from: Place { block, at },
            size,
            count: n,
        } = items;
        let bytes = span(&self.pack[block], at..at + size * n)?;
        let mut out = s21::Items {
            array,
            size: u32_of(size)?,
            items: Vec::new(),
        };
        for i in 0..n {
            let item = span(bytes, i * size..(i + 1) * size)?;
            let mut references = Vec::new();
            for [o, block, to] in self.fixes(item, at + i * size) {
                let o = u32_of(o)?;
                references.push((o, place(Place { block, at: to })?));
            }
            let bytes = item.to_vec();
            out.items.push(s21::Item { bytes, references });
        }
        Ok(out)
    }

    /// The pack's blocks laid out as the fragment lays them, references into the added bytes
    /// moved with them.
    fn laid_out(&self) -> R<Vec<Vec<u8>>> {
        let mut out = Vec::new();
        for (k, b) in self.pack.iter().enumerate() {
            let mut n = b[..self.stock[k]].to_vec();
            n.extend(self.part(k));
            match self.region(k) {
                Some(m) => {
                    n.resize(self.place(m), 0);
                    n.extend(&b[m.to..m.end()]);
                }
                None if self.appended.iter().any(|x| x.tb == k) => n.clone_from(b),
                None => {}
            }
            out.push(n);
        }
        // in the added bytes and the moved arrays' references: a game's reference may point at
        // its block's end (an empty list)
        for (k, b) in out.iter_mut().enumerate() {
            let heads = self.moved.iter().filter(|m| m.block == k).map(|m| m.at);
            let added =
                (self.stock[k].next_multiple_of(U64)..b.len().saturating_sub(U64 - 1)).step_by(U64);
            for o in heads.chain(added) {
                let w = u64_at(b, o)?;
                if let Some([tb, to]) = self.target(w) {
                    let r = (tb + 1) as u64 | ((self.stock[tb] + to) as u64) << REF_SHIFT;
                    b[o..o + U64].copy_from_slice(&r.to_le_bytes());
                }
            }
        }
        Ok(out)
    }
}

/// The `S21PSIN1` fragment that [`lists::psin_append`] turns the stock table into the pack's with,
/// but for where the added bytes are.
///
/// # Errors
/// A table is not a `PSIN` file, or the pack's is not the stock one with rows appended as above.
pub fn psin_fragment(table: Against<'_>) -> R<Append> {
    let Against { stock, pack } = table;
    let s = lists::parse(stock)?;
    let p = lists::parse(pack)?;
    list_check(
        s.blocks.len() == p.blocks.len(),
        "the pack's table has other blocks than the game's",
    )?;
    let mut plan = Plan {
        stock: s.blocks.iter().map(Vec::len).collect(),
        pack: p.blocks.clone(),
        moved: Vec::new(),
        appended: Vec::new(),
    };
    for (k, (a, b)) in s.blocks.iter().zip(&p.blocks).enumerate() {
        list_check(b.len() >= a.len(), "a block of the pack's table is shorter")?;
        let mut q = 0;
        while q + U64 <= a.len() {
            if a[q..q + U64] == b[q..q + U64] {
                q += U64;
            } else if let Some(m) = moved_at(
                &plan,
                Against { stock: a, pack: b },
                Place { block: k, at: q },
            )? {
                plan.moved.push(m);
                q += MOVED.next_multiple_of(U64);
            } else {
                let x = appended_at(
                    &plan,
                    Against { stock: a, pack: b },
                    Place { block: k, at: q },
                )?;
                plan.appended.push(x);
                q += U64;
            }
        }
        list_check(
            a.get(q..) == b.get(q..a.len()),
            "the pack changes the game's rows",
        )?;
    }
    let tbs = |t: &mut Vec<usize>| {
        t.sort_unstable();
        t.windows(2).all(|w| w[0] != w[1])
    };
    let mut targets: Vec<usize> = plan.moved.iter().map(|m| m.tb).collect();
    targets.extend(plan.appended.iter().map(|x| x.tb));
    list_check(tbs(&mut targets), "two arrays grow in one block")?;
    let f = encode(&plan)?;
    let want = lists::build(&Psin {
        head: p.head,
        blocks: plan.laid_out()?,
        rest: p.rest,
    })?;
    list_check(
        lists::psin_append(stock, std::slice::from_ref(&f))? == want,
        "the pack's table is not the game's with rows appended",
    )?;
    Ok(f)
}

/// The moved array whose reference is at `word` of `blocks`, when it is one.
fn moved_at(plan: &Plan, blocks: Against<'_>, word: Place) -> R<Option<Moved>> {
    let (Against { stock: a, pack: b }, Place { block: k, at: q }) = (blocks, word);
    let old = u64_at(a, q)?;
    let new = u64_at(b, q)?;
    let tb = us(new & REF_BLOCK)?.checked_sub(1);
    let to = us(new >> REF_SHIFT)?;
    let Some(tb) =
        tb.filter(|tb| plan.stock.get(*tb).is_some_and(|s| *s <= to) && plan.pack[*tb].len() > to)
    else {
        return Ok(None);
    };
    let count = q + U64;
    let (was, now) = (
        usize::from(u16_at(a, count)?),
        usize::from(u16_at(b, count)?),
    );
    let from = us(old >> REF_SHIFT)?;
    list_check(
        now > was
            && us(old & REF_BLOCK)?.checked_sub(1) == Some(tb)
            && a.get(count + U32..q + MOVED) == b.get(count + U32..q + MOVED),
        "a moved array",
    )?;
    let block = &plan.pack[tb];
    // its item size: the largest whose old items are there, copied
    let size = ALIGNS
        .into_iter()
        .find(|size| {
            to + now * size <= block.len()
                && from + was * size <= plan.stock[tb]
                && block.get(to..to + was * size) == block.get(from..from + was * size)
        })
        .ok_or(Error::List("a moved array without its old items"))?;
    let align = ALIGNS
        .into_iter()
        .find(|al| to.is_multiple_of(*al))
        .unwrap_or(1);
    Ok(Some(Moved {
        block: k,
        at: q,
        tb,
        to,
        was,
        now,
        size,
        align,
    }))
}

/// The list whose count is at `word` of `blocks`, grown in place.
fn appended_at(plan: &Plan, blocks: Against<'_>, word: Place) -> R<Appended> {
    let (Against { stock: a, pack: b }, Place { block: k, at: q }) = (blocks, word);
    let was = rdn(a, q)?;
    let now = rdn(b, q)?;
    let reference = q + LIST_REF..q + LIST_REF + U64;
    list_check(
        now > was && rdn(b, q + U32)? == now && a.get(reference.clone()) == b.get(reference),
        "the pack changes the game's rows",
    )?;
    let list = u64_at(a, q + LIST_REF)?;
    let tb = us(list & REF_BLOCK)?
        .checked_sub(1)
        .ok_or(Error::List("a null list"))?;
    let to = us(list >> REF_SHIFT)?;
    let (start, end) = (plan.stock[tb], plan.pack[tb].len());
    let added = now - was;
    list_check((end - start).is_multiple_of(added), "a grown list")?;
    let size = (end - start) / added;
    list_check(to + was * size == start, "a list grown in another place")?;
    Ok(Appended {
        block: k,
        at: q,
        tb,
        size,
        added,
    })
}

/// `p` as the IR's [`s21::Place`].
fn place(p: Place) -> R<s21::Place> {
    Ok(s21::Place {
        block: u32_of(p.block)?,
        at: u32_of(p.at)?,
    })
}

fn encode(plan: &Plan) -> R<Append> {
    let mut out = Append::default();
    for k in 0..plan.pack.len() {
        let bytes = plan.part(k);
        if bytes.is_empty() {
            continue;
        }
        for [o, tb, to] in plan.part_fixes(k) {
            out.fixes.push(s21::Reference {
                from: place(Place { block: k, at: o })?,
                to: place(Place { block: tb, at: to })?,
            });
        }
        let block = u32_of(k)?;
        out.parts.push(s21::Part { block, bytes });
    }
    for x in &plan.appended {
        let items = Items {
            from: Place {
                block: x.tb,
                at: plan.stock[x.tb],
            },
            size: x.size,
            count: x.added,
        };
        let array = place(Place {
            block: x.block,
            at: x.at,
        })?;
        out.appended.push(plan.items(array, items)?);
    }
    for m in &plan.moved {
        let items = Items {
            from: Place {
                block: m.tb,
                at: m.to + m.was * m.size,
            },
            size: m.size,
            count: m.now - m.was,
        };
        let array = place(Place {
            block: m.block,
            at: m.at,
        })?;
        let items = plan.items(array, items)?;
        let align = u32_of(m.align)?;
        out.moved.push(s21::Moved { items, align });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::ir::s21::APPEND_MAGIC;
    use autoport_read::read::formats::s21::append;
    use autoport_testkit::lists::car_list;

    /// A fragment over the made-up car list: an 8-byte part of block 0 pointing at itself, and the
    /// cars' list (block 4 at 64) one item longer.
    fn grown() -> Vec<u8> {
        let mut f = APPEND_MAGIC.to_vec();
        for v in [1u32, 1, 1, 0, 0, 8] {
            f.extend(v.to_le_bytes());
        }
        f.extend([0u8; 8]);
        for v in [0u32, 0, 0, 0, 4, 64, 16, 1] {
            f.extend(v.to_le_bytes());
        }
        f.extend(b"bcps\0\0\0\0\0\0\0\0\0\0\0\x84");
        f.extend(0u32.to_le_bytes());
        f
    }

    #[test]
    fn a_grown_table_back_to_the_fragment_that_grows_it() {
        let stock = car_list();
        let pack = lists::psin_append(&stock, &[append(&grown()).unwrap()]).unwrap();
        let f = psin_fragment(Against {
            stock: &stock,
            pack: &pack,
        })
        .unwrap();
        assert_eq!(
            lists::psin_append(&stock, std::slice::from_ref(&f)).unwrap(),
            pack
        );
        assert_eq!(lists::names(&pack).unwrap(), ["fast", "bcps"]);
        let same = psin_fragment(Against {
            stock: &stock,
            pack: &stock,
        })
        .unwrap();
        assert_eq!(
            lists::psin_append(&stock, std::slice::from_ref(&same)).unwrap(),
            stock
        );
    }

    #[test]
    fn a_moved_array_and_its_new_item() {
        // block 1 gets an array at 0: a reference to the 4-byte hash at 0 of block 2, one item,
        // and 4 bytes after it
        let mut s = lists::parse(&car_list()).unwrap();
        s.blocks[1][..8].copy_from_slice(&3u64.to_le_bytes());
        s.blocks[1][8..12].copy_from_slice(&[1, 0, 1, 0]);
        s.blocks[2].extend([0u8; 4]);
        let stock = lists::build(&s).unwrap();
        // a car's fragment: an 8-byte part of block 0, the array moved with one item more
        let mut f = APPEND_MAGIC.to_vec();
        for v in [1u32, 0, 0, 1, 0, 8] {
            f.extend(v.to_le_bytes());
        }
        f.extend([7u8; 8]);
        for v in [1u32, 0, 4, 1, 4] {
            f.extend(v.to_le_bytes());
        }
        f.extend([9u8; 4]);
        f.extend(0u32.to_le_bytes());
        let pack = lists::psin_append(&stock, &[append(&f).unwrap()]).unwrap();
        let back = psin_fragment(Against {
            stock: &stock,
            pack: &pack,
        })
        .unwrap();
        assert_eq!(
            lists::psin_append(&stock, std::slice::from_ref(&back)).unwrap(),
            pack
        );
        let mut other = lists::parse(&pack).unwrap();
        other.blocks[3][0] ^= 1;
        let changed = lists::build(&other).unwrap();
        assert!(
            psin_fragment(Against {
                stock: &stock,
                pack: &changed
            })
            .is_err()
        );
    }

    #[test]
    fn an_array_moved_before_the_part_its_block_gets() {
        // block 1: an array at 0 of one 4-byte item at 0 of block 2, an empty list at 16 pointing
        // at block 2's end; block 2 is 8 bytes
        let mut s = lists::parse(&car_list()).unwrap();
        let reference = |to: u64| 3 | to << REF_SHIFT;
        s.blocks[1][..8].copy_from_slice(&reference(0).to_le_bytes());
        s.blocks[1][8..12].copy_from_slice(&[1, 0, 1, 0]);
        s.blocks[1][24..32].copy_from_slice(&reference(8).to_le_bytes());
        s.blocks[2].extend([0u8; 4]);
        let stock = lists::build(&s).unwrap();
        // the pack: the array moved to 8 with a new item, then a part pointing at that item
        let mut p = lists::parse(&stock).unwrap();
        p.blocks[1][..8].copy_from_slice(&reference(8).to_le_bytes());
        p.blocks[1][8..12].copy_from_slice(&[2, 0, 2, 0]);
        let hash = p.blocks[2][..4].to_vec();
        p.blocks[2].extend(hash);
        p.blocks[2].extend([9u8; 4]);
        p.blocks[2].extend(reference(12).to_le_bytes());
        let pack = lists::build(&p).unwrap();
        let f = psin_fragment(Against {
            stock: &stock,
            pack: &pack,
        })
        .unwrap();
        let got =
            lists::parse(&lists::psin_append(&stock, std::slice::from_ref(&f)).unwrap()).unwrap();
        // the part first, then the array; the part's reference follows the item
        assert_eq!(&got.blocks[2][8..16], &reference(20).to_le_bytes());
        assert_eq!(&got.blocks[2][20..24], &[9u8; 4]);
        assert_eq!(&got.blocks[1][..8], &reference(16).to_le_bytes());
        assert_eq!(&got.blocks[1][24..32], &reference(8).to_le_bytes());
    }
}
