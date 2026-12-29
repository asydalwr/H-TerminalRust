struct Uniforms {
    viewport_size: vec2<f32>,
    _pad: vec2<f32>,
}

@group(0) @binding(0)
var<uniform> u: Uniforms;

@group(1) @binding(0)
var atlas_tex: texture_2d<f32>;

@group(1) @binding(1)
var atlas_sampler: sampler;

@group(2) @binding(0)
var extra_tex: texture_2d<f32>;

@group(2) @binding(1)
var extra_sampler: sampler;

struct QuadInstance {
    @location(0) pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv_pos: vec2<f32>,
    @location(3) uv_size: vec2<f32>,
    @location(4) color: vec4<f32>,
    // mode: 0.0 = solid rect, 1.0 = alpha glyph mask, 2.0 = rgba color glyph,
    //       3.0 = rounded solid rect, 4.0 = extra_tex rgba (logo / background image)
    @location(5) mode: f32,
    @location(6) radius: f32,
}

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) size: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) mode: f32,
    @location(5) radius: f32,
}

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: QuadInstance) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
    );
    let corner = corners[vid];
    let px = inst.pos + corner * inst.size;
    let ndc_x = (px.x / max(u.viewport_size.x, 1.0)) * 2.0 - 1.0;
    let ndc_y = 1.0 - (px.y / max(u.viewport_size.y, 1.0)) * 2.0;

    var out: VsOut;
    out.clip_pos = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.local_pos = corner * inst.size;
    out.size = inst.size;
    out.uv = inst.uv_pos + corner * inst.uv_size;
    out.color = inst.color;
    out.mode = inst.mode;
    out.radius = inst.radius;
    return out;
}

fn rounded_box_sdf(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.mode < 0.5) {
        return in.color;
    }
    if (in.mode < 1.5) {
        let alpha = textureSample(atlas_tex, atlas_sampler, in.uv).r;
        return vec4<f32>(in.color.rgb, in.color.a * alpha);
    }
    if (in.mode < 2.5) {
        let texel = textureSample(atlas_tex, atlas_sampler, in.uv);
        return vec4<f32>(texel.rgb, texel.a * in.color.a);
    }
    if (in.mode < 3.5) {
        let half_size = in.size * 0.5;
        let d = rounded_box_sdf(
            in.local_pos - half_size,
            half_size,
            min(in.radius, min(half_size.x, half_size.y))
        );
        let mask = 1.0 - smoothstep(-0.75, 0.75, d);
        return vec4<f32>(in.color.rgb, in.color.a * mask);
    }
    let img = textureSample(extra_tex, extra_sampler, in.uv);
    return vec4<f32>(img.rgb * in.color.rgb, img.a * in.color.a);
}
