//! Turns objects and the light on them into rust3d materials.

use std::f32::consts::PI;

use rust3d::{core::math::Vec3, prelude::*};

use crate::{
    grid::{Grid, Spot},
    light::{self, Body, COLORS, Light, World, parallel},
    noise::Random,
};

/// What a spot of a surface is like.
pub struct Surface {
    pub color: Vec3,
    pub roughness: f32,
    /// Fine relief in metres.
    pub height: f32,
}

type Paint = Box<dyn Fn(&Spot) -> Surface + Sync>;

/// An object before light falls on it.
pub struct Thing {
    pub name: String,
    pub grid: Grid,
    paint: Paint,
    /// Pixels of its textures and of its light map, across and up.
    texture: [usize; 2],
    light: [usize; 2],
    pub is_metal: bool,
    /// Lets some light through, like a leaf.
    pub is_thin: bool,
    pub is_room: bool,
}

impl Thing {
    pub fn new(
        name: impl Into<String>,
        grid: Grid,
        texture: [usize; 2],
        light: [usize; 2],
        paint: impl Fn(&Spot) -> Surface + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            grid,
            paint: Box::new(paint),
            texture,
            light,
            is_metal: false,
            is_thin: false,
            is_room: false,
        }
    }

    pub fn body(&self) -> Body<'_> {
        let colors = parallel(COLORS * COLORS, |i| {
            let [x, y] = [i % COLORS, i / COLORS].map(|c| (c as f32 + 0.5) / COLORS as f32);
            let color = (self.paint)(&self.grid.spot(x, y)).color;
            if self.is_metal { color * 0.7 } else { color }
        });
        Body { grid: &self.grid, colors, is_room: self.is_room }
    }

    /// The mesh, with the light on it in its textures. `brightness` scales that.
    pub fn lit(&self, world: &World<'_>, paths: u32, brightness: f32) -> rust3d::Result<Object3D> {
        let lights = self.light_map(world, paths);
        let [width, height] = self.texture;
        let spot = |i: usize| {
            let u = ((i % width) as f32 + 0.5) / width as f32;
            // Images start at the top.
            self.grid.spot(u, 1.0 - ((i / width) as f32 + 0.5) / height as f32)
        };
        let surfaces = parallel(width * height, |i| (self.paint)(&spot(i)));
        let closed = self.grid.is_closed();

        let pixels = parallel(width * height, |i| {
            let (x, y) = (i % width, i / width);
            let here = spot(i);
            let light = self.look_up(&lights, here.u, here.v);

            // Which way the relief faces.
            let left = if x > 0 {
                i - 1
            } else if closed {
                i + width - 1
            } else {
                i
            };
            let right = if x + 1 < width {
                i + 1
            } else if closed {
                i + 1 - width
            } else {
                i
            };
            let (above, below) =
                (if y > 0 { i - width } else { i }, if y + 1 < height { i + width } else { i });
            let step = 0.5 / width as f32;
            let along_u = self.grid.spot((here.u + step).min(1.0), here.v).at
                - self.grid.spot((here.u - step).max(0.0), here.v).at;
            let step = 0.5 / height as f32;
            let along_v = self.grid.spot(here.u, (here.v + step).min(1.0)).at
                - self.grid.spot(here.u, (here.v - step).max(0.0)).at;
            let slope = |a: usize, b: usize, size: f32| {
                ((surfaces[b].height - surfaces[a].height) / (2.0 * size.max(2e-5)))
                    .clamp(-1.5, 1.5)
            };
            let slope_u = slope(left, right, along_u.length());
            let slope_v = slope(below, above, along_v.length());
            let relief = Vec3::new(-slope_u, -slope_v, 1.0).normalize();

            let right = along_u.normalize_or_zero();
            let up = here.normal.cross(right);
            let normal = (right * relief.x + up * relief.y + here.normal * relief.z)
                .normalize_or(here.normal);
            let from = light.from.normalize_or(here.normal);
            // Relief catches the light on one side and is darker on the other.
            let flat = here.normal.dot(from).max(0.25);
            let shade = 1.0 + (normal.dot(from) - here.normal.dot(from)) / flat;
            let light_on = (light.sun + light.soft) * shade.clamp(0.25, 1.9);

            let surface = &surfaces[i];
            let direction = (relief * 0.5 + 0.5) * 255.0;
            Pixel {
                light: light_on,
                color: surface.color,
                normal: [direction.x as u8, direction.y as u8, direction.z as u8, 255],
                roughness: [0, byte(surface.roughness), if self.is_metal { 255 } else { 0 }, 255],
                open: byte(light.open.powf(1.3)),
            }
        });
        drop(surfaces);

        // Textures hold no more than 1, so the rest goes into the intensity.
        let brightest = pixels.iter().map(|p| p.light.max_element()).fold(1e-3, f32::max);
        let texture = |pixel: &dyn Fn(&Pixel) -> [u8; 4]| {
            let pixels = pixels.iter().map(pixel).collect();
            let mut texture = Texture::new(width as u32, height as u32, pixels)?;
            texture.wrap = [if closed { Wrap::Repeat } else { Wrap::Clamp }, Wrap::Clamp];
            Ok::<_, rust3d::Error>(texture)
        };
        let color = |c: Vec3| {
            let [r, g, b] = Color::linear(c.x, c.y, c.z).to_srgb8();
            [r, g, b, 255]
        };
        let mut material = StandardMaterial::new()
            .color_map(texture(&|p| color(p.color))?)
            .metallic_roughness_map(texture(&|p| p.roughness)?)
            .normal_map(texture(&|p| p.normal)?)
            .occlusion_map(texture(&|p| [p.open, p.open, p.open, 255])?);
        // Metal only reflects.
        if !self.is_metal {
            material = material
                .light_map(texture(&|p| color(p.light / brightest))?)
                .light_map_intensity(brightest * brightness);
        }
        Ok(Mesh::new(self.grid.geometry()?, material).named(self.name.clone()))
    }

    fn light_map(&self, world: &World<'_>, paths: u32) -> Vec<Light> {
        let [width, height] = self.light;
        let spots = parallel(width * height, |i| {
            let u = ((i % width) as f32 + 0.5) / width as f32;
            self.grid.spot(u, ((i / width) as f32 + 0.5) / height as f32)
        });
        let mut lights = parallel(width * height, |i| {
            let mut random = Random::new(i as u64 + 1);
            let mut light = world.light(&spots[i], paths, &mut random);
            if self.is_thin {
                let behind = Spot {
                    normal: -spots[i].normal,
                    at: spots[i].at - spots[i].normal * 8e-4,
                    ..spots[i]
                };
                let behind = world.light(&behind, paths / 2, &mut random);
                let green = Vec3::new(0.34, 0.42, 0.16);
                light.sun += behind.sun * green;
                light.soft += behind.soft * green;
            }
            light
        });
        // Too few paths leave grain in the soft light. Blend neighbours that lie in the
        // same surface, ever further apart.
        let closed = self.grid.is_closed();
        for distance in [1isize, 2, 4] {
            lights = parallel(width * height, |i| {
                let (x, y) = ((i % width) as isize, (i / width) as isize);
                let (here, mut sum) = (lights[i], Light::default());
                let mut weights = 0.0;
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        let (mut x, y) = (x + dx * distance, y + dy * distance);
                        if closed {
                            x = x.rem_euclid(width as isize);
                        }
                        if x < 0 || y < 0 || x >= width as isize || y >= height as isize {
                            continue;
                        }
                        let other = y as usize * width + x as usize;
                        let light = lights[other];
                        let alike = spots[i].normal.dot(spots[other].normal).max(0.0).powi(16);
                        let contrast = (light.soft.y - here.soft.y).abs() / (here.soft.y + 0.02);
                        let nearby = [1.0, 0.6, 0.36][(dx.abs() + dy.abs()) as usize];
                        let weight = nearby * alike * (-contrast * 5.0).exp();
                        sum.soft += light.soft * weight;
                        sum.from += light.from * weight;
                        sum.open += light.open * weight;
                        weights += weight;
                    }
                }
                let share = 1.0 / weights;
                Light {
                    sun: here.sun,
                    soft: sum.soft * share,
                    from: sum.from * share,
                    open: sum.open * share,
                }
            });
        }
        lights
    }

    /// The light between the pixels of the light map.
    fn look_up(&self, lights: &[Light], u: f32, v: f32) -> Light {
        let [width, height] = self.light;
        let closed = self.grid.is_closed();
        let (x, y) = (u * width as f32 - 0.5, v * height as f32 - 0.5);
        let mut sum = Light::default();
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (column, row) = (x.floor() as isize + i, y.floor() as isize + j);
            let column = if closed {
                column.rem_euclid(width as isize)
            } else {
                column.clamp(0, width as isize - 1)
            };
            let row = row.clamp(0, height as isize - 1);
            let part = |t: f32, far: isize| if far == 1 { t } else { 1.0 - t };
            let weight = part(x - x.floor(), i) * part(y - y.floor(), j);
            let light = &lights[row as usize * width + column as usize];
            sum.sun += light.sun * weight;
            sum.soft += light.soft * weight;
            sum.from += light.from * weight;
            sum.open += light.open * weight;
        }
        sum
    }
}

struct Pixel {
    light: Vec3,
    color: Vec3,
    normal: [u8; 4],
    roughness: [u8; 4],
    open: u8,
}

fn byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// What shiny things reflect: the empty room, as seen from the middle of the table.
pub fn reflections(room: &World<'_>, paths: u32) -> Environment {
    let (width, height) = (Environment::WIDTH, Environment::HEIGHT);
    let light = parallel(width * height, |i| {
        let towards = Environment::direction(i % width, i / width);
        let mut random = Random::new(i as u64 + 99);
        room.seen(Vec3::new(0.02, 0.07, 0.03), towards, paths, &mut random)
    });
    // `from_fn` gives directions, not pixels, so find the pixel again.
    Environment::from_fn(|d| {
        let x = (d.z.atan2(d.x) / (2.0 * PI) + 0.5) * width as f32;
        let y = d.y.clamp(-1.0, 1.0).acos() / PI * height as f32;
        let c = light[(y as usize).min(height - 1) * width + (x as usize).min(width - 1)];
        Color::linear(c.x, c.y, c.z)
    })
}

/// The sun itself, for glints, and the wall that keeps it out except at the window.
/// All other light is in the light maps.
pub fn add_sun(scene: &mut Scene, brightness: f32) {
    let strongest = light::SUNLIGHT.max_element();
    let color = light::SUNLIGHT / strongest;
    let at = light::SUN.normalize() * 4.0;
    scene.add(
        DirectionalLight::new(Color::linear(color.x, color.y, color.z), strongest * brightness)
            .cast_shadow(true)
            .angular_size(2.0 * light::SUN_RADIUS.atan().to_degrees())
            .baked(true)
            .named("sun")
            .at(at.x, at.y, at.z)
            .looking_at(0.0, 0.0, 0.0),
    );
    let [(bottom, back), (top, front)] = light::WINDOW;
    let (up, along) = ((bottom + top) / 2.0, (back + front) / 2.0);
    let (tall, wide) = (top - bottom, front - back);
    let (margin, bar) = (0.5, light::BAR * 2.0);
    let mut parts = vec![
        (up, back - margin / 2.0, tall + 2.0 * margin, margin),
        (up, front + margin / 2.0, tall + 2.0 * margin, margin),
        (bottom - margin / 2.0, along, margin, wide),
        (top + margin / 2.0, along, margin, wide),
        (up, along, tall, bar),
    ];
    parts.extend([1.0, 2.0].map(|i| (bottom + tall * i / 3.0, along, bar, wide)));
    for (y, z, height, depth) in parts {
        let wall = BoxGeometry::new(0.01, height, depth);
        let material = StandardMaterial::new().color(Color::BLACK);
        scene.add(Mesh::new(wall, material).named("window").at(light::ROOM_MIN.x, y, z));
    }
}
