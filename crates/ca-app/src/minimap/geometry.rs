//! Resolution-dependent road centerlines for the minimap.
use ca_core::bezier::BezierCurve;
use ca_core::geometry::StraightRoad;
use ca_core::map_json::{MapDocument, StreetPlacement};
use ca_core::streets::RoundaboutDraft;

const DISPLAY_ERROR_PIXELS: f64 = 0.5;
const PADDING: f32 = 0.75;

pub(super) fn tolerance_for_density(pixels_per_world: f64) -> f64 {
    if pixels_per_world.is_finite() && pixels_per_world > 0. {
        DISPLAY_ERROR_PIXELS / pixels_per_world
    } else {
        0.
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GeometryStats {
    /// Retained centerline points across every road lane.
    pub retained_endpoints: usize,
    /// Peak temporary centerline points held while resolving a road.
    pub temporary_endpoints: usize,
}

#[derive(Clone, Copy)]
struct Bounds {
    minimum: [f32; 2],
    maximum: [f32; 2],
}

impl Bounds {
    fn empty() -> Self {
        Self {
            minimum: [f32::INFINITY; 2],
            maximum: [f32::NEG_INFINITY; 2],
        }
    }

    fn include(&mut self, point: [f32; 2]) {
        for (i, value) in point.into_iter().enumerate() {
            self.minimum[i] = self.minimum[i].min(value - PADDING);
            self.maximum[i] = self.maximum[i].max(value + PADDING);
        }
    }
}

pub(super) struct Geometry {
    pub(super) minimum: [f32; 2],
    pub(super) maximum: [f32; 2],
    fixed: Vec<Vec<[f32; 2]>>,
    sources: Vec<Source>,
    tolerance: Option<f64>,
    temporary_endpoints: usize,
}

enum Kind {
    Diagonal(StraightRoad, f64),
    Ring(StreetPlacement),
    Bezier(BezierCurve),
    Legacy(StreetPlacement),
}

struct Source {
    kind: Kind,
    lanes: usize,
    length: usize,
    shift: [f32; 2],
    paths: Vec<Vec<[f32; 2]>>,
}

impl Geometry {
    pub(super) fn new(minimum: [f32; 2], maximum: [f32; 2]) -> Self {
        Self {
            minimum,
            maximum,
            fixed: Vec::new(),
            sources: Vec::new(),
            tolerance: None,
            temporary_endpoints: 0,
        }
    }

    pub(super) fn invalidate(&mut self) {
        self.fixed.clear();
        self.sources.clear();
        self.tolerance = None;
        self.temporary_endpoints = 0;
    }

    pub(super) fn build(document: &MapDocument, shift: [f32; 2]) -> Self {
        let mut geometry = Self::new([0.; 2], [1.; 2]);
        let mut bounds = Bounds::empty();
        for (road, model) in document.layout().iter().zip(document.model().streets()) {
            let lanes = model.config().carriles;
            let length = model.config().tamano;
            if lanes == 0 || length == 0 {
                continue;
            }
            let mut paths = Vec::new();
            let kind = if let Some(curve) = &road.bezier {
                for lane in 0..lanes {
                    for index in 0..length {
                        let point = curve.cell(lane, lanes, index).0;
                        bounds.include(shifted(point, shift));
                    }
                }
                Kind::Bezier(curve.clone())
            } else if let Some(ring) = road.roundabout {
                include_ring(
                    road,
                    ring,
                    lanes,
                    length,
                    shift,
                    &mut bounds,
                    &mut geometry.temporary_endpoints,
                );
                Kind::Ring(road.clone())
            } else if road.legacy_vertices().is_some() {
                let cells = road.cells(lanes, length);
                geometry.temporary_endpoints = geometry.temporary_endpoints.max(2 * lanes * length);
                for lane in &cells.centers {
                    for &point in lane {
                        bounds.include(shifted(point, shift));
                    }
                }
                Kind::Legacy(road.clone())
            } else {
                let line = road.straight_road().expect("constant heading");
                let mut diagonal = false;
                for lane in 0..lanes {
                    let first = shifted(line.center(lane, 0), shift);
                    bounds.include(first);
                    if length > 1 {
                        let last = shifted(line.center(lane, length - 1), shift);
                        bounds.include(last);
                        diagonal |= length > 2 && first[0] != last[0] && first[1] != last[1];
                        geometry.fixed.push(vec![first, last]);
                    } else {
                        geometry.fixed.push(vec![first]);
                    }
                }
                if !diagonal {
                    continue;
                }
                // Rounding the centers and then adding the shift can make a
                // diagonal non-collinear. Keep its compact definition for zoom.
                paths = geometry.fixed.split_off(geometry.fixed.len() - lanes);
                let error = rounding_bound(road.origin, length + lanes, shift);
                Kind::Diagonal(line, error)
            };
            geometry.sources.push(Source {
                kind,
                lanes,
                length,
                shift,
                paths,
            });
        }
        if geometry.is_empty() {
            geometry.minimum = [0.; 2];
            geometry.maximum = [1.; 2];
        } else {
            geometry.minimum = bounds.minimum;
            geometry.maximum = bounds.maximum;
        }
        geometry
    }

    pub(super) fn is_empty(&self) -> bool {
        self.fixed.is_empty() && self.sources.is_empty()
    }

    pub(super) fn needs_refinement(&self, tolerance: f64) -> bool {
        !self.sources.is_empty() && self.tolerance.is_none_or(|current| current > tolerance)
    }

    pub(super) fn ensure(&mut self, tolerance: f64) -> bool {
        if self.tolerance == Some(tolerance) {
            return false;
        }
        self.tolerance = Some(tolerance);
        if self.sources.is_empty() {
            return false;
        }
        let mut temporary = self.temporary_endpoints;
        for source in &mut self.sources {
            if let Kind::Diagonal(_, error) = source.kind
                && error <= tolerance
                && source.paths.iter().all(|path| path.len() == 2)
            {
                continue;
            }
            source.paths.clear();
            let (paths, peak) = match &source.kind {
                Kind::Diagonal(line, error) => {
                    let length = source.length;
                    let sample = *error > tolerance;
                    let paths = (0..source.lanes)
                        .map(|lane| {
                            let point = |i| shifted(line.center(lane, i), source.shift);
                            if sample {
                                let raw: Vec<_> = (0..length).map(point).collect();
                                simplify(&raw, tolerance)
                            } else {
                                vec![point(0), point(length - 1)]
                            }
                        })
                        .collect();
                    (paths, if sample { length } else { 0 })
                }
                Kind::Ring(placement) => (
                    ring_paths(
                        placement,
                        source.lanes,
                        source.length,
                        source.shift,
                        tolerance,
                    ),
                    0,
                ),
                Kind::Bezier(curve) => (
                    bezier_paths(curve, source.lanes, source.length, source.shift, tolerance),
                    source.length,
                ),
                Kind::Legacy(placement) => legacy_paths(
                    placement,
                    source.lanes,
                    source.length,
                    source.shift,
                    tolerance,
                ),
            };
            temporary = temporary.max(peak);
            source.paths = paths;
        }
        self.temporary_endpoints = temporary;
        true
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &Vec<[f32; 2]>> {
        self.fixed
            .iter()
            .chain(self.sources.iter().flat_map(|source| source.paths.iter()))
    }

    pub(super) fn stats(&self) -> GeometryStats {
        GeometryStats {
            retained_endpoints: self.paths().map(Vec::len).sum(),
            temporary_endpoints: self.temporary_endpoints,
        }
    }
}

// Allow one rounding at the cell center and one after translation, for
// both the sample and its chord, on both axes.
fn rounding_bound(origin: [f64; 2], span: usize, shift: [f32; 2]) -> f64 {
    let magnitude = origin[0].abs().max(origin[1].abs()) + span as f64;
    let translation = f64::from(shift[0].abs().max(shift[1].abs()));
    2. * f64::from(f32::EPSILON) * (2. * magnitude + translation)
}

fn shift_point(
    road: &StreetPlacement,
    lane: usize,
    lanes: usize,
    length: usize,
    index: usize,
    shift: [f32; 2],
) -> [f32; 2] {
    let point = road
        .cell_center(lane, lanes, length, index)
        .unwrap_or([0.; 2]);
    shifted(point, shift)
}

fn shifted(point: [f32; 2], shift: [f32; 2]) -> [f32; 2] {
    [point[0] + shift[0], point[1] + shift[1]]
}

fn include_ring(
    road: &StreetPlacement,
    ring: RoundaboutDraft,
    lanes: usize,
    length: usize,
    shift: [f32; 2],
    bounds: &mut Bounds,
    temporary: &mut usize,
) {
    if length < 3 || lanes == 0 || !ring.inner_radius.is_finite() || ring.inner_radius <= 0. {
        *temporary = (*temporary).max(lanes * length);
        for lane in 0..lanes {
            for index in 0..length {
                let point = shift_point(road, lane, lanes, length, index, shift);
                bounds.include(point);
            }
        }
        return;
    }
    let outer = lanes - 1;
    let start = ring.start_angle.to_radians();
    let step = std::f64::consts::TAU / length as f64;
    for target in [
        0.,
        std::f64::consts::PI,
        std::f64::consts::FRAC_PI_2,
        -std::f64::consts::FRAC_PI_2,
    ] {
        let position = (target - start) / step - 0.5;
        let base = position.floor() as i64;
        for offset in [0, 1] {
            let index = (base + offset).rem_euclid(length as i64) as usize;
            let point = shift_point(road, outer, lanes, length, index, shift);
            bounds.include(point);
        }
    }
}

fn ring_paths(
    placement: &StreetPlacement,
    lanes: usize,
    length: usize,
    shift: [f32; 2],
    tolerance: f64,
) -> Vec<Vec<[f32; 2]>> {
    let Some(ring) = placement.roundabout else {
        return Vec::new();
    };
    let mut paths = Vec::with_capacity(lanes);
    for lane in 0..lanes {
        let radius = ring.inner_radius + lane as f64 + 0.5;
        let rounding = rounding_bound(ring.center, radius.ceil() as usize, shift);
        let step = ring_step(radius, length, tolerance - rounding);
        if length == 0 {
            continue;
        }
        let first = shift_point(placement, lane, lanes, length, 0, shift);
        if length == 1 {
            paths.push(vec![first]);
            continue;
        }
        let mut path = Vec::with_capacity((length.div_ceil(step)).max(1) + 1);
        path.push(first);
        let mut index = step;
        while index < length {
            path.push(shift_point(placement, lane, lanes, length, index, shift));
            index += step;
        }
        path.push(first);
        paths.push(path);
    }
    paths
}

fn ring_step(radius: f64, length: usize, tolerance: f64) -> usize {
    if length < 3
        || !tolerance.is_finite()
        || tolerance <= 0.
        || !radius.is_finite()
        || radius <= 0.
    {
        return 1;
    }
    let ratio = tolerance / radius;
    let needed = if ratio >= 1. {
        3
    } else {
        (std::f64::consts::PI / (1. - ratio).acos()).ceil() as usize
    };
    let needed = needed.clamp(3, length);
    (length / needed).max(1)
}

fn bezier_paths(
    curve: &BezierCurve,
    lanes: usize,
    length: usize,
    shift: [f32; 2],
    tolerance: f64,
) -> Vec<Vec<[f32; 2]>> {
    let mut paths = Vec::with_capacity(lanes);
    for lane in 0..lanes {
        let mut raw = Vec::with_capacity(length);
        for index in 0..length {
            let center = curve.cell(lane, lanes, index).0;
            raw.push(shifted(center, shift));
        }
        paths.push(simplify(&raw, tolerance));
    }
    paths
}

fn legacy_paths(
    placement: &StreetPlacement,
    lanes: usize,
    length: usize,
    shift: [f32; 2],
    tolerance: f64,
) -> (Vec<Vec<[f32; 2]>>, usize) {
    let mut cells = placement.cells(lanes, length);
    let mut paths = Vec::with_capacity(lanes);
    for lane in 0..lanes {
        for point in &mut cells.centers[lane] {
            *point = shifted(*point, shift);
        }
        paths.push(simplify(&cells.centers[lane], tolerance));
    }
    (paths, 2 * lanes * length)
}

fn simplify(points: &[[f32; 2]], tolerance: f64) -> Vec<[f32; 2]> {
    if points.len() <= 2
        || !tolerance.is_finite()
        || tolerance < 0.
        || points.iter().flatten().any(|value| !value.is_finite())
    {
        return points.to_vec();
    }
    let last = points.len() - 1;
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[last] = true;
    let tolerance_sq = tolerance * tolerance;
    let mut stack = vec![(0usize, last)];
    while let Some((start, end)) = stack.pop() {
        if end <= start + 1 {
            continue;
        }
        let a = points[start];
        let b = points[end];
        let mut max_distance = -1.;
        let mut max_index = start;
        for (offset, point) in points[start + 1..end].iter().enumerate() {
            let distance = distance_sq(*point, a, b);
            if distance > max_distance {
                max_distance = distance;
                max_index = start + 1 + offset;
            }
        }
        if max_distance > tolerance_sq {
            keep[max_index] = true;
            stack.push((start, max_index));
            stack.push((max_index, end));
        }
    }
    let mut out = Vec::with_capacity(keep.iter().filter(|&&kept| kept).count());
    for (point, kept) in points.iter().zip(keep) {
        if kept {
            out.push(*point);
        }
    }
    out
}

fn distance_sq(point: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f64 {
    let (px, py) = (f64::from(point[0]), f64::from(point[1]));
    let (ax, ay) = (f64::from(a[0]), f64::from(a[1]));
    let (bx, by) = (f64::from(b[0]), f64::from(b[1]));
    let (dx, dy) = (bx - ax, by - ay);
    let length_sq = dx * dx + dy * dy;
    let t = if length_sq > 0. {
        (((px - ax) * dx + (py - ay) * dy) / length_sq).clamp(0., 1.)
    } else {
        0.
    };
    let (ex, ey) = (px - (ax + dx * t), py - (ay + dy * t));
    ex * ex + ey * ey
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: [f64; 2] = [200., 130.];

    fn parse(json: &str) -> MapDocument {
        MapDocument::parse(json).expect("valid fixture")
    }

    fn bezier(
        controls: &[(f64, f64)],
        end: (f64, f64),
        lanes: usize,
        length: usize,
    ) -> MapDocument {
        let controls: Vec<_> = controls
            .iter()
            .map(|(x, y)| serde_json::json!({"x": x * 5., "y": y * 5.}))
            .collect();
        let json = serde_json::json!({"calles":[{
            "nombre":"Curve", "tipo":"conexion", "tamano":length, "carriles":lanes,
            "esCurva":true, "bezierGeometry":true, "vertices":[], "angulo":0,
            "x":0, "y":0, "endX":end.0 * 5., "endY":end.1 * 5.,
            "bezierControls":controls,
            "bezierSegments":[{"controls":controls,"end":{"x":end.0 * 5.,"y":end.1 * 5.}}]
        }]});
        parse(&json.to_string())
    }

    fn fixtures() -> Vec<(&'static str, MapDocument, [f32; 2])> {
        vec![
            (
                "tight curve",
                bezier(&[(20., 0.), (20., 10.)], (0., 10.), 1, 1),
                [0., 0.],
            ),
            (
                "inflection",
                bezier(&[(10., 20.), (20., -20.)], (30., 0.), 1, 1),
                [0., 0.],
            ),
            (
                "shifted lanes",
                bezier(&[(15., 5.)], (30., 0.), 3, 1),
                [7.25, -3.5],
            ),
            (
                "roundabout",
                parse(
                    r#"{"calles":[{"nombre":"Ring","tipo":"conexion","tamano":16,
                    "carriles":2,"geometryType":"roundabout","innerRadius":10,
                    "startAngle":37,"x":200,"y":100}]}"#,
                ),
                [11.5, -6.25],
            ),
            (
                "large roundabout",
                parse(
                    r#"{"calles":[{"nombre":"BigRing","tipo":"conexion","tamano":129,
                    "carriles":2,"geometryType":"roundabout","innerRadius":100,
                    "startAngle":12,"x":200,"y":100}]}"#,
                ),
                [-8., 3.],
            ),
            (
                "large-coordinate diagonal",
                parse(
                    r#"{"calles":[{"nombre":"Diagonal","tipo":"conexion","tamano":3,
                    "carriles":1,"x":655360,"y":0,"angulo":-45}]}"#,
                ),
                [0., 0.],
            ),
            (
                "short road",
                parse(
                    r#"{"calles":[{"nombre":"Short","tipo":"conexion","tamano":2,
                    "carriles":3,"x":0,"y":0}]}"#,
                ),
                [-4.5, 2.75],
            ),
            (
                "single cell",
                parse(
                    r#"{"calles":[{"nombre":"Dot","tipo":"conexion","tamano":1,
                    "carriles":1,"x":50,"y":50}]}"#,
                ),
                [1.5, -2.5],
            ),
            (
                "legacy curve",
                parse(
                    r#"{"calles":[{"nombre":"Legacy","tipo":"conexion","tamano":21,
                    "carriles":1,"esCurva":true,"vertices":[
                    {"indiceCelda":0,"anguloOffset":0},
                    {"indiceCelda":10,"anguloOffset":90},
                    {"indiceCelda":20,"anguloOffset":0}]}]}"#,
                ),
                [3., 4.],
            ),
        ]
    }

    fn reference(
        document: &MapDocument,
        shift: [f32; 2],
    ) -> (Vec<Vec<[f32; 2]>>, [f32; 2], [f32; 2]) {
        let mut paths = Vec::new();
        let mut minimum = [f32::INFINITY; 2];
        let mut maximum = [f32::NEG_INFINITY; 2];
        for (road, model) in document.layout().iter().zip(document.model().streets()) {
            let config = model.config();
            let cells = road.cells(config.carriles, config.tamano);
            for lane in cells.centers {
                let mut path: Vec<[f32; 2]> = lane
                    .into_iter()
                    .map(|point| [point[0] + shift[0], point[1] + shift[1]])
                    .collect();
                for point in &path {
                    for (i, value) in point.iter().enumerate() {
                        minimum[i] = minimum[i].min(value - 0.75);
                        maximum[i] = maximum[i].max(value + 0.75);
                    }
                }
                if road.roundabout.is_some() {
                    path.push(path[0]);
                }
                paths.push(path);
            }
        }
        (paths, minimum, maximum)
    }

    fn distance_to_polyline(point: [f64; 2], path: &[[f32; 2]]) -> f64 {
        let [x, y] = point;
        if path.len() == 1 {
            return (x - f64::from(path[0][0])).hypot(y - f64::from(path[0][1]));
        }
        // Independent oracle: use the triangle altitude for an interior foot.
        path.windows(2)
            .map(|pair| {
                let [ax, ay] = pair[0].map(f64::from);
                let [bx, by] = pair[1].map(f64::from);
                let (dx, dy) = (bx - ax, by - ay);
                if (x - ax) * dx + (y - ay) * dy <= 0. {
                    (x - ax).hypot(y - ay)
                } else if (x - bx) * dx + (y - by) * dy >= 0. {
                    (x - bx).hypot(y - by)
                } else {
                    ((x - ax) * dy - (y - ay) * dx).abs() / dx.hypot(dy)
                }
            })
            .fold(f64::INFINITY, f64::min)
    }

    fn polyline_distance(from: &[[f32; 2]], to: &[[f32; 2]]) -> f64 {
        if from.len() == 1 {
            return distance_to_polyline(from[0].map(f64::from), to);
        }
        let mut maximum: f64 = 0.;
        for pair in from.windows(2) {
            for step in 0..=32 {
                let t = f64::from(step) / 32.;
                let point = std::array::from_fn(|i| {
                    f64::from(pair[0][i]) * (1. - t) + f64::from(pair[1][i]) * t
                });
                maximum = maximum.max(distance_to_polyline(point, to));
            }
        }
        maximum
    }

    fn directions(a: &[[f32; 2]], b: &[[f32; 2]]) -> f64 {
        polyline_distance(a, b).max(polyline_distance(b, a))
    }

    #[test]
    fn ring_bounds_match_full_cells_across_phases() {
        for inner in [0.01_f64, 0.1, 2., 20.] {
            let cells = (std::f64::consts::TAU * (inner + 0.5)).round() as usize;
            for start in [0., 1., 17., 45., 89., 123., 180., 271., 359.9] {
                for lanes in [1, 3] {
                    let json = serde_json::json!({"calles":[{
                        "nombre":"Ring","tipo":"conexion","tamano":cells,"carriles":lanes,
                        "geometryType":"roundabout","innerRadius":inner * 5.,
                        "startAngle":start,"x":-75.,"y":130.
                    }]});
                    let document = parse(&json.to_string());
                    let shift = [-3.25, 8.5];
                    let (_, minimum, maximum) = reference(&document, shift);
                    let geometry = Geometry::build(&document, shift);
                    assert_eq!(geometry.minimum, minimum, "{inner} {start} {lanes}");
                    assert_eq!(geometry.maximum, maximum, "{inner} {start} {lanes}");
                }
            }
        }
    }

    #[test]
    fn simplified_paths_match_full_cells_at_multiple_densities() {
        let mut worst = 0_f64;
        let mut worst_case = "";
        for (name, document, shift) in fixtures() {
            let (reference, minimum, maximum) = reference(&document, shift);
            let mut geometry = Geometry::build(&document, shift);
            assert_eq!(geometry.minimum, minimum, "{name} minimum");
            assert_eq!(geometry.maximum, maximum, "{name} maximum");
            assert!(
                !geometry.fixed.is_empty() || !geometry.sources.is_empty(),
                "{name}"
            );
            let extent = [
                f64::from(maximum[0] - minimum[0]),
                f64::from(maximum[1] - minimum[1]),
            ];
            let logical = (RECT[0] / extent[0]).min(RECT[1] / extent[1]);
            let mut counts = Vec::new();
            for ppp in [0.5, 1., 1.5, 2., 3.] {
                let density = logical * ppp;
                geometry.ensure(tolerance_for_density(density));
                let actual: Vec<&Vec<[f32; 2]>> = geometry.paths().collect();
                assert_eq!(actual.len(), reference.len(), "{name} lanes");
                let mut largest = 0_f64;
                for (lane, (actual, reference)) in actual.iter().zip(&reference).enumerate() {
                    let actual: &Vec<[f32; 2]> = actual;
                    assert!(!actual.is_empty(), "{name} lane {lane}");
                    assert_eq!(actual[0], reference[0], "{name} start ppp {ppp}");
                    assert_eq!(
                        actual[actual.len() - 1],
                        reference[reference.len() - 1],
                        "{name} end ppp {ppp}"
                    );
                    assert!(actual.len() <= reference.len(), "{name} retained");
                    let deviation = directions(actual, reference);
                    largest = largest.max(deviation * density);
                }
                counts.push(actual.iter().map(|path| path.len()).sum::<usize>());
                if largest > worst {
                    worst = largest;
                    worst_case = name;
                }
                assert!(largest <= 0.5, "{name} ppp {ppp}: {largest} px");
                if name.contains("roundabout") {
                    assert!(
                        counts.windows(2).all(|pair| pair[1] >= pair[0]),
                        "roundabout segments shrink with lower density: {counts:?}"
                    );
                }
            }
            println!("{name}: endpoints by scale {counts:?}");
        }
        println!("maximum display deviation {worst} px at {worst_case}");
    }
}
