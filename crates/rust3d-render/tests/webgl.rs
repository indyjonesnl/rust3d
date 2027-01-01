//! Translates every shader to WebGL 2's language, as wgpu does in browsers without WebGPU. It
//! refuses what that language lacks, such as storage buffers.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use naga::{
    back::{glsl, pipeline_constants::process_overrides},
    proc::BoundsCheckPolicies,
    valid::{Capabilities, ValidationFlags, Validator},
};

/// Translates all entry points with every option off, and with every option on. Returns how
/// many there are.
fn translate(source: &str) -> usize {
    let module = naga::front::wgsl::parse_str(source).unwrap();
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    let info = validator.validate(&module).unwrap();
    let options = glsl::Options {
        version: glsl::Version::Embedded { version: 300, is_webgl: true },
        ..Default::default()
    };
    for entry in &module.entry_points {
        for value in [0.0, 1.0] {
            let names = module.overrides.iter().filter_map(|(_, o)| o.name.clone());
            let constants = names.map(|name| (name, value)).collect();
            let entry_point = Some((entry.stage, entry.name.as_str()));
            let (module, info) =
                process_overrides(&module, &info, entry_point, &constants).unwrap();
            let pipeline = glsl::PipelineOptions {
                shader_stage: entry.stage,
                entry_point: entry.name.clone(),
                multiview: None,
            };
            let mut text = String::new();
            let policies = BoundsCheckPolicies::default();
            glsl::Writer::new(&mut text, &module, &info, &options, &pipeline, policies)
                .and_then(|mut writer| writer.write())
                .unwrap_or_else(|error| panic!("{} with {value}: {error}", entry.name));
            assert!(text.starts_with("#version 300 es"), "{}", entry.name);
        }
    }
    module.entry_points.len()
}

#[test]
fn every_shader_works_in_webgl() {
    assert!(translate(include_str!("../src/shader.wgsl")) >= 10);
    assert!(translate(include_str!("../src/film.wgsl")) >= 3);
    assert!(translate(include_str!("../src/occlusion.wgsl")) >= 3);
    assert!(translate(include_str!("../src/lens.wgsl")) >= 3);
    assert!(translate(include_str!("../src/photo.wgsl")) >= 3);
}
