use super::*;
use autoport_ir::files::Memory;
use autoport_ir::ir::opensix::HEADER_LEN;
use autoport_ir::ir::opensix::LIST;
use autoport_read::read::formats::opensix;

/// An `OpenSix` Lite pack whose `.o6tail` parts lie loose in the cars folder, beside the pack, reads
/// them from there.
#[test]
fn opensix_data_loose_in_the_cars_folder_is_found() {
    let host = Memory::new();
    let cars = Path::new("cars");
    let list = cars.join("pack").join("mods");
    let record = "00".repeat(20);
    host.put(
        &list.join(LIST),
        format!("# pack one\nredirect 00000000000000AB 10 - {record} 03 -\n"),
    );
    let mut meta = vec![0u8; 0x68 + HEADER_LEN];
    meta[..8].copy_from_slice(b"O6LITE1\0");
    meta[8..16].copy_from_slice(&0x5000u64.to_le_bytes());
    meta[24..32].copy_from_slice(&0x4000u64.to_le_bytes());
    host.put(&list.join("levels.o6meta"), meta);
    let parts: Vec<_> = (1..=2)
        .map(|n| cars.join(format!("levels.o6tail.part{n}")))
        .collect();
    for p in &parts {
        host.put(p, [0u8; 16]);
    }
    let packs = load_packs(&host, cars, Cache(Path::new("cache")));
    let [pack] = &packs[..] else {
        panic!("one pack, not the loose parts: {packs:?}")
    };
    let c = &pack.components[0];
    assert_eq!(c.format, Format::OpenSixLite);
    assert_eq!(c.outer.last().map(PathBuf::as_path), Some(cars));
    let lite = opensix::read(&host, &c.path, &c.outer).unwrap();
    assert_eq!(lite.files[0].data, parts);
}

/// The empty file the release puts in `cars/` to say what the folder is for is no pack.
#[test]
fn the_release_s_placeholder_in_the_cars_folder_is_no_pack() {
    let host = Memory::new();
    let cars = Path::new("cars");
    host.put(&cars.join("_PUT_YOUR_MOD_ARCHIVES_HERE"), Vec::new());
    let packs = load_packs(&host, cars, Cache(Path::new("cache")));
    assert!(packs.is_empty(), "{packs:?}");
}
