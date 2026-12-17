//! Source-authenticated hull showroom presentation. Inputs grant no World authority.
use super::{
    Piece, Triangle, Vec3, VisualVertex, decode_visual, gpu, subtract, support_mesh, vector,
};
use crate::docked_screens::{ModelPreview, Orientation, Rect};
use meridian_core::{
    docking::Basis3,
    gazelle::{
        GAZELLE_DETAILED_FACES, GAZELLE_DETAILED_SUPPORT_POINTS, GAZELLE_NATIVE_SUPPORT_POINTS,
        GAZELLE_PIECES, GazelleHullSource,
    },
    goshawk::{
        GOSHAWK_DETAILED_VERTICES, GOSHAWK_NATIVE_CANDIDATE_VERTICES, GOSHAWK_PIECES,
        GoshawkHullSource,
    },
    goshawk_custom::{
        CUSTOM_DETAILED_FACES, CUSTOM_DETAILED_VERTICES, CUSTOM_NATIVE_VERTICES, CUSTOM_PIECES,
        GoshawkCustomHullSource,
    },
    goshawk_mk2::{GOSHAWK_MK2_PIECES, GoshawkMk2HullSource},
    mole_miner::{MOLE_MINER_PIECES, MoleMinerHullSource},
    mole_prospector::{
        MoleProspectorHullSource, PROSPECTOR_DETAILED_FACES, PROSPECTOR_DETAILED_VERTICES,
        PROSPECTOR_NATIVE_VERTICES, PROSPECTOR_PIECES,
    },
    mule::EnvelopeError,
    peregrine_mk_i::{
        PEREGRINE_I_DETAILED_FACES, PEREGRINE_I_DETAILED_VERTICES, PEREGRINE_I_NATIVE_VERTICES,
        PEREGRINE_I_PIECES, PeregrineMkIHullSource,
    },
    peregrine_mk3::{
        PEREGRINE_MK3_DETAILED_FACES, PEREGRINE_MK3_DETAILED_VERTICES,
        PEREGRINE_MK3_NATIVE_VERTICES, PEREGRINE_MK3_PIECES, PeregrineMk3HullSource,
    },
    raven::{
        RAVEN_DETAILED_FACES, RAVEN_DETAILED_VERTICES, RAVEN_NATIVE_VERTICES, RAVEN_PIECES,
        RavenHullSource,
    },
    sable_liner::{SABLE_LINER_PIECES, SableLinerHullSource},
    zebra::{
        ZEBRA_DETAILED_FACES, ZEBRA_DETAILED_VERTICES, ZEBRA_NATIVE_VERTICES, ZEBRA_PIECES,
        ZebraHullSource,
    },
};
use std::sync::Arc;

mod authored;
pub(crate) use authored::{AuthoredFace, AuthoredPass, AuthoredVisual};

mod medusa;
mod player;
mod visual_assets;
pub(crate) use player::{FlightModel, FlightModelPass};
#[cfg(feature = "medusa-contact-validation")]
pub(crate) mod medusa_contact;

pub(crate) const MEDUSA_GEOMETRY_KEY: &str = "assets/fleet/sh171/visual.bin";
pub(crate) const GEOMETRY_KEY: &str = "assets/fleet/sh008/visual.bin";
pub(crate) const MK2_GEOMETRY_KEY: &str = "assets/fleet/sh009/visual.bin";
const MK2_SOURCE_POINTS: usize = 2_104 + 568;
const VISUAL: &[u8] = include_bytes!("../../../../assets/fleet/sh008/visual.bin");
const VERTICES: usize = 3_484 * 3;
const VISUAL_FNV: u64 = 0x7a17_0c0c_6cdc_d5fd;
pub(crate) const CUSTOM_GEOMETRY_KEY: &str = "assets/fleet/sh010/visual.bin";
const CUSTOM_VISUAL: &[u8] = include_bytes!("../../../../assets/fleet/sh010/visual.bin");
const CUSTOM_VISUAL_FNV: u64 = 0xfe21_3755_8ea3_8ccb;
pub(crate) const ZEBRA_GEOMETRY_KEY: &str = "assets/fleet/sh021/visual.bin";
const ZEBRA_VISUAL: &[u8] = include_bytes!("../../../../assets/fleet/sh021/visual.bin");
const ZEBRA_VISUAL_FNV: u64 = 0xd344_36cb_554f_1645;
pub(crate) const PEREGRINE_I_GEOMETRY_KEY: &str = "assets/fleet/sh022/visual.bin";
const PEREGRINE_I_VISUAL: &[u8] = include_bytes!("../../../../assets/fleet/sh022/visual.bin");
const PEREGRINE_I_VISUAL_FNV: u64 = 0x0259_dab8_59ed_15d8;
pub(crate) const RAVEN_GEOMETRY_KEY: &str = "assets/fleet/sh015/visual.bin";
const RAVEN_VISUAL: &[u8] = include_bytes!("../../../../assets/fleet/sh015/visual.bin");
const RAVEN_VISUAL_FNV: u64 = 0xcd73_dee3_aabb_2f76;
pub(crate) const PEREGRINE_III_GEOMETRY_KEY: &str = "assets/fleet/sh023/visual.bin";
const PEREGRINE_III_VISUAL: &[u8] = include_bytes!("../../../../assets/fleet/sh023/visual.bin");
const PEREGRINE_III_VISUAL_FNV: u64 = 0x09d8_c8bd_7b6a_6a63;
pub(crate) const MOLE_MINER_GEOMETRY_KEY: &str = "assets/fleet/sh016/visual.bin";
const MOLE_MINER_VISUAL: &[u8] = include_bytes!("../../../../assets/fleet/sh016/visual.bin");
const MOLE_MINER_VISUAL_FNV: u64 = 0xa991_ee15_43a5_1756;
const MOLE_MINER_FACES: usize = 12_836;
// Collar supports share boundary vertex rings, so these are membership slots, not distinct points.
const MOLE_MINER_SOURCE_SLOTS: usize = 8_912;
pub(crate) const PROSPECTOR_GEOMETRY_KEY: &str = "assets/fleet/sh017/visual.bin";
const PROSPECTOR_VISUAL: &[u8] = include_bytes!("../../../../assets/fleet/sh017/visual.bin");
const PROSPECTOR_VISUAL_FNV: u64 = 0xf2a8_36bd_3d89_c5f0;
pub(crate) const SABLE_GEOMETRY_KEY: &str = "assets/fleet/sh012/visual.bin";
const SABLE_SOURCE_POINT_SLOTS: usize = 2_576;
pub(crate) const GAZELLE_GEOMETRY_KEY: &str = "assets/fleet/sh019/visual.bin";
const EMPTY_PIECE: Piece = Piece {
    range: [0; 4],
    low: [0.0; 4],
    high: [0.0; 4],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hull {
    Explorer,
    Mk2,
    Custom,
    MoleMiner,
    MoleProspector,
    SableLiner,
    Gazelle,
    Zebra,
    Medusa,
    PeregrineMkI,
    Raven,
    PeregrineMkIII,
}

pub(crate) fn hull(model: &ModelPreview) -> Option<Hull> {
    match (model.object.as_str(), model.geometry_key.as_str()) {
        ("SH008", GEOMETRY_KEY) => Some(Hull::Explorer),
        ("SH009", MK2_GEOMETRY_KEY) => Some(Hull::Mk2),
        ("SH010", CUSTOM_GEOMETRY_KEY) => Some(Hull::Custom),
        ("SH016", MOLE_MINER_GEOMETRY_KEY) => Some(Hull::MoleMiner),
        ("SH017", PROSPECTOR_GEOMETRY_KEY) => Some(Hull::MoleProspector),
        ("SH012", SABLE_GEOMETRY_KEY) => Some(Hull::SableLiner),
        ("SH019", GAZELLE_GEOMETRY_KEY) => Some(Hull::Gazelle),
        ("SH021", ZEBRA_GEOMETRY_KEY) => Some(Hull::Zebra),
        ("SH171", MEDUSA_GEOMETRY_KEY) => Some(Hull::Medusa),
        ("SH022", PEREGRINE_I_GEOMETRY_KEY) => Some(Hull::PeregrineMkI),
        ("SH015", RAVEN_GEOMETRY_KEY) => Some(Hull::Raven),
        ("SH023", PEREGRINE_III_GEOMETRY_KEY) => Some(Hull::PeregrineMkIII),
        _ => None,
    }
}

pub(crate) fn matches(model: &ModelPreview) -> bool {
    hull(model).is_some()
}

fn authenticated_visual(
    bytes: &[u8],
    expected_hash: u64,
    magic: &[u8; 8],
    count: usize,
) -> Result<Vec<VisualVertex>, &'static str> {
    if fnv(bytes) != expected_hash {
        return Err("Showroom preview bytes changed");
    }
    decode_visual(bytes, magic, count)
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn visual() -> Result<Vec<VisualVertex>, &'static str> {
    authenticated_visual(VISUAL, VISUAL_FNV, b"GOSHVIZ1", VERTICES)
}

fn shader(piece_count: usize, source_colour: bool) -> String {
    include_str!("mule.wgsl")
        .replacen(
            "const MULE_PIECES: u32 = 34u;",
            &format!("const MULE_PIECES: u32 = {piece_count}u;"),
            1,
        )
        .replace(
            "const SOURCE_COLOUR: bool = false;",
            &format!("const SOURCE_COLOUR: bool = {source_colour};"),
        )
}

impl Hull {
    fn display_paint(self) -> bool {
        self != Self::Zebra
    }

    fn visual(self) -> Result<Vec<VisualVertex>, &'static str> {
        match self {
            Self::Explorer => visual_assets::load(GEOMETRY_KEY),
            Self::Mk2 => visual_assets::load(MK2_GEOMETRY_KEY),
            Self::Custom => visual_assets::load(CUSTOM_GEOMETRY_KEY),
            Self::MoleMiner => authenticated_visual(
                MOLE_MINER_VISUAL,
                MOLE_MINER_VISUAL_FNV,
                b"MOLEVIS1",
                MOLE_MINER_FACES * 3,
            ),
            Self::MoleProspector => authenticated_visual(
                PROSPECTOR_VISUAL,
                PROSPECTOR_VISUAL_FNV,
                b"SH017VZ1",
                PROSPECTOR_DETAILED_FACES * 3,
            ),
            Self::SableLiner => visual_assets::load(SABLE_GEOMETRY_KEY),
            Self::Gazelle => visual_assets::load(GAZELLE_GEOMETRY_KEY),
            Self::Zebra => authenticated_visual(
                ZEBRA_VISUAL,
                ZEBRA_VISUAL_FNV,
                b"SH021VZ1",
                ZEBRA_DETAILED_FACES * 3,
            ),
            Self::Medusa => medusa::visual(),
            Self::PeregrineMkI => authenticated_visual(
                PEREGRINE_I_VISUAL,
                PEREGRINE_I_VISUAL_FNV,
                b"SH022VZ1",
                PEREGRINE_I_DETAILED_FACES * 3,
            ),
            Self::Raven => authenticated_visual(
                RAVEN_VISUAL,
                RAVEN_VISUAL_FNV,
                b"SH015VZ1",
                RAVEN_DETAILED_FACES * 3,
            ),
            Self::PeregrineMkIII => authenticated_visual(
                PEREGRINE_III_VISUAL,
                PEREGRINE_III_VISUAL_FNV,
                b"PRG3VIZ1",
                PEREGRINE_MK3_DETAILED_FACES * 3,
            ),
        }
    }

    fn piece_count(self) -> usize {
        match self {
            Self::Explorer => GOSHAWK_PIECES,
            Self::Mk2 => GOSHAWK_MK2_PIECES,
            Self::Custom => CUSTOM_PIECES,
            Self::MoleMiner => MOLE_MINER_PIECES,
            Self::MoleProspector => PROSPECTOR_PIECES,
            Self::SableLiner => SABLE_LINER_PIECES,
            Self::Gazelle => GAZELLE_PIECES,
            Self::Zebra => ZEBRA_PIECES,
            Self::Medusa => medusa::PIECES,
            Self::PeregrineMkI => PEREGRINE_I_PIECES,
            Self::Raven => RAVEN_PIECES,
            Self::PeregrineMkIII => PEREGRINE_MK3_PIECES,
        }
    }

    fn supports(self) -> Result<(Vec<Triangle>, Vec<Piece>), SupportError> {
        match self {
            Self::Medusa => medusa::supports().map_err(SupportError::Render),
            Self::Explorer => {
                let source = GoshawkHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(
                    source.pieces().as_ref(),
                    GOSHAWK_DETAILED_VERTICES + GOSHAWK_NATIVE_CANDIDATE_VERTICES,
                )
                .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::Mk2 => {
                let source = GoshawkMk2HullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(source.pieces().as_ref(), MK2_SOURCE_POINTS)
                    .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::Custom => {
                let source = GoshawkCustomHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(
                    source.pieces(),
                    CUSTOM_DETAILED_VERTICES + CUSTOM_NATIVE_VERTICES,
                )
                .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::Zebra => {
                let source = ZebraHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(
                    source.pieces(),
                    ZEBRA_DETAILED_VERTICES + ZEBRA_NATIVE_VERTICES,
                )
                .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::MoleMiner => {
                let source = MoleMinerHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(source.pieces(), MOLE_MINER_SOURCE_SLOTS)
                    .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::MoleProspector => {
                let source = MoleProspectorHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(
                    source.pieces(),
                    PROSPECTOR_DETAILED_VERTICES + PROSPECTOR_NATIVE_VERTICES,
                )
                .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::SableLiner => {
                let source = SableLinerHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(source.pieces(), SABLE_SOURCE_POINT_SLOTS)
                    .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::Gazelle => {
                let source = GazelleHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(
                    source.pieces(),
                    GAZELLE_DETAILED_SUPPORT_POINTS + GAZELLE_NATIVE_SUPPORT_POINTS,
                )
                .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::PeregrineMkI => {
                let source = PeregrineMkIHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(
                    source.pieces(),
                    PEREGRINE_I_DETAILED_VERTICES + PEREGRINE_I_NATIVE_VERTICES,
                )
                .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::Raven => {
                let source = RavenHullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(
                    source.pieces(),
                    RAVEN_DETAILED_VERTICES + RAVEN_NATIVE_VERTICES,
                )
                .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
            Self::PeregrineMkIII => {
                let source = PeregrineMk3HullSource::bundled().map_err(SupportError::Source)?;
                let (triangles, pieces) = support_mesh(
                    source.pieces(),
                    PEREGRINE_MK3_DETAILED_VERTICES + PEREGRINE_MK3_NATIVE_VERTICES,
                )
                .map_err(SupportError::Render)?;
                Ok((triangles, pieces.to_vec()))
            }
        }
    }
}

#[derive(Debug)]
enum SupportError {
    Source(EnvelopeError),
    Render(&'static str),
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    projection: [f32; 4],
    origin: [f32; 4],
    x: [f32; 4],
    y: [f32; 4],
    z: [f32; 4],
    camera: [f32; 4],
    banks: [f32; 4],
    low: [f32; 4],
    high: [f32; 4],
}

struct View {
    center: Vec3,
    radius: f64,
    low: [f32; 4],
    high: [f32; 4],
}
impl View {
    fn new(vertices: &[VisualVertex], pieces: impl AsRef<[Piece]>) -> Self {
        let mut low = [f32::INFINITY; 4];
        let mut high = [f32::NEG_INFINITY; 4];
        let mut visual_low = [f32::INFINITY; 3];
        let mut visual_high = [f32::NEG_INFINITY; 3];
        for v in vertices {
            for axis in 0..3 {
                visual_low[axis] = visual_low[axis].min(v.position[axis]);
                visual_high[axis] = visual_high[axis].max(v.position[axis]);
            }
        }
        let [cx, cy, cz] = std::array::from_fn::<_, 3, _>(|axis| {
            (f64::from(visual_low[axis]) + f64::from(visual_high[axis])) * 0.5
        });
        let center = Vec3::new(cx, cy, cz);
        let radius = vertices
            .iter()
            .map(|v| {
                let delta = subtract(point(v.position), center);
                delta.dot(delta).sqrt()
            })
            .fold(0.0, f64::max);
        for piece in pieces.as_ref() {
            let stand_off = piece.low[3] + 0.001;
            for axis in 0..3 {
                low[axis] = low[axis].min(piece.low[axis] - stand_off);
                high[axis] = high[axis].max(piece.high[axis] + stand_off);
            }
        }
        low[3] = 0.0;
        high[3] = 0.0;
        Self {
            center,
            radius,
            low,
            high,
        }
    }

    fn uniforms(
        &self,
        orientation: Orientation,
        aspect: f64,
        srgb: bool,
    ) -> Result<Uniforms, String> {
        if ![
            orientation.pitch,
            orientation.roll,
            orientation.yaw,
            aspect,
            self.radius,
        ]
        .into_iter()
        .all(f64::is_finite)
            || aspect <= 0.0
            || self.radius <= 0.0
        {
            return Err("Invalid showroom view".into());
        }
        // The original bow points +Z. The Showroom's camera looks along +Z, so start
        // bow-on and retain the existing pitch, roll and yaw controls in the preview.
        let orientation = Orientation {
            yaw: orientation.yaw + std::f64::consts::PI,
            ..orientation
        };
        let rotated = |axis| {
            let [x, y, z] = crate::docked_render::rotate(axis, orientation);
            Vec3::new(x, y, z)
        };
        let basis = Basis3 {
            x: rotated([1.0, 0.0, 0.0]),
            y: rotated([0.0, 1.0, 0.0]),
            z: rotated([0.0, 0.0, 1.0]),
        };
        let distance = self.radius * 2.25;
        let focal = 0.84 * aspect.min(1.0) * (2.25_f64.powi(2) - 1.0).sqrt();
        let translation = subtract(Vec3::new(0.0, 0.0, distance), basis.apply(self.center));
        let mut origin = vector(translation);
        origin[3] = if srgb { 1.0 } else { 0.0 };
        Ok(Uniforms {
            projection: [aspect as f32, focal as f32, 0.1, 128.0],
            origin,
            x: vector(basis.x),
            y: vector(basis.y),
            z: vector(basis.z),
            camera: vector(
                basis.inverse_coordinates(subtract(Vec3::new(0.0, 0.0, 0.0), translation)),
            ),
            // Static showroom illumination. These fractions do not represent gameplay banks.
            banks: [1.0, 1.0, 0.018, 64.0],
            low: self.low,
            high: self.high,
        })
    }
}

fn point([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(x), f64::from(y), f64::from(z))
}

pub(crate) struct Assets {
    hardware: gpu::HardwareAssets,
    view: View,
    pieces: Vec<Piece>,
    shimmer: bool,
    hull: Hull,
    vertex_count: u32,
}

impl Assets {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        hull: Hull,
    ) -> Result<Self, String> {
        Self::new_with_display_paint(device, queue, format, hull, hull.display_paint())
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn new_raw(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        hull: Hull,
    ) -> Result<Self, String> {
        Self::new_with_display_paint(device, queue, format, hull, false)
    }

    fn new_with_display_paint(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        hull: Hull,
        display_paint: bool,
    ) -> Result<Self, String> {
        let vertices = hull.visual()?;
        let (triangles, pieces, shimmer) = match hull.supports() {
            Ok((triangles, pieces)) => (triangles, pieces, true),
            Err(SupportError::Source(reason)) => return Err(reason.to_string()),
            Err(SupportError::Render(reason)) => {
                eprintln!("Meridian {hull:?} showroom shimmer unavailable: {reason}");
                (
                    vec![bytemuck::Zeroable::zeroed()],
                    vec![EMPTY_PIECE; hull.piece_count()],
                    false,
                )
            }
        };
        Self::assemble(
            device,
            queue,
            format,
            hull,
            vertices,
            (triangles, pieces, shimmer),
            display_paint,
        )
    }

    fn assemble(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        hull: Hull,
        vertices: Vec<VisualVertex>,
        (triangles, pieces, shimmer): (Vec<Triangle>, Vec<Piece>, bool),
        display_paint: bool,
    ) -> Result<Self, String> {
        let vertex_count =
            u32::try_from(vertices.len()).map_err(|_| "Showroom visual count overflow")?;
        let hardware = gpu::HardwareAssets::new(
            device,
            queue,
            format,
            gpu::Inputs {
                shader: &shader(
                    pieces.len(),
                    matches!(hull, Hull::SableLiner | Hull::Gazelle),
                ),
                uniform_size: (size_of::<Uniforms>() + pieces.len() * size_of::<Piece>()) as u64,
                points: &triangles,
                visual: &vertices,
                authored_materials: false,
                display_paint,
            },
        )?;
        Ok(Self {
            hardware,
            view: View::new(&vertices, &pieces),
            pieces,
            shimmer,
            hull,
            vertex_count,
        })
    }
}

pub(crate) struct Pass {
    hardware: gpu::Hardware,
    assets: Arc<Assets>,
    viewport: [f32; 4],
}

impl Pass {
    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        Self::for_hull(device, queue, format, Hull::Explorer)
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn for_hull(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        hull: Hull,
    ) -> Result<Self, String> {
        let assets = Arc::new(Assets::new(device, queue, format, hull)?);
        Ok(Self::from_assets(device, queue, assets))
    }

    pub(crate) fn from_assets(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        assets: Arc<Assets>,
    ) -> Self {
        let hardware = assets.hardware.bind(device);
        // Every pane writes its own view header. The source-local support records
        // follow it in the same buffer and need copying only once per pane.
        queue.write_buffer(
            &hardware.uniform,
            size_of::<Uniforms>() as u64,
            bytemuck::cast_slice(&assets.pieces),
        );
        Self {
            hardware,
            assets,
            viewport: [0.0; 4],
        }
    }

    pub(crate) fn hull(&self) -> Hull {
        self.assets.hull
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(crate) fn view_buffer(&self) -> wgpu::Buffer {
        self.hardware.uniform.clone()
    }

    pub(crate) fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        model: &ModelPreview,
        bounds: Rect,
        scale: [f64; 2],
        srgb: bool,
    ) -> Result<(), String> {
        if hull(model) != Some(self.hull()) {
            return Err("Showroom hull mismatch".into());
        }
        let [x, y, width, height] = [
            bounds.x * scale[0],
            bounds.y * scale[1],
            bounds.width * scale[0],
            bounds.height * scale[1],
        ];
        let viewport = [x as f32, y as f32, width as f32, height as f32];
        if !viewport.into_iter().all(f32::is_finite)
            || viewport[0] < 0.0
            || viewport[1] < 0.0
            || viewport[2] <= 0.0
            || viewport[3] <= 0.0
        {
            return Err("Invalid Showroom viewport".into());
        }
        let data = self
            .assets
            .view
            .uniforms(model.orientation, width / height, srgb)?;
        self.viewport = viewport;
        queue.write_buffer(&self.hardware.uniform, 0, bytemuck::bytes_of(&data));
        Ok(())
    }

    pub(crate) fn draw(&self, render: &mut wgpu::RenderPass<'_>) {
        self.set_viewport(render);
        self.draw_solid(render);
        self.draw_shimmer(render);
    }

    fn set_viewport(&self, render: &mut wgpu::RenderPass<'_>) {
        let [x, y, width, height] = self.viewport;
        render.set_viewport(x, y, width, height, 0.0, 1.0);
    }

    pub(crate) fn draw_solid(&self, render: &mut wgpu::RenderPass<'_>) {
        render.set_pipeline(&self.hardware.solid);
        render.set_bind_group(0, &self.hardware.group, &[]);
        render.set_vertex_buffer(0, self.hardware.vertices.slice(..));
        render.draw(0..self.assets.vertex_count, 0..1);
    }

    fn draw_shimmer(&self, render: &mut wgpu::RenderPass<'_>) {
        if self.assets.shimmer {
            render.set_pipeline(&self.hardware.shimmer);
            render.set_bind_group(0, &self.hardware.group, &[]);
            render.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod material_witness;
#[cfg(test)]
mod mole_miner_tests;

#[cfg(test)]
mod minimum_qualification;

#[cfg(test)]
mod minimum_rgb;

#[cfg(all(test, target_os = "macos"))]
mod metal_qualification;

#[cfg(test)]
mod tests {
    use super::*;
    use meridian_core::mule::SmoothPiece;
    use wgpu::naga::{self, ArraySize, TypeInner};

    fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        result.unwrap_or_else(|error| panic!("{error:?}"))
    }

    #[test]
    fn goshawk_original_visual_and_all_local_supports_bind_to_the_shader() {
        check_variant(Hull::Explorer, 3484, GOSHAWK_PIECES);
        let source = ok(GoshawkHullSource::bundled());
        assert_local_supports(Hull::Explorer, source.pieces().as_ref());
    }

    #[test]
    fn goshawk_mk2_original_visual_and_73_local_supports_bind_to_the_shader() {
        check_variant(Hull::Mk2, 3532, GOSHAWK_MK2_PIECES);
        let source = ok(GoshawkMk2HullSource::bundled());
        assert_eq!(source.pieces().len(), 73);
        assert_local_supports(Hull::Mk2, source.pieces().as_ref());
    }

    fn assert_local_supports(hull: Hull, originals: &[SmoothPiece]) {
        let (triangles, pieces) = ok(hull.supports());
        assert_eq!(pieces.len(), originals.len());
        assert!(!triangles.is_empty());
        let mut first = 0;
        for (rendered, original) in pieces.iter().zip(originals) {
            assert_eq!(rendered.range[0], first);
            assert!(rendered.range[1] > 0);
            first += rendered.range[1];
            let (low, high) = original.source_bounds();
            assert_eq!(rendered.low[..3], vector(low)[..3]);
            assert_eq!(rendered.high[..3], vector(high)[..3]);
            assert_eq!(rendered.low[3], original.rounding_metres() as f32);
        }
        assert_eq!(first as usize, triangles.len());
    }

    #[test]
    fn source_selection_requires_matching_goshawk_ship_id_and_geometry_key() {
        for (object, key, expected) in [
            ("SH008", GEOMETRY_KEY, Hull::Explorer),
            ("SH009", MK2_GEOMETRY_KEY, Hull::Mk2),
            ("SH015", RAVEN_GEOMETRY_KEY, Hull::Raven),
            ("SH012", SABLE_GEOMETRY_KEY, Hull::SableLiner),
            ("SH019", GAZELLE_GEOMETRY_KEY, Hull::Gazelle),
            ("SH010", CUSTOM_GEOMETRY_KEY, Hull::Custom),
        ] {
            let mut model = ModelPreview {
                object: object.into(),
                geometry_key: key.into(),
                bounds: Rect::new(0.0, 0.0, 100.0, 100.0),
                orientation: Orientation::default(),
            };
            assert_eq!(hull(&model), Some(expected));
            for other in [
                GEOMETRY_KEY,
                MK2_GEOMETRY_KEY,
                CUSTOM_GEOMETRY_KEY,
                RAVEN_GEOMETRY_KEY,
                SABLE_GEOMETRY_KEY,
            ] {
                if other != key {
                    model.geometry_key = other.into();
                    assert!(!matches(&model));
                }
            }
            model.object = "SH025".into();
            model.geometry_key = key.into();
            assert!(!matches(&model));
        }
    }

    #[test]
    fn raven_original_visual_and_all_local_supports_bind_to_its_own_shader() {
        check_variant(Hull::Raven, RAVEN_DETAILED_FACES, RAVEN_PIECES);
        assert!(authenticated_visual(RAVEN_VISUAL, VISUAL_FNV, b"GOSHVIZ1", VERTICES).is_err());
        assert!(
            authenticated_visual(
                VISUAL,
                RAVEN_VISUAL_FNV,
                b"SH015VZ1",
                RAVEN_DETAILED_FACES * 3,
            )
            .is_err()
        );
        assert!(
            authenticated_visual(
                RAVEN_VISUAL,
                CUSTOM_VISUAL_FNV,
                b"SH010VZ1",
                CUSTOM_DETAILED_FACES * 3,
            )
            .is_err()
        );
        assert!(
            authenticated_visual(
                CUSTOM_VISUAL,
                RAVEN_VISUAL_FNV,
                b"SH015VZ1",
                RAVEN_DETAILED_FACES * 3,
            )
            .is_err()
        );
    }

    #[test]
    fn mole_miner_original_visual_and_203_supports_bind_to_the_shader() {
        check_variant(Hull::MoleMiner, MOLE_MINER_FACES, MOLE_MINER_PIECES);
    }

    #[test]
    fn mole_prospector_original_visual_and_all_local_supports_bind_to_its_own_shader() {
        check_variant(
            Hull::MoleProspector,
            PROSPECTOR_DETAILED_FACES,
            PROSPECTOR_PIECES,
        );
        assert!(
            authenticated_visual(PROSPECTOR_VISUAL, VISUAL_FNV, b"GOSHVIZ1", VERTICES).is_err()
        );
        assert!(
            authenticated_visual(
                PROSPECTOR_VISUAL,
                CUSTOM_VISUAL_FNV,
                b"SH010VZ1",
                CUSTOM_DETAILED_FACES * 3
            )
            .is_err()
        );
        assert!(
            authenticated_visual(
                CUSTOM_VISUAL,
                PROSPECTOR_VISUAL_FNV,
                b"SH017VZ1",
                PROSPECTOR_DETAILED_FACES * 3
            )
            .is_err()
        );
        assert!(
            authenticated_visual(
                VISUAL,
                PROSPECTOR_VISUAL_FNV,
                b"SH017VZ1",
                PROSPECTOR_DETAILED_FACES * 3
            )
            .is_err()
        );
        let mut model = ModelPreview {
            object: "SH017".into(),
            geometry_key: PROSPECTOR_GEOMETRY_KEY.into(),
            bounds: Rect::new(0.0, 0.0, 256.0, 256.0),
            orientation: Orientation::default(),
        };
        assert_eq!(hull(&model), Some(Hull::MoleProspector));
        model.geometry_key = GEOMETRY_KEY.into();
        assert!(!matches(&model));
        model.object = "SH008".into();
        assert_eq!(hull(&model), Some(Hull::Explorer));
        model.geometry_key = PROSPECTOR_GEOMETRY_KEY.into();
        assert!(!matches(&model));
        model.object = "SH010".into();
        assert!(!matches(&model));
        model.geometry_key = CUSTOM_GEOMETRY_KEY.into();
        assert_eq!(hull(&model), Some(Hull::Custom));
        model.object = "SH017".into();
        assert!(!matches(&model));
        model.geometry_key = "assets/fleet/sh016/visual.bin".into();
        assert!(!matches(&model));
        model.object = "SH016".into();
        model.geometry_key = PROSPECTOR_GEOMETRY_KEY.into();
        assert!(!matches(&model));
        assert!(
            authenticated_visual(
                PROSPECTOR_VISUAL,
                PROSPECTOR_VISUAL_FNV,
                b"SH016VZ1",
                PROSPECTOR_DETAILED_FACES * 3,
            )
            .is_err()
        );
    }

    #[test]
    fn sable_liner_original_visual_and_47_supports_bind_to_the_shader() {
        check_variant(Hull::SableLiner, 4496, SABLE_LINER_PIECES);
    }

    #[test]
    fn gazelle_original_visual_and_all_local_supports_bind_to_its_own_shader() {
        check_variant(Hull::Gazelle, GAZELLE_DETAILED_FACES, GAZELLE_PIECES);
    }

    #[test]
    fn gazelle_original_untextured_materials_use_only_its_shader_variant() {
        // Keep the original test identity; the shared shader now recognizes both markers,
        // while the decoder still admits only the Gazelle marker for the Gazelle format.
        let faces = material_witness::material_faces(Hull::Gazelle);
        assert_eq!(faces.len(), 1_216);
        assert_eq!(
            faces
                .iter()
                .filter(|(_, _, rgb)| *rgb == [116, 191, 204])
                .count(),
            960
        );
        assert_eq!(
            faces
                .iter()
                .filter(|(_, _, rgb)| *rgb == [185, 235, 217])
                .count(),
            256
        );
        let source = shader(GAZELLE_PIECES, true);
        assert!(source.contains("i32(min(v.layer,2u))"));
        assert!(source.contains("v.layer==0xffffffffu || v.layer==3u"));
    }

    #[test]
    fn medusa_original_untextured_artwork_and_shield_bind_to_the_shader() {
        check_variant(Hull::Medusa, medusa::DETAIL_FACES, medusa::PIECES);
        let mut material_colours = std::collections::BTreeSet::new();
        for vertex in ok(Hull::Medusa.visual()) {
            assert_eq!(vertex.texture, u32::MAX);
            material_colours.insert((vertex.color.map(f32::to_bits), vertex.emissive));
        }
        assert_eq!(material_colours.len(), 7);
        assert_eq!(
            material_colours
                .iter()
                .filter(|(_, emissive)| *emissive == 1)
                .count(),
            1
        );
    }

    #[test]
    fn custom_original_visual_and_all_local_supports_bind_to_its_own_shader() {
        check_variant(Hull::Custom, CUSTOM_DETAILED_FACES, CUSTOM_PIECES);
        let source = ok(GoshawkCustomHullSource::bundled());
        assert_local_supports(Hull::Custom, source.pieces());
        assert!(authenticated_visual(CUSTOM_VISUAL, VISUAL_FNV, b"GOSHVIZ1", VERTICES).is_err());
        assert!(
            authenticated_visual(
                VISUAL,
                CUSTOM_VISUAL_FNV,
                b"SH010VZ1",
                CUSTOM_DETAILED_FACES * 3
            )
            .is_err()
        );
        let mut model = ModelPreview {
            object: "SH010".into(),
            geometry_key: CUSTOM_GEOMETRY_KEY.into(),
            bounds: Rect::new(0.0, 0.0, 256.0, 256.0),
            orientation: Orientation::default(),
        };
        assert_eq!(hull(&model), Some(Hull::Custom));
        model.geometry_key = GEOMETRY_KEY.into();
        assert!(!matches(&model));
        model.object = "SH008".into();
        assert_eq!(hull(&model), Some(Hull::Explorer));
        model.geometry_key = CUSTOM_GEOMETRY_KEY.into();
        assert!(!matches(&model));
    }

    #[test]
    fn peregrine_mk_i_original_visual_and_all_local_supports_bind_to_its_own_shader() {
        check_variant(
            Hull::PeregrineMkI,
            PEREGRINE_I_DETAILED_FACES,
            PEREGRINE_I_PIECES,
        );
        assert!(
            authenticated_visual(PEREGRINE_I_VISUAL, VISUAL_FNV, b"GOSHVIZ1", VERTICES).is_err()
        );
        assert!(
            authenticated_visual(
                PEREGRINE_I_VISUAL,
                CUSTOM_VISUAL_FNV,
                b"SH010VZ1",
                CUSTOM_DETAILED_FACES * 3
            )
            .is_err()
        );
        assert!(
            authenticated_visual(
                CUSTOM_VISUAL,
                PEREGRINE_I_VISUAL_FNV,
                b"SH022VZ1",
                PEREGRINE_I_DETAILED_FACES * 3
            )
            .is_err()
        );
        assert!(
            authenticated_visual(
                VISUAL,
                PEREGRINE_I_VISUAL_FNV,
                b"SH022VZ1",
                PEREGRINE_I_DETAILED_FACES * 3
            )
            .is_err()
        );
        let mut model = ModelPreview {
            object: "SH022".into(),
            geometry_key: PEREGRINE_I_GEOMETRY_KEY.into(),
            bounds: Rect::new(0.0, 0.0, 256.0, 256.0),
            orientation: Orientation::default(),
        };
        assert_eq!(hull(&model), Some(Hull::PeregrineMkI));
        model.geometry_key = GEOMETRY_KEY.into();
        assert!(!matches(&model));
        model.object = "SH008".into();
        assert_eq!(hull(&model), Some(Hull::Explorer));
        model.geometry_key = PEREGRINE_I_GEOMETRY_KEY.into();
        assert!(!matches(&model));
        model.object = "SH010".into();
        assert!(!matches(&model));
        model.geometry_key = CUSTOM_GEOMETRY_KEY.into();
        assert_eq!(hull(&model), Some(Hull::Custom));
        model.object = "SH022".into();
        assert!(!matches(&model));
        model.geometry_key = PEREGRINE_III_GEOMETRY_KEY.into();
        assert!(!matches(&model));
        model.object = "SH023".into();
        assert_eq!(hull(&model), Some(Hull::PeregrineMkIII));
        model.geometry_key = PEREGRINE_I_GEOMETRY_KEY.into();
        assert!(!matches(&model));
        assert!(
            authenticated_visual(
                PEREGRINE_I_VISUAL,
                PEREGRINE_I_VISUAL_FNV,
                b"PRG3VIZ1",
                PEREGRINE_I_DETAILED_FACES * 3,
            )
            .is_err()
        );
    }

    #[test]
    fn peregrine_mk_iii_original_visual_and_all_local_supports_bind_to_its_own_shader() {
        check_variant(
            Hull::PeregrineMkIII,
            PEREGRINE_MK3_DETAILED_FACES,
            PEREGRINE_MK3_PIECES,
        );
    }

    #[test]
    fn peregrine_mk_i_and_mk_iii_refuse_actual_crossed_visual_payloads() {
        let mk3 = PEREGRINE_III_VISUAL;
        const MK3_FNV: u64 = PEREGRINE_III_VISUAL_FNV;
        const MK3_MAGIC: &[u8; 8] = b"PRG3VIZ1";
        const MK3_VERTICES: usize = PEREGRINE_MK3_DETAILED_FACES * 3;
        assert_eq!(ok(Hull::PeregrineMkIII.visual()).len(), MK3_VERTICES);
        assert_eq!(
            ok(Hull::PeregrineMkI.visual()).len(),
            PEREGRINE_I_DETAILED_FACES * 3
        );
        assert!(
            authenticated_visual(
                mk3,
                PEREGRINE_I_VISUAL_FNV,
                b"SH022VZ1",
                PEREGRINE_I_DETAILED_FACES * 3
            )
            .is_err()
        );
        assert!(
            authenticated_visual(PEREGRINE_I_VISUAL, MK3_FNV, MK3_MAGIC, MK3_VERTICES).is_err()
        );
        // Even with each payload's real fingerprint, the other original's header must refuse.
        assert!(
            authenticated_visual(mk3, MK3_FNV, b"SH022VZ1", PEREGRINE_I_DETAILED_FACES * 3)
                .is_err()
        );
        assert!(
            authenticated_visual(
                PEREGRINE_I_VISUAL,
                PEREGRINE_I_VISUAL_FNV,
                MK3_MAGIC,
                MK3_VERTICES
            )
            .is_err()
        );
        let native = include_bytes!("../../../../assets/fleet/sh023/native-visual.bin");
        assert!(authenticated_visual(native, MK3_FNV, MK3_MAGIC, MK3_VERTICES).is_err());
        let source_i = include_bytes!("../../../../assets/fleet/sh022/source.vertices");
        let membership_i =
            include_bytes!("../../../../assets/fleet/sh022/source-piece-membership.bin");
        let source_iii = include_bytes!("../../../../assets/fleet/sh023/source.vertices");
        let membership_iii =
            include_bytes!("../../../../assets/fleet/sh023/source-piece-membership.bin");
        assert!(PeregrineMkIHullSource::from_bytes(source_iii, membership_iii).is_err());
        assert!(PeregrineMk3HullSource::from_bytes(source_i, membership_i).is_err());
        assert!(PeregrineMkIHullSource::from_bytes(source_i, membership_iii).is_err());
        assert!(PeregrineMk3HullSource::from_bytes(source_iii, membership_i).is_err());
        assert_eq!(
            PeregrineMkIHullSource::from_bytes(source_iii, membership_i),
            Err(EnvelopeError::ChangedSource)
        );
        assert_eq!(
            PeregrineMk3HullSource::from_bytes(source_i, membership_iii),
            Err(EnvelopeError::ChangedSource)
        );
    }

    #[test]
    fn zebra_original_visual_and_all_local_supports_bind_to_its_own_shader() {
        check_variant(Hull::Zebra, ZEBRA_DETAILED_FACES, ZEBRA_PIECES);
        assert!(authenticated_visual(ZEBRA_VISUAL, VISUAL_FNV, b"GOSHVIZ1", VERTICES).is_err());
        assert!(
            authenticated_visual(
                ZEBRA_VISUAL,
                CUSTOM_VISUAL_FNV,
                b"SH010VZ1",
                CUSTOM_DETAILED_FACES * 3
            )
            .is_err()
        );
        assert!(
            authenticated_visual(
                CUSTOM_VISUAL,
                ZEBRA_VISUAL_FNV,
                b"SH021VZ1",
                ZEBRA_DETAILED_FACES * 3
            )
            .is_err()
        );
        assert!(
            authenticated_visual(
                VISUAL,
                ZEBRA_VISUAL_FNV,
                b"SH021VZ1",
                ZEBRA_DETAILED_FACES * 3
            )
            .is_err()
        );
        let mut model = ModelPreview {
            object: "SH021".into(),
            geometry_key: ZEBRA_GEOMETRY_KEY.into(),
            bounds: Rect::new(0.0, 0.0, 256.0, 256.0),
            orientation: Orientation::default(),
        };
        assert_eq!(hull(&model), Some(Hull::Zebra));
        model.geometry_key = GEOMETRY_KEY.into();
        assert!(!matches(&model));
        model.object = "SH008".into();
        assert_eq!(hull(&model), Some(Hull::Explorer));
        model.geometry_key = ZEBRA_GEOMETRY_KEY.into();
        assert!(!matches(&model));
        model.object = "SH010".into();
        assert!(!matches(&model));
        model.geometry_key = CUSTOM_GEOMETRY_KEY.into();
        assert_eq!(hull(&model), Some(Hull::Custom));
        model.object = "SH021".into();
        assert!(!matches(&model));
        model.geometry_key = "assets/fleet/sh020/visual.bin".into();
        assert!(!matches(&model));
        model.object = "SH020".into();
        model.geometry_key = ZEBRA_GEOMETRY_KEY.into();
        assert!(!matches(&model));
        assert!(
            authenticated_visual(
                ZEBRA_VISUAL,
                ZEBRA_VISUAL_FNV,
                b"SH020VZ1",
                ZEBRA_DETAILED_FACES * 3,
            )
            .is_err()
        );
    }

    fn check_variant(hull: Hull, face_count: usize, piece_count: usize) {
        let vertices = ok(hull.visual());
        assert_eq!(vertices.len(), face_count * 3);
        let (triangles, pieces) = ok(hull.supports());
        assert_eq!(pieces.len(), piece_count);
        assert!(!triangles.is_empty());
        assert!(
            pieces
                .iter()
                .all(|piece| piece.range[1] > 0 && piece.low[3] == 0.02)
        );
        let view = View::new(&vertices, pieces);
        for aspect in [0.5, 1.0, 4.0] {
            let data = ok(view.uniforms(Orientation::default(), aspect, true));
            let [aspect, focal, near, far] = data.projection;
            for v in &vertices {
                let [a, b, c] = v.position;
                let [x, y, z]: [f32; 3] = std::array::from_fn(|i| {
                    data.origin[i] + a * data.x[i] + b * data.y[i] + c * data.z[i]
                });
                assert!(z > near && z < far);
                assert!((x * focal / aspect).abs() <= z);
                assert!((y * focal).abs() <= z);
            }
        }
        let module = ok(naga::front::wgsl::parse_str(&shader(
            piece_count,
            matches!(hull, Hull::SableLiner | Hull::Gazelle),
        )));
        ok(naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module));
        let input = module
            .types
            .iter()
            .find(|(_, t)| t.name.as_deref() == Some("Inputs"))
            .map(|(_, t)| &t.inner)
            .unwrap_or_else(|| panic!("missing shader Inputs"));
        let TypeInner::Struct { members, span } = input else {
            panic!("unexpected shader Inputs")
        };
        assert_eq!(
            *span as usize,
            size_of::<Uniforms>() + piece_count * size_of::<Piece>()
        );
        let pieces = members.last().unwrap_or_else(|| panic!("missing pieces"));
        assert_eq!(pieces.offset as usize, size_of::<Uniforms>());
        assert_eq!(size_of::<Uniforms>(), 9 * 16);
        assert_eq!(
            members[5].offset as usize,
            std::mem::offset_of!(Uniforms, camera)
        );
        let TypeInner::Array {
            size: ArraySize::Constant(count),
            stride,
            ..
        } = &module.types[pieces.ty].inner
        else {
            panic!("unexpected GPU support array");
        };
        assert_eq!(count.get() as usize, piece_count);
        assert_eq!(*stride as usize, size_of::<Piece>());
    }
}

#[cfg(test)]
mod display_paint_tests {
    use super::*;
    #[test]
    fn original_materials_and_painted_vertices_are_distinct_for_each_hull() {
        for (vertices, source, finish) in [
            (super::super::visual(), [214, 217, 211], [45, 112, 124]),
            (Hull::Explorer.visual(), [75, 117, 101], [39, 126, 83]),
            (Hull::Custom.visual(), [75, 117, 101], [39, 126, 83]),
        ] {
            let vertices = vertices.unwrap_or_else(|error| panic!("{error}"));
            let rgb = |channels: [u8; 3]| channels.map(|c| f32::from(c) / 255.0);
            let mut matching = 0;
            for v in vertices {
                let painted = v.with_display_paint();
                if v.color[..3] == rgb(source) {
                    assert_eq!(painted.color[..3], rgb(finish));
                    matching += 1;
                }
                assert_eq!(v.position, painted.position);
                assert_eq!(v.normal, painted.normal);
                assert_eq!(v.uv, painted.uv);
                assert_eq!(v.texture, painted.texture);
                assert_eq!(v.emissive, painted.emissive);
                assert_eq!(v.color[3], painted.color[3]);
            }
            assert!(matching > 0);
        }
    }
}
