//! vicerpf's data files (vendored `vicerpf-cars`): PSO resources and PSIN files to XML and an XML
//! edit put back, text tables, loose resources. The first byte picks the reader; for `apply` the
//! next two bytes are the data's length, the rest the XML.
#![no_main]

use libfuzzer_sys::fuzz_target;
use vicerpf_cars::{modpack, psin, pso, texttable, write};

fuzz_target!(|data: &[u8]| {
    let Some((&pick, d)) = data.split_first() else {
        return;
    };
    // a loose resource's own data and virtual size, else the bytes as they are
    let (virt, d) = write::read_loose(d).unwrap_or((d.len() as u64, d));
    let none = |_: u32| None;
    let dict = psin::Dict(&none);
    match pick % 8 {
        0 => {
            if let Ok(Some(xml)) = pso::to_xml(d, virt, &dict) {
                let _ = pso::apply(d, virt, &xml);
            }
        }
        1 => {
            let _ = pso::to_xml_before(d, virt, 1 + pick / 8 % 3);
        }
        2 => {
            if d.len() < 2 {
                return;
            }
            let n = usize::from(u16::from_le_bytes([d[0], d[1]]));
            let rest = &d[2..];
            let (b, xml) = rest.split_at(n.min(rest.len()));
            if let Ok(xml) = std::str::from_utf8(xml) {
                let _ = pso::apply(b, b.len() as u64, xml);
            }
        }
        3 => {
            if let Ok(Some(dom)) = psin::PsinContainer::parse(d).map(|p| p.dom) {
                let _ = dom.to_xml(&dict);
            }
        }
        4 => {
            let _ = psin::parse_lenm(d);
        }
        5 => {
            if let Ok(Some(e)) = texttable::entries(d) {
                let _ = texttable::apply(d, &e);
            }
        }
        6 => {
            let _ = texttable::from_json(d);
        }
        _ => {
            let _ = write::read_loose(d);
            let _ = modpack::sized(d);
            let _ = modpack::resource_file(d.to_vec());
        }
    }
});
