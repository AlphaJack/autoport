//! XML text, such as a V mod's `.meta` files and the tables as vicerpf shows them.
//!
//! The one module that parses it. Reading and writing go through here, so one parser reads every document the same way, and writers edit the text
//! at the ranges it found.

pub use roxmltree::{Document, Error, Node};

/// The document of `text`.
///
/// # Errors
/// `text` is not well-formed XML.
pub fn parse(text: &str) -> Result<Document<'_>, Error> {
    Document::parse(text)
}

/// The child elements of `n`, without its text and comments.
pub fn elements<'a, 'i>(n: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(Node::is_element)
}

/// The first child element of `n` named `name`.
#[must_use]
pub fn element<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    elements(n).find(|c| c.has_tag_name(name))
}
