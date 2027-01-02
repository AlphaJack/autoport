//! Synthetic resources laid out as the game's presets file and a car's lights: no game bytes.

use autoport_testkit::valet_lamps::{
    G1, HEADLIGHT, LIGHT_SIZE, V, X, a, lamp, lamps, lights, presets,
};

use super::layout::{ACROSS, ALONG, FLAGS, HAZE, LUMENS, NAME, NAME64, REACH, half, whole};
use super::*;

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(Words(b).u32(at).unwrap())
}

/// The synthetic car's lamps applied over the synthetic presets: the game's file, the car's
/// lights after, and what was made.
fn applied() -> (Vec<u8>, Vec<u8>, Made) {
    let stock = presets(LIGHT_SIZE);
    let presets_file = Presets::parse(stock.clone()).unwrap();
    let mut car = lights(0x40);
    let set = lamps();
    let request = Request {
        car: "Golf",
        lamps: &set,
    };
    let made = apply(&presets_file, request, &mut car).unwrap();
    (stock, car, made)
}

#[test]
fn a_car_gets_a_preset_of_its_own() {
    let (stock, _, made) = applied();
    let file = made.file.unwrap();
    assert_eq!(file.len() % 0x1_0000, 0);
    assert_eq!(Words(&file).u16(pso::KEPT_PAGES_AT).unwrap(), 0);
    // the file reads as a presets file again, with the car's archetype alone
    Presets::parse(file.clone()).unwrap();
    let p = Pso::parse(&file).unwrap();
    let name = name_hash("golf_valet_lamps");
    let listed = archetypes(&p).unwrap();
    assert_eq!(listed.len(), 1);
    let (_, at) = listed[0];
    assert_eq!(Words(&file).u64(at + NAME64).unwrap(), name);
    assert_eq!(
        Words(&file).u32(at + NAME).unwrap(),
        joaat("golf_valet_lamps")
    );
    assert_eq!(
        Words(&file).u64(at + 0x20).unwrap(),
        a(),
        "its drawable kept"
    );
    let (k1, k2) = (joaat("golf_valet_lamp_1"), joaat("golf_valet_lamp_2"));
    let source = |group| Source {
        lamp: 0,
        preset: name,
        group,
    };
    let (_, rows) = group(&p, source(k1)).unwrap();
    assert_eq!(rows.len(), 2);
    for &row in &rows {
        assert_eq!(f32_at(&file, row + LUMENS), 40.0);
        assert_eq!(f32_at(&file, row + REACH), 12.0);
        assert_eq!(Words(&file).u16(row + ALONG).unwrap(), 0x3c00);
        assert_eq!(Words(&file).u16(row + ACROSS).unwrap(), 0x3800);
        assert_eq!(Words(&file).u32(row + FLAGS).unwrap(), 0x80_0001);
        assert_eq!(Words(&file).u16(row + HAZE[0]).unwrap(), 0x4000);
    }
    let (_, rows) = group(&p, source(k2)).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(f32_at(&file, rows[0] + LUMENS), 3.0);
    assert_eq!(
        Words(&file).u32(rows[0] + FLAGS).unwrap(),
        1,
        "it shows on smoke"
    );
    // the game's presets are as they were
    let stock_rows = Pso::parse(&stock).unwrap();
    let (_, rows) = group(
        &stock_rows,
        Source {
            lamp: 0,
            preset: a(),
            group: G1,
        },
    )
    .unwrap();
    assert_eq!(f32_at(&stock, rows[0] + LUMENS), 8.0);
}

#[test]
fn the_car_s_rows_name_its_own_preset() {
    let (_, car, made) = applied();
    let name = name_hash("golf_valet_lamps");
    let (k1, k2) = (joaat("golf_valet_lamp_1"), joaat("golf_valet_lamp_2"));
    // X at its place and Y moved; X elsewhere, Z and W as they were
    let w = Words(&car);
    let row = |i: usize| Pso::parse(&car).unwrap().rows(&LAMP_ROW).unwrap()[i];
    assert_eq!(
        (
            w.u64(row(0) + PRESET).unwrap(),
            w.u32(row(0) + PRESET_GROUP).unwrap()
        ),
        (name, k1)
    );
    assert_eq!(
        (
            w.u64(row(1) + PRESET).unwrap(),
            w.u32(row(1) + PRESET_GROUP).unwrap()
        ),
        (a(), G1)
    );
    assert_eq!(
        (
            w.u64(row(2) + PRESET).unwrap(),
            w.u32(row(2) + PRESET_GROUP).unwrap()
        ),
        (name, k2)
    );
    assert_eq!(w.u64(row(3) + PRESET).unwrap(), HEADLIGHT);
    assert_eq!(w.u64(row(4) + PRESET).unwrap(), a());
    let lines = made.lines.join("\n");
    assert!(
        lines.contains("lamp 00000005: a row left as it is; the game tells"),
        "{lines}"
    );
    assert!(
        lines.contains("lamp 00000006: a row left as it is; preset"),
        "{lines}"
    );
    assert!(lines.contains("lamp 00000007: no lamp row"), "{lines}");
    assert!(
        lines.contains(
            "2 lamp rows on a light preset of the car's own (golf_valet_lamps.ztyp, 2 groups"
        ),
        "{lines}"
    );
}

#[test]
fn a_car_whose_lamps_match_no_row_gets_no_file() {
    let presets_file = Presets::parse(presets(LIGHT_SIZE)).unwrap();
    let mut car = lights(0x40);
    let before = car.clone();
    let set = Lamps {
        lamps: vec![lamp(V, 1.0, None), lamp(X, 1.0, Some([9.0, 0.0, 0.0]))],
        haze: 1.0,
    };
    let made = apply(
        &presets_file,
        Request {
            car: "golf",
            lamps: &set,
        },
        &mut car,
    )
    .unwrap();
    assert!(made.file.is_none());
    assert_eq!(car, before);
    assert_eq!(made.lines.len(), 2, "{:?}", made.lines);
}

#[test]
fn presets_and_lights_laid_out_otherwise_are_refused() {
    assert!(matches!(
        Presets::parse(presets(0x2B0)),
        Err(Error::RowSize {
            what: "light",
            size: 0x2B0,
            want: 0x2A0
        })
    ));
    // the archetype's name field renamed in the schema
    let mut renamed = presets(LIGHT_SIZE);
    let field = [0xE6E1_7F14u32.to_le_bytes(), 0x78u32.to_le_bytes()].concat();
    let at = renamed.windows(8).position(|w| w == field).unwrap();
    renamed[at..at + 4].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        Presets::parse(renamed).unwrap_err(),
        Error::Field {
            what: "archetype",
            offset: NAME
        }
    );
    assert_eq!(Presets::parse(vec![0; 0x60]).unwrap_err(), Error::NotPso);
    let presets_file = Presets::parse(presets(LIGHT_SIZE)).unwrap();
    let set = lamps();
    let request = Request {
        car: "golf",
        lamps: &set,
    };
    let err = apply(&presets_file, request, &mut lights(0x48)).unwrap_err();
    assert_eq!(
        err,
        Error::RowSize {
            what: "lamp row",
            size: 0x48,
            want: 0x40
        }
    );
    assert!(err.to_string().starts_with("a lamp row is 72 bytes"));
}

#[test]
fn halves_are_valet_s() {
    assert_eq!(half(1.0), 0x3c00);
    assert_eq!(half(0.5), 0x3800);
    assert_eq!(half(2.0), 0x4000);
    assert_eq!(half(0.000_01), 0);
    assert_eq!(half(f32::NAN), 0);
    assert_eq!(half(1.0e9), 0x7bff);
    assert_eq!(whole(0x3c00), 1.0);
    assert_eq!(whole(0xbc00), 1.0);
    assert_eq!(whole(0x0001), 0.0);
    assert_eq!(file_name("Golf"), "golf_valet_lamps");
}
