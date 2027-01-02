//! Made-up one-file mods of VI Car Studio, laid out as its `ModExport.cs` (`Pack`) writes them: the
//! loader's bytes (and vicerpf's on a `.dll`), the gzipped `vcs1` entries, then the trailer.

use std::io::Write as _;

use crate::error::Fallible;

/// Which launchers the file is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loader {
    /// A `.dll` for the Windows launchers: `VCSDLL01`, with vicerpf's builder behind the loader.
    Dll,
    /// A `.so` for `PengVIn`: `VCSCAR01`.
    So,
}

/// Stand-ins for the binaries a real file carries: never loaded, only read past.
const WINDOWS_LOADER: &[u8] = b"MZ stand-in for the Windows loader";
const BUILDER: &[u8] = b"MZ stand-in for vicerpf.exe";
const LINUX_LOADER: &[u8] = b"\x7fELF stand-in for the PengVIn loader";
/// The version a `.dll` names: 0.4.0, 16 bits each.
const VERSION: u64 = 0x0000_0004_0000_0000;
/// Each entry's time, in nanoseconds since 1970.
const TIME: u64 = 1_700_000_000_123_456_700;

/// A one-file mod for `loader` of `entries` (name, bytes), in that order.
///
/// # Errors
/// A name or size too large, or the encoder fails.
pub fn one_file(loader: Loader, entries: &[(&str, &[u8])]) -> Fallible<Vec<u8>> {
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(b"vcs1")?;
    for (name, bytes) in entries {
        let name_len = i32::try_from(name.len())?;
        z.write_all(&name_len.to_le_bytes())?;
        z.write_all(name.as_bytes())?;
        z.write_all(&TIME.to_le_bytes())?;
        let size = u64::try_from(bytes.len())?;
        z.write_all(&size.to_le_bytes())?;
        z.write_all(bytes)?;
    }
    z.write_all(&0i32.to_le_bytes())?;
    let stream = z.finish()?;
    let mut out = match loader {
        Loader::Dll => WINDOWS_LOADER.to_vec(),
        Loader::So => LINUX_LOADER.to_vec(),
    };
    let tool = u64::try_from(out.len())?;
    if loader == Loader::Dll {
        out.extend(BUILDER);
    }
    let at = u64::try_from(out.len())?;
    out.extend(&stream);
    let len = u64::try_from(stream.len())?;
    match loader {
        Loader::Dll => {
            out.extend(b"VCSDLL01");
            for n in [VERSION, tool, at - tool] {
                out.extend(n.to_le_bytes());
            }
        }
        Loader::So => out.extend(b"VCSCAR01"),
    }
    out.extend(at.to_le_bytes());
    out.extend(len.to_le_bytes());
    Ok(out)
}
