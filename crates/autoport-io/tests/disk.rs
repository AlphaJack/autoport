//! The disk applies the core's changes: a package's files are hard links to the packs' own (VISE
//! skips symlinks), and a failed change is undone.

#![expect(
    clippy::disallowed_methods,
    reason = "the tests look at the disk the edge wrote"
)]

use std::fs;
use std::io::Write as _;
use std::path::PathBuf;

use autoport_core::files::{Changes, Files as _, Host as _, Op};
use autoport_io::Disk;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!(
        "{}-{name}-{}",
        env!("CARGO_PKG_NAME"),
        std::process::id()
    ));
    fs::remove_dir_all(&d).ok();
    d
}

#[test]
fn links_are_the_same_file() {
    let d = dir("link");
    let (from, at) = (
        d.join("pack").join("car.zft"),
        d.join("package").join("car.zft"),
    );
    let write = Op::Write {
        at: from.clone(),
        bytes: b"model".to_vec().into(),
    };
    let link = Op::Link {
        at: at.clone(),
        from: from.clone(),
    };
    let applied = Disk.apply(&Changes::of(vec![write, link])).unwrap();
    assert_eq!((applied.linked, applied.copied), (1, 0));
    assert_eq!(&Disk.read(&at).unwrap()[..], b"model");
    assert!(fs::symlink_metadata(&at).unwrap().is_file());
    // one file under two names: a write through one shows through the other (in place, same
    // length: `at` is mapped, and Windows refuses to truncate a mapped file)
    fs::OpenOptions::new()
        .write(true)
        .open(&from)
        .and_then(|mut f| f.write_all(b"MODEL"))
        .unwrap();
    assert_eq!(fs::read(&at).unwrap(), b"MODEL");
    fs::remove_dir_all(&d).ok();
}

#[test]
fn a_failed_change_is_undone() {
    let d = dir("undo");
    let made = d.join("made");
    let changes = Changes {
        ops: vec![
            Op::Write {
                at: made.clone(),
                bytes: b"x".to_vec().into(),
            },
            Op::Rename {
                from: d.join("missing"),
                to: d.join("to"),
            },
        ],
        undo: vec![Op::Remove(made.clone())],
    };
    assert!(Disk.apply(&changes).is_err());
    assert!(!Disk.exists(&made));
    fs::remove_dir_all(&d).ok();
}
