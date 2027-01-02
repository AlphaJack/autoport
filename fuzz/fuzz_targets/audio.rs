//! The game's audio settings files (`.dat<n>.rel`): a stock one and a pack's, read and compared as
//! a pack's sounds are. The first two bytes are the stock file's length.
#![no_main]

use autoport_core::audio;
use autoport_core::read::audio::{Pair, diff};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() < 2 {
        return;
    }
    let n = usize::from(u16::from_le_bytes([data[0], data[1]]));
    let rest = &data[2..];
    let (stock, pack) = rest.split_at(n.min(rest.len()));
    let Ok(stock) = audio::read(stock) else {
        return;
    };
    let _ = stock.write();
    let Ok(pack) = audio::read(pack) else {
        return;
    };
    let _ = pack.write();
    let _ = diff(Pair {
        stock: &stock,
        pack: &pack,
    });
});
