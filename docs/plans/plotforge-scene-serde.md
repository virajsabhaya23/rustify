# Plan: `plotforge` scene serialization

Status: built 2026-12-14 · ROADMAP 0.2 `plotforge` · PR TBD

## Goal

Give `Scene` a serde representation for caching and remote rendering without a
dependency in the default build.

This is the next non-spike `plotforge` item. PNG export is also open, but the
roadmap gates it on a rasteriser decision, so it stays a separate spike.

## Design

* New `serde` feature on `plotforge`: optional `serde` dependency plus
  `mathtext/serde`.
*   `#[cfg_attr(feature = "serde", derive(...))]` on `Scene`, `Primitive`,
  `PathOp`, `Rect`, `Dash`, `StrokeStyle`, `Color`, `Anchor`; `TextRun` and
  `FontFace` derive in `mathtext` behind its own `serde` feature.
* Enums use `snake_case` tags; struct fields are already `snake_case`.
* `scene_payload.rs` owns the wire format: `ScenePayload { version, scene }`,
  `SCENE_FORMAT_VERSION = 1`, and `into_scene` rejects an unknown version.
  `deny_unknown_fields` rejects added fields instead of rendering without them.
* The backend-independent scene stays the contract; the default build gains no
  dependency.

## Verification

* `scripts/scene_reference.py` builds a 3,498 B version 1 payload with all four
  primitive variants, a nested group and mixed text runs; its `--check` guards
  the committed fixture. Rust deserializes it, checks typed values and
  serializes back to an equal value.
* `scene_serde.rs` also checks that version 2, an extra envelope field, an extra
  scene field and an extra path field are rejected.
* `tests/render.rs` round-trips the scenes of all eleven golden figures through
  the payload and requires `Scene` equality and byte-identical SVG and PDF.
* `serde_json` must enable `float_roundtrip`: the first run moved a path
  coordinate by 1 ULP and failed byte equality. The feature is set on
  plotforge's test dependency, not workspace-wide, so production
  `plotforge-live` keeps its default parser.
* Gate: fmt, workspace clippy `-D warnings`, rustdoc `-D warnings`, default
  workspace tests (678), feature tests (682), all reference `--check` scripts.

## Limits

* The version is written by hand; a field or tag change must bump
  `SCENE_FORMAT_VERSION`. The payload has no migration hook yet.
* Other formats (bincode, MessagePack) work through the same derives; the
  `f64` round-trip property depends on the format, and JSON needs
  `float_roundtrip`.
* No compression and no streaming serializer; a cached scene is one document.
* Non-finite coordinates have no JSON number; cache a scene built from a
  validated `Figure`.

## Audit notes

One audit ran before the merge. It found no runtime defect. Fixed: the
versionless envelope (now `ScenePayload` with strict unknown fields), the
workspace-wide `float_roundtrip` change (now scoped to plotforge tests), a
status command that named the wrong test count, stale line counts, an overclaim
about mark coverage, the redundant stability test, and the Python script's
independence wording. Kept: the hand-written fixture, because it is the
cross-language shape contract, and the separate envelope test, because it also
proves the current version is accepted.
