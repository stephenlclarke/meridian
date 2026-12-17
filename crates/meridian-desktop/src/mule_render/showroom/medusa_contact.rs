//! Draw the exact World-owned rounded contact pieces with the existing production shader.
use super::{Assets, Hull, Pass, Uniforms, subtract, support_mesh, vector};
use meridian_core::{
    mule::medusa_validation::{BANK_CAPACITY, Frame, PIECES},
    mule::{MULE_MAX_SHIMMER_OPACITY, SmoothPiece},
};
use std::sync::Arc;

pub(crate) struct ContactPass {
    pass: Pass,
    pieces: Arc<[SmoothPiece; PIECES]>,
    srgb: bool,
}

impl ContactPass {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        frame: &Frame,
    ) -> Result<Self, String> {
        let source = frame.pieces();
        let point_count = source.iter().map(|piece| piece.source_points().len()).sum();
        let (triangles, pieces) = support_mesh(source.as_ref(), point_count)?;
        let assets = Assets::assemble(
            device,
            queue,
            format,
            Hull::Medusa,
            Hull::Medusa.visual()?,
            (triangles, pieces.to_vec(), true),
            false,
        )?;
        let pass = Pass::from_assets(device, queue, Arc::new(assets));
        Ok(Self {
            pass,
            pieces: source.clone(),
            srgb: format.is_srgb(),
        })
    }

    pub(crate) fn prepare(
        &self,
        queue: &wgpu::Queue,
        frame: &Frame,
        projection: [f32; 4],
    ) -> Result<(), String> {
        if !Arc::ptr_eq(&self.pieces, frame.pieces()) {
            return Err("SH171 contact surface changed".into());
        }
        let uniform = self.uniforms(frame, projection);
        queue.write_buffer(&self.pass.hardware.uniform, 0, bytemuck::bytes_of(&uniform));
        Ok(())
    }

    fn uniforms(&self, frame: &Frame, projection: [f32; 4]) -> Uniforms {
        let model = frame.actor;
        let camera = frame.camera;
        let transform = |point| camera.orientation.inverse_coordinates(point);
        let mut origin = vector(transform(subtract(model.position, camera.position)));
        origin[3] = if self.srgb { 1.0 } else { 0.0 };
        let mut camera = vector(
            model
                .orientation
                .inverse_coordinates(subtract(camera.position, model.position)),
        );
        camera[3] = (frame.tick % 4096) as f32 / 60.0;
        let [front, rear] = frame
            .shield_banks
            .map(|bank| f32::from(bank) / f32::from(BANK_CAPACITY));
        Uniforms {
            projection,
            origin,
            x: vector(transform(model.orientation.x)),
            y: vector(transform(model.orientation.y)),
            z: vector(transform(model.orientation.z)),
            camera,
            banks: [front, rear, MULE_MAX_SHIMMER_OPACITY, 64.0],
            low: self.pass.assets.view.low,
            high: self.pass.assets.view.high,
        }
    }

    pub(crate) fn draw_solid(&self, render: &mut wgpu::RenderPass<'_>) {
        self.pass.draw_solid(render);
    }

    pub(crate) fn draw_shimmer(&self, render: &mut wgpu::RenderPass<'_>) {
        self.pass.draw_shimmer(render);
    }
}
