//! Versioned envelope for cached and remote scenes.
//!
//! The bare [`Scene`] derives serde impls for convenience, but a cache needs to
//! know which wire format it holds. [`ScenePayload`] adds that version and
//! [`ScenePayload::into_scene`] rejects a version this build cannot read.
//! Bump [`SCENE_FORMAT_VERSION`] for any field, tag or meaning change; the
//! version is not inferred from the crate version.

use serde::{Deserialize, Serialize};

use crate::{Error, Scene};

/// Wire format version written by [`ScenePayload::new`].
///
/// Version 1 is the first public shape (2026-12-14).
pub const SCENE_FORMAT_VERSION: u32 = 1;

/// A scene plus the version of the wire format it uses.
///
/// ```
/// use plotforge::{Scene, ScenePayload};
///
/// let payload = ScenePayload::new(Scene::new(120.0, 80.0));
/// let json = serde_json::to_string(&payload).unwrap();
/// let read: ScenePayload = serde_json::from_str(&json).unwrap();
/// assert_eq!(read.into_scene().unwrap().width, 120.0);
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenePayload {
    /// Wire format version; see [`SCENE_FORMAT_VERSION`].
    pub version: u32,
    /// The scene to render.
    pub scene: Scene,
}

impl ScenePayload {
    /// Wrap a scene with the current format version.
    #[must_use]
    pub fn new(scene: Scene) -> Self {
        Self {
            version: SCENE_FORMAT_VERSION,
            scene,
        }
    }

    /// Unwrap the scene if this build supports its format version.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedSceneVersion`] when `version` is not
    /// [`SCENE_FORMAT_VERSION`].
    pub fn into_scene(self) -> Result<Scene, Error> {
        if self.version == SCENE_FORMAT_VERSION {
            Ok(self.scene)
        } else {
            Err(Error::UnsupportedSceneVersion(self.version))
        }
    }
}
