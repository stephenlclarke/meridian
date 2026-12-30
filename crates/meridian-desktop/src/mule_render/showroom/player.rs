//! Source-authenticated flight models in the shared station camera.
use super::{EMPTY_PIECE, Piece, Triangle, Uniforms, gpu, medusa, shader, subtract, vector};
use crate::mule_render::{View, valid_pose, view_vector};
use meridian_core::docking::RigidPose;

pub(crate) struct FlightModelPass {
    hardware: gpu::Hardware,
    vertex_count: u32,
    active: bool,
    srgb: bool,
}

fn flight_uniforms(model: RigidPose, view: View, srgb: bool) -> Result<Uniforms, String> {
    let [aspect, focal, near, far] = view.projection;
    if !valid_pose(model, 1e-5)
        || !valid_pose(view.camera, 1e-5)
        || !view.projection.iter().all(|value| value.is_finite())
        || aspect <= 0.0
        || focal <= 0.0
        || near <= 0.0
        || far <= near
    {
        return Err("Invalid flight model presentation frame".into());
    }
    let transform = |v| view_vector(view.flight, view.camera.orientation.inverse_coordinates(v));
    let relative = subtract(model.position, view.camera.position);
    let mut origin = vector(transform(relative));
    origin[3] = if srgb { 1.0 } else { 0.0 };
    Ok(Uniforms {
        projection: view.projection,
        origin,
        x: vector(transform(model.orientation.x)),
        y: vector(transform(model.orientation.y)),
        z: vector(transform(model.orientation.z)),
        camera: vector(
            model
                .orientation
                .inverse_coordinates(subtract(view.camera.position, model.position)),
        ),
        banks: [0.0; 4],
        low: [0.0; 4],
        high: [0.0; 4],
    })
}

pub(crate) enum FlightModel {
    Medusa,
    Saiga,
    Okapi,
    CustodyRecorder,
}
impl FlightModel {
    fn visual(self) -> Result<Vec<super::VisualVertex>, &'static str> {
        match self {
            Self::Medusa => medusa::visual(),
            Self::Okapi => super::authenticated_visual(
                include_bytes!("../../../../../assets/fleet/sh029/native-visual.bin"),
                0x5dd2_c770_55e7_ad03,
                b"OKAPVIZ1",
                120 * 3,
            ),
            Self::CustodyRecorder => {
                let mut vertices = super::authenticated_visual(
                    include_bytes!("../../../../../assets/fleet/sh058/native-visual.bin"),
                    0xfe3f_2e4b_0997_8f6f,
                    b"MUSKVIZ1",
                    244 * 3,
                )?;
                for v in &mut vertices {
                    v.position = v.position.map(|metres| metres * 0.2);
                }
                Ok(vertices)
            }
            Self::Saiga => super::authenticated_visual(
                include_bytes!("../../../../../assets/fleet/sh061/visual.bin"),
                0x48ee_66cb_49b1_ca6f,
                b"SAIGVIZ1",
                5776 * 3,
            ),
        }
    }
}

impl FlightModelPass {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        model: FlightModel,
    ) -> Result<Self, String> {
        Self::from_vertices(device, queue, format, &model.visual()?)
    }

    pub(crate) fn recovery(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        model: meridian_core::station::recovery::RecoveryModel,
    ) -> Result<Self, String> {
        Self::from_vertices(device, queue, format, &Self::recovery_vertices(model)?)
    }
    fn recovery_vertices(
        model: meridian_core::station::recovery::RecoveryModel,
    ) -> Result<Vec<super::VisualVertex>, String> {
        let mesh = model
            .mesh()
            .ok_or("Original recovery geometry unavailable")?;
        let mut vertices = Vec::with_capacity(mesh.triangles.len() * 3);
        for (face, indices) in mesh.triangles.iter().enumerate() {
            let points = indices.map(|i| mesh.vertices[i]);
            let [a, b, c] = points;
            let [nx, ny, nz, _] = crate::mule_render::triangle(a, b, c)?.normal;
            let material = &mesh.palette[mesh.face_materials[face]];
            let mapping = &mesh.textures[face];
            let [r, g, b] = material.rgb;
            for (p, uv) in points.into_iter().zip(mapping.uv) {
                vertices.push(super::VisualVertex {
                    position: [p.x as f32, p.y as f32, p.z as f32],
                    normal: [nx, ny, nz],
                    color: [r, g, b, material.alpha].map(|x| f32::from(x) / 255.),
                    texture: mapping.texture.map_or(u32::MAX, |t| t.atlas_index()),
                    uv: uv.map(|x| x as f32),
                    emissive: u32::from(material.emissive),
                });
            }
        }
        Ok(vertices)
    }

    fn from_vertices(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        vertices: &[super::VisualVertex],
    ) -> Result<Self, String> {
        // Flight does not render the archived showroom shield. The solid material shader
        // shares its bind layout with inspection; only an inert, unused support is supplied.
        let points = [<Triangle as bytemuck::Zeroable>::zeroed()];
        let hardware = gpu::Hardware::new(
            device,
            queue,
            format,
            gpu::Inputs {
                shader: &shader(1, false),
                uniform_size: (size_of::<Uniforms>() + size_of::<Piece>()) as u64,
                points: &points,
                visual: vertices,
                authored_materials: false,
                display_paint: true,
            },
        )?;
        queue.write_buffer(
            &hardware.uniform,
            size_of::<Uniforms>() as u64,
            bytemuck::bytes_of(&EMPTY_PIECE),
        );
        Ok(Self {
            hardware,
            vertex_count: vertices.len() as u32,
            active: false,
            srgb: format.is_srgb(),
        })
    }

    pub(crate) fn prepare(
        &mut self,
        queue: &wgpu::Queue,
        model: RigidPose,
        view: View,
    ) -> Result<(), String> {
        self.active = false;
        let data = flight_uniforms(model, view, self.srgb)?;
        queue.write_buffer(&self.hardware.uniform, 0, bytemuck::bytes_of(&data));
        self.active = true;
        Ok(())
    }

    pub(crate) fn hide(&mut self) {
        self.active = false;
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.active {
            pass.set_pipeline(&self.hardware.solid);
            pass.set_bind_group(0, &self.hardware.group, &[]);
            pass.set_vertex_buffer(0, self.hardware.vertices.slice(..));
            pass.draw(0..self.vertex_count, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use meridian_core::{
        FlightView,
        docking::{Basis3, Vec3},
    };

    #[test]
    fn cevilis_flight_models_retain_untextured_faces() -> Result<(), &'static str> {
        for (model, count) in [
            (FlightModel::Okapi, 120 * 3),
            (FlightModel::CustodyRecorder, 244 * 3),
        ] {
            let vertices = model.visual()?;
            assert_eq!(vertices.len(), count);
            assert_eq!(
                vertices.iter().filter(|v| v.texture == u32::MAX).count(),
                48
            );
            assert!(vertices.iter().any(|v| v.texture < 3));
        }
        Ok(())
    }

    #[test]
    fn cevilis_visuals_reject_unknown_texture_layers() {
        for magic in [b"OKAPVIZ1", b"MUSKVIZ1"] {
            let mut record = [0_u8; 16 + 56];
            record[..8].copy_from_slice(magic);
            record[8..12].copy_from_slice(&1_u32.to_le_bytes());
            record[12..16].copy_from_slice(&56_u32.to_le_bytes());
            for layer in [0, 1, 2, u32::MAX, 3, 4, u32::MAX - 1] {
                record[64..68].copy_from_slice(&layer.to_le_bytes());
                assert_eq!(
                    crate::mule_render::decode_visual(&record, magic, 1).is_ok(),
                    matches!(layer, 0..=2 | u32::MAX)
                );
            }
        }
    }

    #[test]
    fn identified_salvage_draws_all_original_corners_and_face_materials() {
        use meridian_core::station::recovery::RecoveryModel;
        for model in [
            RecoveryModel::SalamanderCradle,
            RecoveryModel::MuskoxPackage,
        ] {
            let vertices =
                FlightModelPass::recovery_vertices(model).unwrap_or_else(|e| panic!("{e}"));
            let mesh = model
                .mesh()
                .unwrap_or_else(|| panic!("missing recovery mesh"));
            assert_eq!(vertices.len(), mesh.triangles.len() * 3);
            for (f, face) in mesh.triangles.iter().enumerate() {
                let mat = &mesh.palette[mesh.face_materials[f]];
                for (i, index) in face.iter().enumerate() {
                    let v = vertices[f * 3 + i];
                    let p = mesh.vertices[*index];
                    assert_eq!(v.position, [p.x as f32, p.y as f32, p.z as f32]);
                    assert_eq!(v.uv, mesh.textures[f].uv[i].map(|x| x as f32));
                    assert_eq!(
                        v.texture,
                        mesh.textures[f]
                            .texture
                            .map_or(u32::MAX, |t| t.atlas_index())
                    );
                    assert_eq!(v.emissive, u32::from(mat.emissive));
                    assert_eq!(
                        v.color,
                        [mat.rgb[0], mat.rgb[1], mat.rgb[2], mat.alpha]
                            .map(|v| f32::from(v) / 255.)
                    );
                }
            }
        }
    }

    #[test]
    fn c08_saiga_pass_uses_every_source_corner_and_original_material() -> Result<(), &'static str> {
        let visual = FlightModel::Saiga.visual()?;
        assert_eq!(visual.len(), 5776 * 3);
        assert!(visual.iter().any(|corner| corner.texture != u32::MAX));
        Ok(())
    }
    #[test]
    fn medusa_player_uniforms_follow_the_shared_flight_camera() {
        let model = RigidPose {
            position: Vec3::new(100.0, 200.0, 300.0),
            orientation: Basis3::IDENTITY,
        };
        let camera = RigidPose {
            position: Vec3::new(100.0, 215.0, 224.0),
            orientation: Basis3::IDENTITY,
        };
        let mut view = View {
            camera,
            flight: FlightView::Front,
            projection: [1.5, 1.6, 1.0, 20_000.0],
            tick: 0,
        };
        let uniform = flight_uniforms(model, view, true).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(uniform.origin, [0.0, -15.0, 76.0, 1.0]);
        assert_eq!(uniform.z, [0.0, 0.0, 1.0, 0.0]);
        view.flight = FlightView::Rear;
        let uniform = flight_uniforms(model, view, false).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(uniform.origin, [0.0, -15.0, -76.0, 0.0]);
        assert_eq!(uniform.z, [0.0, 0.0, -1.0, 0.0]);
    }
}
