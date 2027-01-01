//! WAV files in the one form hazey's sound packs keep them in: mono, 48 kHz, 16-bit PCM behind a
//! plain 44-byte header, which VISE's engine sound plays as it is.
//!
//! [`canonical`] gives a file in that form back as it is, and makes one of any other PCM or float
//! WAV: its channels mixed into one, resampled to 48 kHz, an effect past its most length cut with a
//! short fade. After Hazey Car Loader 2.0's `code/app/sound.ps1` (`CheckWave`, `ToWave`; by hazey,
//! <https://github.com/RandomNoob402/Hazey-Car-Loader-2.0>, `215a711`).

use std::borrow::Cow;
use std::fmt;

use crate::text::usize_of;

/// The sample rate made, in samples a second.
pub const RATE: u32 = 48_000;
/// The plain header: `RIFF`, `WAVE`, a 16-byte `fmt ` chunk and the `data` chunk's head.
const HEADER: usize = 44;
const RIFF: &[u8; 4] = b"RIFF";
const WAVE: &[u8; 4] = b"WAVE";
const FMT: &[u8; 4] = b"fmt ";
const DATA: &[u8; 4] = b"data";
/// A chunk's head: its tag and its length.
const CHUNK_HEAD: usize = 8;
/// Where the `RIFF` chunk's length and the form tag (`WAVE`) are, and where its first chunk starts.
const RIFF_LEN_AT: usize = 4;
const FORM_AT: usize = 8;
const FIRST_CHUNK: usize = 12;
/// The plain `fmt ` chunk's length.
const FMT_LEN: u32 = 16;
/// Fields of the `fmt ` chunk, from its start.
const FMT_CHANNELS: usize = 2;
const FMT_RATE: usize = 4;
const FMT_BITS: usize = 14;
/// `WAVE_FORMAT_EXTENSIBLE`'s sub-format, whose first two bytes are the format.
const FMT_SUBFORMAT: usize = 24;
const PCM: u16 = 1;
const FLOAT: u16 = 3;
const EXTENSIBLE: u16 = 0xFFFE;
const MONO: u16 = 1;
/// The most channels and the rates taken.
const MOST_CHANNELS: u16 = 8;
const LEAST_RATE: u32 = 8_000;
const MOST_RATE: u32 = 192_000;
const BITS_PER_BYTE: u16 = 8;
const BITS_16: u16 = 16;
const BITS_24: u16 = 24;
const BITS_32: u16 = 32;
/// The fewest samples a sound has.
const FEWEST: usize = 2;
/// Samples faded out at the end of a sound cut to its most length.
const FADE: usize = 480;
/// 8-bit samples are unsigned around this.
const U8_MIDDLE: f64 = 128.0;
/// Scales to a 16-bit sample: from 8 bits, from 24 bits (down), from 32 bits (down).
const FROM_8: f64 = 256.0;
const FROM_24: f64 = 256.0;
const FROM_32: f64 = 65_536.0;

/// What a sound is, which says how long it may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// An RPM loop: at most 20 seconds, refused when longer.
    Loop,
    /// An effect: at most four seconds, cut when longer.
    Effect,
}

impl Kind {
    /// The most samples at [`RATE`].
    const fn most(self) -> usize {
        match self {
            Self::Loop => 960_000,
            Self::Effect => 192_000,
        }
    }
}

/// Why a file is not made into a WAV of the one form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Not a RIFF WAVE file with a `fmt ` and a `data` chunk (an MP3 or an OGG).
    NotWav,
    /// A format other than 8, 16, 24 or 32-bit PCM or 32-bit float, or more than eight channels,
    /// or a rate out of 8 to 192 kHz.
    Format,
    /// Fewer than two samples.
    Empty,
    /// A loop past 20 seconds.
    TooLong,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotWav => "not a WAV file; use PCM WAV, not MP3 or OGG",
            Self::Format => "a WAV of a format not taken (8 to 32-bit PCM or 32-bit float, 1 to 8 channels, 8 to 192 kHz)",
            Self::Empty => "no sound in it",
            Self::TooLong => "longer than 20 seconds",
        })
    }
}

impl std::error::Error for Error {}

/// How the samples of a file are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Layout {
    format: u16,
    channels: u16,
    rate: u32,
    bits: u16,
}

/// The one form: mono, [`RATE`], 16 bits.
const ONE_FORM: Layout = Layout {
    format: PCM,
    channels: MONO,
    rate: RATE,
    bits: BITS_16,
};

/// A file's layout and where its samples are.
struct Parsed<'a> {
    layout: Layout,
    fmt_len: u32,
    data_at: usize,
    data: &'a [u8],
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    let end = at + size_of::<u32>();
    Some(u32::from_le_bytes(b.get(at..end)?.try_into().ok()?))
}

/// The chunks of `b` up to `data`: the `fmt ` chunk's layout and the samples.
fn parse(b: &[u8]) -> Result<Parsed<'_>, Error> {
    if b.get(..RIFF.len()) != Some(RIFF.as_slice())
        || b.get(FORM_AT..FIRST_CHUNK) != Some(WAVE.as_slice())
    {
        return Err(Error::NotWav);
    }
    let mut fmt = None;
    let mut at = FIRST_CHUNK;
    while at + CHUNK_HEAD <= b.len() {
        let tag = &b[at..at + size_of::<u32>()];
        let len = u32_at(b, at + size_of::<u32>()).ok_or(Error::NotWav)?;
        let body = at + CHUNK_HEAD;
        if tag == FMT {
            fmt = Some((body, len));
        }
        if tag == DATA {
            let (fmt_at, fmt_len) = fmt.ok_or(Error::NotWav)?;
            let end = body.saturating_add(usize_of(len)).min(b.len());
            return Ok(Parsed {
                layout: layout(b, fmt_at).ok_or(Error::NotWav)?,
                fmt_len,
                data_at: body,
                data: &b[body..end],
            });
        }
        // chunks are padded to an even length
        at = body
            .saturating_add(usize_of(len))
            .saturating_add(usize_of(len % 2));
    }
    Err(Error::NotWav)
}

/// The layout of the `fmt ` chunk at `at`, an extensible one by its sub-format.
fn layout(b: &[u8], at: usize) -> Option<Layout> {
    let mut format = u16_at(b, at)?;
    if format == EXTENSIBLE {
        format = u16_at(b, at + FMT_SUBFORMAT)?;
    }
    Some(Layout {
        format,
        channels: u16_at(b, at + FMT_CHANNELS)?,
        rate: u32_at(b, at + FMT_RATE)?,
        bits: u16_at(b, at + FMT_BITS)?,
    })
}

/// Whether `b` is already in the one form, with its plain header, within `most` samples.
fn is_one_form(b: &[u8], p: &Parsed<'_>, most: usize) -> bool {
    let len = b.len();
    p.layout == ONE_FORM
        && p.fmt_len == FMT_LEN
        && p.data_at == HEADER
        && p.data.len() == len - HEADER
        && len.is_multiple_of(2)
        && len <= HEADER + most * 2
        && u32_at(b, RIFF_LEN_AT).is_some_and(|l| usize_of(l).saturating_add(CHUNK_HEAD) == len)
}

/// Whether the layout is one [`canonical`] reads.
fn taken(l: Layout) -> bool {
    let bits_ok = match l.format {
        PCM => [BITS_PER_BYTE, BITS_16, BITS_24, BITS_32].contains(&l.bits),
        FLOAT => l.bits == BITS_32,
        _ => false,
    };
    bits_ok
        && (MONO..=MOST_CHANNELS).contains(&l.channels)
        && (LEAST_RATE..=MOST_RATE).contains(&l.rate)
}

/// One sample of `bits` bits (of `format`) at the start of `s`, on the scale of a 16-bit one.
fn sample(s: &[u8], l: Layout) -> f64 {
    let byte = |i: usize| s.get(i).copied().unwrap_or_default();
    let word = u32_at(s, 0).unwrap_or_default();
    match (l.format, l.bits) {
        (FLOAT, _) => f64::from(f32::from_bits(word)) * f64::from(i16::MAX),
        (_, BITS_PER_BYTE) => (f64::from(byte(0)) - U8_MIDDLE) * FROM_8,
        (_, BITS_16) => f64::from(i16::from_le_bytes([byte(0), byte(1)])),
        // the three bytes at the top of an i32 keep their sign; shifted down, as 24 bits
        (_, BITS_24) => {
            f64::from(i32::from_le_bytes([0, byte(0), byte(1), byte(2)]) >> BITS_PER_BYTE) / FROM_24
        }
        _ => f64::from(word.cast_signed()) / FROM_32,
    }
}

/// The samples of `p`, their channels mixed into one.
fn mono(p: &Parsed<'_>) -> Vec<f64> {
    let step = usize::from(p.layout.bits / BITS_PER_BYTE);
    let channels = usize::from(p.layout.channels);
    p.data
        .chunks_exact(step * channels)
        .map(|frame| {
            let sum: f64 = frame.chunks_exact(step).map(|s| sample(s, p.layout)).sum();
            sum / f64::from(p.layout.channels)
        })
        .collect()
}

/// The plain header of a file of `samples` samples in the one form.
fn header(samples: usize) -> Result<Vec<u8>, Error> {
    let data = u32::try_from(samples * 2).map_err(|_| Error::TooLong)?;
    let header_len = u32::try_from(HEADER - CHUNK_HEAD).map_err(|_| Error::TooLong)?;
    let mut h = Vec::with_capacity(HEADER + samples * 2);
    h.extend_from_slice(RIFF);
    h.extend_from_slice(&(data + header_len).to_le_bytes());
    h.extend_from_slice(WAVE);
    h.extend_from_slice(FMT);
    h.extend_from_slice(&FMT_LEN.to_le_bytes());
    h.extend_from_slice(&PCM.to_le_bytes());
    h.extend_from_slice(&MONO.to_le_bytes());
    h.extend_from_slice(&RATE.to_le_bytes());
    let bytes = BITS_16 / BITS_PER_BYTE;
    h.extend_from_slice(&(RATE * u32::from(bytes)).to_le_bytes());
    h.extend_from_slice(&bytes.to_le_bytes());
    h.extend_from_slice(&BITS_16.to_le_bytes());
    h.extend_from_slice(DATA);
    h.extend_from_slice(&data.to_le_bytes());
    Ok(h)
}

/// `y` as a 16-bit sample: rounded, held within its range, 0 for no number.
#[expect(
    clippy::cast_possible_truncation,
    reason = "rounded and held within i16 first"
)]
fn to_i16(y: f64) -> i16 {
    if y.is_nan() {
        0
    } else {
        y.round_ties_even()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
    }
}

/// `bytes` in the one form: as it is when it already is, else made so. A sound of `kind` longer than
/// it may be is refused (a loop) or cut with a fade (an effect).
///
/// # Errors
///
/// [`Error`] when `bytes` is not a WAV file of a layout taken, holds no sound, or is a loop too long.
pub fn canonical(bytes: &[u8], kind: Kind) -> Result<Cow<'_, [u8]>, Error> {
    let parsed = parse(bytes)?;
    let most = kind.most();
    if is_one_form(bytes, &parsed, most) {
        return Ok(Cow::Borrowed(bytes));
    }
    if !taken(parsed.layout) {
        return Err(Error::Format);
    }
    let mut samples = mono(&parsed);
    if samples.len() < FEWEST {
        return Err(Error::Empty);
    }
    let rate = usize_of(parsed.layout.rate);
    let out_rate = usize_of(RATE);
    let mut want = samples.len() * out_rate / rate;
    let mut fade = 0;
    if want > most {
        if kind == Kind::Loop {
            return Err(Error::TooLong);
        }
        want = most;
        fade = FADE;
        samples.truncate((most * rate).div_ceil(out_rate) + FEWEST);
    }
    let last = samples.len() - 1;
    let mut out = header(want)?;
    for made in 0..want {
        // the source position made * rate / RATE, whole and fraction, in integers
        let at = made * rate;
        let (whole, rest) = (at / out_rate, at % out_rate);
        let frac = u32::try_from(rest).map_or(0.0, f64::from) / f64::from(RATE);
        let mut value = if whole >= last {
            samples[last]
        } else {
            (samples[whole + 1] - samples[whole]).mul_add(frac, samples[whole])
        };
        if fade > 0 && made + fade >= want {
            let left = u32::try_from(want - made).map_or(0.0, f64::from);
            value *= left / u32::try_from(fade).map_or(1.0, f64::from);
        }
        out.extend_from_slice(&to_i16(value).to_le_bytes());
    }
    Ok(Cow::Owned(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV of `layout` holding `data`, with a `LIST` chunk before `data` when `list`.
    fn wav(l: Layout, data: &[u8], list: bool) -> Vec<u8> {
        let mut b = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        b.extend(16u32.to_le_bytes());
        b.extend(l.format.to_le_bytes());
        b.extend(l.channels.to_le_bytes());
        b.extend(l.rate.to_le_bytes());
        let block = l.channels * l.bits / 8;
        b.extend((l.rate * u32::from(block)).to_le_bytes());
        b.extend(block.to_le_bytes());
        b.extend(l.bits.to_le_bytes());
        if list {
            b.extend(b"LIST\x03\0\0\0abc\0");
        }
        b.extend(b"data");
        b.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        b.extend(data);
        let len = u32::try_from(b.len() - 8).unwrap().to_le_bytes();
        b[4..8].copy_from_slice(&len);
        b
    }

    fn samples(b: &[u8]) -> Vec<i16> {
        b[HEADER..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|s| i16::from_le_bytes(*s))
            .collect()
    }

    /// A file already in the one form comes back as it is, not copied.
    #[test]
    fn the_one_form_stays_as_it_is() {
        let data: Vec<u8> = [100i16, -200, 300]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let b = wav(ONE_FORM, &data, false);
        assert!(matches!(canonical(&b, Kind::Loop), Ok(Cow::Borrowed(_))));
        let file = wav(ONE_FORM, &data, true);
        let made = canonical(&file, Kind::Loop).unwrap();
        assert_eq!(made.as_ref(), b.as_slice());
    }

    /// Stereo 24-bit at 96 kHz: the channels averaged, every second sample kept.
    #[test]
    fn stereo_24_bit_is_mixed_and_resampled() {
        let l = Layout {
            format: PCM,
            channels: 2,
            rate: 96_000,
            bits: 24,
        };
        // frames (left, right) of 24-bit samples: 256 * (1000, 3000), then -256 * (500, 500)
        let mut data = Vec::new();
        for (left, right) in [(1000, 3000), (-500, -500), (1000, 3000), (-500, -500)] {
            for s in [left * 256, right * 256] {
                data.extend(&i32::to_le_bytes(s)[..3]);
            }
        }
        let file = wav(l, &data, false);
        let made = canonical(&file, Kind::Loop).unwrap();
        assert_eq!(samples(&made), [2000, 2000]);
        assert_eq!(made.len(), HEADER + 4);
        assert!(matches!(canonical(&made, Kind::Loop), Ok(Cow::Borrowed(_))));
    }

    /// 8-bit and float samples on the 16-bit scale.
    #[test]
    fn eight_bit_and_float_are_scaled() {
        let u8_form = Layout {
            bits: 8,
            ..ONE_FORM
        };
        let file = wav(u8_form, &[128, 192], false);
        let made = canonical(&file, Kind::Loop).unwrap();
        assert_eq!(samples(&made), [0, 16384]);
        let float = Layout {
            format: FLOAT,
            bits: 32,
            ..ONE_FORM
        };
        let data: Vec<u8> = [0.5f32, -1.0]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let file = wav(float, &data, false);
        let made = canonical(&file, Kind::Loop).unwrap();
        assert_eq!(samples(&made), [16384, -32767]);
    }

    /// An effect past four seconds is cut to them and fades out; a loop past 20 is refused.
    #[test]
    fn long_effects_are_cut_and_long_loops_refused() {
        let data: Vec<u8> = std::iter::repeat_n(1000i16.to_le_bytes(), 200_000)
            .flatten()
            .collect();
        let file = wav(ONE_FORM, &data, false);
        let made = canonical(&file, Kind::Effect).unwrap();
        let s = samples(&made);
        assert_eq!(s.len(), 192_000);
        assert_eq!(
            (s[0], s[192_000 - 481], s[192_000 - 240], s[192_000 - 1]),
            (1000, 1000, 500, 2)
        );
        let long: Vec<u8> = std::iter::repeat_n(0u8, 2 * 960_001).collect();
        assert_eq!(
            canonical(&wav(ONE_FORM, &long, false), Kind::Loop),
            Err(Error::TooLong)
        );
    }

    #[test]
    fn what_is_no_wav_is_refused() {
        assert_eq!(canonical(b"ID3\x04 an mp3", Kind::Loop), Err(Error::NotWav));
        let adpcm = Layout {
            format: 2,
            bits: 4,
            ..ONE_FORM
        };
        assert_eq!(
            canonical(&wav(adpcm, &[0; 8], false), Kind::Loop),
            Err(Error::Format)
        );
        let one = wav(
            Layout {
                rate: 44_100,
                ..ONE_FORM
            },
            &[1, 0],
            false,
        );
        assert_eq!(canonical(&one, Kind::Loop), Err(Error::Empty));
    }
}
