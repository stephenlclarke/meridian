//! One native LOD supplies both the moving contact and its coloured display.
use super::{CollisionMesh, OriginalStationData, PORT_BYTES, STATION_BYTES, Vec3};
use serde::Deserialize;

pub struct Triangle {
    pub vertices: [Vec3; 3],
    pub rgb: [u8; 3],
}
pub(crate) struct Model {
    pub(crate) geometry: OriginalStationData,
    pub(crate) triangles: Vec<Triangle>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Archive {
    id: String,
    coordinate_units: Option<String>,
    native_design: Design,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Design {
    vertices: Vec<[f64; 3]>,
    faces: Vec<[usize; 3]>,
    face_materials: Vec<usize>,
    materials: Vec<Paint>,
}
#[derive(Deserialize)]
struct Paint {
    colour: u32,
}
impl Model {
    pub(crate) fn decode(bytes: &[u8], id: &str, scale: f64) -> Option<Self> {
        let source = serde_json::from_slice::<Archive>(bytes).ok()?;
        let d = source.native_design;
        if source.id != id
            || source.coordinate_units.as_deref() != (scale == 1.0).then_some("metres")
            || d.vertices.len() < 4
            || d.faces.len() < 4
            || d.faces.len() != d.face_materials.len()
            || d.vertices.iter().flatten().any(|v| !v.is_finite())
            || d.faces.iter().flatten().any(|i| *i >= d.vertices.len())
        {
            return None;
        }
        let vertices: Vec<_> = d
            .vertices
            .into_iter()
            .map(|[x, y, z]| Vec3::new(x * scale, y * scale, z * scale))
            .collect();
        let mut triangles = Vec::with_capacity(d.faces.len());
        for (face, idx) in d.faces.iter().zip(d.face_materials) {
            let [r, g, b, _] = d.materials.get(idx)?.colour.to_be_bytes();
            triangles.push(Triangle {
                vertices: face.map(|i| vertices[i]),
                rgb: [r, g, b],
            });
        }
        let hull =
            CollisionMesh::from_triangles(vertices, d.faces.into_iter().map(Vec::from).collect())
                .ok()?;
        let geometry =
            OriginalStationData::from_pinned_parts(STATION_BYTES, hull, PORT_BYTES, None).ok()?;
        Some(Self {
            geometry,
            triangles,
        })
    }
}
