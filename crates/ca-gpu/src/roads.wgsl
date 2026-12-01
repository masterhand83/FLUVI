struct View { origin: vec2<f32>, span: vec2<f32> }
struct Colors { values: array<vec4<f32>, 3> }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> colors: Colors;
struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) across: f32,
    @location(1) half_width: f32,
    @location(2) distance: f32,
    @location(3) @interpolate(flat) role: u32,
    @location(4) @interpolate(flat) dashed: u32,
}
@vertex fn vs_main(@location(0) point: vec2<f32>, @location(1) across: f32,
    @location(2) half_width: f32, @location(3) distance: f32,
    @location(4) role: u32, @location(5) dashed: u32) -> Vertex {
    var out: Vertex;
    out.position = vec4<f32>((point-view.origin)/view.span*vec2<f32>(2,-2)+vec2<f32>(-1,1),0,1);
    out.across = across;
    out.half_width = half_width;
    out.distance = distance;
    out.role = role;
    out.dashed = dashed;
    return out;
}
@fragment fn fs_main(in: Vertex) -> @location(0) vec4<f32> {
    let aa = max(fwidth(in.across), 0.00001);
    let coverage = 1.0-smoothstep(in.half_width-aa*0.5, in.half_width+aa*0.5, abs(in.across));
    let phase = in.distance - floor(in.distance / 1.5) * 1.5;
    let gap_aa = max(fwidth(in.distance), 0.00001);
    let dash = 1.0-smoothstep(0.9-gap_aa*0.5, 0.9+gap_aa*0.5, phase);
    return vec4<f32>(colors.values[in.role].rgb, coverage*select(1.0,dash,in.dashed!=0u));
}
