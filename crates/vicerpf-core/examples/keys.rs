//! `cargo run -p vicerpf-core --example keys -- <executable>`: what the key search finds.
fn main() -> anyhow::Result<()> {
    let path = std::env::args_os().nth(1).ok_or_else(|| anyhow::anyhow!("usage: keys <executable>"))?;
    let exe = vicerpf_core::exe::Exe::load(std::path::Path::new(&path))?;
    for (ty, name) in (0u8..0x13).filter_map(|t| exe.ext(t).map(|n| (t, n))) {
        println!("ext {ty:#04x} {name}");
    }
    let rsa = (0..64).filter(|&id| exe.rsa(id).is_some()).count();
    println!("rsa keys with ids below 64: {rsa}");
    Ok(())
}
