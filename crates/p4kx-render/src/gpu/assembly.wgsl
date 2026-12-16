struct Uniforms {
    view_proj: mat4x4<f32>,
    eye: vec4<f32>,
    key_light: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Uniforms;
@group(1) @binding(0) var base_texture: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) row0: vec4<f32>,
    @location(4) row1: vec4<f32>,
    @location(5) row2: vec4<f32>,
    @location(6) colour: vec4<f32>,
}

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) colour: vec4<f32>,
    @location(4) @interpolate(flat) orientation: f32,
}

fn place(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let local = vec4<f32>(input.position, 1.0);
    let world = vec3<f32>(dot(input.row0, local), dot(input.row1, local), dot(input.row2, local));
    let has_normal = dot(input.normal, input.normal) > 0.25;
    let cofactor_x = cross(input.row1.xyz, input.row2.xyz);
    let cofactor_y = cross(input.row2.xyz, input.row0.xyz);
    let cofactor_z = cross(input.row0.xyz, input.row1.xyz);
    let turned = vec3<f32>(
        dot(cofactor_x, input.normal),
        dot(cofactor_y, input.normal),
        dot(cofactor_z, input.normal),
    );
    let unit = turned / max(length(turned), 1.0e-20);
    output.clip = frame.view_proj * vec4<f32>(world, 1.0);
    output.world = world;
    output.normal = select(vec3<f32>(0.0), unit, has_normal);
    output.uv = input.uv;
    output.colour = input.colour;
    output.orientation = dot(input.row0.xyz, cofactor_x);
    return output;
}

@vertex
fn vs_main(input: VertexInput) -> VertexOutput {
    return place(input);
}

@vertex
fn vs_tinted(input: VertexInput, @location(7) tint: vec4<f32>) -> VertexOutput {
    var output = place(input);
    output.colour = vec4<f32>(input.colour.rgb * tint.rgb, input.colour.a);
    return output;
}

@vertex
fn vs_glass_film(input: VertexInput, @location(7) tint: vec4<f32>) -> VertexOutput {
    var output = place(input);
    output.colour = input.colour * tint;
    return output;
}

fn reflection(direction: vec3<f32>) -> f32 {
    const roughness = 0.5;
    const exponent = 2.0 / (roughness * roughness) - 2.0;
    let key = max(dot(direction, frame.key_light.xyz), 0.0);
    let sky = mix(0.18, 0.42, 0.5 + 0.5 * direction.z);
    return sky + 0.50 * pow(key, exponent);
}

fn shaded_texel(input: VertexOutput, metal: bool, coated: bool) -> vec4<f32> {
    let texel = textureSample(base_texture, base_sampler, input.uv);
    let slope = cross(dpdx(input.world), dpdy(input.world));
    let flat_normal = slope / max(length(slope), 1.0e-20);
    let stored = length(input.normal) > 0.5;
    var normal = select(flat_normal, normalize(input.normal), stored);
    let to_eye = normalize(frame.eye.xyz - input.world);
    if dot(normal, to_eye) < 0.0 {
        normal = -normal;
    }
    let head = max(dot(normal, to_eye), 0.0);
    let direction = reflect(-to_eye, normal);
    let key = max(dot(normal, frame.key_light.xyz), 0.0);
    let sky = mix(0.18, 0.42, 0.5 + 0.5 * normal.z);
    let light = sky + 0.30 * head + 0.50 * key;
    let base = input.colour.rgb * texel.rgb;
    var colour = base * light;
    if metal {
        colour = base * reflection(direction);
    }
    if coated {
        // Opaque paint stores normal-incidence reflectance in the unused alpha channel.
        let weight = input.colour.a;
        colour = mix(colour, vec3<f32>(reflection(direction)), weight);
    }
    colour /= 1.22;
    return vec4<f32>(clamp(colour, vec3<f32>(0.0), vec3<f32>(1.0)), texel.a);
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(shaded_texel(input, false, false).rgb, input.colour.a);
}

fn pane(input: VertexOutput, front: bool, reflective: bool) -> vec4<f32> {
    let colour = shaded_texel(input, reflective, false);
    // A mirrored instance reverses the winding of the pane.
    if front == (input.orientation < 0.0) {
        discard;
    }
    return vec4<f32>(colour.rgb, input.colour.a);
}

@fragment
fn fs_pane(input: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return pane(input, front, false);
}

@fragment
fn fs_tinted_pane(input: VertexOutput, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // The blend constant tints transmitted light, leaving the reflection neutral.
    var neutral = input;
    neutral.colour = vec4<f32>(vec3<f32>(1.0), input.colour.a);
    return pane(neutral, front, true);
}

@fragment
fn fs_blended_texture(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = shaded_texel(input, false, false);
    return vec4<f32>(texel.rgb, input.colour.a * texel.a);
}

@fragment
fn fs_metal(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(shaded_texel(input, true, false).rgb, input.colour.a);
}

@fragment
fn fs_coated(input: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(shaded_texel(input, false, true).rgb, 1.0);
}

@fragment
fn fs_cutout(input: VertexOutput) -> @location(0) vec4<f32> {
    let texel = shaded_texel(input, false, false);
    if texel.a < input.colour.a {
        discard;
    }
    return vec4<f32>(texel.rgb, 1.0);
}
