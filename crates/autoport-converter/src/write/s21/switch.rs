//! A car's switch, `mods/<name>.dll`, written here rather than shipped as a binary.
//!
//! s21carloader adds the car while the file is in `mods` (the launcher renames a switched-off one
//! `.disabled`). It is loaded as a DLL and does nothing: an x64
//! image whose entry point returns `TRUE`, with no imports, and an empty relocation block so the
//! loader may place it anywhere.

use autoport_core::le::{self, Short};

/// The DOS header's size; the PE header follows it (`e_lfanew`).
const PE_AT: usize = 0x40;
/// Where the DOS header names the PE header's offset.
const LFANEW_AT: usize = 0x3c;
const DOS_MAGIC: &[u8] = b"MZ";
const PE_MAGIC: &[u8] = b"PE\0\0";
/// `IMAGE_FILE_MACHINE_AMD64`.
const MACHINE_AMD64: u16 = 0x8664;
/// The sections: code, then relocations.
const SECTIONS: u16 = 2;
/// The PE32+ optional header with its 16 data directories.
const OPTIONAL_SIZE: u16 = 0xf0;
/// `EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE | DLL`.
const FILE_FLAGS: u16 = 0x2022;
/// `PE32+`.
const PE32_PLUS: u16 = 0x20b;
/// The usual base of a 64-bit DLL.
const IMAGE_BASE: u64 = 0x1_8000_0000;
/// A section's alignment in memory: one page.
const PAGE: u32 = 0x1000;
/// A section's alignment in the file.
const FILE_ALIGN: u32 = 0x200;
/// Windows Vista and later (6.0), as OS and subsystem version.
const WINDOWS_MAJOR: u16 = 6;
/// `IMAGE_SUBSYSTEM_WINDOWS_GUI`.
const SUBSYSTEM_GUI: u16 = 2;
/// `HIGH_ENTROPY_VA | DYNAMIC_BASE | NX_COMPAT`.
const DLL_FLAGS: u16 = 0x160;
/// Stack and heap reserve.
const RESERVE: u64 = 0x10_0000;
/// The data directories.
const DIRECTORIES: u32 = 16;
/// `IMAGE_DIRECTORY_ENTRY_BASERELOC`.
const BASERELOC: usize = 5;
/// A section header's size.
const SECTION_HEADER: usize = 40;
/// `CNT_CODE | MEM_EXECUTE | MEM_READ`.
const CODE_FLAGS: u32 = 0x6000_0020;
/// `CNT_INITIALIZED_DATA | MEM_DISCARDABLE | MEM_READ`.
const RELOC_FLAGS: u32 = 0x4200_0040;
/// `mov eax, 1; ret`: `DllMain` returns `TRUE`.
const CODE: &[u8] = &[0xb8, 0x01, 0x00, 0x00, 0x00, 0xc3];
/// A relocation block's header: the page it covers and its size, with no entries.
const RELOC_BLOCK: u32 = 8;
/// The first section's place, in memory and in the file.
const TEXT_RVA: u32 = PAGE;
const TEXT_RAW: u32 = FILE_ALIGN;
/// The second section's place.
const RELOC_RVA: u32 = TEXT_RVA + PAGE;
const RELOC_RAW: u32 = TEXT_RAW + FILE_ALIGN;
/// The image's size in memory: headers and two sections, a page each.
const IMAGE_SIZE: u32 = RELOC_RVA + PAGE;
const FILE_SIZE: u32 = RELOC_RAW + FILE_ALIGN;
/// The fields of the optional header before its data directories.
const OPTIONAL_FIXED: usize = 112;
/// The bytes of one data directory.
const DIRECTORY: usize = 8;

/// The switch's bytes.
///
/// # Errors
/// A field written past the file's end: the layout's sizes disagree.
pub fn switch() -> Result<Vec<u8>, Short> {
    let mut out = Out {
        file: vec![0; usize::try_from(FILE_SIZE).unwrap_or_default()],
        short: Ok(()),
    };
    out.bytes(0, DOS_MAGIC);
    out.u32(LFANEW_AT, u32::try_from(PE_AT).unwrap_or_default());
    out.bytes(PE_AT, PE_MAGIC);
    let file = PE_AT + PE_MAGIC.len();
    out.u16(file, MACHINE_AMD64);
    out.u16(file + 2, SECTIONS);
    out.u16(file + OPTIONAL_SIZE_AT, OPTIONAL_SIZE);
    out.u16(file + FLAGS_AT, FILE_FLAGS);
    optional(&mut out, file + FILE_HEADER);
    let sections = file + FILE_HEADER + usize::from(OPTIONAL_SIZE);
    let text = Section {
        name: *b".text\0\0\0",
        size: CODE.len(),
        rva: TEXT_RVA,
        raw_at: TEXT_RAW,
        flags: CODE_FLAGS,
    };
    section(&mut out, sections, &text);
    let reloc = Section {
        name: *b".reloc\0\0",
        size: usize::try_from(RELOC_BLOCK).unwrap_or_default(),
        rva: RELOC_RVA,
        raw_at: RELOC_RAW,
        flags: RELOC_FLAGS,
    };
    section(&mut out, sections + SECTION_HEADER, &reloc);
    out.bytes(raw(TEXT_RAW), CODE);
    out.u32(raw(RELOC_RAW), TEXT_RVA);
    out.u32(raw(RELOC_RAW) + WORD, RELOC_BLOCK);
    out.short.map(|()| out.file)
}

/// Where the COFF file header holds the optional header's size, then the file flags.
const OPTIONAL_SIZE_AT: usize = 16;
const FLAGS_AT: usize = OPTIONAL_SIZE_AT + 2;
/// The COFF file header's size.
const FILE_HEADER: usize = 20;
const WORD: usize = 4;
const QUAD: usize = 8;

fn raw(at: u32) -> usize {
    usize::try_from(at).unwrap_or_default()
}

/// The PE32+ optional header at `at`, field by field.
fn optional(out: &mut Out, at: usize) {
    let mut f = Fields { out, at };
    f.u16(PE32_PLUS);
    f.u16(0); // linker version
    f.u32(FILE_ALIGN); // SizeOfCode
    f.u32(FILE_ALIGN); // SizeOfInitializedData
    f.u32(0); // SizeOfUninitializedData
    f.u32(TEXT_RVA); // AddressOfEntryPoint
    f.u32(TEXT_RVA); // BaseOfCode
    f.u64(IMAGE_BASE);
    f.u32(PAGE);
    f.u32(FILE_ALIGN);
    f.u16(WINDOWS_MAJOR); // OS
    f.u16(0);
    f.u32(0); // image version
    f.u16(WINDOWS_MAJOR); // subsystem
    f.u16(0);
    f.u32(0); // Win32VersionValue
    f.u32(IMAGE_SIZE);
    f.u32(FILE_ALIGN); // SizeOfHeaders
    f.u32(0); // CheckSum
    f.u16(SUBSYSTEM_GUI);
    f.u16(DLL_FLAGS);
    f.u64(RESERVE); // stack reserve
    f.u64(u64::from(PAGE)); // stack commit
    f.u64(RESERVE); // heap reserve
    f.u64(u64::from(PAGE)); // heap commit
    f.u32(0); // LoaderFlags
    f.u32(DIRECTORIES);
    let reloc = at + OPTIONAL_FIXED + BASERELOC * DIRECTORY;
    out.u32(reloc, RELOC_RVA);
    out.u32(reloc + WORD, RELOC_BLOCK);
}

/// A section header's own fields: its name, its size in memory, where it is in memory and in the
/// file, and its flags.
struct Section {
    name: [u8; QUAD],
    size: usize,
    rva: u32,
    raw_at: u32,
    flags: u32,
}

/// The header of section `s` at `at`.
fn section(out: &mut Out, at: usize, s: &Section) {
    out.bytes(at, &s.name);
    let mut f = Fields { out, at: at + QUAD };
    f.u32(u32::try_from(s.size).unwrap_or_default()); // VirtualSize
    f.u32(s.rva);
    f.u32(FILE_ALIGN); // SizeOfRawData
    f.u32(s.raw_at);
    f.u32(0); // relocations
    f.u32(0); // line numbers
    f.u32(0); // their counts
    f.u32(s.flags);
}

/// The file written, and the first write past its end: the writes after it are skipped.
struct Out {
    file: Vec<u8>,
    short: Result<(), Short>,
}

impl Out {
    fn bytes(&mut self, at: usize, b: &[u8]) {
        if self.short.is_ok() {
            self.short = le::put(&mut self.file, at, b);
        }
    }

    fn u16(&mut self, at: usize, v: u16) {
        self.bytes(at, &v.to_le_bytes());
    }

    fn u32(&mut self, at: usize, v: u32) {
        self.bytes(at, &v.to_le_bytes());
    }

    fn u64(&mut self, at: usize, v: u64) {
        self.bytes(at, &v.to_le_bytes());
    }
}

/// Consecutive fields from `at`.
struct Fields<'a> {
    out: &'a mut Out,
    at: usize,
}

impl Fields<'_> {
    fn u16(&mut self, v: u16) {
        self.out.u16(self.at, v);
        self.at += 2;
    }

    fn u32(&mut self, v: u32) {
        self.out.u32(self.at, v);
        self.at += WORD;
    }

    fn u64(&mut self, v: u64) {
        self.out.u64(self.at, v);
        self.at += QUAD;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use autoport_core::le::{u16_at, u32_at};

    fn at16(b: &[u8], at: usize) -> u16 {
        u16_at(b, at).unwrap()
    }

    fn at32(b: &[u8], at: usize) -> u32 {
        u32_at(b, at).unwrap()
    }

    #[test]
    fn an_x64_dll_whose_entry_returns_true() {
        let b = switch().unwrap();
        assert_eq!(b.len(), 0x600);
        assert_eq!(&b[..2], b"MZ");
        let pe = usize::try_from(at32(&b, 0x3c)).unwrap();
        assert_eq!(&b[pe..pe + 4], b"PE\0\0");
        assert_eq!(at16(&b, pe + 4), 0x8664);
        assert_eq!(at16(&b, pe + 22) & 0x2000, 0x2000, "a DLL");
        let opt = pe + 24;
        assert_eq!(at16(&b, opt), 0x20b);
        let entry = usize::try_from(at32(&b, opt + 16)).unwrap();
        // The entry point's page is the first section, at 0x200 in the file.
        assert_eq!(&b[entry - 0x1000 + 0x200..][..6], CODE);
        assert_eq!(at32(&b, opt + 112 + 5 * 8), 0x2000, "relocations");
        assert_eq!(&b[0x400..0x408], &[0, 0x10, 0, 0, 8, 0, 0, 0]);
    }
}
