//! Another mod's patch over the game's code where Autoport looks for it.
//!
//! What the bytes there are and where they lead, so the log says what probably holds the place
//! instead of only that a pattern is not found.
//!
//! A hook written over code changes a few bytes in a row and leaves the rest as it was: a pattern
//! that is not in the game may be there with one short run changed ([`patched_run`],
//! `signature::find_patched`). The bytes of that run are read as a patch ([`classify`]); one that
//! leads out of the game's image, or an `int3`, is another mod's ([`Patch::foreign`]). The hosts
//! read the memory and name the module a patch leads into.

use std::fmt;

use crate::span::Span;

/// Bytes read at a patched place: enough for the longest patch read here, `jmp [rip+0]` and the
/// address after it (14).
pub const LOOK: usize = 16;
/// The most bytes in a row a patch over a pattern changes, for [`patched_run`].
pub const WINDOW: usize = LOOK;
/// The fewest bytes of a pattern left as they were around the patch, for [`patched_run`]: fewer
/// would match elsewhere in the game too.
pub const KEPT: usize = 24;

/// `jmp rel32`, `jmp rel8`, `call rel32`.
const JMP: u8 = 0xE9;
const JMP_SHORT: u8 = 0xEB;
const CALL: u8 = 0xE8;
/// `FF /4` and `FF /2` with a RIP-relative operand: `jmp [rip+disp32]`, `call [rip+disp32]`.
const INDIRECT: u8 = 0xFF;
const JMP_VIA: u8 = 0x25;
const CALL_VIA: u8 = 0x15;
/// `int3`.
const INT3: u8 = 0xCC;
/// `mov rax, imm64; jmp rax` and `mov r11, imm64; jmp r11`.
const MOV_RAX: [u8; 2] = [0x48, 0xB8];
const JMP_RAX: [u8; 2] = [0xFF, 0xE0];
const MOV_R11: [u8; 2] = [0x49, 0xBB];
const JMP_R11: [u8; 3] = [0x41, 0xFF, 0xE3];
/// Where the register jump starts after a `mov reg, imm64`.
const IMM64_END: usize = MOV_RAX.len() + size_of::<u64>();
/// Bytes of a 32-bit displacement.
const REL32: usize = size_of::<i32>();

/// What a patch is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `jmp rel32` or `jmp rel8`: a detour's jump.
    Jump,
    /// `call rel32`.
    Call,
    /// `jmp [rip+disp32]` or `call [rip+disp32]`: to the address held next to it.
    Indirect,
    /// `mov rax, imm64; jmp rax` or the same with `r11`.
    Absolute,
    /// `int3`: a hook run by the breakpoint's exception, or a debugger's breakpoint.
    Breakpoint,
    /// A patch another mod staged with `PengVIn`, which refused ours over it.
    Staged,
    /// Other bytes: another version of the game, or a patch not read here.
    Other,
}

/// A patch at a place of the game's code, and where it leads when it is a jump or a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patch {
    pub kind: Kind,
    pub to: Option<usize>,
}

impl Patch {
    /// Whether it is another mod's.
    ///
    /// An `int3`, a staged patch, or a jump or call out of `image` (or to an address not read)
    /// is; a jump into the game is the game's own code, of another version.
    #[must_use]
    pub fn foreign(&self, image: Span) -> bool {
        match self.kind {
            Kind::Breakpoint | Kind::Staged => true,
            Kind::Other => false,
            Kind::Jump | Kind::Call | Kind::Indirect | Kind::Absolute => {
                self.to.is_none_or(|to| to < image.at || to >= image.end())
            }
        }
    }
}

impl fmt::Display for Patch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.kind {
            Kind::Jump => "a jump",
            Kind::Call => "a call",
            Kind::Indirect => "an indirect jump",
            Kind::Absolute => "an absolute jump",
            Kind::Breakpoint => "an int3 (a breakpoint hook)",
            Kind::Staged => "a patch staged with PengVIn",
            Kind::Other => "other bytes",
        })?;
        match self.to {
            Some(to) => write!(f, " to 0x{to:x}"),
            None => Ok(()),
        }
    }
}

/// The `N` bytes of `b` at `at`.
fn bytes_at<const N: usize>(b: &[u8], at: usize) -> Option<[u8; N]> {
    let end = at.checked_add(N)?;
    b.get(at..end)?.try_into().ok()
}

/// The patch whose bytes at `site` are `now`. `slot` reads the address held at an address, for
/// an indirect jump's target; `None` where it can't.
#[must_use]
pub fn classify(site: usize, now: [u8; LOOK], slot: impl FnOnce(usize) -> Option<usize>) -> Patch {
    // where a displacement at `at` of `now` leads: from the end of the displacement
    let rel32 = |at: usize| {
        let rel = i32::from_le_bytes(bytes_at(&now, at)?);
        let next = site.checked_add(at + REL32)?;
        next.checked_add_signed(isize::try_from(rel).ok()?)
    };
    let imm64 = || usize::try_from(u64::from_le_bytes(bytes_at(&now, MOV_RAX.len())?)).ok();
    let register_jump = |mov: &[u8], jump: &[u8]| {
        now.starts_with(mov) && now.get(IMM64_END..IMM64_END + jump.len()) == Some(jump)
    };
    let (kind, to) = match now {
        [JMP, ..] => (Kind::Jump, rel32(1)),
        [CALL, ..] => (Kind::Call, rel32(1)),
        [JMP_SHORT, rel, ..] => (
            Kind::Jump,
            site.checked_add(2)
                .and_then(|next| next.checked_add_signed(isize::from(rel.cast_signed()))),
        ),
        [INDIRECT, JMP_VIA | CALL_VIA, ..] => (Kind::Indirect, rel32(2).and_then(slot)),
        [INT3, ..] => (Kind::Breakpoint, None),
        _ if register_jump(&MOV_RAX, &JMP_RAX) || register_jump(&MOV_R11, &JMP_R11) => {
            (Kind::Absolute, imm64())
        }
        _ => (Kind::Other, None),
    };
    Patch { kind, to }
}

/// Where bytes of the length of `pattern` differ from it as a patch over it would.
///
/// One run of at most [`WINDOW`] bytes, from its first byte that differs to its last, with at
/// least [`KEPT`] bytes of the pattern around it; `None` when they are alike or differ otherwise.
pub fn patched_run(pattern: &[u8]) -> impl Fn(&[u8]) -> Option<Span> + '_ {
    move |now| {
        if now.len() != pattern.len() {
            return None;
        }
        let differs = |(a, b): (&u8, &u8)| a != b;
        let first = now.iter().zip(pattern).position(differs)?;
        let last = now.iter().zip(pattern).rposition(differs)?;
        let len = last + 1 - first;
        (len <= WINDOW && pattern.len() - len >= KEPT).then_some(Span { at: first, len })
    }
}

/// Another mod's patch at a place Autoport looks for: where, what, and the module it leads into
/// as the host names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// The RVA of its first byte.
    pub rva: usize,
    pub patch: Patch,
    /// The module (or the memory) its target is in; `None` when the host can't tell.
    pub module: Option<String>,
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at game +0x{:x}", self.patch, self.rva)?;
        match &self.module {
            Some(m) => write!(f, ", into {m}"),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(head: &[u8]) -> [u8; LOOK] {
        let mut now = [0x90u8; LOOK];
        now[..head.len()].copy_from_slice(head);
        now
    }

    const SITE: usize = 0x1_4000_1000;
    const IMAGE: Span = Span {
        at: 0x1_4000_0000,
        len: 0x10_0000,
    };

    fn read(_: usize) -> Option<usize> {
        None
    }

    #[test]
    fn jumps_and_calls_are_read_with_their_target() {
        let jump = classify(SITE, at(&[JMP, 0x10, 0, 0, 0]), read);
        assert_eq!(
            jump,
            Patch {
                kind: Kind::Jump,
                to: Some(SITE + 5 + 0x10)
            }
        );
        assert!(!jump.foreign(IMAGE), "a jump into the game is the game's");
        let back = classify(SITE, at(&[CALL, 0xFB, 0xFF, 0xFF, 0xFF]), read);
        assert_eq!(
            back,
            Patch {
                kind: Kind::Call,
                to: Some(SITE)
            }
        );
        let short = classify(SITE, at(&[JMP_SHORT, 0xFE]), read);
        assert_eq!(short.to, Some(SITE));
        // out of the image: 0x7FF0_0000 past the site
        let out = classify(SITE, at(&[JMP, 0, 0, 0xF0, 0x7F]), read);
        assert!(out.foreign(IMAGE));
        assert_eq!(
            out.to_string(),
            format!("a jump to 0x{:x}", SITE + 5 + 0x7FF0_0000)
        );
    }

    #[test]
    fn indirect_and_absolute_jumps_lead_to_their_address() {
        let slot = |want: usize| move |a: usize| (a == want).then_some(0x7FFA_0000_1000usize);
        let via = classify(SITE, at(&[INDIRECT, JMP_VIA, 0, 0, 0, 0]), slot(SITE + 6));
        assert_eq!(
            via,
            Patch {
                kind: Kind::Indirect,
                to: Some(0x7FFA_0000_1000)
            }
        );
        assert!(via.foreign(IMAGE));
        let unread = classify(SITE, at(&[INDIRECT, CALL_VIA, 8, 0, 0, 0]), read);
        assert_eq!(
            unread,
            Patch {
                kind: Kind::Indirect,
                to: None
            }
        );
        assert!(unread.foreign(IMAGE));
        let mut rax = at(&MOV_RAX);
        rax[2..10].copy_from_slice(&0x7FFA_0000_2000u64.to_le_bytes());
        rax[10..12].copy_from_slice(&JMP_RAX);
        assert_eq!(classify(SITE, rax, read).to, Some(0x7FFA_0000_2000));
        let mut r11 = at(&MOV_R11);
        r11[10..13].copy_from_slice(&JMP_R11);
        assert_eq!(classify(SITE, r11, read).kind, Kind::Absolute);
        // a mov not followed by its jump is other code
        assert_eq!(classify(SITE, at(&MOV_RAX), read).kind, Kind::Other);
    }

    #[test]
    fn a_breakpoint_is_foreign_and_other_bytes_are_not() {
        let int3 = classify(SITE, at(&[INT3]), read);
        assert!(int3.foreign(IMAGE));
        assert_eq!(int3.to_string(), "an int3 (a breakpoint hook)");
        let other = classify(SITE, at(&[0x48, 0x8B]), read);
        assert_eq!(other.kind, Kind::Other);
        assert!(!other.foreign(IMAGE));
        let staged = Patch {
            kind: Kind::Staged,
            to: None,
        };
        assert!(staged.foreign(IMAGE));
    }

    #[test]
    fn a_short_run_changed_is_a_patch_and_more_is_not() {
        let pattern: Vec<u8> = (0..40).collect();
        let run = patched_run(&pattern);
        let mut now = pattern.clone();
        assert_eq!(run(&now), None);
        now[3..8].copy_from_slice(&[JMP, 1, 2, 3, 4]);
        assert_eq!(run(&now), Some(Span { at: 3, len: 5 }));
        now[3 + WINDOW] = 0xFF;
        assert_eq!(run(&now), None, "longer than a patch");
        assert_eq!(run(&now[1..]), None);
        let short: Vec<u8> = (0..u8::try_from(KEPT + 4).unwrap()).collect();
        let mut five = short.clone();
        five[..5].copy_from_slice(&[JMP; 5]);
        assert_eq!(
            patched_run(&short)(&five),
            None,
            "too little left to know it by"
        );
    }

    #[test]
    fn a_held_place_names_its_module() {
        let held = Held {
            rva: 0xDE_F2C3,
            patch: Patch {
                kind: Kind::Jump,
                to: Some(0x7FFA_0000_1000),
            },
            module: Some("engine_swap.asi".into()),
        };
        assert_eq!(
            held.to_string(),
            "a jump to 0x7ffa00001000 at game +0xdef2c3, into engine_swap.asi"
        );
        let bare = Held {
            module: None,
            ..held
        };
        assert!(bare.to_string().ends_with("+0xdef2c3"));
    }
}
