//! `resource_file` of vicerpf's modpack.rs.

use crate::write;

/// A file that says where a resource's virtual block ends, without the sized form (VRES): a loose resource (RSC8) gives
/// where its virtual block ends and its blocks; any other file comes back as it is.
pub fn resource_file(bytes: Vec<u8>) -> (Option<u64>, Vec<u8>) {
    match write::read_loose(&bytes) {
        Ok((v, body)) => (Some(v), body.to_vec()),
        Err(_) => (None, bytes),
    }
}
