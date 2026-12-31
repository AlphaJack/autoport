//! Whether a V model is a car or a bike, and the kind of donor it is fitted over.

use autoport_core::ir::Body;

use crate::fit::place::Mode;

/// A bike's steering bone, and the right-hand wheels only a car has (V names): a V bike's
/// skeleton has `wheel_lf`, `wheel_lr` and `handlebars`.
const HANDLEBARS: &str = "handlebars";
const RIGHT_WHEELS: [&str; 2] = ["wheel_rf", "wheel_rr"];

/// How a source is fitted over a donor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fitting {
    /// How the body is placed.
    pub mode: Mode,
    /// What the donor is.
    pub donor: Body,
    /// What the source is by its metadata; `None` to tell it by its skeleton ([`of`]).
    pub source: Option<Body>,
}

/// What a V model is by its bones' names: a bike with handlebars and no right-hand wheels, else a
/// car.
#[must_use]
pub fn of(bones: &[String]) -> Body {
    let has = |n: &str| bones.iter().any(|b| b.eq_ignore_ascii_case(n));
    if has(HANDLEBARS) && !RIGHT_WHEELS.iter().any(|w| has(w)) {
        Body::Bike
    } else {
        Body::Car
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bones(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    #[test]
    fn two_wheels_and_handlebars_are_a_bike() {
        let bike = bones(&["chassis", "wheel_lf", "wheel_lr", "Handlebars", "forks_u"]);
        assert_eq!(of(&bike), Body::Bike);
        let car = bones(&["chassis", "wheel_lf", "wheel_rf", "wheel_lr", "wheel_rr"]);
        assert_eq!(of(&car), Body::Car);
        // a quad has handlebars and four wheels
        let quad = bones(&["chassis", "handlebars", "wheel_lf", "wheel_rf", "wheel_rr"]);
        assert_eq!(of(&quad), Body::Car);
        assert_eq!(of(&[]), Body::Car);
    }
}
