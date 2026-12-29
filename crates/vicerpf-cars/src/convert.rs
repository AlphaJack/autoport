//! `pso_resource` of vicerpf's convert.rs.

use crate::texttable;

/// A PSO resource that is not a text table.
pub fn pso_resource(data: &[u8]) -> bool {
    texttable::is_table(data) && !matches!(texttable::entries(data), Ok(Some(_)))
}
