//! The car IR of a component ([`CarOf::of`]): who its cars are, which rows they start from, their
//! undecoded ranges and register records, as far as its load plan says.

use vicerpf_core::hash::joaat;

use std::path::{Path, PathBuf};

use crate::model::Component;
use crate::read::formats::valet;
use autoport_ir::files::Files;
use autoport_ir::ir::valet::{Ask, Error as ValetError, FILE as VALET, Found, GLOW};
use autoport_ir::ir::{Aspects, Base, Car, Format, Kind, ModelName, Origin, Range, Rows};

/// What vicerpf's `car copy` names after the new car besides the car: its kit and its text code.
const COPY_NAMES: [&str; 2] = ["_kit", "_name"];

/// What ends a player's file beside the car's switch, `<car>.ini`.
const INI: &str = ".ini";

/// The file of `dir` named `name` in any case.
fn named(fs: &dyn Files, dir: &Path, name: &str) -> Option<PathBuf> {
    fs.list(dir).ok()?.into_iter().find(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
    })
}

/// The `valet.ini` of the s21 car `c`, decoded.
///
/// A folder's (Valet reads none from a DLL), with the player's `<car>.ini` beside the car's folder,
/// and its `valet_glow.txt`; `None` when it has none, an error when it names no car.
#[doc(hidden)]
pub fn valet_of(fs: &dyn Files, c: &Component) -> Option<Result<Found, ValetError>> {
    if c.format != Format::S21 {
        return None;
    }
    let dir = c.path.as_path();
    let text = fs.read_string(&named(fs, dir, VALET)?).ok()?;
    let players = dir.parent().zip(dir.file_name()).and_then(|(up, car)| {
        let file = named(fs, up, &format!("{}{INI}", car.to_string_lossy()))?;
        fs.read_string(&file).ok()
    });
    Some(valet::read(&text, players.as_deref()).map(|v| {
        let glow = named(fs, dir, GLOW).and_then(|p| fs.read_string(&p).ok());
        Found {
            glow: glow.map(|t| valet::glow(&t, v.code)),
            valet: v,
        }
    }))
}

/// Whether one of the s21 cars `s21` asks for room for more convertible roofs.
#[doc(hidden)]
pub fn valet_roofs(fs: &dyn Files, s21: &[&Component]) -> bool {
    s21.iter()
        .any(|c| matches!(valet_of(fs, c), Some(Ok(f)) if f.valet.wants(Ask::Roof)))
}

/// The cars of a component (the IR's `Car` is `autoport_ir`'s, so its reading is a trait of the readers').
pub trait CarOf: Sized {
    /// The cars of a component, as far as its load plan says: who they are, which rows they start
    /// from, their undecoded ranges and register records. A car copy comes first, over its donor;
    /// then each stock car it replaces and each other car it adds; a component that names none is
    /// one [`Kind::Unnamed`] car. Its ranges go with its first car, its records with each.
    #[must_use]
    fn of(c: &Component) -> Vec<Self>;

    /// [`CarOf::of`] component `c` of the pack `pack` (its id).
    #[must_use]
    fn in_pack(pack: &str, c: &Component) -> Vec<Self>;

    /// The new car `id` of component `c`, with no donor and no rows yet: a reader gives them.
    #[must_use]
    fn added(id: &str, c: &Component) -> Self;
}

impl CarOf for Car {
    fn of(c: &Component) -> Vec<Self> {
        let mut out = Vec::new();
        if let Some(copy) = &c.copy {
            let donor = copy.donor.as_deref().map(ModelName::new);
            let mut car = from_component(&copy.name, Kind::AddOn { donor }, c);
            car.handling = Rows::from(Base::CloneDonor);
            car.catalogue = Rows::from(Base::CloneDonor);
            out.push(car);
        }
        for stock in &c.replaces {
            let stock = ModelName::new(stock);
            out.push(from_component(
                &stock,
                Kind::Replace {
                    stock: stock.clone(),
                },
                c,
            ));
        }
        for id in &c.adds {
            if !out.iter().any(|car| car.id.eq_ignore_ascii_case(id)) {
                out.push(Self::added(id, c));
            }
        }
        if out.is_empty() {
            out.push(from_component(&c.label, Kind::Unnamed, c));
        }
        if let Some(copy) = &c.copy {
            let names = COPY_NAMES.map(|s| joaat(&format!("{}{s}", copy.name)));
            for car in &mut out {
                car.records.extend(names);
            }
        }
        for car in out.iter_mut().skip(1) {
            car.raw.clear();
        }
        out
    }

    fn in_pack(pack: &str, c: &Component) -> Vec<Self> {
        let mut cars = Self::of(c);
        for car in &mut cars {
            pack.clone_into(&mut car.from.pack);
        }
        cars
    }

    fn added(id: &str, c: &Component) -> Self {
        from_component(id, Kind::AddOn { donor: None }, c)
    }
}

/// What each car of `c` changes: what its reader tells, and what its byte ranges change
/// ([`Range::changes`]); everything when that is nothing.
fn changes_of(c: &Component) -> Aspects {
    let all = Range::all_changes(&c.ranges, c.changes);
    if all.is_empty() { Aspects::ALL } else { all }
}

/// Car `id` of component `c`, its rows the game's own, with the component's ranges, texture
/// needs, records and what it changes.
fn from_component(id: &str, kind: Kind, c: &Component) -> Car {
    Car {
        raw: c.ranges.clone(),
        needs: c.requests.clone(),
        records: c.records.clone(),
        changes: changes_of(c),
        sound: c.sound.as_deref().map(ModelName::new),
        engine: c.engine.clone(),
        handling: Rows::from(Base::Stock),
        catalogue: Rows::from(Base::Stock),
        ..Car::new(id, kind, Origin::of(c))
    }
}

/// Where a component was read from (the IR's `Origin` is `autoport_ir`'s).
pub trait OriginOf {
    /// Where component `c` was read from.
    #[must_use]
    fn of(c: &Component) -> Self;
}

impl OriginOf for Origin {
    fn of(c: &Component) -> Self {
        Self {
            format: Some(c.format),
            path: c.path.clone(),
            label: c.label.clone(),
            pack: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::model::{CarCopy, CopySource};
    use autoport_ir::files;
    use autoport_ir::ir::{Base, DataRef, Format, Range};

    #[test]
    fn a_copy_is_an_add_on_over_its_donor_and_a_replacement_keeps_the_stock_rows() {
        let mut c = Component::new(Format::CzftAddon, PathBuf::from("p"), "Car");
        c.requests.push(1);
        c.copy = Some(CarCopy {
            name: "car".into(),
            shown: "Car".into(),
            donor: Some("donor1".into()),
            source: CopySource::Models,
        });
        let [car] = <[Car; 1]>::try_from(Car::of(&c)).unwrap();
        assert_eq!(
            (
                car.id.as_str(),
                &car.kind,
                &car.catalogue.base,
                &car.needs[..]
            ),
            (
                "car",
                &Kind::AddOn {
                    donor: Some("donor1".into())
                },
                &Base::CloneDonor,
                &[1][..]
            )
        );
        let mut r = Component::new(Format::RangeDat, PathBuf::from("r"), "R");
        r.replaces = vec!["Vitello".into(), "other".into()];
        let cars = Car::of(&r);
        let kinds: Vec<&Kind> = cars.iter().map(|c| &c.kind).collect();
        assert_eq!(
            kinds,
            [
                &Kind::Replace {
                    stock: "vitello".into()
                },
                &Kind::Replace {
                    stock: "other".into()
                }
            ]
        );
        assert!(cars.iter().all(|c| c.handling.base == Base::Stock));
        r.ranges = vec![Range {
            file: "a.rpf".into(),
            offset: 0,
            len: 1,
            raw: true,
            old_sha256: None,
            new_sha256: None,
            file_stock: None,
            table: false,
            aspects: Aspects::ALL,
            data: DataRef {
                path: PathBuf::from("d"),
                offset: 0,
                len: 1,
                zlib: false,
                xor: false,
            },
        }];
        let cars = Car::in_pack("pack", &r);
        let raw: Vec<usize> = cars.iter().map(|c| c.raw.len()).collect();
        assert_eq!(
            (raw, cars[1].from.name()),
            (vec![1, 0], "pack / R".to_owned())
        );
    }

    #[test]
    fn every_component_has_a_car_and_a_copy_its_kit_and_text_records() {
        let mut c = Component::new(Format::S21, PathBuf::from("p"), "P");
        c.adds = vec!["Mine".into()];
        c.records = vec![7];
        let [car] = <[Car; 1]>::try_from(Car::of(&c)).unwrap();
        assert_eq!(
            (car.id.as_str(), &car.kind, &car.records[..]),
            ("mine", &Kind::AddOn { donor: None }, &[7][..])
        );
        let lists = Component::new(Format::S21Shared, PathBuf::from("l"), "Lists");
        let [car] = <[Car; 1]>::try_from(Car::of(&lists)).unwrap();
        assert_eq!((car.id.as_str(), &car.kind), ("lists", &Kind::Unnamed));
        c.copy = Some(CarCopy {
            name: "mine".into(),
            shown: String::new(),
            donor: None,
            source: CopySource::ModFolder,
        });
        let [car] = <[Car; 1]>::try_from(Car::of(&c)).unwrap();
        assert_eq!(car.records, [7, joaat("mine_kit"), joaat("mine_name")]);
    }

    #[test]
    fn finds_the_file_in_any_case_with_the_player_s_beside_it() {
        let host = files::Memory::new();
        let dir = Path::new("mods").join("mycar");
        host.put(
            &dir.join("Valet.INI"),
            b"[car]\ncode=5\n[gauges]\non=1\n[car]\ndonor=6".to_vec(),
        );
        host.put(
            &Path::new("mods").join("MyCar.ini"),
            b"[gauges]\non=0".to_vec(),
        );
        let c = Component::new(Format::S21, dir, "mycar");
        let f = valet_of(&host, &c).unwrap().unwrap();
        assert_eq!((f.valet.code, f.glow), (5, None));
        assert!(!f.valet.wants(Ask::Gauges));
        let dll = Component::new(Format::S21Dll, "x.dll".into(), "x");
        assert!(valet_of(&host, &dll).is_none());
        assert!(!valet_roofs(&host, &[&c]));
    }
}
