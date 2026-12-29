//! The stock cars a car can be made over: LCK Car Maker's `donors.txt` (GPL-3.0), one line a car,
//! `name|class|doors|front wheel x,y,z, rear wheel x,y,z, box min x,y,z, box max x,y,z, wheel radius`.

const TABLE: &str = include_str!("donors.txt");
const FIELDS: char = '|';
const NUMBERS: char = ',';
/// Where the numbers are: front wheel y, rear wheel y, box min x and y, box max x and y.
const FRONT_Y: usize = 1;
const REAR_Y: usize = 4;
const MIN_X: usize = 6;
const MIN_Y: usize = 7;
const MAX_X: usize = 9;
const MAX_Y: usize = 10;
const CLASS_PREFIX: &str = "vehicles_cars_";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Donor {
    pub name: &'static str,
    /// Its class (`vehicles_cars_muscle`): its folder and sheet in `levels.rpf`.
    pub class: &'static str,
    pub doors: u8,
    /// Its length, width and wheelbase in metres.
    pub size: (f32, f32, f32),
}

impl Donor {
    fn parse(line: &'static str) -> Option<Self> {
        let mut f = line.trim().split(FIELDS);
        let name = f.next()?;
        let class = f.next()?;
        let doors = f.next()?;
        let numbers = f.next()?;
        let n: Vec<f32> = numbers
            .split(NUMBERS)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .ok()?;
        let at = |i: usize| n.get(i).copied();
        Some(Self {
            name,
            class,
            doors: doors.parse().ok()?,
            size: (
                at(MAX_Y)? - at(MIN_Y)?,
                at(MAX_X)? - at(MIN_X)?,
                at(FRONT_Y)? - at(REAR_Y)?,
            ),
        })
    }

    /// Its class, doors and size, to choose by.
    #[must_use]
    pub fn hint(&self) -> String {
        let class = self.class.strip_prefix(CLASS_PREFIX).unwrap_or(self.class);
        let (l, w, b) = self.size;
        format!(
            "{class}, {} doors, {l:.2} x {w:.2} m, wheelbase {b:.2} m",
            self.doors
        )
    }
}

#[must_use]
pub fn donors() -> Vec<Donor> {
    TABLE.lines().filter_map(Donor::parse).collect()
}

#[must_use]
pub fn donor(name: &str) -> Option<Donor> {
    donors()
        .into_iter()
        .find(|d| d.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_reads() {
        assert_eq!(donors().len(), TABLE.lines().count());
        let p = donor("phoenix").unwrap();
        assert_eq!(p.class, "vehicles_cars_muscle");
        assert_eq!(p.hint(), "muscle, 2 doors, 5.04 x 1.88 m, wheelbase 2.73 m");
    }
}
