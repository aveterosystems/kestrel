//! What the graphics programs become on Direct3D, checked on every system, since most work here is done on a Mac.

use naga::{
    back::{
        hlsl::{Options, PipelineOptions, ShaderModel, Writer},
        pipeline_constants::process_overrides,
    },
    valid::{Capabilities, ValidationFlags, Validator},
};

fn hlsl(shader: &str) -> String {
    let module = naga::front::wgsl::parse_str(shader).unwrap();
    let info = Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap();
    let (module, info) = process_overrides(&module, &info, None, &Default::default()).unwrap();
    let options = Options {
        shader_model: ShaderModel::V5_1,
        ..Default::default()
    };
    let (mut text, pipeline) = (String::new(), PipelineOptions::default());
    Writer::new(&mut text, &options, &pipeline)
        .write(&module, &info, None)
        .unwrap();
    text
}

/// The matrices of two rows that a program writes into a structure, which naga does by calling a function that gets
/// a copy of the structure and so changes nothing.
fn lost_matrices(shader: &str) -> Vec<String> {
    hlsl(shader)
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("SetMat"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn no_program_loses_a_matrix() {
    let broken = "struct Spot { at: vec2f, shift: mat2x2f }
        @fragment fn main() -> @location(0) vec4f {
            var spot: Spot;
            spot.shift = mat2x2f(1.0, 2.0, 3.0, 4.0);
            return vec4f(spot.shift[0], spot.at);
        }";
    assert_eq!(
        lost_matrices(broken).len(),
        1,
        "naga has changed, so look at whether this is still needed"
    );
    for shader in [crate::flat::SHADER, crate::three::SHADER] {
        assert_eq!(lost_matrices(shader), [""; 0]);
    }
}
