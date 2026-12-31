//! The stock vehicles a V one can be made over, cars and bikes.
//!
//! The cars are LCK Car Maker's `donors.txt` (GPL-3.0), one line a car,
//! `name|class|doors|front wheel x,y,z, rear wheel x,y,z, box min x,y,z, box max x,y,z, wheel radius`.
//! The bikes are Autoport's own `bikes.txt`, read from the game's bike models: the same line
//! without the doors, after its `#` lines saying so.

use autoport_core::ir::Body;

const CARS: &str = include_str!("donors.txt");
const BIKES: &str = include_str!("bikes.txt");
/// A line of a table that is no row.
const COMMENT: char = '#';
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
    /// A car or a bike: what can be made over it.
    pub body: Body,
    /// 0 for a bike.
    pub doors: u8,
    /// Its length, width and wheelbase in metres.
    pub size: (f32, f32, f32),
}

impl Donor {
    /// A row of the table of `body`s.
    fn parse(line: &'static str, body: Body) -> Option<Self> {
        let mut f = line.trim().split(FIELDS);
        let name = f.next()?;
        let class = f.next()?;
        let doors = match body {
            Body::Car => f.next()?.parse().ok()?,
            Body::Bike => 0,
        };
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
            body,
            doors,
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
        let (l, w, b) = self.size;
        let size = format!("{l:.2} x {w:.2} m, wheelbase {b:.2} m");
        match self.body {
            Body::Car => {
                let class = self.class.strip_prefix(CLASS_PREFIX).unwrap_or(self.class);
                format!("{class}, {} doors, {size}", self.doors)
            }
            Body::Bike => format!("bike, {}, {size}", self.class),
        }
    }
}

/// The rows of `table`, a table of `body`s.
fn rows(table: &'static str, body: Body) -> impl Iterator<Item = Donor> {
    (table.lines())
        .filter(|l| !l.starts_with(COMMENT))
        .filter_map(move |l| Donor::parse(l, body))
}

/// The cars, then the bikes.
#[must_use]
pub fn donors() -> Vec<Donor> {
    rows(CARS, Body::Car)
        .chain(rows(BIKES, Body::Bike))
        .collect()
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

    fn lines(table: &str) -> usize {
        table.lines().filter(|l| !l.starts_with(COMMENT)).count()
    }

    #[test]
    fn every_line_reads() {
        assert_eq!(donors().len(), lines(CARS) + lines(BIKES));
        let p = donor("phoenix").unwrap();
        assert_eq!((p.class, p.body), ("vehicles_cars_muscle", Body::Car));
        assert_eq!(p.hint(), "muscle, 2 doors, 5.04 x 1.88 m, wheelbase 2.73 m");
        let bikes = donors().into_iter().filter(|d| d.body == Body::Bike);
        assert_eq!(bikes.count(), lines(BIKES));
    }

    #[test]
    fn a_bike_row_has_no_doors() {
        let line =
            "bike1|vehicles_bikes_sport|0,0.7,-0.3,0,-0.7,-0.3,-0.4,-1.1,-0.6,0.4,1.1,0.6,0.3";
        let b = Donor::parse(line, Body::Bike).unwrap();
        assert_eq!((b.name, b.body, b.doors), ("bike1", Body::Bike, 0));
        assert_eq!(
            b.hint(),
            "bike, vehicles_bikes_sport, 2.20 x 0.80 m, wheelbase 1.40 m"
        );
        // a car row is not a bike's: its doors would be read as its numbers
        let car = "akane|vehicles_cars_compact|4|-0.742,1.291,-0.478,-0.747,-1.258,-0.478,-0.954,-1.915,-0.807,0.954,2.132,0.686,0.328";
        assert_eq!(Donor::parse(car, Body::Bike), None);
        assert!(rows(BIKES, Body::Bike).all(|d| d.body == Body::Bike));
    }
}
