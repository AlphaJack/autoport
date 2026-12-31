//! The test game's executable as a file ([`exe_file`]): code that opens the game itself
//! ([`crate::read::game::Archives::open`]) reads its keys and entry types from it.

use std::path::PathBuf;

use super::{MODEL, NESTED, TABLE};
use crate::files::Memory;

/// The test game's executable as a file, for code that opens the game itself
/// ([`crate::read::game::Archives::open`]): a PE with only an `.rdata` section holding what vicerpf
/// finds there by its shape. An archive key record and its blob, the extension table ([`super::exe`]'s
/// types, the others with made-up names) and two sets of cipher tables. The test game's archives
/// are in the clear, so neither its key nor its tables are used.
pub(crate) fn exe_file() -> Vec<u8> {
    use vicerpf_core::exe::MAGIC_DEC;
    const HEAD: usize = 0x1000;
    const PE: usize = 0x80;
    const OPTIONAL: usize = 0xF0;
    const BASE: u64 = 0x1_4000_0000;
    // `.rdata` at the same offset in the file and in memory
    const RVA: usize = 0x1000;
    // 16 input tables of 256 bytes, then 16 T-tables of 1 KiB
    const SET: usize = 0x5000;
    const RECORD: usize = 2 * SET;
    const EXTS: usize = RECORD + 24;
    const TYPES: usize = 19;
    const NAMES: usize = EXTS + TYPES * 8;
    const BLOB: usize = 0xA200;
    const BLOB_LEN: usize = 4340;
    const ARCHIVE_KEY: u64 = 0x1000_0001;
    const AES_KEY: u64 = 2;
    let va = |at: usize| BASE + u64::try_from(RVA + at).unwrap();
    let mut rdata = vec![0u8; BLOB + BLOB_LEN];
    for set in 0..2 {
        for (i, b) in rdata[set * SET..set * SET + 16 * 256]
            .iter_mut()
            .enumerate()
        {
            *b = u8::try_from(i % 256).unwrap();
        }
    }
    let record = [
        (ARCHIVE_KEY << 32) | (AES_KEY << 24),
        va(BLOB),
        u64::try_from(BLOB_LEN).unwrap(),
    ];
    for (i, w) in record.iter().enumerate() {
        rdata[RECORD + i * 8..RECORD + i * 8 + 8].copy_from_slice(&w.to_le_bytes());
    }
    for ty in 0..TYPES {
        let name = match u8::try_from(ty).unwrap() {
            NESTED => "rpf".to_owned(),
            MODEL => "zft".to_owned(),
            TABLE => "zmt".to_owned(),
            n => format!("x{n}"),
        };
        let at = NAMES + ty * 8;
        rdata[at..at + name.len()].copy_from_slice(name.as_bytes());
        rdata[EXTS + ty * 8..EXTS + ty * 8 + 8].copy_from_slice(&va(at).to_le_bytes());
    }
    rdata[BLOB..BLOB + 4].copy_from_slice(&MAGIC_DEC.to_le_bytes());
    let mut file = vec![0u8; HEAD];
    file[..2].copy_from_slice(b"MZ");
    file[0x3C..0x40].copy_from_slice(&u32::try_from(PE).unwrap().to_le_bytes());
    file[PE..PE + 4].copy_from_slice(b"PE\0\0");
    file[PE + 6..PE + 8].copy_from_slice(&1u16.to_le_bytes());
    file[PE + 20..PE + 22].copy_from_slice(&u16::try_from(OPTIONAL).unwrap().to_le_bytes());
    file[PE + 48..PE + 56].copy_from_slice(&BASE.to_le_bytes());
    let section = PE + 24 + OPTIONAL;
    file[section..section + 6].copy_from_slice(b".rdata");
    let len = u32::try_from(rdata.len()).unwrap();
    let rva = u32::try_from(RVA).unwrap();
    for (at, w) in [(8, len), (12, rva), (16, len), (20, rva)] {
        file[section + at..section + at + 4].copy_from_slice(&w.to_le_bytes());
    }
    file.extend(rdata);
    file
}

/// A test game ([`super::game`]) in `host`'s folder `fixtures/<name>` with its executable
/// ([`exe_file`]), which code that opens the game itself reads.
pub(crate) fn game_with_exe(host: &Memory, name: &str) -> PathBuf {
    let dir = super::game(host, name);
    host.put(&dir.join(crate::read::game::EXE), exe_file());
    dir
}

/// The test game's handling table (`data/vehiclehandling` in `data.rpf`): its archive and entry,
/// as `dir`'s archives have them.
pub(crate) fn handling(
    host: &Memory,
    dir: &std::path::Path,
) -> (crate::read::game::Archives, usize, vicerpf_core::rpf::Entry) {
    let mut game = crate::read::game::Archives::with_exe(host, dir, super::exe());
    let key = crate::hash::name_hash("data/vehiclehandling");
    let (a, e) = game.find("data.rpf", key).unwrap();
    (game, a, e)
}

/// A car's raw byte ranges of `data.rpf` (in the test game in `dir`) that change its handling
/// table: each byte `at` of the decoded table XOR `flip`, its data in `packs/<name>/`.
pub(crate) fn table_ranges(
    host: &Memory,
    dir: &std::path::Path,
    name: &str,
    changes: &[(usize, u8)],
) -> Vec<crate::model::Range> {
    use crate::model::{DataRef, Range};
    let (game, a, e) = handling(host, dir);
    let mut table = game.read_entry(a, &e).unwrap();
    for (at, flip) in changes {
        table[*at] ^= flip;
    }
    let (file, patches) = game.rewrite_entry(a, &e, &table).unwrap();
    let folder = dir.join("packs").join(name);
    let range = |(k, (offset, bytes)): (usize, (u64, Vec<u8>))| {
        let path = folder.join(format!("{k}.bin"));
        let len = u64::try_from(bytes.len()).unwrap();
        host.put(&path, bytes);
        Range {
            file: file.clone(),
            offset,
            len,
            raw: true,
            old_sha256: None,
            new_sha256: None,
            file_stock: None,
            table: true,
            data: DataRef {
                path,
                offset: 0,
                len,
                zlib: false,
                xor: false,
            },
        }
    };
    patches.into_iter().enumerate().map(range).collect()
}
