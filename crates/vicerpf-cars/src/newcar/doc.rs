//! Autoport: a data file's XML and its car record, which `newcar.rs` and its test fixtures share (upstream: in
//! `newcar.rs`).

use super::{CAR, MODEL_NAME, NAMED_IN};
use crate::modpack::resource_file;
use crate::pso;
use anyhow::{Context, Result};
use roxmltree::{Document, Node};
use vicerpf_core::hash::{joaat, name64};

/// A name's hash as a field of text or a number shows it.
pub(super) fn hash(name: &str) -> String {
    format!("0x{:08X}", joaat(name))
}

/// A data file as XML with every name and hash as a number, so the same file reads the same with any name list.
/// `d` is an ordinary file, or a resource as a loose file (RSC8), as `Game::load` gives it.
pub fn xml(d: &[u8]) -> Result<String> {
    let (virt, body) = resource_file(d.to_vec());
    pso::to_xml(&body, virt.unwrap_or(0), &crate::psin::Dict(&|_: u32| None))?.context("not a data file vicerpf reads")
}

pub(super) fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.has_tag_name(name))
}

pub(super) fn text<'a>(n: Node<'a, '_>, name: &str) -> &'a str {
    child(n, name).and_then(|c| c.text()).unwrap_or("").trim()
}

/// The typed items of the root's list `list`.
pub(super) fn items<'a, 'i>(doc: &'a Document<'i>, list: &str) -> Result<Vec<Node<'a, 'i>>> {
    let l = child(doc.root_element(), list).with_context(|| format!("it has no list {list}"))?;
    Ok(l.children().filter(Node::is_element).collect())
}

pub(super) fn is(n: &Node, ty: &str) -> bool {
    n.attribute("type") == Some(ty)
}

/// The car record of `donor` in its file.
pub(super) fn car_record<'a, 'i>(list: &[Node<'a, 'i>], donor: &str) -> Option<Node<'a, 'i>> {
    list.iter().copied().find(|i| is(i, CAR) && text(*i, MODEL_NAME).eq_ignore_ascii_case(donor))
}

/// The near, middle and far model of a car, as its class item lists them.
pub(super) fn model_list(car: &str) -> Vec<u8> {
    ["_hi", "_mid", ""].iter().flat_map(|part| name64(&format!("{car}{part}")).to_le_bytes()).collect()
}

/// The lists in `NAMED_IN` that have `car`, each by its path in the content list `d`. The path finds the list by the
/// car's name in it, so it still fits after another mod adds or removes a list.
pub fn named_in(d: &[u8], car: &str) -> Result<Vec<String>> {
    let x = xml(d)?;
    let doc = Document::parse(&x)?;
    let mut on = Vec::new();
    for (outer, inner) in NAMED_IN.iter().filter_map(|l| l.split_once("/Item/")) {
        let lists = child(doc.root_element(), outer).into_iter().flat_map(|l| l.children()).filter_map(|i| child(i, inner));
        let mut names = lists.flat_map(|l| l.children()).filter(Node::is_element).filter_map(|i| i.text()).map(str::trim);
        if let Some(n) = names.find(|n| n.eq_ignore_ascii_case(car) || *n == hash(car)) {
            on.push(format!("{outer}/Item/{inner}[Item='{n}']"));
        }
    }
    Ok(on)
}
