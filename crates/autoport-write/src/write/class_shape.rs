//! A car copy's own lamp glow points and wheel sizes (`autoport_ir::ir::class_shape`) set in its class
//! file, as `OpenSix` installs a vehicle pack's (`Gta6VehicleRegistry.MoveLights`, `SetSize`).
//!
//! In the class item (`35113883`) every lamp point grows by `size`, one off the origin then moves by
//! `shift`, and the points of each lamp moved move with it: the lamp's group (`25491bf3`, keyed by
//! the bone's code) has its first point in the low 16 bits of its value and how many in the next
//! 16. In the vehicle record (`06b510a2`) each wheel row (`ec2ac8cc`, keyed by the bone's code)
//! named takes the model's width and radius, its rim's radius scaled as the wheel's. Layout:
//! FORMATS.md, "`OpenSix` package".

use std::collections::BTreeMap;
use std::ops::Range;
use std::str::FromStr;

use vicerpf_cars::newcar;

use crate::write::bikepack::{ITEMS, LAMP_POINTS, SHAPED, class_path};
use autoport_ir::ir::class_shape::{AXES, Bone, ClassShape};
use autoport_ir::names::MetaTag;
use autoport_ir::text;
use autoport_ir::text::short_list;
use autoport_ir::xml::{self, Node};

/// The class item's lamp groups: by the lamp bone's code, its first point and how many.
const LAMP_GROUPS: &str = "_0x25491BF3";
/// The class file's vehicle record, with the wheels.
const VEHICLE: &str = "_0x06B510A2";
/// The vehicle record's wheel rows.
const WHEELS: &str = "_0xEC2AC8CC";
/// A wheel row's bone code.
const WHEEL_BONE: &str = "_0xCE197274";
/// A wheel row's width, written twice (`+04`, `+0c`).
const WIDTHS: [&str; 2] = ["_0x8CFE49FF", "_0x90CFEC85"];
/// A wheel row's radius (`+08`).
const RADIUS: &str = "_0xF19CF45E";
/// A wheel row's rim radius (`+10`).
const RIM: &str = "_0x639F5E8F";
/// Numbers of a lamp point: x, y, z, and how far along its bar.
const POINT: usize = AXES + 1;
/// Bits of a lamp group's first point, and of its count above it.
const POINT_BITS: u32 = 16;
const POINT_MASK: u64 = (1 << POINT_BITS) - 1;
/// Centimetres in a metre, for the log.
const CM: f32 = 100.0;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the copy has no class file")]
    NoClassFile,
    #[error("the copy's class file: {0:#}")]
    Vicerpf(#[source] anyhow::Error),
    #[error("the copy's class file: {0}")]
    Xml(#[source] xml::Error),
    /// The copy's class file has no such item.
    #[error("the copy's class file has no {0}")]
    NoClassField(&'static str),
    /// A value of the class file that is not the numbers its type holds.
    #[error("the copy's class file: a value of {0} is not numbers")]
    Number(&'static str),
}

/// An edit of the class file's text: the range of an element, and the element in its place.
type Edit = (Range<usize>, String);

/// What was set, for the log.
#[derive(Default)]
struct Done {
    /// The lamps moved, each with its points and how far.
    moved: Vec<String>,
    /// The lamp moves with no group in the class item, which `OpenSix` leaves too.
    ungrouped: Vec<String>,
    /// The wheels sized, and the wheel rows there are.
    sized: Vec<String>,
    rows: usize,
    /// The wheel sizes of no row of the vehicle record.
    unmatched_wheels: Vec<String>,
}

/// Sets `shape` in the class file of the copy of `car` among `files`; nothing when it sets none.
///
/// # Errors
/// The copy has no class file, it does not read, or has no class item or vehicle record to set.
pub fn apply(
    files: &mut BTreeMap<String, Vec<u8>>,
    car: &str,
    shape: &ClassShape,
) -> Result<(), Error> {
    if shape.is_empty() {
        return Ok(());
    }
    let at = class_path(car);
    let d = files.get(&at).ok_or(Error::NoClassFile)?;
    let x = newcar::xml(d).map_err(Error::Vicerpf)?;
    let (x, done) = shaped(&x, shape)?;
    let d = newcar::put(d, &x).map_err(Error::Vicerpf)?;
    files.insert(at, d);
    say(car, shape, &done);
    Ok(())
}

/// The log's rows of what `done` set in the class file of the copy of `car`.
fn say(car: &str, shape: &ClassShape, done: &Done) {
    let at = class_path(car);
    let file = at.as_str();
    if shape.moves_lamps() {
        let mut how = Vec::new();
        if shape.resized() {
            how.push(format!("all {:.2} times as far out", shape.size));
        }
        if shape.shifted() {
            let by: Vec<String> = shape.shift.iter().map(ToString::to_string).collect();
            how.push(format!("moved by {}", by.join(", ")));
        }
        if !done.moved.is_empty() {
            how.push(format!("with their lamps: {}", short_list(&done.moved)));
        }
        if how.is_empty() {
            tracing::info!(car, file, "no lamp glow point of the class item moved");
        } else {
            tracing::info!(car, file, "lamp glow points {}", how.join("; "));
        }
    }
    if !done.ungrouped.is_empty() {
        tracing::info!(
            car,
            file,
            "lampMoves of no lamp group of the class item, not used as in OpenSix: {}",
            short_list(&done.ungrouped)
        );
    }
    if !done.sized.is_empty() {
        tracing::info!(
            car,
            file,
            "{} of its {} wheels the model's size: {}",
            done.sized.len(),
            done.rows,
            short_list(&done.sized)
        );
    }
    if !done.unmatched_wheels.is_empty() {
        tracing::info!(
            car,
            file,
            "wheelSizes of no wheel of the vehicle record, not used as in OpenSix: {}",
            short_list(&done.unmatched_wheels)
        );
    }
}

/// The numbers of the text `t`, `N` of them.
fn floats<const N: usize>(t: &str) -> Option<[f32; N]> {
    let mut out = [0.0; N];
    let mut parts = t.split(',');
    for to in &mut out {
        let part = parts.next()?;
        *to = f32::from_str(part.trim()).ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// The element `name` of `n`, and its number.
fn number<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> Result<(Node<'a, 'i>, f32), Error> {
    let e = xml::element(n, name).ok_or(Error::NoClassField(name))?;
    let [v] = floats::<1>(e.text().unwrap_or_default()).ok_or(Error::Number(name))?;
    Ok((e, v))
}

/// A hash as vicerpf shows it: `0x` and hex digits.
fn hash(t: &str) -> Option<u32> {
    let t = t.trim();
    let digits = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X"))?;
    u32::from_str_radix(digits, text::HEX).ok()
}

/// The child elements of the element `name` of `n`; none when it has none.
fn children<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Vec<Node<'a, 'i>> {
    xml::element(n, name).map_or_else(Vec::new, |e| xml::elements(e).collect())
}

/// The names of `bones` whose code is none of `found`.
fn unmatched<'b>(bones: impl Iterator<Item = &'b Bone>, found: &[u32]) -> Vec<String> {
    bones
        .filter(|b| !found.contains(&b.code))
        .map(|b| b.name.clone())
        .collect()
}

/// `n` as its element, holding `values`.
fn element(n: Node<'_, '_>, values: &[f32]) -> Edit {
    let name = n.tag_name().name();
    let text: Vec<String> = values.iter().map(ToString::to_string).collect();
    (n.range(), format!("<{name}>{}</{name}>", text.join(", ")))
}

/// `x` (a class file as vicerpf shows it) with `shape` set, and what was set.
fn shaped(x: &str, shape: &ClassShape) -> Result<(String, Done), Error> {
    let doc = xml::parse(x).map_err(Error::Xml)?;
    let items = xml::element(doc.root_element(), ITEMS).ok_or(Error::NoClassField(ITEMS))?;
    let of = |ty: &'static str| {
        xml::elements(items)
            .find(|i| i.attribute(MetaTag::Type.as_str()) == Some(ty))
            .ok_or(Error::NoClassField(ty))
    };
    let mut edits = Vec::new();
    let mut done = Done::default();
    if shape.moves_lamps() {
        let item = of(SHAPED)?;
        lamps(item, shape, &mut edits, &mut done)?;
    }
    if !shape.wheels.is_empty() {
        let record = of(VEHICLE)?;
        wheels(record, shape, &mut edits, &mut done)?;
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
    let mut out = x.to_owned();
    for (r, new) in edits {
        out.replace_range(r, &new);
    }
    Ok((out, done))
}

/// The class item's lamp points moved as `OpenSix` `MoveLights` moves them: grown, shifted when
/// off the origin (the points at it are unused ones), then each moved lamp's with it.
fn lamps(
    item: Node<'_, '_>,
    shape: &ClassShape,
    edits: &mut Vec<Edit>,
    done: &mut Done,
) -> Result<(), Error> {
    let points = children(item, LAMP_POINTS);
    let was = points
        .iter()
        .map(|p| floats::<POINT>(p.text().unwrap_or_default()))
        .collect::<Option<Vec<_>>>()
        .ok_or(Error::Number(LAMP_POINTS))?;
    let mut rows = was.clone();
    for row in &mut rows {
        if shape.resized() {
            for axis in row.iter_mut().take(AXES) {
                *axis *= shape.size;
            }
        }
        if shape.shifted() && row.iter().take(AXES).any(|axis| *axis != 0.0) {
            for (axis, by) in row.iter_mut().zip(shape.shift) {
                *axis += by;
            }
        }
    }
    let mut grouped = Vec::new();
    for group in children(item, LAMP_GROUPS) {
        let key = group.attribute(MetaTag::Key.as_str()).and_then(hash);
        let Some(lamp) = shape.lamps.iter().find(|l| l.bone.is(key)) else {
            continue;
        };
        grouped.push(lamp.bone.code);
        let value = xml::element(group, MetaTag::Value.as_str())
            .and_then(|v| v.text())
            .and_then(|t| u64::from_str(t.trim()).ok())
            .ok_or(Error::Number(LAMP_GROUPS))?;
        let first = usize::try_from(value & POINT_MASK).unwrap_or(usize::MAX);
        let count = usize::try_from((value >> POINT_BITS) & POINT_MASK).unwrap_or_default();
        let Some(range) = rows.get_mut(first..first.saturating_add(count)) else {
            continue;
        };
        if count == 0 {
            continue;
        }
        for row in range {
            for (axis, by) in row.iter_mut().zip(lamp.by) {
                *axis += by;
            }
        }
        let far = lamp.by[0].hypot(lamp.by[1]).hypot(lamp.by[2]) * CM;
        let plural = if count == 1 { "" } else { "s" };
        done.moved.push(format!(
            "{} ({count} point{plural}, {far:.0} cm)",
            lamp.bone.name
        ));
    }
    done.ungrouped = unmatched(shape.lamps.iter().map(|l| &l.bone), &grouped);
    for ((point, old), new) in points.iter().zip(&was).zip(&rows) {
        if old.map(f32::to_bits) != new.map(f32::to_bits) {
            edits.push(element(*point, new));
        }
    }
    Ok(())
}

/// The vehicle record's wheel rows of the bones `shape` sizes, as `OpenSix` `SetSize` sets them.
fn wheels(
    record: Node<'_, '_>,
    shape: &ClassShape,
    edits: &mut Vec<Edit>,
    done: &mut Done,
) -> Result<(), Error> {
    let rows = children(record, WHEELS);
    done.rows = rows.len();
    let mut sized = Vec::new();
    for row in rows {
        let key = xml::element(row, WHEEL_BONE)
            .and_then(|k| k.text())
            .and_then(hash);
        let Some(wheel) = shape.wheels.iter().find(|w| w.bone.is(key)) else {
            continue;
        };
        let (radius_at, radius) = number(row, RADIUS)?;
        let (rim_at, rim) = number(row, RIM)?;
        for width in WIDTHS {
            let (at, _) = number(row, width)?;
            edits.push(element(at, &[wheel.width]));
        }
        edits.push(element(radius_at, &[wheel.radius]));
        if radius > 0.0 {
            edits.push(element(rim_at, &[rim * wheel.radius / radius]));
        }
        sized.push(wheel.bone.code);
        done.sized.push(wheel.bone.name.clone());
    }
    done.unmatched_wheels = unmatched(shape.wheels.iter().map(|w| &w.bone), &sized);
    Ok(())
}

#[cfg(test)]
mod tests;
