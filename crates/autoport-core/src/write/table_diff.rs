//! A pack's whole table against another, both as vicerpf shows them in XML (`newcar::xml`).
//!
//! The rows by key, which rows one has that the other lacks or has otherwise, and where two rows
//! differ, field by field.
//!
//! Packs that ship a whole table (Czft's `vehiclehandling` and class file) are read this way into
//! the rows of their own car (`write/czft.rs`).

use std::fmt;
use std::ops::Range;

use crate::xml::{self, Node, element, elements};

use crate::names::MetaTag;

#[derive(Debug)]
pub enum Error {
    Xml(xml::Error),
    /// The root has no such list.
    NoList(String),
    /// A row has no node at a change's place.
    NoNode(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Xml(e) => write!(f, "{e}"),
            Self::NoList(l) => write!(f, "the table has no list {l}"),
            Self::NoNode(at) => write!(f, "the row has no {at}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<xml::Error> for Error {
    fn from(e: xml::Error) -> Self {
        Self::Xml(e)
    }
}

/// A typed item of a table's list, its text borrowed from the table's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<'x> {
    pub ty: String,
    /// The text of its key field.
    pub key: String,
    /// The item, as its XML text.
    pub xml: &'x str,
    /// Where that text is in the table's.
    pub at: Range<usize>,
}

/// A list of the root of a table: its name, and the field whose text keys its items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct List<'a> {
    pub name: &'a str,
    pub key: &'a str,
}

/// Each item of the root's list `of` in the table `x`, keyed by the text of its key field.
///
/// # Errors
/// `x` does not read, or has no such list.
pub fn rows<'x>(x: &'x str, of: List<'_>) -> Result<Vec<Row<'x>>, Error> {
    let List { name: list, key } = of;
    let doc = xml::parse(x)?;
    let l = element(doc.root_element(), list).ok_or_else(|| Error::NoList(list.to_owned()))?;
    Ok(elements(l)
        .map(|i| Row {
            ty: i
                .attribute(MetaTag::Type.as_str())
                .unwrap_or_default()
                .to_owned(),
            key: element(i, key)
                .and_then(|k| k.text())
                .unwrap_or_default()
                .trim()
                .to_owned(),
            xml: &x[i.range()],
            at: i.range(),
        })
        .collect())
}

/// What a pack's table has that the stock one does not.
#[derive(Debug, Default)]
pub struct Diff<'x> {
    /// Rows whose type and key the stock table has no row of.
    pub added: Vec<Row<'x>>,
    /// Rows whose type and key the stock table has, but none the same.
    pub changed: Vec<Row<'x>>,
}

/// The rows of `pack` that `stock` lacks, by type and key (a key can be there twice).
#[must_use]
pub fn diff<'x>(stock: &[Row<'_>], pack: Vec<Row<'x>>) -> Diff<'x> {
    let mut d = Diff::default();
    for r in pack {
        let mut same_key = stock.iter().filter(|s| s.ty == r.ty && s.key == r.key);
        match same_key.next() {
            None => d.added.push(r),
            Some(first) => {
                if first.xml != r.xml && !same_key.any(|s| s.xml == r.xml) {
                    d.changed.push(r);
                }
            }
        }
    }
    d
}

/// A step from a node to one of its elements: the `nth` of those named `tag`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub tag: String,
    pub nth: usize,
}

/// A place where two rows differ, and what the second has there.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// The steps from the row to the node.
    pub at: Vec<Step>,
    /// The second row's node, as its XML text.
    pub xml: String,
    /// Its numbers, when it is one or more numbers (`1`, `1, 2, 3`) or a list of single numbers.
    pub numbers: Option<Vec<f32>>,
}

/// The list items vicerpf writes.
const ITEM: &str = MetaTag::Item.as_str();
/// The attribute vicerpf gives a list: its count.
const COUNT: &str = MetaTag::Count.as_str();
/// How vicerpf writes a field it has no name for: its hash, as `_0x` and 8 hex digits.
const FIELD: &str = "_0x";

impl Change {
    /// The place as `newcar::HandlingValue` names it (`a7494918[0].72d22009`): names as 8 hex
    /// digits, `[i]` for a list's item, joined by `.`. `None` where it can't: an item of an item,
    /// a field with a plain name.
    #[must_use]
    pub fn path(&self) -> Option<String> {
        let mut out = String::new();
        let mut indexed = true;
        for s in &self.at {
            if s.tag == ITEM {
                if indexed {
                    return None;
                }
                out.push('[');
                out.push_str(&s.nth.to_string());
                out.push(']');
                indexed = true;
            } else {
                let hex = s.tag.strip_prefix(FIELD)?.to_ascii_lowercase();
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(&hex);
                indexed = false;
            }
        }
        Some(out)
    }

    /// Its first step's tag.
    #[must_use]
    pub fn field(&self) -> Option<&str> {
        self.at.first().map(|s| s.tag.as_str())
    }
}

/// A row as one table has it and as another does (each one element's XML text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Versions<'a> {
    pub from: &'a str,
    pub to: &'a str,
}

/// Where the row's version `to` differs from its version `from`.
///
/// At each leaf whose text or attributes differ, and at each node whose elements are not the same
/// in name, type and count, as a whole.
///
/// # Errors
/// A row does not read.
pub fn changes(row: Versions<'_>) -> Result<Vec<Change>, Error> {
    let a = xml::parse(row.from)?;
    let b = xml::parse(row.to)?;
    let mut out = Vec::new();
    let nodes = Nodes {
        from: a.root_element(),
        to: b.root_element(),
    };
    walk(nodes, row.to, &mut Vec::new(), &mut out);
    Ok(out)
}

/// A node of each version of a row, at the same place.
#[derive(Clone, Copy)]
struct Nodes<'a, 'i> {
    from: Node<'a, 'i>,
    to: Node<'a, 'i>,
}

fn walk(nodes: Nodes<'_, '_>, text: &str, at: &mut Vec<Step>, out: &mut Vec<Change>) {
    let Nodes { from: a, to: b } = nodes;
    let (ka, kb): (Vec<Node<'_, '_>>, Vec<Node<'_, '_>>) =
        (elements(a).collect(), elements(b).collect());
    let same_shape = ka.len() == kb.len()
        && ka.iter().zip(&kb).all(|(x, y)| {
            let ty = MetaTag::Type.as_str();
            x.tag_name().name() == y.tag_name().name() && x.attribute(ty) == y.attribute(ty)
        });
    if kb.is_empty() && ka.is_empty() {
        let attrs = |n: Node<'_, '_>| {
            n.attributes()
                .map(|t| (t.name().to_owned(), t.value().to_owned()))
                .collect::<Vec<_>>()
        };
        let leaf = |n: Node<'_, '_>| n.text().unwrap_or_default().trim().to_owned();
        if leaf(a) != leaf(b) || attrs(a) != attrs(b) {
            out.push(change(b, text, at));
        }
    } else if same_shape {
        for (x, y) in ka.into_iter().zip(kb) {
            let tag = y.tag_name().name();
            let nth = elements(b)
                .take_while(|n| *n != y)
                .filter(|n| n.has_tag_name(tag))
                .count();
            at.push(Step {
                tag: tag.to_owned(),
                nth,
            });
            walk(Nodes { from: x, to: y }, text, at, out);
            at.pop();
        }
    } else {
        out.push(change(b, text, at));
    }
}

fn change(n: Node<'_, '_>, text: &str, at: &[Step]) -> Change {
    Change {
        at: at.to_vec(),
        xml: text[n.range()].to_owned(),
        numbers: numbers(n),
    }
}

/// The numbers of `n`: of its text, or of each of its items'.
fn numbers(n: Node<'_, '_>) -> Option<Vec<f32>> {
    let plain = |n: Node<'_, '_>| n.attributes().len() == 0;
    // a list's count is no value
    let counted = |n: Node<'_, '_>| n.attributes().all(|a| a.name() == COUNT);
    let parse = |n: Node<'_, '_>| -> Option<Vec<f32>> {
        n.text()
            .unwrap_or_default()
            .split(',')
            .map(|t| t.trim().parse::<f32>().ok())
            .collect()
    };
    let items: Vec<Node<'_, '_>> = elements(n).collect();
    if items.is_empty() {
        return parse(n).filter(|_| plain(n));
    }
    if !counted(n) {
        return None;
    }
    let mut out = Vec::new();
    for i in items {
        let one = parse(i)
            .filter(|v| v.len() == 1 && plain(i) && i.has_tag_name(ITEM))
            .and_then(|v| v.first().copied())?;
        out.push(one);
    }
    Some(out)
}

/// The row `x` (one element's XML text) with each change's node in place of its own.
///
/// # Errors
/// `x` does not read, or has no node at a change's place.
pub fn put(x: &str, changes: &[&Change]) -> Result<String, Error> {
    let doc = xml::parse(x)?;
    let mut edits = Vec::new();
    for c in changes {
        let mut n = doc.root_element();
        for s in &c.at {
            n = elements(n)
                .filter(|k| k.has_tag_name(s.tag.as_str()))
                .nth(s.nth)
                .ok_or_else(|| Error::NoNode(where_(&c.at)))?;
        }
        edits.push((n.range(), c.xml.as_str()));
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
    let mut out = x.to_owned();
    for (r, new) in edits {
        out.replace_range(r, new);
    }
    Ok(out)
}

fn where_(at: &[Step]) -> String {
    let steps: Vec<String> = at.iter().map(|s| format!("{}[{}]", s.tag, s.nth)).collect();
    steps.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &str = r#"<r><_0x00000001 n="2">
<Item type="_0x0000000A"><_0x0000000B>0x1</_0x0000000B><_0x0000000C>1</_0x0000000C></Item>
<Item type="_0x0000000A"><_0x0000000B>0x2</_0x0000000B><_0x0000000C>2</_0x0000000C></Item>
</_0x00000001></r>"#;

    #[test]
    fn rows_the_stock_lacks_or_has_otherwise() {
        let pack = STOCK.replace("<_0x0000000C>2<", "<_0x0000000C>3<").replace(
            "</_0x00000001>",
            r#"<Item type="_0x0000000A"><_0x0000000B>0x3</_0x0000000B></Item></_0x00000001>"#,
        );
        let key = "_0x0000000B";
        let of = List {
            name: "_0x00000001",
            key,
        };
        let d = diff(&rows(STOCK, of).unwrap(), rows(&pack, of).unwrap());
        let keys = |r: &[Row<'_>]| r.iter().map(|r| r.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&d.added), ["0x3"]);
        assert_eq!(keys(&d.changed), ["0x2"]);
        assert!(matches!(
            rows(
                STOCK,
                List {
                    name: "_0x00000009",
                    key
                }
            ),
            Err(Error::NoList(_))
        ));
    }

    #[test]
    fn changes_by_leaf_and_whole_where_the_shape_differs() {
        let from = r#"<Item type="_0x0000000A"><_0x0000000B>1, 2</_0x0000000B><_0x0000000D n="2"><Item><_0x0000000E>1</_0x0000000E><_0x0000000F>true</_0x0000000F></Item><Item><_0x0000000E>2</_0x0000000E><_0x0000000F>true</_0x0000000F></Item></_0x0000000D><_0x00000010 n="1"><Item>1</Item></_0x00000010></Item>"#;
        let to = from
            .replace(">1, 2<", ">1, 5<")
            .replace("<_0x0000000E>2<", "<_0x0000000E>7<")
            .replace(
                "true</_0x0000000F></Item></_0x0000000D>",
                "false</_0x0000000F></Item></_0x0000000D>",
            )
            .replace(
                r#"<_0x00000010 n="1"><Item>1</Item>"#,
                r#"<_0x00000010 n="2"><Item>3</Item><Item>4</Item>"#,
            );
        let c = changes(Versions { from, to: &to }).unwrap();
        let paths: Vec<Option<String>> = c.iter().map(Change::path).collect();
        assert_eq!(
            paths,
            [
                Some("0000000b".to_owned()),
                Some("0000000d[1].0000000e".to_owned()),
                Some("0000000d[1].0000000f".to_owned()),
                Some("00000010".to_owned()),
            ]
        );
        let numbers: Vec<Option<Vec<f32>>> = c.iter().map(|c| c.numbers.clone()).collect();
        assert_eq!(
            numbers,
            [
                Some(vec![1.0, 5.0]),
                Some(vec![7.0]),
                None,
                Some(vec![3.0, 4.0])
            ]
        );
        let all: Vec<&Change> = c.iter().collect();
        assert_eq!(put(from, &all).unwrap(), to);
        assert_eq!(changes(Versions { from: &to, to: &to }).unwrap(), []);
        let item_of_item = Change {
            at: vec![
                Step {
                    tag: "_0x00000010".into(),
                    nth: 0,
                },
                Step {
                    tag: ITEM.into(),
                    nth: 0,
                },
                Step {
                    tag: ITEM.into(),
                    nth: 0,
                },
            ],
            xml: String::new(),
            numbers: None,
        };
        assert_eq!(item_of_item.path(), None);
        assert!(matches!(put(from, &[&item_of_item]), Err(Error::NoNode(_))));
    }
}
