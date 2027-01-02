//! The original look's 3D scene drawn smaller than its picture and
//! stretched over it (the launcher's "3D resolution", `--original-res=N`):
//! far fewer pixels for a weak graphics card, with the menus and the race
//! display, drawn after, as sharp as ever. Split screen too, each player's
//! part the same way. The stretch is SGSR's one light pass (fsr.wgsl).
//!
//! Only for the original look: the enhanced one has its own scene sizes
//! (crate::graphics) and dynamic resolution (crate::dynres).

use crate::dynres::Governor;
use std::sync::atomic::{AtomicU32, Ordering};

/// The share of the picture, each way, that Auto draws at now, as f32 bits.
static AUTO: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// Whether the size follows the frame rate (`--original-res=0`).
pub fn auto() -> bool {
    crate::tweaks::more().original_res == 0
}

/// The size to draw the original look's scene at for a picture of `size`.
pub fn scene_size(size: (u32, u32)) -> (u32, u32) {
    let share = match crate::tweaks::more().original_res {
        0 => f32::from_bits(AUTO.load(Ordering::Relaxed)),
        n => n as f32 / 100.0,
    };
    shrunk(size, share)
}

fn shrunk(size: (u32, u32), share: f32) -> (u32, u32) {
    let of = |n: u32| ((n as f32 * share).round() as u32).clamp(1, n.max(1));
    (of(size.0), of(size.1))
}

/// Auto's size, following the frame rate: smaller while frames come late,
/// down to 60%, and bigger again while they keep time, up to all of it.
pub struct Auto(Governor);

impl Default for Auto {
    fn default() -> Self {
        Auto(Governor::size_only())
    }
}

impl Auto {
    /// After a frame that took `real` seconds when `wanted` was wanted.
    pub fn frame(&mut self, real: f32, wanted: f32) {
        let share = self.0.frame(real, wanted, 1.0);
        AUTO.store(share.to_bits(), Ordering::Relaxed);
    }

    /// Back to the whole size (out of a race).
    pub fn reset(&mut self) {
        *self = Auto::default();
        AUTO.store(1.0f32.to_bits(), Ordering::Relaxed);
    }
}

/// The pass, and the smaller scene it reads.
pub struct Stretch {
    pipeline: wgpu::RenderPipeline,
    numbers: wgpu::Buffer,
    format: wgpu::TextureFormat,
    scene: Option<(wgpu::TextureView, wgpu::BindGroup, (u32, u32))>,
}

impl Stretch {
    /// For scenes and pictures of `format`.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Stretch {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stretch"),
            source: wgpu::ShaderSource::Wgsl(include_str!("fsr.wgsl").into()),
        });
        Stretch {
            pipeline: crate::post::pipeline(device, &shader, "fs_sgsr_linear", format, None),
            numbers: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("stretch"),
                size: std::mem::size_of::<crate::post::FsrGlobals>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            format,
            scene: None,
        }
    }

    /// What to draw the scene into at `size`.
    pub fn scene(&mut self, device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        if let Some((view, _, was)) = &self.scene {
            if *was == size {
                return view.clone();
            }
        }
        let view = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("smaller scene"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stretch"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.numbers.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        self.scene = Some((view.clone(), group, size));
        view
    }

    /// Stretches the scene over `target`, a picture of `size`.
    pub fn finish(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: (u32, u32)) {
        let Some((_, group, scene)) = &self.scene else { return };
        let of = |(w, h): (u32, u32)| [w as f32, h as f32, 1.0 / w.max(1) as f32, 1.0 / h.max(1) as f32];
        let numbers = crate::post::FsrGlobals { input: of(*scene), output: of(size), sharp: [0.0; 4] };
        queue.write_buffer(&self.numbers, 0, bytemuck::bytes_of(&numbers));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("stretch"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_of_the_picture_each_way() {
        assert_eq!(shrunk((1920, 1080), 1.0), (1920, 1080));
        assert_eq!(shrunk((1920, 1080), 0.5), (960, 540));
        // A split screen quarter, and nothing ever goes to no pixels.
        assert_eq!(shrunk((960, 540), 0.67), (643, 362));
        assert_eq!(shrunk((1, 1), 0.5), (1, 1));
    }

    /// Drawn on a real (or software) card where there is one: a plain
    /// colour comes out as it went in, and all of the picture is covered.
    #[test]
    fn stretches_a_colour_as_it_is() {
        let _turn = crate::gpu_turn();
        let Ok((_, device, queue)) = pollster::block_on(crate::gpu(None)) else {
            eprintln!("no graphics card here: not checked");
            return;
        };
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let mut s = Stretch::new(&device, format);
        let small = s.scene(&device, (43, 24));
        let size = wgpu::Extent3d { width: 64, height: 36, depth_or_array_layers: 1 };
        let out = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &small,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.5, g: 0.2, b: 0.02, a: 1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        s.finish(&queue, &mut encoder, &out.create_view(&Default::default()), (64, 36));
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 256 * 36,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(256), rows_per_image: None },
            },
            size,
        );
        queue.submit([encoder.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        // 0.5, 0.2 and 0.02 of full light, as sRGB codes them.
        let want = [188i32, 124, 39, 255];
        for p in read.slice(..).get_mapped_range().unwrap().chunks(4) {
            for (got, want) in p.iter().zip(want) {
                assert!((*got as i32 - want).abs() <= 1, "{p:?}");
            }
        }
    }

    #[test]
    fn auto_goes_down_while_frames_are_late_and_back_after() {
        const BEAT: f32 = 1.0 / 60.0;
        let mut a = Auto::default();
        let share = || f32::from_bits(AUTO.load(Ordering::Relaxed));
        for _ in 0..600 {
            a.frame(BEAT * 2.0, BEAT);
        }
        assert_eq!(share(), 0.6);
        // Never any bigger than the picture.
        for _ in 0..60 * 120 {
            a.frame(BEAT, BEAT);
        }
        assert_eq!(share(), 1.0);
        for _ in 0..600 {
            a.frame(BEAT * 2.0, BEAT);
        }
        a.reset();
        assert_eq!(share(), 1.0);
    }
}
