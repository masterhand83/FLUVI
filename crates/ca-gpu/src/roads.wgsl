struct View { origin: vec2<f32>, span: vec2<f32> }
struct Colors { values: array<vec4<f32>, 4> }
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var<uniform> colors: Colors;
struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) across: f32,
    @location(1) half_width: f32,
    @location(2) distance: f32,
    @location(3) @interpolate(flat) role: u32,
}
@vertex fn vs_main(@location(0) point: vec2<f32>, @location(1) across: f32,
    @location(2) half_width: f32, @location(3) distance: f32,
    @location(4) role: u32) -> Vertex {
    var out: Vertex;
    out.position = vec4<f32>((point-view.origin)/view.span*vec2<f32>(2,-2)+vec2<f32>(-1,1),0,1);
    out.across = across;
    out.half_width = half_width;
    out.distance = distance;
    out.role = role;
    return out;
}
// Sparse, deterministic 12 × 12 grain in road space, independent of camera position.
fn pavement(base: vec3<f32>, uv: vec2<f32>, pixel: f32) -> vec3<f32> {
    let grid = max(uv, vec2<f32>(0.0)) * 12.0;
    let cell = vec2<u32>(floor(grid));
    var h = cell.x * 0x9e3779b9u + cell.y * 0x85ebca6bu;
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    let shade = select(0.0, 1.0, (h & 1u) != 0u);
    let edge = 0.5 - abs(fract(grid) - 0.5);
    let coverage = clamp(0.5 + min(edge.x,edge.y) / (pixel * 12.), 0., 1.);
    return mix(base, vec3<f32>(shade), select(0.0, 0.105 * coverage, (h >> 16u) < 5571u));
}

fn chevron(x: f32, y: f32, aa: f32) -> f32 {
    // Horizontal steps in the prototype's 100-unit artwork, scaled to 0.86 cells.
    let left = select(select(-5., -20., y >= 8.), -35., y >= 18.);
    let right = select(select(32., 20., y >= 5.), select(5., -10., y >= 20.), y >= 10.);
    let edge = min(min(x-left, right-x), 30.-y);
    return clamp(0.5 + edge / aa, 0., 1.);
}

@fragment fn fs_main(in: Vertex) -> @location(0) vec4<f32> {
    let aa = max(fwidth(in.across), 0.00001);
    let gap_aa = max(fwidth(in.distance), 0.00001);
    let pixel = length(vec2<f32>(dpdx(in.across), dpdy(in.across)));
    if in.role == 4u {
        let ink = select(1., 0., dot(colors.values[0].rgb, vec3<f32>(0.2126,0.7152,0.0722)) > 0.55);
        let x = in.distance / 0.0086;
        let y = abs(in.across) / 0.0086;
        let width = aa / 0.0086;
        let alpha = 0.5 * (chevron(x, abs(y - width * 0.25), width)
                         + chevron(x, y + width * 0.25, width));
        return vec4<f32>(vec3<f32>(ink), alpha);
    }
    let coverage = 1.0-smoothstep(in.half_width-aa*0.5, in.half_width+aa*0.5, abs(in.across));
    var color = colors.values[in.role].rgb;
    if in.role == 0u && pixel <= 1.0/18.0 {
        color = pavement(color, vec2<f32>(in.distance, in.across + in.half_width), max(pixel, 0.00001));
    }
    if in.role != 2u { return vec4<f32>(color, coverage); }
    let period = select(1.16, 1.5, pixel > 1.0/7.0);
    let paint = select(0.58, 0.9, pixel > 1.0/7.0);
    let phase = abs(fract((in.distance - paint*0.5) / period + 0.5) - 0.5) * period;
    let dash = clamp(0.5 + (paint*0.5 - phase) / gap_aa, 0., 1.);
    return vec4<f32>(color, coverage*dash);
}
