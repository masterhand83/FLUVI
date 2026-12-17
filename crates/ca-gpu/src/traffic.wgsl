struct WorldView { origin: vec2<f32>, span: vec2<f32> }
struct Tile {
    center: vec2<f32>, axis: vec2<f32>,
    offset: u32, street_type: u32, direction: u32, lane_and_arrow: u32
}
struct HeatLane { offset: u32, length: u32, periodic: u32, padding: u32 }
override HEAT_MODE: bool = false;
override DISRUPTION_ART_SIZE: u32;
@group(0) @binding(0) var<uniform> view: WorldView;
@group(0) @binding(1) var<storage, read> cells: array<u32>;
@group(0) @binding(2) var<storage, read> tiles: array<Tile>;
@group(0) @binding(3) var<storage, read> heat_lanes: array<HeatLane>;
@group(0) @binding(4) var<storage, read> disruption_art: array<u32>;
struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) instance: u32,
    @location(2) @interpolate(flat) heat_colour: vec3<f32>,
    @location(3) @interpolate(flat) appearance: u32,
}
fn heat_colour(tile: Tile) -> vec3<f32> {
    let lane = heat_lanes[tile.lane_and_arrow >> 1u];
    let physical = tile.offset - lane.offset;
    var start = physical - min(physical, 2u);
    let end = min(physical + 3u, lane.length);
    var count = end - start;
    if lane.periodic != 0u {
        start = (physical + lane.length - (2u % lane.length)) % lane.length;
        count = min(5u, lane.length);
    }
    var vehicles = 0u;
    var index = start;
    for (var i = 0u; i < count; i++) {
        let value = cells[lane.offset + index] & 255u;
        vehicles += select(0u, 1u, value >= 1u && value <= 6u);
        index += 1u;
        if index == lane.length { index = 0u; }
    }
    let density = f32(vehicles) / f32(count);
    return vec3<f32>(min(2.0 * density, 1.0), min(2.0 - 2.0 * density, 1.0) * (220.0 / 255.0), 40.0 / 255.0);
}
@vertex
fn vs_main(@builtin(vertex_index) index: u32, @builtin(instance_index) instance: u32) -> Vertex {
    let corners = array<vec2<f32>,6>(
        vec2<f32>(0,0),vec2<f32>(1,0),vec2<f32>(0,1),
        vec2<f32>(0,1),vec2<f32>(1,0),vec2<f32>(1,1));
    let uv = corners[index];
    let tile = tiles[instance];
    let arrow = (tile.lane_and_arrow & 1u) == 1u;
    let size = select(1.0, 1.4, arrow);
    let p = tile.center + tile.axis * (uv.x-0.5) * size
        + vec2<f32>(-tile.axis.y,tile.axis.x) * (uv.y-0.5);
    var out: Vertex;
    out.position = vec4<f32>(((p-view.origin)/view.span) * vec2<f32>(2,-2) + vec2<f32>(-1,1),0,1);
    out.uv = uv;
    out.instance = instance;
    out.heat_colour = vec3<f32>(0);
    out.appearance = 0u;
    if !arrow {
        let packed = cells[tile.offset];
        let value = packed & 255u;
        if value >= 1u && value <= 6u {
            if HEAT_MODE {
                out.heat_colour = heat_colour(tile);
            } else {
                out.appearance = packed >> 16u;
                let tint = vehicle_colour((out.appearance-1u) % 6u + 1u);
                out.heat_colour = round(tint * 255.0) / 255.0;
            }
        }
    }
    return out;
}
fn vehicle_colour(value: u32) -> vec3<f32> {
    switch value {
        case 1u: { return vec3<f32>(0.95,0.18,0.17); }
        case 2u: { return vec3<f32>(1.0,0.65,0.08); }
        case 3u: { return vec3<f32>(0.95,0.9,0.15); }
        case 4u: { return vec3<f32>(0.12,0.85,0.35); }
        case 5u: { return vec3<f32>(0.1,0.6,1.0); }
        case 6u: { return vec3<f32>(0.8,0.25,0.95); }
        default: { return vec3<f32>(0.95); }
    }
}
fn in_box(p: vec2<u32>, left: u32, top: u32, right: u32, bottom: u32) -> bool {
    return p.x >= left && p.x < right && p.y >= top && p.y < bottom;
}

// Pixel prototype: one 20 × 20 grid per cell, with the nose at +X.
// Keep the art procedural so the display needs no textures or extra instances.
fn vehicle_pixel(uv: vec2<f32>, appearance: u32, tint: vec3<f32>, reverse: bool) -> vec4<f32> {
    let grid = min(vec2<u32>(uv * 20.0), vec2<u32>(19u));
    let p = select(grid, vec2<u32>(19u) - grid, reverse);
    let tyre = vec4<f32>(vec3<f32>(9.0 / 255.0), 1);
    let light = vec4<f32>(vec3<f32>(242.0 / 255.0), 1);
    let shine = vec4<f32>(mix(tint, vec3<f32>(1.0), 0.37), 1);

    if appearance <= 6u {
        let body = in_box(p, 3u, 5u, 17u, 15u) || in_box(p, 2u, 6u, 18u, 14u);
        if !body {
            if (p.y == 4u || p.y == 15u) &&
                ((p.x >= 4u && p.x < 7u) || (p.x >= 13u && p.x < 16u)) {
                return tyre;
            }
            return vec4<f32>(0);
        }

        let lamp_row = (p.y >= 6u && p.y < 8u) || (p.y >= 12u && p.y < 14u);
        if lamp_row && p.x == 17u { return light; }
        if lamp_row && p.x == 2u { return vec4<f32>(vec3<f32>(173, 35, 58) / 255.0, 1); }
        if in_box(p, 6u, 8u, 11u, 12u) { return shine; }
        if in_box(p, 5u, 7u, 13u, 13u) || in_box(p, 4u, 8u, 14u, 12u) {
            return vec4<f32>(vec3<f32>(31, 46, 56) / 255.0, 1);
        }
        if in_box(p, 3u, 13u, 17u, 15u) || in_box(p, 15u, 8u, 17u, 12u) {
            return vec4<f32>(tint * 0.68, 1);
        }
        return vec4<f32>(tint, 1);
    }

    if in_box(p, 15u, 9u, 16u, 11u) { return light; }
    if in_box(p, 13u, 7u, 14u, 13u) || in_box(p, 14u, 9u, 15u, 11u) {
        return vec4<f32>(vec3<f32>(183, 198, 206) / 255.0, 1);
    }
    if in_box(p, 10u, 8u, 12u, 9u) { return shine; }
    if in_box(p, 7u, 9u, 10u, 11u) { return vec4<f32>(vec3<f32>(23.0 / 255.0), 1); }
    if in_box(p, 5u, 9u, 16u, 11u) || in_box(p, 7u, 8u, 9u, 12u) ||
        in_box(p, 10u, 8u, 13u, 12u) {
        return vec4<f32>(tint, 1);
    }
    if in_box(p, 2u, 9u, 6u, 11u) || in_box(p, 14u, 9u, 18u, 11u) { return tyre; }
    return vec4<f32>(0);
}
// The brush shelf uses the same unfiltered RGBA art in Disruption ID order.
fn disruption_pixel(mark: u32, uv: vec2<f32>) -> vec4<f32> {
    let p = min(vec2<u32>(uv * f32(DISRUPTION_ART_SIZE)), vec2<u32>(DISRUPTION_ART_SIZE - 1u));
    let row = (mark - 1u) * DISRUPTION_ART_SIZE + p.y;
    return unpack4x8unorm(disruption_art[row * DISRUPTION_ART_SIZE + p.x]);
}
@fragment
fn fs_main(in: Vertex) -> @location(0) vec4<f32> {
    let tile = tiles[in.instance];
    let x = in.uv.x;
    let y = in.uv.y;
    if (tile.lane_and_arrow & 1u) == 1u {
        let dx = (x-0.5)*1.4*select(-1.0,1.0,tile.direction == 1u);
        let dy = abs(y-0.5);
        if !((abs(dx)<0.5 && dy<0.055) ||
             (dx>0.0 && dx<0.5 && abs(dy-(0.5-dx)*0.55)<0.07)) { discard; }
        return vec4<f32>(0.7,0.8,0.9,1);
    }
    var colour = vec3<f32>(0.085,0.10,0.13);
    let packed = cells[tile.offset];
    let value = packed & 255u;
    let mark = (packed >> 8u) & 255u;
    if value == 7u && mark >= 1u && mark <= 6u {
        // Follow the road angle without turning the artwork upside down.
        let upside_down = tile.axis.x < 0.0 || (tile.axis.x == 0.0 && tile.axis.y < 0.0);
        let uv = select(in.uv, vec2<f32>(1.0) - in.uv, upside_down);
        let disruption = disruption_pixel(mark, uv);
        if disruption.a == 0.0 { discard; }
        return disruption;
    }
    if HEAT_MODE && value >= 1u && value <= 6u {
        if abs(x - 0.5) < 0.34 && abs(y - 0.5) < 0.34 {
            colour = in.heat_colour;
        }
        else { discard; }
        return vec4<f32>(colour, 1);
    }
    if value >= 1u && value <= 6u {
        let vehicle = vehicle_pixel(in.uv, in.appearance, in.heat_colour, tile.direction != 1u);
        if vehicle.a == 0.0 { discard; }
        colour = vehicle.rgb;
    } else if value!=0u && x>0.1 && x<0.9 && y>0.16 && y<0.84 {
        colour = vehicle_colour(value);
        if value==7u && abs(x-y)<0.12 {
            colour=vec3<f32>(0.05);
        }
    } else { discard; }
    return vec4<f32>(colour,1);
}
