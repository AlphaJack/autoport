//! Packs of byte ranges and recipes, made from the test game's own archives so that they check out
//! against it.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::Path;

use autoport_testkit::ranges::range_dat;
use sha2::{Digest as _, Sha256};
use vicerpf_core::rpf::{COL_LOC, Entry};

use super::cars;
use autoport_ir::files::Memory;
use autoport_ir::game;
use autoport_ir::game::Archives;
use autoport_ir::hash::name_hash;
use autoport_ir::text;
use autoport_testkit::fixture;
use autoport_write::write::catalogue;
use autoport_write::write::rebuild::Rebuild as _;

/// The test game's model of `fast` that range packs change, in `levels.rpf`.
const MODEL: &str = "fast_hi";
/// A table of `levels.rpf` (the class file), which two cars may change.
const TABLE: &str = "vehicles/class";
const LEVELS: &str = "levels.rpf";

/// One changed run of a game file: where, its stock bytes and the new ones.
struct Patch {
    at: u64,
    old: Vec<u8>,
    new: Vec<u8>,
}

/// The test game's archives in `game`.
fn archives(host: &Memory, game: &Path) -> Archives {
    Archives::with_exe(host, game, fixture::exe())
}

/// The raw runs of `file` that change entry `path` with each byte `at` XOR `flip`.
fn patches(
    host: &Memory,
    game: &Path,
    (file, path): (&str, &str),
    flips: &[(usize, u8)],
) -> Vec<Patch> {
    let mut g = archives(host, game);
    let (a, e) = g.find(file, name_hash(path)).unwrap();
    let mut decoded = g.read_entry(a, &e).unwrap();
    for (at, flip) in flips {
        decoded[*at] ^= flip;
    }
    let (_, runs) = g.rewrite_entry(a, &e, &decoded).unwrap();
    let stock = host.get(&game.join(file)).unwrap();
    runs.into_iter()
        .map(|(at, new)| {
            let from = usize::try_from(at).unwrap();
            Patch {
                at,
                old: stock[from..from + new.len()].to_vec(),
                new,
            }
        })
        .collect()
}

fn sha(b: &[u8]) -> [u8; 32] {
    Sha256::digest(b).into()
}

fn hex(b: &[u8]) -> String {
    text::hex_text(b)
}

/// A Kagasaki `.dat` of `runs`, with its credits naming the model it replaces.
fn kagasaki_dat(runs: &[Patch], credits: &str) -> Vec<u8> {
    let records: Vec<(i64, &[u8], [u8; 32])> = runs
        .iter()
        .map(|p| (i64::try_from(p.at).unwrap(), p.new.as_slice(), sha(&p.old)))
        .collect();
    let mut dat = range_dat(*b"FASTMOD1", &records);
    dat.extend(credits.as_bytes());
    dat
}

/// Kagasaki's byte ranges of `levels.rpf`, replacing `fast`.
pub(super) fn kagasaki(host: &Memory, game: &Path) {
    let runs = patches(host, game, (LEVELS, MODEL), &[(0, 0x5A), (1, 0xA5)]);
    let dat = kagasaki_dat(&runs, "\r\nFast for VI (replaces fast) v1.0\r\n");
    host.put(&cars().join("kagasaki").join("FastMod.dat"), dat);
}

/// Two cars changing one table of `levels.rpf` at other bytes: both load, the table merged.
pub(super) fn two_cars(host: &Memory, game: &Path) {
    for (name, at) in [("one", 0), ("two", 4)] {
        let runs = patches(host, game, (LEVELS, TABLE), &[(at, 0x11)]);
        let dat = kagasaki_dat(&runs, "\r\ncredits\r\n");
        host.put(&cars().join(format!("table-{name}")).join("car.dat"), dat);
    }
}

/// hazey's `AUTOPAK1` `car.dat` of ranges of `levels.rpf`.
pub(super) fn autopak(host: &Memory, game: &Path) {
    let runs = patches(host, game, (LEVELS, MODEL), &[(2, 0x33)]);
    let v = autopak_dat(
        host,
        game,
        ["Fast GT", "Fast", "fast"],
        &[(LEVELS, runs.as_slice())],
    );
    let files = cars().join("autopak").join("files");
    host.put(&files.join("car.dat"), v);
    host.put(&files.join("mod.ps1"), "# writes car.dat into levels.rpf\n");
}

/// An `AUTOPAK1` file named `names` (its name, car and spawn name) of the runs of each game file.
fn autopak_dat(
    host: &Memory,
    game: &Path,
    names: [&str; 3],
    files: &[(&str, &[Patch])],
) -> Vec<u8> {
    let text = |v: &mut Vec<u8>, t: &str| {
        v.extend(i32::try_from(t.len()).unwrap().to_le_bytes());
        v.extend(t.as_bytes());
    };
    let mut v = b"AUTOPAK1".to_vec();
    for n in names {
        text(&mut v, n);
    }
    v.extend(i32::try_from(files.len()).unwrap().to_le_bytes());
    for (file, _) in files {
        let size = host.get(&game.join(file)).unwrap().len();
        text(&mut v, file);
        v.extend(i64::try_from(size).unwrap().to_le_bytes());
    }
    let count: usize = files.iter().map(|(_, runs)| runs.len()).sum();
    v.extend(i32::try_from(count).unwrap().to_le_bytes());
    for (i, (_, runs)) in files.iter().enumerate() {
        for p in *runs {
            v.extend(i32::try_from(i).unwrap().to_le_bytes());
            v.extend(i64::try_from(p.at).unwrap().to_le_bytes());
            v.extend(i32::try_from(p.new.len()).unwrap().to_le_bytes());
            v.extend(sha(&p.old));
            v.extend(sha(&p.new));
            v.extend(&p.new);
        }
    }
    let all = sha(&v);
    v.extend(all);
    v
}

/// RDTK's XOR deltas: one described by its installer script, one by a JSON manifest.
pub(super) fn xor_delta(host: &Memory, game: &Path) {
    let size = host.get(&game.join(LEVELS)).unwrap().len();
    let xor = |p: &Patch| -> Vec<u8> { p.old.iter().zip(&p.new).map(|(a, b)| a ^ b).collect() };
    let runs = patches(host, game, (LEVELS, MODEL), &[(3, 0x44)]);
    let p = &runs[0];
    let delta = xor(p);
    let pack = cars().join("saveiro");
    host.put(&pack.join("Iluminacao").join("fast.delta"), delta.clone());
    let mut script = format!("$arquivo = \"{LEVELS}\"\n");
    for (k, v) in [
        ("offset", p.at.to_string()),
        ("tamanho", delta.len().to_string()),
        ("total", size.to_string()),
    ] {
        writeln!(script, "${k}={v}").unwrap();
    }
    for (k, b) in [("delta", &delta), ("antes", &p.old), ("depois", &p.new)] {
        writeln!(script, "$hash{k}=\"{}\"", hex(&sha(b))).unwrap();
    }
    host.put(&pack.join("Instalar.ps1"), script);

    let runs = patches(host, game, (LEVELS, "fast"), &[(3, 0x44)]);
    let p = &runs[0];
    let delta = xor(p);
    let pack = cars().join("trailblazer");
    host.put(&pack.join("Perfil").join("Catalogo.pmdelta"), delta.clone());
    let manifest = serde_json::json!({
        "offset": p.at, "length": delta.len(),
        "original": hex(&sha(&host.get(&game.join(LEVELS)).unwrap())),
        "files": { LEVELS: size },
        "components": { "Perfil/Catalogo.pmdelta": hex(&sha(&delta)) },
    });
    host.put(
        &pack.join("Perfil").join("manifesto.json"),
        manifest.to_string(),
    );
    host.put(&pack.join("install.ps1"), format!("# patches {LEVELS}\n"));
}

/// RDTK's before/after blocks, named by their offsets, the archive named by the script.
pub(super) fn before_after(host: &Memory, game: &Path) {
    let runs = patches(host, game, (LEVELS, MODEL), &[(4, 0x77)]);
    let dir = cars().join("m1000rr").join("luzes");
    for p in &runs {
        host.put(&dir.join(format!("{}.antes", p.at)), p.old.clone());
        host.put(&dir.join(format!("{}.bmw", p.at)), p.new.clone());
    }
    host.put(
        &cars().join("m1000rr").join("BMW.py"),
        format!("open('{LEVELS}', 'r+b')\n"),
    );
}

/// Where each chunk of `e` (in archive `a` of `g`) starts in its game file, and its decoded bytes.
fn chunks(g: &Archives, a: usize, e: &Entry) -> Vec<(u64, Vec<u8>)> {
    let decoded = g.read_entry(a, e).unwrap();
    let chunked = game::chunked(e);
    let mut at = g.opened[a].base + e.offset + (e.stored - chunked);
    let mut dec = 0usize;
    let mut out = Vec::new();
    for c in &e.chunks {
        let size = usize::try_from(c.size).unwrap();
        out.push((at, decoded[dec..dec + size].to_vec()));
        at += u64::from(c.stored + c.pad);
        dec += size;
    }
    out
}

/// The first chunk of the test game's [`MODEL`]: its place, stored size and decoded bytes.
fn first_chunk(host: &Memory, game: &Path) -> (u64, u32, Vec<u8>) {
    let mut g = archives(host, game);
    let (a, e) = g.find(LEVELS, name_hash(MODEL)).unwrap();
    let (at, bytes) = chunks(&g, a, &e).swap_remove(0);
    (at, e.chunks[0].stored, bytes)
}

/// A `patches.txt` of the decoded chunks of [`MODEL`], the first one changed.
pub(super) fn patches_txt(host: &Memory, game: &Path) {
    let mut g = archives(host, game);
    let (a, e) = g.find(LEVELS, name_hash(MODEL)).unwrap();
    let dir = cars().join("vida").join("cars").join("fast");
    let mut list = String::from("# fast, made for the test game\n");
    for (k, (at, mut bytes)) in chunks(&g, a, &e).into_iter().enumerate() {
        if k == 0 {
            bytes[0] ^= 0x66;
        }
        host.put(&dir.join("car").join(format!("{at}.bin")), bytes.clone());
        writeln!(list, "{LEVELS}\t0x{at:x}\t{}\tcar\\{at}.bin", bytes.len()).unwrap();
    }
    host.put(&dir.join("patches.txt"), list);
}

/// A LEB128 number, as Valoria's recipe stores them.
fn num(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let low = u8::try_from(n & 0x7F).unwrap();
        n >>= 7;
        if n == 0 {
            out.push(low);
            return;
        }
        out.push(low | 0x80);
    }
}

/// Valoria's `VRV1` recipe: the first chunk of [`MODEL`] rebuilt from new bytes.
pub(super) fn valoria(host: &Memory, game: &Path) {
    let (at, stored, stock) = first_chunk(host, game);
    let mut made = stock.clone();
    made[0] ^= 0x99;
    let mut body = Vec::new();
    num(&mut body, u64::try_from(LEVELS.len()).unwrap());
    body.extend(LEVELS.as_bytes());
    num(&mut body, 1);
    num(&mut body, at);
    num(&mut body, u64::from(stored));
    num(&mut body, u64::try_from(made.len()).unwrap());
    body.extend(sha(&stock));
    body.extend(sha(&made));
    num(&mut body, u64::try_from(made.len()).unwrap());
    body.extend(&made);
    num(&mut body, 0);
    let mut e =
        flate2::write::DeflateEncoder::new(b"VRV1".to_vec(), flate2::Compression::default());
    e.write_all(&body).unwrap();
    let car = cars().join("valoria").join("cars").join("Fast-X");
    host.put(&car.join("recipe.bin"), e.finish().unwrap());
}

/// Base64, as a car recipe's changes hold their bytes.
fn base64(b: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |a, (i, &x)| a | (u32::from(x) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= c.len() {
                out.push(char::from(
                    ALPHABET[usize::try_from((n >> (18 - 6 * i)) & 63).unwrap()],
                ));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// shapowed's car recipe: a table built from the first chunk of [`MODEL`] with a change, which
/// the pack's `patches.txt` then names.
pub(super) fn car_recipe(host: &Memory, game: &Path) {
    let (at, stored, stock) = first_chunk(host, game);
    let mut made = stock.clone();
    made[8..12].copy_from_slice(b"NEW!");
    let pack = cars().join("m2");
    let files = pack.join("files");
    let list = format!("{LEVELS}\t0x{at:x}\t{}\tcar\\a.bin\n", made.len());
    host.put(
        &files.join("cars").join("M2").join("patches.txt"),
        list.clone(),
    );
    let json = serde_json::json!({
        "id": "m2", "name": "Fast M2", "donor": "Fast",
        "tables": [{ "file": "cars/M2/car/a.bin", "archive": LEVELS, "size": made.len(),
            "needed": true, "without": "", "parts": [[at, stored, 1]],
            "changes": [[8, &hex(&sha(&stock[8..12]))[..16], base64(b"NEW!")]],
            "sha": hex(&sha(&made)) }],
        "files": [{ "file": "cars/M2/patches.txt", "sha": hex(&sha(list.as_bytes())) }],
    });
    host.put(&pack.join("installer").join("car.json"), json.to_string());
}

/// `OpenSix` Lite's redirect of `fast`'s model to a copy of its stored bytes appended to
/// `levels.rpf`, its archive told apart by an id written into the test game. The list's text.
fn opensix_list(host: &Memory, game: &Path, dir: &Path) -> (String, Entry) {
    const ID: u64 = 0x0123_4567_89AB_CDEF;
    let key = name_hash(fixture::CAR);
    let levels = game.join(LEVELS);
    let mut bytes = host.get(&levels).unwrap();
    let base = {
        let mut g = archives(host, game);
        let (a, _) = g.find(LEVELS, key).unwrap();
        usize::try_from(g.opened[a].base).unwrap()
    };
    bytes[base + 0x10..base + 0x18].copy_from_slice(&ID.to_le_bytes());
    host.put(&levels, bytes.clone());
    let mut g = archives(host, game);
    let (a, entry) = g.find(LEVELS, key).unwrap();
    let ar = &g.opened[a];
    let (toc, raws) = ar.raw_toc(&g.exe).unwrap();
    let index = ar
        .entries
        .iter()
        .position(|x| x.name == entry.name)
        .unwrap();
    let loc = &raws[index]
        .iter()
        .find(|(col, _)| *col == COL_LOC)
        .unwrap()
        .1;
    let found = toc.windows(loc.len()).position(|w| w == &loc[..]).unwrap();
    let at = u64::try_from(bytes.len()).unwrap();
    host.put(&dir.join("levels.bin"), ar.read_raw(&entry).unwrap());
    let mut record = loc.clone();
    let offset =
        (at - ar.base) >> 4 | (u64::from_le_bytes(loc[..8].try_into().unwrap()) & !0xFF_FFFF_FFFF);
    record[..8].copy_from_slice(&offset.to_le_bytes());
    let mut meta = vec![0u8; 0x68 + 0x40];
    meta[..8].copy_from_slice(b"O6LITE1\0");
    meta[8..16].copy_from_slice(&at.to_le_bytes());
    meta[24..32].copy_from_slice(&at.to_le_bytes());
    meta[0x68..].copy_from_slice(&bytes[..0x40]);
    host.put(&dir.join("levels.o6meta"), meta);
    let list = format!(
        "# pack one\nredirect {ID:016X} {:X} - {} 00 -\n",
        found - 0x40,
        hex(&record)
    );
    (list, entry)
}

/// An `OpenSix` Lite pack.
pub(super) fn opensix_lite(host: &Memory, game: &Path) {
    let dir = cars().join("crx").join("mods");
    let (list, _) = opensix_list(host, game, &dir);
    host.put(&dir.join("opensix-lite.txt"), list);
}

/// An `OpenSix` Lite pack of the second form (the Honda CR-X 0.6): `pack.txt` and the
/// tagged `lines.txt`, a line for every install and one for another set of the author's mods
/// (not read), and an older list of another of them with no data (not read either).
pub(super) fn opensix_lite_lines(host: &Memory, game: &Path) {
    let dir = cars().join("crx").join("data");
    let (list, _) = opensix_list(host, game, &dir);
    let line = list.lines().find(|l| l.starts_with("redirect")).unwrap();
    host.put(&dir.join("pack.txt"), "format=2\nid=crx\ntitle=CR-X\n");
    let mut other = line.split(' ').collect::<Vec<_>>();
    other[4] = "FF";
    host.put(
        &dir.join("lines.txt"),
        format!(
            "levels\t*\t{line}\nlevels\t@cbr,crx:cbr+crx\t{}\n",
            other.join(" ")
        ),
    );
    let older = dir.join("older").join("cbr");
    host.put(&older.join("pack.txt"), "format=2\nid=cbr\n");
    host.put(&older.join("lines.txt"), "levels\t@cbr:cbr\tredirect 1\n");
}

/// An `OpenSix` Lite pack and its car fix: the same list, and DFX2 edits of the first chunk.
pub(super) fn opensix_fix(host: &Memory, game: &Path) {
    let dir = cars().join("crx").join("mods");
    let (list, entry) = opensix_list(host, game, &dir);
    host.put(&dir.join("opensix-lite.txt"), list.clone());
    let fix = cars().join("crx-fix").join("scripts");
    host.put(&fix.join("opensix-lite.txt"), list);
    let first = entry.chunks[0];
    let at = entry.stored - game::chunked(&entry);
    let mut d = b"DFX2".to_vec();
    d.extend(1u32.to_le_bytes());
    d.extend(at.to_le_bytes());
    let mode = u32::from(first.codec != game::ZLIB);
    for w in [first.stored, first.size, mode, 0, 1] {
        d.extend(w.to_le_bytes());
    }
    d.extend([0, 4]);
    d.extend(b"EDIT");
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&d).unwrap();
    let mut edits = u32::try_from(d.len()).unwrap().to_le_bytes().to_vec();
    edits.extend(z.finish().unwrap());
    host.put(&fix.join("edits-1.bin"), edits);
}

/// Sound bank ranges: a header-less `.dat` of `audio.rpf`, which the installer script names.
pub(super) fn sound_banks(host: &Memory, game: &Path) {
    sound_bank(host, game, (8, 0x21));
}

/// The last byte of `fast`'s engine object in [`fixture::REL`] (after the file's type and data
/// size, the data's first word and the engine's 15 bytes before it), set to `ff`: the entry
/// recompresses to its size, as a range needs.
const ENGINE_BYTE: (usize, u8) = (27, 0xFF);

/// A sound bank range in `fast`'s engine object, as the Ducati pack changes lectro's, and an add-on
/// that takes `fast`'s engine sound: the merged `game_common.dat581.rel` holds the change.
pub(super) fn sound_bank_and_addon(host: &Memory, game: &Path) {
    sound_bank(host, game, ENGINE_BYTE);
    super::s21::valet(host, game);
}

/// The sound bank range of [`sound_bank_and_addon`] beside an add-on that takes no engine sound:
/// no merged `game_common.dat581.rel` is written, so the range stays the sound pack's own and the
/// pack's package holds all of it.
pub(super) fn sound_bank_beside_addon(host: &Memory, game: &Path) {
    sound_bank(host, game, ENGINE_BYTE);
    super::s21::car(host, game);
}

/// Two packs changing one car, each a part of it the other does not: Kagasaki's models of `fast`,
/// and a sound pack in the Ducati pack's format (ranges of `audio.rpf`) changing the engine sounds
/// of `fast` and the Akane, its installer script naming the first as Kagasaki's do. The test game
/// has one engine object, `fast`'s: the pack's ranges change it for both cars.
pub(super) fn sound_and_models(host: &Memory, game: &Path) {
    kagasaki(host, game);
    let runs = patches(host, game, ("audio.rpf", fixture::REL), &[ENGINE_BYTE]);
    let dat = kagasaki_dat(&runs, "");
    let pack = cars().join("streetfighter");
    host.put(&pack.join("engine.dat"), dat[12..].to_vec());
    host.put(
        &pack.join("install.ps1"),
        "# engine sounds of the Fast (spawn name: fast) and the Akane\nWrite-Patch engine.dat audio\n",
    );
}

/// A pack of ranges of `fast`'s models and its sound after Kagasaki's of its models, in hazey's
/// `AUTOPAK1` (as his MET SOUND packs ship a car's model and engine sound together): its ranges of
/// the models are left out, logged, and those of the sound load.
pub(super) fn met_sound(host: &Memory, game: &Path) {
    kagasaki(host, game);
    let models = patches(host, game, (LEVELS, MODEL), &[(6, 0x77)]);
    let sound = patches(host, game, ("audio.rpf", fixture::REL), &[ENGINE_BYTE]);
    let v = autopak_dat(
        host,
        game,
        ["Fast MET SOUND", "Fast", "fast"],
        &[(LEVELS, models.as_slice()), ("audio.rpf", sound.as_slice())],
    );
    let files = cars().join("metsound").join("files");
    host.put(&files.join("car.dat"), v);
    host.put(
        &files.join("mod.ps1"),
        "# writes car.dat into levels.rpf and audio.rpf\n",
    );
}

/// Two packs of ranges replacing `fast` in hazey's `AUTOPAK1`, one of its handling row and one of
/// its catalogue record: each changes a part of it the other does not, so both load.
pub(super) fn handling_and_catalogue(host: &Memory, game: &Path) {
    let tables = [
        ("handling", ("data.rpf", "data/vehiclehandling")),
        ("catalogue", ("packs.rpf", catalogue::NAME)),
    ];
    for (name, (file, entry)) in tables {
        let runs = patches(host, game, (file, entry), &[(8, 0x01)]);
        let shown = format!("Fast {name}");
        let v = autopak_dat(
            host,
            game,
            [&shown, "Fast", "fast"],
            &[(file, runs.as_slice())],
        );
        let files = cars().join(format!("fast-{name}")).join("files");
        host.put(&files.join("car.dat"), v);
    }
}

/// A sound bank pack whose ranges flip the byte `flip.0` of [`fixture::REL`] by `flip.1`.
fn sound_bank(host: &Memory, game: &Path, flip: (usize, u8)) {
    let runs = patches(host, game, ("audio.rpf", fixture::REL), &[flip]);
    let dat = kagasaki_dat(&runs, "");
    let pack = cars().join("streetfighter");
    host.put(&pack.join("engine.dat"), dat[12..].to_vec());
    host.put(&pack.join("install.ps1"), "Write-Patch engine.dat audio\n");
}

/// hazey's `AUTOPAK1` replacement with its sound pack (Hazey Car Loader 2.0): `SOUND/` next to
/// `files/`, one folder down, no `rpm.txt` (the default RPM values), for the replaced `fast`.
pub(super) fn hazey_sound_replace(host: &Memory, game: &Path) {
    autopak(host, game);
    let set = cars()
        .join("autopak")
        .join("SOUND")
        .join("scripts")
        .join("fast_v8");
    for n in ["idle", "low", "mid", "high"] {
        host.put(
            &set.join(format!("{n}.wav")),
            super::s21::wav(1, 48_000, 32),
        );
    }
}

/// A VISE package in a pack (`packages/<id>/`, as Hazey Car Loader 2.0 copies it): its stream
/// file and its byte range of `levels.rpf`, a whole game file in `overrides/`, its patches with
/// their preset, its clone of the walk list and its stock entry under a new key; its scripts'
/// assets, its script and its plugin set aside.
pub(super) fn vise_package(host: &Memory, game: &Path) {
    let runs = patches(host, game, (LEVELS, MODEL), &[(5, 0x66)]);
    let p = &runs[0];
    let ranges = serde_json::json!({
        "schema": "vise.byte_ranges.v1",
        "ranges": [{
            "file": LEVELS,
            "offset": format!("{:#x}", p.at),
            "data": "parts/0001.bin",
            "expect_sha256": hex(&sha(&p.old)),
        }],
    });
    let patch = r#"{"schema":"vise.xml_patch.v1","mod":"vp","target":"common:/data/handling.meta","ops":[]}"#;
    super::packs::put_all(
        host,
        &cars().join("vise-package").join("packages").join("vp"),
        &[
            (
                "vise.mod.json",
                br#"{"schema":"vise.mod.v1","id":"vp","name":"VP Car","entry":"scripts/main.luau","plugins":["plugins/vp.asi"]}"#.to_vec(),
            ),
            ("stream/akane_hi.zft", super::packs::resource(b"vp hi")),
            ("ranges/ranges.json", ranges.to_string().into_bytes()),
            ("ranges/parts/0001.bin", p.new.clone()),
            ("overrides/common/data/version.txt", b"vp".to_vec()),
            ("patches/tune/handling.vpatch.json", patch.as_bytes().to_vec()),
            ("patches/tune/preset.json", br#"{"schema":"vise.xml_preset.v1"}"#.to_vec()),
            (
                "tables/tables.json",
                br#"{"schema":"vise.table_merge.v1","clone":[{"table":"walk","from":"akane","as":"vp"}]}"#.to_vec(),
            ),
            (
                "entries/entries.json",
                br#"{"schema":"vise.stock_entries.v1","entries":[{"key":"0x00000000000000b1","ext":"zmt","from":"0x00000000000000b2","file":"levels.rpf"}]}"#.to_vec(),
            ),
            ("assets/icon.png", b"PNG".to_vec()),
            ("scripts/main.luau", b"-- entry\n".to_vec()),
            ("plugins/vp.asi", b"MZ".to_vec()),
        ],
    );
}
