//! Cross-language tests for the optional `serde` scene representation.
//!
//! Run with `cargo test -p plotforge --features serde`.

#![cfg(feature = "serde")]

use std::path::Path;

use mathtext::FontFace;
use plotforge::{Anchor, PathOp, Primitive, SCENE_FORMAT_VERSION, ScenePayload};
use serde_json::Value;

fn fixture() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/scene_reference.json");
    let text = std::fs::read_to_string(path).expect("scene fixture");
    serde_json::from_str(&text).expect("scene JSON")
}

#[test]
fn python_fixture_round_trips() {
    let expected = fixture();
    let payload: ScenePayload = serde_json::from_value(expected.clone()).expect("payload");
    assert_eq!(payload.version, SCENE_FORMAT_VERSION);
    let scene = payload.into_scene().expect("supported version");
    assert_eq!(scene.width, 240.0);
    assert_eq!(scene.height, 160.0);
    assert_eq!(scene.background, None);
    assert_eq!(scene.primitives.len(), 4);

    let Primitive::Path { ops, stroke, fill } = &scene.primitives[0] else {
        panic!("first primitive is not a path");
    };
    assert!(fill.is_none());
    assert!(matches!(ops[0], PathOp::MoveTo(10.0, 20.0)));
    assert!(matches!(ops[3], PathOp::Close));
    let style = stroke.as_ref().expect("dashed stroke");
    assert_eq!(style.width, 1.25);
    assert_eq!(style.color.a, 255);
    let dash = style.dash.as_ref().expect("dash");
    assert_eq!(dash.pattern, vec![3.0, 2.0]);
    assert_eq!(dash.offset, 0.5);

    let Primitive::Text {
        runs,
        anchor,
        angle,
        ..
    } = &scene.primitives[2]
    else {
        panic!("third primitive is not text");
    };
    assert_eq!(*anchor, Anchor::Middle);
    assert!((angle - 0.25).abs() < 1e-12);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].text, "ΔT");
    assert_eq!(runs[0].face, FontFace::Serif);
    assert!(runs[0].bold);
    assert_eq!(runs[1].face, FontFace::SansSerif);
    assert!(runs[1].italic);

    let Primitive::Group { clip, children } = &scene.primitives[3] else {
        panic!("fourth primitive is not a group");
    };
    assert!(clip.is_some());
    assert_eq!(children.len(), 2);

    let actual = serde_json::to_value(ScenePayload::new(scene.clone())).expect("serialize");
    assert_eq!(actual, expected);

    let again: ScenePayload = serde_json::from_value(actual).expect("read back");
    assert_eq!(again.into_scene().expect("supported version"), scene);
}

#[test]
fn payload_rejects_unknown_versions_and_fields() {
    let mut value = fixture();

    value["version"] = Value::from(2);
    let payload: ScenePayload = serde_json::from_value(value.clone()).expect("version 2 envelope");
    assert!(payload.into_scene().is_err());

    value = fixture();
    value["format"] = Value::from("v2");
    assert!(serde_json::from_value::<ScenePayload>(value).is_err());

    value = fixture();
    value["scene"]["units"] = Value::from("points");
    assert!(serde_json::from_value::<ScenePayload>(value).is_err());

    value = fixture();
    value["scene"]["primitives"][0]["path"]["units"] = Value::from("points");
    assert!(serde_json::from_value::<ScenePayload>(value).is_err());
}
