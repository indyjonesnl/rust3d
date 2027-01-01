//! Copies of textures in graphics memory.

use std::{
    collections::HashMap,
    iter,
    sync::{Arc, Weak},
};

use rust3d_core::{Color, Filter, MapSlot, Material, Texture, TextureData, Wrap};
use wgpu::util::DeviceExt;

/// How a texture can be sampled.
type Sampling = (Filter, [Wrap; 2]);

/// Identifies pixels in graphics memory: their address in main memory, and
/// whether they are sRGB, which differs if one image has two uses. The `Weak` in
/// [`GpuTexture`] keeps the address from being reused.
type TextureKey = (usize, bool);

/// Identifies what a material binds, in the order of [`MapSlot::ALL`].
pub(crate) type MaterialKey = [Option<(TextureKey, Sampling)>; MapSlot::ALL.len()];

/// Textures that scenes use, and what is needed to bind them.
#[derive(Debug)]
pub(crate) struct Textures {
    pub(crate) layout: wgpu::BindGroupLayout,
    samplers: HashMap<Sampling, wgpu::Sampler>,
    uploaded: HashMap<TextureKey, GpuTexture>,
    bind_groups: HashMap<MaterialKey, wgpu::BindGroup>,
    /// For empty slots. One white pixel changes nothing.
    white: wgpu::TextureView,
    /// See [`Quality::anisotropy`](crate::Quality::anisotropy).
    anisotropy: u16,
}

#[derive(Debug)]
struct GpuTexture {
    source: Weak<TextureData>,
    view: wgpu::TextureView,
}

impl Textures {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, anisotropy: u16) -> Self {
        let entries: Vec<_> = (0..MapSlot::ALL.len() as u32)
            .flat_map(|slot| {
                [
                    wgpu::BindGroupLayoutEntry {
                        binding: slot * 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: slot * 2 + 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ]
            })
            .collect();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rust3d textures"),
            entries: &entries,
        });
        let white =
            upload(device, queue, Level { width: 1, height: 1, pixels: vec![[255; 4]] }, true);
        Self {
            layout,
            samplers: HashMap::new(),
            uploaded: HashMap::new(),
            bind_groups: HashMap::new(),
            white,
            anisotropy,
        }
    }

    /// Uploads a material's textures unless that has been done.
    pub(crate) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        material: &Material,
    ) {
        for (slot, texture) in material.maps() {
            let data = texture.data();
            self.uploaded.entry(texture_key(slot, texture)).or_insert_with(|| {
                let (width, height) = (data.width(), data.height());
                let level = Level { width, height, pixels: data.pixels().to_vec() };
                GpuTexture {
                    source: Arc::downgrade(data),
                    view: upload(device, queue, level, slot.is_srgb()),
                }
            });
        }
        let key = material_key(material);
        // The default is for empty slots.
        for sampling in key.iter().flatten().map(|map| map.1).chain([Sampling::default()]) {
            self.samplers
                .entry(sampling)
                .or_insert_with(|| sampler(device, sampling, self.anisotropy));
        }
        self.bind_groups.entry(key).or_insert_with(|| {
            let entries: Vec<_> = key
                .iter()
                .zip(0..)
                .flat_map(|(map, slot)| {
                    let (view, sampling) = match map {
                        Some((texture, sampling)) => (&self.uploaded[texture].view, *sampling),
                        None => (&self.white, Sampling::default()),
                    };
                    [
                        wgpu::BindGroupEntry {
                            binding: slot * 2,
                            resource: wgpu::BindingResource::TextureView(view),
                        },
                        wgpu::BindGroupEntry {
                            binding: slot * 2 + 1,
                            resource: wgpu::BindingResource::Sampler(&self.samplers[&sampling]),
                        },
                    ]
                })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("rust3d textures"),
                layout: &self.layout,
                entries: &entries,
            })
        });
    }

    /// What to bind for a material that has been prepared.
    pub(crate) fn bind_group(&self, key: &MaterialKey) -> &wgpu::BindGroup {
        &self.bind_groups[key]
    }

    /// Frees textures that the program has dropped.
    pub(crate) fn clean_up(&mut self) {
        self.uploaded.retain(|_, texture| texture.source.strong_count() > 0);
        let uploaded = &self.uploaded;
        self.bind_groups.retain(|key, _| {
            key.iter().flatten().all(|(texture, _)| uploaded.contains_key(texture))
        });
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.uploaded.len()
    }
}

fn texture_key(slot: MapSlot, texture: &Texture) -> TextureKey {
    (Arc::as_ptr(texture.data()).addr(), slot.is_srgb())
}

pub(crate) fn material_key(material: &Material) -> MaterialKey {
    MapSlot::ALL.map(|slot| {
        let texture = material.map(slot)?;
        Some((texture_key(slot, texture), (texture.filter, texture.wrap)))
    })
}

fn sampler(device: &wgpu::Device, (filter, wrap): Sampling, anisotropy: u16) -> wgpu::Sampler {
    let [across, up] = wrap.map(|wrap| match wrap {
        Wrap::Repeat => wgpu::AddressMode::Repeat,
        Wrap::Mirror => wgpu::AddressMode::MirrorRepeat,
        Wrap::Clamp => wgpu::AddressMode::ClampToEdge,
    });
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("rust3d texture"),
        address_mode_u: across,
        address_mode_v: up,
        mag_filter: match filter {
            Filter::Linear => wgpu::FilterMode::Linear,
            Filter::Nearest => wgpu::FilterMode::Nearest,
        },
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        // Not allowed in combination with sharp pixels.
        anisotropy_clamp: if filter == Filter::Nearest { 1 } else { anisotropy },
        ..Default::default()
    })
}

/// Uploads an image along with smaller versions of it, down to one pixel.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    mut level: Level,
    srgb: bool,
) -> wgpu::TextureView {
    let size =
        wgpu::Extent3d { width: level.width, height: level.height, depth_or_array_layers: 1 };
    let mut data = level.pixels.clone();
    let mut levels = 1;
    while (level.width, level.height) != (1, 1) {
        level = level.halved(srgb);
        data.extend_from_slice(&level.pixels);
        levels += 1;
    }
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("rust3d texture"),
                size,
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                // The hardware decodes sRGB before it filters.
                format: if srgb {
                    wgpu::TextureFormat::Rgba8UnormSrgb
                } else {
                    wgpu::TextureFormat::Rgba8Unorm
                },
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                texture_binding_view_dimension: None,
                view_formats: &[],
            },
            wgpu::wgt::TextureDataOrder::LayerMajor,
            data.as_flattened(),
        )
        .create_view(&Default::default())
}

/// One size of an image.
struct Level {
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
}

impl Level {
    /// The image at half the size, rounded down. In colours, averages light
    /// rather than sRGB codes, and lets pixels count by their opacity, so that the
    /// colour of invisible ones does not leak.
    fn halved(&self, srgb: bool) -> Self {
        let linear: [f32; 256] =
            std::array::from_fn(|code| if srgb { Color::hex(code as u32).b } else { code as f32 });
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let (columns, rows) = (footprints(self.width, width), footprints(self.height, height));
        let mut pixels = Vec::with_capacity(width as usize * height as usize);
        for row in &rows {
            for column in &columns {
                let mut sum = [0.0; 3];
                let mut alpha = 0.0;
                // Slightly more than alpha, so that a fully transparent area
                // still has a colour.
                let mut total = 0.0;
                for &(y, weight_y) in row {
                    for &(x, weight_x) in column {
                        let [r, g, b, a] = self.pixels[y * self.width as usize + x];
                        let (area, a) = (weight_x * weight_y, f32::from(a));
                        let weight = if srgb { area * (a + 0.01) } else { area };
                        for (sum, c) in sum.iter_mut().zip([r, g, b]) {
                            *sum += linear[usize::from(c)] * weight;
                        }
                        alpha += area * a;
                        total += weight;
                    }
                }
                let [r, g, b] = sum.map(|c| c / total);
                let [r, g, b] = if srgb {
                    Color::linear(r, g, b).to_srgb8()
                } else {
                    [r, g, b].map(|c| c.round() as u8)
                };
                pixels.push([r, g, b, alpha.round() as u8]);
            }
        }
        Self { width, height, pixels }
    }
}

/// For each of `to` pixels, the pixels out of `from` that it covers and the
/// fraction of it that each makes up.
pub(crate) fn footprints(from: u32, to: u32) -> Vec<Vec<(usize, f32)>> {
    let size = from as f32 / to as f32;
    (0..to)
        .map(|i| {
            // Whole numbers keep even sizes exact.
            let (start, end) = (i * from, (i + 1) * from);
            iter::successors(Some(start / to), |j| Some(j + 1))
                .take_while(|j| j * to < end)
                .map(|j| {
                    let overlap = ((j + 1) * to).min(end) - (j * to).max(start);
                    (j as usize, overlap as f32 / to as f32 / size)
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halved(width: u32, height: u32, pixels: Vec<[u8; 4]>) -> Level {
        Level { width, height, pixels }.halved(true)
    }

    #[test]
    fn halving_averages_light() {
        let (black, white) = ([0, 0, 0, 255], [255; 4]);
        let half = halved(2, 2, vec![black, white, white, black]);
        // Half the light of white is sRGB 188, not 128.
        assert_eq!((half.width, half.height, half.pixels), (1, 1, vec![[188, 188, 188, 255]]));
    }

    #[test]
    fn halving_numbers_is_a_plain_average() {
        let pixels = vec![[0, 10, 255, 0], [255, 20, 255, 255]];
        let half = Level { width: 2, height: 1, pixels }.halved(false);
        assert_eq!(half.pixels, [[128, 15, 255, 128]]);
    }

    #[test]
    fn halving_odd_sizes_uses_every_pixel_equally() {
        for position in 0..3 {
            let mut pixels = vec![[0, 0, 0, 255]; 3];
            pixels[position] = [255; 4];
            // A third of the light of white.
            let expected = Color::linear(1.0 / 3.0, 0.0, 0.0).to_srgb8()[0];
            assert_eq!(halved(3, 1, pixels).pixels[0][0], expected, "{position}");
        }
        // Five into two: the middle pixel is shared.
        assert_eq!(footprints(5, 2)[0], [(0, 0.4), (1, 0.4), (2, 0.2)]);
        assert_eq!(footprints(5, 2)[1], [(2, 0.2), (3, 0.4), (4, 0.4)]);
    }

    #[test]
    fn invisible_pixels_do_not_leak_their_colour() {
        let half = halved(2, 1, vec![[255, 0, 0, 255], [0, 255, 0, 0]]);
        let [red, green, blue, alpha] = half.pixels[0];
        assert!(red == 255 && green < 5 && blue == 0 && alpha == 128, "{:?}", half.pixels);
        assert_eq!(halved(2, 1, vec![[9, 9, 9, 0]; 2]).pixels, [[9, 9, 9, 0]]);
    }
}
