//! The s21 formats: `S21DIFF1`, `S21REG01`, `S21PSIN1`, walk entries, tints, `S21PTCH1`, the DLL
//! record table and `s21car.json`/`shared.json`. The first byte picks the reader; what decodes is
//! encoded again.
#![no_main]

use autoport_core::read::formats::s21;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&pick, d)) = data.split_first() else {
        return;
    };
    match pick % 9 {
        0 => {
            if let Ok(x) = s21::diff(d) {
                let _ = x.encode();
            }
        }
        1 => {
            if let Ok(x) = s21::fragment(d) {
                let _ = x.encode();
            }
        }
        2 => {
            if let Ok(x) = s21::append(d) {
                let _ = x.encode();
            }
        }
        3 => {
            if let Ok(x) = s21::walk(d) {
                let _ = x.encode();
            }
        }
        4 => {
            let _ = s21::tints(d.to_vec());
        }
        5 => {
            let _ = s21::read_patch(d);
        }
        6 => {
            let _ = s21::dll_files(d);
        }
        7 => {
            if let Ok(s) = std::str::from_utf8(d) {
                if let Ok(car) = s21::read(s) {
                    let _ = car.like_donor();
                    let _ = s21::unnamed(&car, &[]);
                }
            }
        }
        _ => {
            if let Ok(s) = std::str::from_utf8(d) {
                let _ = s21::read_grafts(s);
            }
        }
    }
});
