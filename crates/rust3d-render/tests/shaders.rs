//! Checks that shaders can be translated for WebGL 2, without a browser.

#![allow(clippy::unwrap_used, reason = "tests should fail loudly")]

use naga::{
    ShaderStage,
    back::glsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

/// Translates an entry point to the language of WebGL 2.
fn translate(source: &str, stage: ShaderStage, entry_point: &str) -> String {
    let module = naga::front::wgsl::parse_str(source).unwrap();
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    let info = validator.validate(&module).unwrap();
    let options =
        glsl::Options { version: glsl::Version::new_gles(300), ..glsl::Options::default() };
    let pipeline = glsl::PipelineOptions {
        shader_stage: stage,
        entry_point: entry_point.to_owned(),
        multiview: None,
    };
    let mut output = String::new();
    let policies = naga::proc::BoundsCheckPolicies::default();
    glsl::Writer::new(&mut output, &module, &info, &options, &pipeline, policies)
        .unwrap()
        .write()
        .unwrap();
    output
}

#[test]
fn the_overlay_works_in_webgl() {
    let source = include_str!("../src/overlay.wgsl");
    for (stage, entry_point) in
        [(ShaderStage::Vertex, "vertex"), (ShaderStage::Fragment, "fragment")]
    {
        let translated = translate(source, stage, entry_point);
        assert!(translated.starts_with("#version 300 es"), "{translated}");
        // WebGL 2 has no storage buffers.
        assert!(!translated.contains("buffer "), "{translated}");
    }
}
