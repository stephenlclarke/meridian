//! Original passive recovery models shared by the PELL and Wayfarer encounters.
//! L337 ScriptNPCAssets selects the SH141 design and the calibrated native SH058.
//! ScriptNPCRendering applies encounter scale to each source vertex once.
use super::{OriginalStationData, add, beam::triangle_distance, scale, sub};
use crate::docking::{RigidPose, Vec3};
use crate::hull_package::{FaceTexture, HullPackage, Material, Texture};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryModel {
    SalamanderCradle,
    MuskoxPackage,
    RenasFeeder,
    EnronModule,
    GlassHarrier,
    GlassRecorder,
    GlassStandard,
    GlassSide,
    GlassBack,
    GlassArm,
    GlassRelay,
    GlassCradle,
    Bison,
    Mule,
    Onager,
    Saiga,
    Probe,
    Drone,
}

pub struct RecoveryMesh {
    pub vertices: Vec<Vec3>,
    pub triangles: Vec<[usize; 3]>,
    pub palette: Vec<Material>,
    pub face_materials: Vec<usize>,
    pub textures: Vec<FaceTexture>,
    pub radius: f64,
}

impl RecoveryModel {
    /// A missing or invalid bundled source cannot supply a selectable or collectable model.
    pub fn mesh(self) -> Option<&'static RecoveryMesh> {
        static CRADLE: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static PACKAGE: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static ENRON: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static FEEDER: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static GLASS_HARRIER: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static GLASS_RECORDER: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static GLASS_STANDARD: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static GLASS_SIDE: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static GLASS_BACK: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static GLASS_ARM: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static GLASS_RELAY: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static GLASS_CRADLE: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static BISON: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static MULE: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static ONAGER: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static SAIGA: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static PROBE: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        static DRONE: OnceLock<Option<RecoveryMesh>> = OnceLock::new();
        match self {
            Self::Bison => BISON.get_or_init(|| {
                mission_hull(include_bytes!(
                    "../../../../integration/sh005-bison/SH005-STUDIO.json"
                ))
            }),
            Self::Mule => MULE.get_or_init(|| {
                mission_hull(include_bytes!(
                    "../../../../integration/sh001-mule/MULE-STUDIO.json"
                ))
            }),
            Self::Onager => ONAGER.get_or_init(|| {
                mission_hull(include_bytes!(
                    "../../../../integration/sh018-onager/ONAGER-STUDIO.json"
                ))
            }),
            Self::Saiga => SAIGA.get_or_init(|| {
                mission_hull(include_bytes!(
                    "../../../../integration/sh061-saiga/SAIGA-STUDIO.json"
                ))
            }),
            Self::Probe => PROBE.get_or_init(|| {
                mission_hull(include_bytes!(
                    "../../../../integration/sh162-larvaal-probe/ORIGINAL-INSPECTION.json"
                ))
            }),
            Self::Drone => DRONE.get_or_init(load_drone),
            Self::GlassHarrier => GLASS_HARRIER.get_or_init(load_harrier),
            Self::GlassRecorder => GLASS_RECORDER.get_or_init(|| box_mesh(0.8, 0.5, 0.3)),
            Self::GlassStandard => GLASS_STANDARD.get_or_init(|| prop("timing-standard")),
            Self::GlassSide => GLASS_SIDE.get_or_init(|| box_mesh(1., 8., 12.)),
            Self::GlassBack => GLASS_BACK.get_or_init(|| box_mesh(12., 8., 1.)),
            Self::GlassArm => GLASS_ARM.get_or_init(|| box_mesh(120., 2., 2.)),
            Self::GlassRelay => GLASS_RELAY.get_or_init(|| prop("relay-node")),
            Self::GlassCradle => GLASS_CRADLE.get_or_init(|| prop("maintenance-cradle")),

            Self::SalamanderCradle => CRADLE.get_or_init(load_cradle),
            Self::MuskoxPackage => PACKAGE.get_or_init(load_package),
            Self::RenasFeeder => FEEDER.get_or_init(|| {
                load_enclosure(include_bytes!(
                    "../../../../integration/g11-external-isolation/enclosure.json"
                ))
            }),
            Self::EnronModule => ENRON.get_or_init(|| {
                load_enclosure(include_bytes!(
                    "../../../meridian-mission-content/packs/l337-induction-utility/models/enclosure.json"
                ))
            }),
        }
        .as_ref()
    }
}

// ScriptEncounters defaults an unspecified hull to Cobra. ScriptNPCRendering
// uses its cyan, non-emissive ink when the original model has no materials.
fn load_enclosure(bytes: &[u8]) -> Option<RecoveryMesh> {
    #[derive(Deserialize)]
    struct Enclosure {
        vertices: Vec<[f64; 3]>,
        faces: [[usize; 4]; 6],
    }
    let source: Enclosure = serde_json::from_slice(bytes).ok()?;
    let faces = source
        .faces
        .into_iter()
        .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
        .collect();
    RecoveryMesh::new(
        source.vertices,
        faces,
        1.0,
        vec![Material {
            name: "Native fallback".into(),
            rgb: [0, 255, 255],
            alpha: 255,
            emissive: false,
        }],
        vec![0; 12],
        vec![
            FaceTexture {
                texture: None,
                uv: [[0.; 2]; 3]
            };
            12
        ],
    )
}

fn load_cradle() -> Option<RecoveryMesh> {
    let source = HullPackage::from_json(include_bytes!(
        "../../../../integration/sh141-salamander-station/SALAMANDER-STUDIO.json"
    ))
    .ok()?;
    if source.metres_per_unit != 1.0 || source.detail.triangles.len() != 6252 {
        return None;
    }
    RecoveryMesh::new(
        source.detail.vertices,
        source.detail.triangles,
        1.0,
        source.materials,
        source.face_materials,
        source.face_textures?,
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Archive {
    native_design: Design,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Design {
    vertices: Vec<[f64; 3]>,
    faces: Vec<[usize; 3]>,
    materials: Vec<LegacyMaterial>,
    face_materials: Vec<usize>,
    #[serde(default)]
    textures: Vec<LegacyTexture>,
    #[serde(default)]
    face_textures: Vec<LegacyMapping>,
}
#[derive(Deserialize)]
struct LegacyMaterial {
    name: String,
    colour: u32,
    emissive: bool,
}
#[derive(Deserialize)]
struct LegacyTexture {
    asset: Texture,
}
#[derive(Deserialize)]
struct LegacyMapping {
    texture: i32,
    uv: [[f64; 2]; 3],
}

fn load_package() -> Option<RecoveryMesh> {
    let archive: Archive = serde_json::from_slice(include_bytes!(
        "../../../../assets/fleet/sh058/native-export.json"
    ))
    .ok()?;
    let design = archive.native_design;
    if design.faces.len() != 244 {
        return None;
    }
    from_design(design, 0.2)
}

fn load_harrier() -> Option<RecoveryMesh> {
    mission_hull(include_bytes!(
        "../../../../integration/sh026-harrier/HARRIER-STUDIO.json"
    ))
}
fn load_drone() -> Option<RecoveryMesh> {
    let source: Archive =
        serde_json::from_slice(include_bytes!("../../../../assets/legacy/choir/SH125.json"))
            .ok()?;
    let mut design = source.native_design;
    // The original untextured drone has no face mapping table.
    if design.face_textures.is_empty() {
        design.face_textures = design
            .faces
            .iter()
            .map(|_| LegacyMapping {
                texture: -1,
                uv: [[0.; 2]; 3],
            })
            .collect();
    }
    from_design(design, 19.069010749903903)
}

fn mission_hull(bytes: &[u8]) -> Option<RecoveryMesh> {
    let h = HullPackage::from_json(bytes).ok()?;
    RecoveryMesh::new(
        h.detail.vertices,
        h.detail.triangles,
        h.metres_per_unit,
        h.materials,
        h.face_materials,
        h.face_textures?,
    )
}
fn prop(name: &str) -> Option<RecoveryMesh> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Prop {
        design: Design,
        metres_per_source_unit: f64,
    }
    let bytes: &[u8] = match name {
        "timing-standard" => include_bytes!(
            "../../../meridian-mission-content/packs/l337-glass-meridian/native-props/timing-standard.json"
        ),
        "relay-node" => include_bytes!(
            "../../../meridian-mission-content/packs/l337-glass-meridian/native-props/relay-node.json"
        ),
        "maintenance-cradle" => include_bytes!(
            "../../../meridian-mission-content/packs/l337-glass-meridian/native-props/maintenance-cradle.json"
        ),
        _ => return None,
    };
    let prop: Prop = serde_json::from_slice(bytes).ok()?;
    from_design(prop.design, prop.metres_per_source_unit)
}
fn box_mesh(x: f64, y: f64, z: f64) -> Option<RecoveryMesh> {
    let points = (0..8)
        .map(|i| {
            std::array::from_fn(|axis| {
                [x, y, z][axis] * if i & (1 << axis) == 0 { -0.5 } else { 0.5 }
            })
        })
        .collect();
    let faces = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ]
    .into_iter()
    .flat_map(|[a, b, c, d]| [[a, b, c], [a, c, d]])
    .collect();
    RecoveryMesh::new(
        points,
        faces,
        1.,
        vec![Material {
            name: "Recorder and cradle".into(),
            rgb: [255, 164, 24],
            alpha: 255,
            emissive: true,
        }],
        vec![0; 12],
        vec![
            FaceTexture {
                texture: None,
                uv: [[0.; 2]; 3]
            };
            12
        ],
    )
}
fn from_design(design: Design, unit: f64) -> Option<RecoveryMesh> {
    let palette = design
        .materials
        .into_iter()
        .map(|m| {
            let [r, g, b, alpha] = m.colour.to_be_bytes();
            Material {
                name: m.name,
                rgb: [r, g, b],
                alpha,
                emissive: m.emissive,
            }
        })
        .collect();
    let textures = design
        .face_textures
        .into_iter()
        .map(|face| {
            let texture = match face.texture {
                -1 => None,
                i => Some(design.textures.get(usize::try_from(i).ok()?)?.asset),
            };
            Some(FaceTexture {
                texture,
                uv: face.uv,
            })
        })
        .collect::<Option<_>>()?;
    RecoveryMesh::new(
        design.vertices,
        design.faces,
        unit,
        palette,
        design.face_materials,
        textures,
    )
}

impl RecoveryMesh {
    fn new(
        points: Vec<[f64; 3]>,
        triangles: Vec<[usize; 3]>,
        unit: f64,
        palette: Vec<Material>,
        face_materials: Vec<usize>,
        textures: Vec<FaceTexture>,
    ) -> Option<Self> {
        if points.iter().flatten().any(|x| !x.is_finite())
            || triangles.iter().flatten().any(|i| *i >= points.len())
            || face_materials.len() != triangles.len()
            || textures.len() != triangles.len()
            || face_materials.iter().any(|i| *i >= palette.len())
        {
            return None;
        }
        let vertices: Vec<_> = points
            .into_iter()
            .map(|[x, y, z]| Vec3::new(x * unit, y * unit, z * unit))
            .collect();
        let radius = vertices.iter().map(|v| v.dot(*v)).fold(0., f64::max).sqrt();
        Some(Self {
            vertices,
            triangles,
            palette,
            face_materials,
            textures,
            radius,
        })
    }

    pub fn ray_distance(&self, pose: RigidPose, ray: RigidPose, limit: f64) -> Option<f64> {
        if !pose.orientation.is_valid_rotation()
            || !ray.orientation.is_valid_rotation()
            || !limit.is_finite()
            || limit < 0.
        {
            return None;
        }
        let origin = pose
            .orientation
            .inverse_coordinates(sub(ray.position, pose.position));
        let direction = pose.orientation.inverse_coordinates(ray.orientation.z);
        // Radius bounds only reject distant rays. Actual hits always name a mesh surface.
        let t = -origin.dot(direction);
        let closest = add(origin, scale(direction, t.clamp(0., limit)));
        if closest.dot(closest) > (self.radius + 1e-7).powi(2) {
            return None;
        }
        self.triangles
            .iter()
            .filter_map(|face| {
                let [a, b, c] = face.map(|i| self.vertices[i]);
                triangle_distance(origin, direction, a, b, c, limit)
            })
            .min_by(f64::total_cmp)
    }

    pub fn flight_sweep_clear(
        &self,
        ship: &OriginalStationData,
        actor: RigidPose,
        from: RigidPose,
        to: RigidPose,
        rotation: f64,
    ) -> bool {
        if !actor.orientation.is_valid_rotation()
            || [actor.position.x, actor.position.y, actor.position.z]
                .iter()
                .any(|x| !x.is_finite())
        {
            return false;
        }
        let bound = Vec3::new(self.radius, self.radius, self.radius);
        ship.motion_clear_geometry(
            from,
            to,
            rotation,
            (sub(actor.position, bound), add(actor.position, bound)),
            self.triangles.iter().map(|face| {
                face.map(|i| add(actor.position, actor.orientation.apply(self.vertices[i])))
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::docking::Basis3;
    fn pose(x: f64, y: f64, z: f64) -> RigidPose {
        RigidPose {
            position: Vec3::new(x, y, z),
            orientation: Basis3::IDENTITY,
        }
    }
    #[test]
    fn recovery_mesh_uses_scripted_source_and_actor_scale_for_queries() -> Result<(), String> {
        let shell = RecoveryModel::SalamanderCradle
            .mesh()
            .ok_or("missing cradle")?;
        let package = RecoveryModel::MuskoxPackage
            .mesh()
            .ok_or("missing package")?;
        let ship = OriginalStationData::bundled().map_err(|e| e.to_string())?;
        assert_eq!(
            (shell.triangles.len(), package.triangles.len()),
            (6252, 244)
        );
        assert!((package.radius - 6.438658555941602).abs() < 1e-12);
        let cradle = pose(0., 0., 24_000.);
        // Select the first authored triangle through its interior in the original actor frame.
        let [a, b, c] = shell.triangles[0].map(|i| shell.vertices[i]);
        let centre = scale(add(add(a, b), c), 1. / 3.);
        let normal = super::super::cross(sub(b, a), sub(c, a));
        let length = normal.dot(normal).sqrt();
        let direction = scale(normal, 1. / length);
        let x = super::super::cross(Vec3::new(1., 0., 0.), direction);
        let x = scale(x, 1. / x.dot(x).sqrt());
        let ray = RigidPose {
            position: sub(add(cradle.position, centre), scale(direction, 0.01)),
            orientation: Basis3 {
                x,
                y: super::super::cross(direction, x),
                z: direction,
            },
        };
        assert!(shell.ray_distance(cradle, ray, 0.011).is_some());
        assert!(shell.ray_distance(cradle, ray, 0.005).is_none());
        let actor = pose(2_000., 0., 24_000.);
        let ray = pose(2_000., 0., 23_900.);
        let hit = package
            .ray_distance(actor, ray, 120.)
            .ok_or("no front surface")?;
        assert!((93. ..107.).contains(&hit));
        assert!(package.ray_distance(actor, ray, hit - 0.01).is_none());
        assert!(
            package
                .ray_distance(actor, pose(2010., 0., 23_900.), 120.)
                .is_none()
        );
        assert!(!package.flight_sweep_clear(&ship, actor, ray, pose(2_000., 0., 24_100.), 0.));
        assert!(package.flight_sweep_clear(
            &ship,
            actor,
            pose(2_200., 0., 23_900.),
            pose(2_200., 0., 24_100.),
            0.
        ));
        Ok(())
    }
}
