use vicerpf_core::hash::joaat;

use super::*;
use autoport_ir::ir::class_shape::{Bone, LampMove, WheelSize};

/// A class file as vicerpf shows one: two lamps of two points each (`headlight_l`, `taillight_l`),
/// a point at the origin, and two wheels.
const CLASS: &str = r#"<_0x70A06C31><_0xB411FA7E n="2">
<Item type="_0x06B510A2"><_0xEC2AC8CC n="2">
<Item><_0xCE197274>0xC5632281</_0xCE197274><_0x8CFE49FF>0.12</_0x8CFE49FF><_0xF19CF45E>0.25</_0xF19CF45E><_0x90CFEC85>0.12</_0x90CFEC85><_0x639F5E8F>0.125</_0x639F5E8F><_0x927FE2CB>0</_0x927FE2CB><_0xD6DD74DB>0</_0xD6DD74DB></Item>
<Item><_0xCE197274>0x6512E1D6</_0xCE197274><_0x8CFE49FF>0.14</_0x8CFE49FF><_0xF19CF45E>0.32</_0xF19CF45E><_0x90CFEC85>0.14</_0x90CFEC85><_0x639F5E8F>0.22</_0x639F5E8F><_0x927FE2CB>0</_0x927FE2CB><_0xD6DD74DB>0</_0xD6DD74DB></Item>
</_0xEC2AC8CC></Item>
<Item type="_0x35113883">
<_0xD54FAEAC n="5"><Item>0, 1, 0.5, 0.25</Item><Item>0.5, 1, 0.5, 0.75</Item><Item>0, -1, 0.5, 0</Item><Item>0.5, -1, 0.5, 1</Item><Item>0, 0, 0, 0</Item></_0xD54FAEAC>
<_0x25491BF3><Item key="0x8F403980"><value>131072</value></Item><Item key="0xB356FC4D"><value>131074</value></Item></_0x25491BF3>
</Item></_0xB411FA7E></_0x70A06C31>"#;

fn bone(name: &str) -> Bone {
    Bone {
        name: name.into(),
        code: joaat(name),
    }
}

fn lamp(name: &str, by: [f32; 3]) -> LampMove {
    LampMove {
        bone: bone(name),
        by,
    }
}

/// The texts of the elements that hold a value, in order.
fn values(x: &str) -> Vec<String> {
    let doc = xml::parse(x).unwrap();
    doc.descendants()
        .filter(|n| n.is_element() && n.children().all(|c| c.is_text()))
        .filter_map(|n| n.text().map(str::to_owned))
        .collect()
}

#[test]
fn lamp_points_grow_shift_and_move_with_their_lamps() {
    let shape = ClassShape {
        size: 2.0,
        shift: [0.0, 0.5, 0.0],
        lamps: vec![
            lamp("headlight_l", [0.0, 0.25, 0.0]),
            lamp("headlight_l_glass", [1.0, 0.0, 0.0]),
        ],
        wheels: Vec::new(),
    };
    let (x, done) = shaped(CLASS, &shape).unwrap();
    let v = values(&x);
    // headlight_l's two points: grown, shifted, moved; taillight_l's grown and shifted; the
    // point at the origin stays
    assert_eq!(
        v[v.len() - 7..v.len() - 2],
        [
            "0, 2.75, 1, 0.25",
            "1, 2.75, 1, 0.75",
            "0, -1.5, 1, 0",
            "1, -1.5, 1, 1",
            "0, 0, 0, 0"
        ]
    );
    assert_eq!(done.moved, ["headlight_l (2 points, 25 cm)"]);
    assert_eq!(done.ungrouped, ["headlight_l_glass"]);
    // the wheels are left as they were
    assert_eq!(&v[..v.len() - 7], &values(CLASS)[..v.len() - 7]);
}

#[test]
fn wheels_take_the_model_s_size_and_their_rims_grow_with_them() {
    let wheel = |name: &str| WheelSize {
        bone: bone(name),
        radius: 0.5,
        width: 0.1,
    };
    let shape = ClassShape {
        wheels: vec![wheel("wheel_lf"), wheel("wheel_rf")],
        ..ClassShape::default()
    };
    let (x, done) = shaped(CLASS, &shape).unwrap();
    let v = values(&x);
    // wheel_lf's widths and radius, its rim as much bigger as its radius
    assert_eq!(
        v[..7],
        ["0xC5632281", "0.1", "0.5", "0.1", "0.25", "0", "0"]
    );
    assert_eq!(done.sized, ["wheel_lf"]);
    assert_eq!(done.rows, 2);
    assert_eq!(done.unmatched_wheels, ["wheel_rf"]);
    // wheel_lr and the lamps are left as they were
    assert_eq!(v[7..], values(CLASS)[7..]);
}

#[test]
fn what_is_not_there_is_refused() {
    let shape = ClassShape {
        lamps: vec![lamp("headlight_l", [0.0, 0.1, 0.0])],
        ..ClassShape::default()
    };
    assert!(matches!(
        shaped("<a><_0xB411FA7E/></a>", &shape),
        Err(Error::NoClassField(SHAPED))
    ));
    let mut files = BTreeMap::new();
    assert!(apply(&mut files, "mine", &ClassShape::default()).is_ok());
    assert!(matches!(
        apply(&mut files, "mine", &shape),
        Err(Error::NoClassFile)
    ));
}
