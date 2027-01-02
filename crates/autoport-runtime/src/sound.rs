//! Add-on cars' engine sound: their donor's, set in the game's memory as the game looks it up.
//!
//! After Hazey's `loader/source/hazeyloader.c` (Hazey Standalone Cars, `RandomNoob402`, `588805c`):
//! the game picks a vehicle's engine and exhaust sound by its model's name, so a new model gets a
//! spare one. One call, in the code that sets a vehicle's audio up, goes to the function that looks
//! the sound up (`lookup(audio, spare)`). That function first takes the sound id at
//! `audio + 0x62C` when it is not 0 (and clears it), then the model's name, then `spare`.
//! Hazey redirects that call; Autoport has VISE hook the function itself at its entry
//! (`register_hook`, ABI 1.6), which is the same: its arguments are the call's, and its own reads
//! of the audio object are those the hook makes. The hook writes the donor's sound id there for
//! our add-ons only, then calls the function as it was (VISE's `original`): the game's, or another
//! mod's detour of it, which VISE chains after the hook. An id already set is never overwritten.
//!
//! The function is found through its call, by the bytes around it, as `LNcarLoader` finds that
//! code (`k_car_audio` in its `src/loader/LNcarLoader.c`, cmury10, `446966e`), not by address: in
//! 1.0.2.1 the pattern is at `+0xDEF295`, the call at `+0xDEF2C3` and the function at `+0xDEF480`.
//! `LNcarLoader` rewrites the code around the call to look the sound up by the model's
//! `audioNameHash`; a hook on the function leaves that code to other mods and needs no data
//! change. The hosts read the game's memory (the VISE plugin on Windows, the `PengVIn` mod on
//! Linux) and the plugin asks VISE for the hook; this module finds the function, picks each
//! add-on's donor and decides what the hook writes.

use std::fmt;

use crate::foreign::Held;
use crate::signature::{self, Section};
use autoport_ir::hash::name_hash;
use autoport_ir::span::Span;
use vicerpf_core::hash::joaat;

/// The code around the call, ending with its `E8`.
///
/// `mov rax,[rcx+0xB0]; mov rsi,rcx; mov r8d,<bike spare>; mov edx,<car spare>; mov al,[rax+0xFA]; lea ecx,[rax-7]; cmp cl,2; mov rcx,rsi; cmovb edx,r8d;
/// cmp al,2; cmove edx,r8d; call`.
pub const PATTERN: [u8; 47] = [
    0x48, 0x8B, 0x81, 0xB0, 0x00, 0x00, 0x00, 0x48, 0x89, 0xCE, 0x41, 0xB8, 0xB8, 0xA6, 0xEA, 0x5D,
    0xBA, 0xCB, 0x76, 0x75, 0xFB, 0x8A, 0x80, 0xFA, 0x00, 0x00, 0x00, 0x8D, 0x48, 0xF9, 0x80, 0xF9,
    0x02, 0x48, 0x89, 0xF1, 0x41, 0x0F, 0x42, 0xD0, 0x3C, 0x02, 0x41, 0x0F, 0x44, 0xD0, 0xE8,
];
/// Where in [`PATTERN`] the call starts.
pub const CALL_AT: usize = 46;
/// A near call: `E8` and a 32-bit displacement from the next instruction.
pub const CALL: u8 = 0xE8;
pub const CALL_LEN: usize = 5;
/// The function's own first instructions: `push rsi; push rdi; push rbx; sub rsp,0x30`.
pub const PROLOGUE: [u8; 7] = [0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30];
/// What a function another mod detoured starts with: `jmp rel32`, or `jmp [..]`.
const JMP: u8 = 0xE9;
const JMP_FAR: u8 = 0xFF;

/// In the audio object: its vehicle.
pub const AUDIO_VEHICLE: usize = 0xB0;
/// In the vehicle: its model info.
pub const VEHICLE_MODEL: usize = 0x20;
/// In the model info: its 64-bit name hash.
pub const MODEL_HASH: usize = 0x60;
/// In the audio object: the 32-bit sound id the lookup takes first.
pub const SOUND_ID: usize = 0x62C;

/// Why add-on cars keep the game's spare sound.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The code is not there once, or can't be read: another version of the game, or another mod
    /// rewrote it.
    #[error("the sound lookup's call: {0}")]
    Scan(#[from] signature::Error),
    /// The bytes at the call are not a near call.
    #[error("the sound lookup's call is not a call")]
    NotCall,
    /// The function the call goes to starts with these bytes, not the game's nor a jump.
    #[error("the sound lookup starts with {0:02x?}, neither the game's nor a jump; left alone")]
    Start([u8; PROLOGUE.len()]),
    /// The call goes out of the game's image: another mod redirected it, and the function it
    /// went to is not known.
    #[error("the sound lookup's call goes out of the game, redirected by another mod; left to it")]
    Elsewhere,
    /// The hook was asked for twice in one process.
    #[error("the engine sound hook is already set up")]
    Twice,
    /// The host's VISE has no function hooks (`"hooks"`, ABI 1.6).
    #[error("this VISE has no function hooks (\"hooks\")")]
    NoHooks,
    /// VISE refused the hook, with this status; its log says why.
    #[error("VISE refused the hook on the sound lookup ({0}); left alone")]
    Refused(&'static str),
    /// The host gave no game image.
    #[error("the host gave no game image")]
    NoImage,
    /// Another mod's patch is over the code or the call, read: left to it.
    #[error("another mod patches the sound lookup's call: {0}; left to it")]
    Held(Held),
}

/// The RVA of the call: the one place of [`PATTERN`] in `sections`, plus [`CALL_AT`]. `read` as
/// for [`signature::find_once`].
///
/// # Errors
/// The pattern is there other than once, or a section can't be read.
pub fn find(
    sections: &[Section],
    read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Result<usize, Error> {
    Ok(signature::find_once(sections, &PATTERN, read)? + CALL_AT)
}

/// A near call: where it is and where it goes, as addresses (or both as RVAs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call {
    pub site: usize,
    pub target: usize,
    /// Its displacement, from the end of the call.
    pub rel: i32,
}

impl Call {
    /// The call at `site` whose bytes are `bytes`.
    ///
    /// # Errors
    /// They are not a near call ([`Error::NotCall`]).
    pub fn read(site: usize, bytes: [u8; CALL_LEN]) -> Result<Self, Error> {
        let [op, rel @ ..] = bytes;
        if op != CALL {
            return Err(Error::NotCall);
        }
        let rel = i32::from_le_bytes(rel);
        let next = site.checked_add(CALL_LEN).ok_or(Error::NotCall)?;
        let step = isize::try_from(rel).map_err(|_| Error::NotCall)?;
        let target = next.checked_add_signed(step).ok_or(Error::NotCall)?;
        Ok(Self { site, target, rel })
    }
}

/// What the function the call goes to starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// The game's own first instructions.
    Own,
    /// A jump: another mod detoured it (an engine swap mod).
    Detoured,
}

/// What the function's first bytes, `now`, say.
///
/// # Errors
/// Neither the game's nor a jump ([`Error::Start`]).
pub const fn start(now: [u8; PROLOGUE.len()]) -> Result<Start, Error> {
    match now {
        PROLOGUE => Ok(Start::Own),
        [JMP | JMP_FAR, ..] => Ok(Start::Detoured),
        _ => Err(Error::Start(now)),
    }
}

/// The sound lookup, found through its call: where VISE hooks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lookup {
    /// The call's RVA.
    pub call: usize,
    /// The function's RVA: its entry, which VISE hooks.
    pub rva: usize,
    /// What it starts with.
    pub start: Start,
    /// Its first bytes as they are now, which the function must still start with when VISE hooks
    /// it (`expected`): the game's own, or another mod's jump and the game's bytes after it.
    pub expected: [u8; PROLOGUE.len()],
}

/// The sound lookup in the game image `image` (its base and size), whose executable sections are
/// `sections`: found by its call. `read` as for [`signature::find_once`], by RVA.
///
/// # Errors
/// The call is not found once or can't be read, is not a call, goes out of the image
/// ([`Error::Elsewhere`]), or its function starts with unknown code ([`Error::Start`]).
pub fn locate(
    sections: &[Section],
    image: Span,
    mut read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Result<Lookup, Error> {
    let at = find(sections, &mut read)?;
    let mut bytes = [0u8; CALL_LEN];
    if !read(at, &mut bytes) {
        return Err(Error::Scan(signature::Error::Unread(at)));
    }
    let site = image.at.checked_add(at).ok_or(Error::NotCall)?;
    let call = Call::read(site, bytes)?;
    let rva = call
        .target
        .checked_sub(image.at)
        .filter(|r| *r < image.len)
        .ok_or(Error::Elsewhere)?;
    let mut now = [0u8; PROLOGUE.len()];
    if !read(rva, &mut now) {
        return Err(Error::Scan(signature::Error::Unread(rva)));
    }
    Ok(Lookup {
        call: at,
        rva,
        start: start(now)?,
        expected: now,
    })
}

/// Where a donor's name came from, in the order they are taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum By {
    /// The car's own: an s21 car's `sound` (Hazey's cars) or `audio` (`LNcarLoader`'s), which
    /// `autoport convert` writes from a V mod's `audioNameHash`.
    Car,
    /// Valet's `[sound] like`.
    Valet,
    /// The stock car it is made from: its `.like` donor, or its catalogue rows' donor.
    Donor,
}

impl fmt::Display for By {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Car => "its own",
            Self::Valet => "valet.ini [sound] like",
            Self::Donor => "its donor's",
        })
    }
}

/// The stock cars a new model could take its sound from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sources<'a> {
    pub car: Option<&'a str>,
    pub valet: Option<&'a str>,
    pub donor: Option<&'a str>,
}

impl Sources<'_> {
    /// The first one given, in the order of [`By`], lowercase.
    #[must_use]
    pub fn choose(self) -> Option<Choice> {
        [
            (By::Car, self.car),
            (By::Valet, self.valet),
            (By::Donor, self.donor),
        ]
        .into_iter()
        .find_map(|(by, name)| {
            let name = name?.trim();
            (!name.is_empty()).then(|| Choice {
                by,
                donor: name.to_ascii_lowercase(),
            })
        })
    }
}

/// The stock car a new model takes its sound from, and where its name came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub by: By,
    pub donor: String,
}

/// The row of the choice, in its car's span (`autoport_ir::log`).
impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "engine sound of {} ({})", self.donor, self.by)
    }
}

/// The donor's sound id of each add-on, by its model's 64-bit name hash.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    cars: Vec<(u64, u32)>,
}

impl Table {
    /// The table of `cars` (model name, donor name): the first of a model counts.
    #[must_use]
    pub fn new<'a>(cars: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut cars: Vec<(u64, u32)> = cars
            .into_iter()
            .map(|(model, donor)| (name_hash(model), joaat(donor)))
            .collect();
        cars.sort_by_key(|(model, _)| *model);
        cars.dedup_by_key(|(model, _)| *model);
        Self { cars }
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.cars.len()
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.cars.is_empty()
    }

    /// The donor's sound id of the model `model`.
    #[must_use]
    pub fn donor(&self, model: u64) -> Option<u32> {
        let at = self.cars.binary_search_by_key(&model, |(m, _)| *m).ok()?;
        self.cars.get(at).map(|(_, d)| *d)
    }

    /// The sound id to write at `audio +` [`SOUND_ID`], where it is `now`: the donor's when it is
    /// 0 and the audio object's vehicle is one of ours. `read` reads 8 bytes at an address, `None`
    /// where it can't; the chain is the game's own (`audio + 0xB0 -> + 0x20 -> + 0x60`), each
    /// pointer checked not to be null.
    #[must_use]
    pub fn fill(
        &self,
        audio: usize,
        now: u32,
        mut read: impl FnMut(usize) -> Option<u64>,
    ) -> Option<u32> {
        if now != 0 || self.is_empty() {
            return None;
        }
        let mut field = |object: usize, at: usize| {
            read(object.checked_add(at)?)
                .filter(|v| *v != 0)
                .and_then(|v| usize::try_from(v).ok())
        };
        let vehicle = field(audio, AUDIO_VEHICLE)?;
        let model = field(vehicle, VEHICLE_MODEL)?;
        let at = model.checked_add(MODEL_HASH)?;
        let hash = read(at)?;
        self.donor(hash)
    }
}

/// The log line of VISE's hook on `lookup`, for `cars` add-ons.
#[must_use]
pub fn hooked(lookup: &Lookup, cars: usize) -> String {
    let chain = match lookup.start {
        Start::Own => "",
        Start::Detoured => "; the lookup is another mod's detour, called after",
    };
    format!(
        "engine sound: {cars} add-on(s) take their donor's (VISE hook on game +0x{:x}, called at \
         +0x{:x}){chain}",
        lookup.rva, lookup.call
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::foreign::{self, Kind, LOOK};
    use crate::signature::tests::{image, reader};

    /// A made-up game: the pattern at 0x40 of its code, its call going to a function at 0x100.
    fn game(function: [u8; PROLOGUE.len()]) -> Vec<u8> {
        let mut text = vec![0xCCu8; 0x200];
        text[0x40..0x40 + PATTERN.len()].copy_from_slice(&PATTERN);
        let call = 0x40 + CALL_AT;
        let rel = i32::try_from(0x100 - (call + CALL_LEN)).unwrap();
        text[call + 1..call + CALL_LEN].copy_from_slice(&rel.to_le_bytes());
        text[0x100..0x100 + PROLOGUE.len()].copy_from_slice(&function);
        image(&text)
    }

    fn call_in(b: &[u8]) -> Result<Call, Error> {
        let sections = signature::executable_sections(&b[..signature::HEADERS])?;
        let rva = find(&sections, reader(b))?;
        Call::read(rva, b[rva..rva + CALL_LEN].try_into().unwrap())
    }

    fn locate_in(b: &[u8]) -> Result<Lookup, Error> {
        let sections = signature::executable_sections(&b[..signature::HEADERS])?;
        locate(
            &sections,
            Span {
                at: 0,
                len: b.len(),
            },
            reader(b),
        )
    }

    #[test]
    fn the_lookup_is_found_through_its_call() {
        let b = game(PROLOGUE);
        let call = call_in(&b).unwrap();
        assert_eq!(call.site, 0x2040 + CALL_AT);
        assert_eq!(call.target, 0x2100);
        let lookup = locate_in(&b).unwrap();
        assert_eq!(
            lookup,
            Lookup {
                call: call.site,
                rva: 0x2100,
                start: Start::Own,
                expected: PROLOGUE,
            }
        );
        assert_eq!(
            hooked(&lookup, 3),
            "engine sound: 3 add-on(s) take their donor's (VISE hook on game +0x2100, called at \
             +0x206e)"
        );
        // at a base: the same RVAs
        let sections = signature::executable_sections(&b[..signature::HEADERS]).unwrap();
        assert_eq!(
            locate(
                &sections,
                Span {
                    at: 0x1_4000_0000,
                    len: b.len()
                },
                reader(&b)
            ),
            Ok(lookup)
        );
    }

    /// Another mod's detour of the lookup is chained after the hook, and its bytes are what VISE
    /// checks; other code is left alone, and so is a call out of the game, a game without the
    /// code, or with it twice.
    #[test]
    fn another_version_or_mod_is_refused_cleanly() {
        let mut detour = PROLOGUE;
        detour[..CALL_LEN].copy_from_slice(&[JMP, 0x10, 0, 0, 0]);
        assert_eq!(start(detour), Ok(Start::Detoured));
        let lookup = locate_in(&game(detour)).unwrap();
        assert_eq!((lookup.start, lookup.expected), (Start::Detoured, detour));
        assert!(hooked(&lookup, 1).ends_with("another mod's detour, called after"));
        let other = [0x48, 0x89, 0x5C, 0x24, 0x08, 0x57, 0x90];
        assert_eq!(start(other), Err(Error::Start(other)));
        assert_eq!(locate_in(&game(other)), Err(Error::Start(other)));
        assert!(Error::Start(other).to_string().contains("left alone"));
        // the call redirected out of the image
        let mut b = game(PROLOGUE);
        let call = 0x2040 + CALL_AT;
        b[call + 1..call + CALL_LEN].copy_from_slice(&0x1000_0000i32.to_le_bytes());
        assert_eq!(locate_in(&b), Err(Error::Elsewhere));
        let mut text = vec![0u8; 0x200];
        assert_eq!(
            call_in(&image(&text)),
            Err(Error::Scan(signature::Error::Found(0)))
        );
        text[..PATTERN.len()].copy_from_slice(&PATTERN);
        text[0x100..0x100 + PATTERN.len()].copy_from_slice(&PATTERN);
        assert_eq!(
            call_in(&image(&text)),
            Err(Error::Scan(signature::Error::Found(2)))
        );
        assert_eq!(Call::read(0, [0x90; CALL_LEN]), Err(Error::NotCall));
    }

    /// A detour's jump over the code: not found, then found patched, read and named.
    #[test]
    fn a_jump_over_the_code_is_found_and_read() {
        let mut b = game(PROLOGUE);
        let at = 0x2040 + 4;
        // jmp +0x1000_0000: out of the made-up image
        b[at..at + CALL_LEN].copy_from_slice(&[0xE9, 0, 0, 0, 0x10]);
        assert_eq!(call_in(&b), Err(Error::Scan(signature::Error::Found(0))));
        let sections = signature::executable_sections(&b[..signature::HEADERS]).unwrap();
        let rva = signature::find_patched(&sections, &PATTERN, reader(&b)).unwrap();
        assert_eq!(rva, at);
        let now: [u8; LOOK] = b[rva..rva + LOOK].try_into().unwrap();
        let patch = foreign::classify(rva, now, |_| None);
        assert_eq!(patch.kind, Kind::Jump);
        assert!(patch.foreign(Span {
            at: 0,
            len: b.len()
        }));
        let held = Error::Held(Held {
            rva,
            patch,
            module: Some("swap.asi".into()),
        });
        assert_eq!(
            held.to_string(),
            "another mod patches the sound lookup's call: a jump to 0x10002049 at game +0x2044, \
             into swap.asi; left to it"
        );
        // the code as the game has it is no patch
        assert_eq!(
            signature::find_patched(&sections, &PATTERN, reader(&game(PROLOGUE))),
            Err(signature::Error::Found(0))
        );
    }

    #[test]
    fn a_call_goes_where_its_displacement_says() {
        let call = Call::read(0x1001, [CALL, 0x10, 0, 0, 0]).unwrap();
        assert_eq!((call.target, call.rel), (0x1016, 0x10));
        let back = Call::read(0x1001, [CALL, 0xFB, 0xFF, 0xFF, 0xFF]).unwrap();
        assert_eq!(back.target, 0x1001);
        assert_eq!(
            Call::read(0, [CALL, 0xF0, 0xFF, 0xFF, 0xFF]),
            Err(Error::NotCall)
        );
    }

    /// The car's own sound first, then Valet's, then its donor's; empty names don't count.
    #[test]
    fn the_donor_is_chosen_in_order() {
        let all = Sources {
            car: Some("Jugular"),
            valet: Some("schafter3"),
            donor: Some("futo"),
        };
        let choice = all.choose().unwrap();
        assert_eq!((choice.by, choice.donor.as_str()), (By::Car, "jugular"));
        let valet = Sources {
            car: Some(" "),
            ..all
        };
        assert_eq!(valet.choose().unwrap().by, By::Valet);
        let donor = Sources {
            car: None,
            valet: None,
            ..all
        };
        assert_eq!(donor.choose().unwrap().donor, "futo");
        assert_eq!(Sources::default().choose(), None);
        assert_eq!(choice.to_string(), "engine sound of jugular (its own)");
    }

    /// The hook writes the donor's id for our models only, and only where none is set; the
    /// spec's checks of the hash.
    #[test]
    fn the_table_fills_only_an_unset_id_of_our_models() {
        let table = Table::new([("g468", "jugular"), ("s65", "schafter3"), ("g468", "futo")]);
        assert_eq!(table.len(), 2);
        let g468 = name_hash("g468");
        assert_eq!(table.donor(g468), Some(0xF38C_4245));
        assert_eq!(table.donor(name_hash("s65")), Some(0xA774_B5A6));
        let (audio, vehicle, model) = (0x1000usize, 0x2000usize, 0x3000usize);
        let at = |p: usize| u64::try_from(p).unwrap();
        let memory = |hash: u64| {
            BTreeMap::from([
                (audio + AUDIO_VEHICLE, at(vehicle)),
                (vehicle + VEHICLE_MODEL, at(model)),
                (model + MODEL_HASH, hash),
            ])
        };
        let ours = memory(g468);
        let read = |m: &BTreeMap<usize, u64>| {
            let m = m.clone();
            move |at: usize| m.get(&at).copied()
        };
        assert_eq!(table.fill(audio, 0, read(&ours)), Some(0xF38C_4245));
        assert_eq!(table.fill(audio, 7, read(&ours)), None);
        assert_eq!(table.fill(audio, 0, read(&memory(name_hash("futo")))), None);
        let mut no_vehicle = ours;
        no_vehicle.insert(audio + AUDIO_VEHICLE, 0);
        assert_eq!(table.fill(audio, 0, read(&no_vehicle)), None);
        assert_eq!(Table::default().fill(audio, 0, read(&memory(g468))), None);
    }
}
