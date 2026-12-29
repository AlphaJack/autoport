//! A table printed a row at a time.
//!
//! Every column is padded to its width, text to the left and numbers to the right, so a terminal and
//! a CI log line it up.

/// How a column lines up its values.
#[derive(Debug, Clone, Copy)]
pub enum Align {
    /// Text: names.
    Left,
    /// Numbers.
    Right,
}

/// One column: its header, how wide its widest value is and how it lines up.
#[derive(Debug, Clone, Copy)]
pub struct Column {
    header: &'static str,
    width: usize,
    align: Align,
}

impl Column {
    /// A column of text as wide as `widest`.
    #[must_use]
    pub const fn left(header: &'static str, widest: usize) -> Self {
        Self {
            header,
            width: widest,
            align: Align::Left,
        }
    }

    /// A column of numbers as wide as `widest`.
    #[must_use]
    pub const fn right(header: &'static str, widest: usize) -> Self {
        Self {
            header,
            width: widest,
            align: Align::Right,
        }
    }
}

/// The characters of the longest of `texts`.
#[must_use]
pub fn widest<S: AsRef<str>>(texts: impl Iterator<Item = S>) -> usize {
    texts
        .map(|t| t.as_ref().chars().count())
        .max()
        .unwrap_or_default()
}

/// A table whose header is printed. [`Table::row`] prints each row.
#[derive(Debug)]
pub struct Table(Vec<Column>);

impl Table {
    /// Prints the header. A column is as wide as its header or its widest value, whichever is
    /// wider.
    #[must_use]
    pub fn new(columns: &[Column]) -> Self {
        let widened = columns
            .iter()
            .map(|c| Column {
                width: c.width.max(c.header.chars().count()),
                ..*c
            })
            .collect();
        let table = Self(widened);
        let headers: Vec<String> = table.0.iter().map(|c| c.header.to_owned()).collect();
        table.row(&headers);
        table
    }

    /// Prints one row: a cell per column, in order.
    pub fn row(&self, cells: &[String]) {
        let padded: Vec<String> = self
            .0
            .iter()
            .zip(cells)
            .map(|(c, cell)| match c.align {
                Align::Left => format!("{cell:<width$}", width = c.width),
                Align::Right => format!("{cell:>width$}", width = c.width),
            })
            .collect();
        println!("{}", padded.join(" ").trim_end());
    }
}
