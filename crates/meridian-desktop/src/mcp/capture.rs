//! One bounded readback of the native surface after the last overlay pass.
use super::ImageReply;
use std::{sync::mpsc, time::Duration};

const MAX_PIXELS: u64 = 3840 * 2160;
const READBACK_TIMEOUT: Duration = Duration::from_millis(750);

pub(crate) fn supports(format: wgpu::TextureFormat) -> bool {
    matches!(
        format,
        wgpu::TextureFormat::Rgba8Unorm
            | wgpu::TextureFormat::Rgba8UnormSrgb
            | wgpu::TextureFormat::Bgra8Unorm
            | wgpu::TextureFormat::Bgra8UnormSrgb
    )
}

pub(crate) struct Capture {
    reply: ImageReply,
    buffer: wgpu::Buffer,
    width: u32,
    height: u32,
    stride: u32,
    bgra: bool,
}

impl Capture {
    pub(crate) fn encode(
        reply: ImageReply,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        surface: &wgpu::Texture,
    ) -> Option<Self> {
        let (width, height) = (surface.width(), surface.height());
        if !surface.usage().contains(wgpu::TextureUsages::COPY_SRC) || !supports(surface.format()) {
            let _ = reply.send(Err("This graphics surface cannot be captured.".into()));
            return None;
        }
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
            let _ = reply.send(Err(
                "Resize the game to 3840 × 2160 pixels or fewer and retry.".into(),
            ));
            return None;
        }
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let stride = (width * 4).div_ceil(align) * align;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Meridian MCP frame readback"),
            size: u64::from(stride) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            surface.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(height),
                },
            },
            surface.size(),
        );
        let bgra = matches!(
            surface.format(),
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        Some(Self {
            reply,
            buffer,
            width,
            height,
            stride,
            bgra,
        })
    }

    pub(crate) fn finish(self, device: &wgpu::Device, submission: wgpu::SubmissionIndex) {
        let pixels = self.read(device, submission);
        let (reply, width, height) = (self.reply, self.width, self.height);
        match pixels {
            Ok(pixels) => {
                // Compression runs after presentation, outside the event loop.
                let failure = reply.clone();
                if std::thread::Builder::new()
                    .name("meridian-frame-png".into())
                    .spawn(move || {
                        let _ = reply.send(png_bytes(&pixels, width, height));
                    })
                    .is_err()
                {
                    let _ = failure.send(Err("Could not start image encoding.".into()));
                }
            }
            Err(error) => {
                let _ = reply.send(Err(error));
            }
        }
    }

    fn read(
        &self,
        device: &wgpu::Device,
        submission: wgpu::SubmissionIndex,
    ) -> Result<Vec<u8>, String> {
        let (reply, result) = mpsc::sync_channel(1);
        self.buffer
            .map_async(wgpu::MapMode::Read, .., move |status| {
                let _ = reply.send(status);
            });
        device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(READBACK_TIMEOUT),
            })
            .map_err(|error| format!("Frame readback did not finish: {error}"))?;
        result
            .recv_timeout(READBACK_TIMEOUT)
            .map_err(|_| "Frame readback did not return a result.".to_owned())?
            .map_err(|error| format!("Frame readback failed: {error}"))?;
        let mapped = self.buffer.get_mapped_range(..);
        let pixels = rgba_rows(
            &mapped,
            self.width as usize,
            self.stride as usize,
            self.bgra,
        );
        drop(mapped);
        self.buffer.unmap();
        Ok(pixels)
    }
}

fn rgba_rows(bytes: &[u8], width: usize, stride: usize, bgra: bool) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(width * 4 * (bytes.len() / stride));
    for row in bytes.chunks_exact(stride) {
        pixels.extend_from_slice(&row[..width * 4]);
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if bgra {
            pixel.swap(0, 2);
        }
        pixel[3] = 255;
    }
    pixels
}

fn png_bytes(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| {
                writer.write_image_data(rgba)?;
                writer.finish()
            })
            .map_err(|error| format!("Could not encode the frame: {error}"))?;
    }
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_removes_padding_and_encodes_surface_colours() {
        let rows = [9, 6, 3, 0, 7, 7, 7, 7, 22, 33, 44, 0, 7, 7, 7, 7];
        let rgba = rgba_rows(&rows, 1, 8, true);
        assert_eq!(rgba, [3, 6, 9, 255, 44, 33, 22, 255]);
        let png = png_bytes(&rgba, 1, 2).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[16..24], &[0, 0, 0, 1, 0, 0, 0, 2]);
    }
}
