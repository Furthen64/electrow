//! Shared import pipeline: post-geometry computation, coordinate merging
//! and node-id assignment. Used by the Falstad text and reference-XML
//! importers so both produce identical documents for equivalent files.

use crate::circuit_doc::{CircuitElement, Geometry};
use std::collections::HashMap;

const MAX_COORD: i64 = 1_000_000;

#[derive(Clone, Debug)]
pub(crate) struct PendingRecord {
    pub line: usize,
    pub type_token: String,
    pub element: CircuitElement,
}

#[derive(Clone, Debug)]
pub(crate) struct GeometryFailure {
    pub line: usize,
    pub type_token: String,
    pub reason: String,
}

fn coords_in_range(geometry: &Geometry) -> bool {
    geometry.x1.saturating_abs() <= MAX_COORD
        && geometry.y1.saturating_abs() <= MAX_COORD
        && geometry.x2.saturating_abs() <= MAX_COORD
        && geometry.y2.saturating_abs() <= MAX_COORD
}

fn sign(x: i64) -> i64 {
    if x < 0 {
        -1
    } else if x == 0 {
        0
    } else {
        1
    }
}

// interpPoint2: two points at fraction `f` along a→b, offset perpendicular by ±g.
// Java: gx = b.y-a.y; gy = a.x-b.x; g /= hypot(gx, gy);
//       c.x = floor(a.x*(1-f)+b.x*f + g*gx + .48); c.y = floor(...+g*gy+.48)
fn interp_point2(a: (i64, i64), b: (i64, i64), f: f64, g: f64) -> [(i64, i64); 2] {
    let (gx, gy) = (b.1 - a.1, a.0 - b.0);
    let g_mag = ((gx as f64) * (gx as f64) + (gy as f64) * (gy as f64)).sqrt();
    let g = g / g_mag;
    let ax = a.0 as f64 * (1.0 - f) + b.0 as f64 * f;
    let ay = a.1 as f64 * (1.0 - f) + b.1 as f64 * f;
    let c = (
        (ax + g * gx as f64 + 0.48).floor() as i64,
        (ay + g * gy as f64 + 0.48).floor() as i64,
    );
    let d = (
        (ax - g * gx as f64 + 0.48).floor() as i64,
        (ay - g * gy as f64 + 0.48).floor() as i64,
    );
    [c, d]
}

fn interp_point(a: (i64, i64), b: (i64, i64), f: f64) -> (i64, i64) {
    (
        (a.0 as f64 * (1.0 - f) + b.0 as f64 * f + 0.48).floor() as i64,
        (a.1 as f64 * (1.0 - f) + b.1 as f64 * f + 0.48).floor() as i64,
    )
}

/// BJT posts: base, collector, emitter. Ports TransistorElm::setPoints (FLAG_FLIP = 1).
fn bjt_posts(x1: i64, y1: i64, x2: i64, y2: i64, flags: u32, pnp: i64) -> Vec<(i64, i64)> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let dn = ((dx as f64) * (dx as f64) + (dy as f64) * (dy as f64)).sqrt();
    if dn < 1e-6 {
        return Vec::new();
    }
    let mut dsign = if dy == 0 { sign(dx) } else { sign(dy) };
    if flags & 1 != 0 {
        dsign = -dsign;
    }
    let hs2 = 16 * dsign * pnp;
    let [collector, emitter] = interp_point2((x1, y1), (x2, y2), 1.0, hs2 as f64);
    vec![(x1, y1), collector, emitter]
}

/// MOSFET posts: gate, source, drain. Ports MosfetElm::setPoints (FLAG_FLIP = 8).
fn mosfet_posts(x1: i64, y1: i64, x2: i64, y2: i64, flags: u32) -> Vec<(i64, i64)> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let dn = ((dx as f64) * (dx as f64) + (dy as f64) * (dy as f64)).sqrt();
    if dn < 1e-6 {
        return Vec::new();
    }
    let dsign = if dy == 0 { sign(dx) } else { sign(dy) };
    let mut hs2 = 16 * dsign;
    if flags & 8 != 0 {
        hs2 = -hs2;
    }
    // interpPoint2(point1, point2, src[0], drn[0], 1, -hs2)
    let [source, drain] = interp_point2((x1, y1), (x2, y2), 1.0, -(hs2) as f64);
    vec![(x1, y1), source, drain]
}

fn mosfet_body_posts(x1: i64, y1: i64, x2: i64, y2: i64, flags: u32) -> Vec<(i64, i64)> {
    let posts = mosfet_posts(x1, y1, x2, y2, flags);
    if posts.is_empty() {
        return posts;
    }
    let body = interp_point(posts[1], posts[2], 0.5);
    vec![posts[0], posts[1], posts[2], body]
}

fn transformer_posts(geometry: &Geometry, reverse: bool) -> Vec<(i64, i64)> {
    let vertical = geometry.flags & 8 != 0;
    let flip = if geometry.flags & 16 != 0 { -1.0 } else { 1.0 };
    let dsign = if geometry.y2 == geometry.y1 {
        sign(geometry.x2 - geometry.x1)
    } else {
        sign(geometry.y2 - geometry.y1)
    };
    let first = (geometry.x1, geometry.y1);
    let second = if vertical {
        (geometry.x1, geometry.y2)
    } else {
        (geometry.x2, geometry.y1)
    };
    if first == second {
        return Vec::new();
    }
    let magnitude = if vertical {
        (geometry.x2 - geometry.x1).saturating_abs().max(32)
    } else {
        (geometry.y2 - geometry.y1).saturating_abs().max(32)
    };
    let width = if vertical {
        -magnitude as f64
    } else {
        magnitude as f64
    };
    let offset = -(dsign as f64) * width * flip;
    let mut posts = vec![
        first,
        second,
        interp_point2(first, second, 0.0, offset)[0],
        interp_point2(first, second, 1.0, offset)[0],
    ];
    if reverse {
        posts.swap(1, 3);
    }
    posts
}

fn offset_point(start: (i64, i64), end: (i64, i64), fraction: f64, offset: f64) -> (i64, i64) {
    interp_point2(start, end, fraction, -offset)[0]
}

fn tapped_transformer_posts(geometry: &Geometry) -> Vec<(i64, i64)> {
    let start = (geometry.x1, geometry.y1);
    let end = (geometry.x2, geometry.y2);
    if start == end {
        return Vec::new();
    }
    let flip = if geometry.flags & 1 != 0 { -1.0 } else { 1.0 };
    vec![
        start,
        offset_point(start, end, 0.0, 64.0 * flip),
        end,
        offset_point(start, end, 1.0, 32.0 * flip),
        offset_point(start, end, 1.0, 64.0 * flip),
    ]
}

fn custom_transformer_posts(element: &CircuitElement, geometry: &Geometry) -> Vec<(i64, i64)> {
    let Some(description) = element.winding_description.as_deref() else {
        return Vec::new();
    };
    let Ok(parsed) = crate::models::parse_custom_transformer_description(description) else {
        return Vec::new();
    };
    let start = (geometry.x1, geometry.y1);
    let end = (geometry.x2, geometry.y2);
    if start == end {
        return Vec::new();
    }
    let primary_count = parsed
        .windings
        .iter()
        .take_while(|winding| winding.primary)
        .count();
    let mut points = vec![None; parsed.node_count];
    for primary in [true, false] {
        let group: Vec<_> = parsed
            .windings
            .iter()
            .enumerate()
            .filter(|(_, winding)| winding.primary == primary)
            .collect();
        let height = group.len() as f64 * 32.0
            + group
                .iter()
                .take(group.len().saturating_sub(1))
                .filter(|(index, _)| parsed.separators[*index] == ',')
                .count() as f64
                * 16.0;
        let center_y = if primary { geometry.y1 } else { geometry.y2 };
        let mut cursor = center_y as f64 - height / 2.0;
        let x = if primary { geometry.x1 } else { geometry.x2 };
        for (index, winding) in group {
            points[winding.node_a] = Some((x, (cursor + 0.48).floor() as i64));
            points[winding.node_b] = Some((x, (cursor + 32.0 + 0.48).floor() as i64));
            cursor += if parsed.separators.get(index) == Some(&'+') {
                32.0
            } else {
                48.0
            };
        }
    }
    if primary_count == 0 || points.iter().any(Option::is_none) {
        return Vec::new();
    }
    points.into_iter().flatten().collect()
}

fn post_points(element: &CircuitElement) -> Result<Vec<(i64, i64)>, String> {
    let geometry = element
        .geometry
        .as_ref()
        .ok_or_else(|| "missing geometry".to_string())?;
    if !coords_in_range(geometry) {
        return Err(format!("coordinate outside ±{MAX_COORD}"));
    }
    match element.kind.as_str() {
        "bjt" => {
            let pnp = if element.params.get("pnp").copied().unwrap_or(0.0) == 1.0 {
                -1
            } else {
                1
            };
            let posts = bjt_posts(
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                pnp,
            );
            if posts.is_empty() {
                return Err("zero-length BJT".to_string());
            }
            Ok(posts)
        }
        "mosfet" | "mosfet_body" => {
            let posts = if element.kind == "mosfet_body" {
                mosfet_body_posts(
                    geometry.x1,
                    geometry.y1,
                    geometry.x2,
                    geometry.y2,
                    geometry.flags,
                )
            } else {
                mosfet_posts(
                    geometry.x1,
                    geometry.y1,
                    geometry.x2,
                    geometry.y2,
                    geometry.flags,
                )
            };
            if posts.is_empty() {
                return Err("zero-length MOSFET".to_string());
            }
            Ok(posts)
        }
        "transformer" => {
            let reverse = element
                .params
                .get("reverse_polarity")
                .copied()
                .unwrap_or(0.0)
                == 1.0;
            let posts = transformer_posts(geometry, reverse);
            if posts.is_empty() {
                return Err("zero-length transformer".to_string());
            }
            Ok(posts)
        }
        "tapped_transformer" => {
            let posts = tapped_transformer_posts(geometry);
            if posts.is_empty() {
                return Err("zero-length tapped transformer".to_string());
            }
            Ok(posts)
        }
        "custom_transformer" => {
            let posts = custom_transformer_posts(element, geometry);
            if posts.is_empty() {
                return Err("invalid or zero-length custom transformer".to_string());
            }
            Ok(posts)
        }
        "transmission_line" => {
            let start = (geometry.x1, geometry.y1);
            let end = (geometry.x2, geometry.y2);
            if start == end {
                return Err("zero-length transmission line".to_string());
            }
            let width = element.params.get("width").copied().unwrap_or(32.0);
            if !width.is_finite() || width <= 0.0 || width > 1e6 {
                return Err("invalid transmission-line width".to_string());
            }
            Ok(vec![
                offset_point(start, end, 0.0, width),
                offset_point(start, end, 1.0, width),
                start,
                end,
            ])
        }
        "ground" | "voltage_rail" | "variable_rail" | "clock_source" | "sweep_source"
        | "am_source" | "fm_source" | "noise_source" => {
            if element.kind != "ground" && geometry.x1 == geometry.x2 && geometry.y1 == geometry.y2
            {
                return Err(format!("zero-length {}", element.kind));
            }
            Ok(vec![(geometry.x1, geometry.y1)])
        }
        _ => {
            if geometry.x1 == geometry.x2 && geometry.y1 == geometry.y2 {
                return Err(format!("zero-length {}", element.kind));
            }
            Ok(vec![(geometry.x1, geometry.y1), (geometry.x2, geometry.y2)])
        }
    }
}

fn node_for(
    key: (i64, i64),
    node_ids: &mut HashMap<(i64, i64), String>,
    next_index: &mut usize,
) -> String {
    if let Some(id) = node_ids.get(&key) {
        return id.clone();
    }
    let id = format!("n{}", *next_index);
    *next_index += 1;
    node_ids.insert(key, id.clone());
    id
}

/// Convert element geometry into explicit terminal connectivity by exact
/// endpoint-coordinate matching (ground elements share one reference node;
/// rail sources expose their single output post).
/// Elements whose geometry is degenerate fail as `GeometryFailure` and must
/// be reported as unsupported records, never silently merged.
pub(crate) fn assign_nodes(
    pending: Vec<PendingRecord>,
) -> (Vec<CircuitElement>, Vec<GeometryFailure>) {
    let mut node_ids: HashMap<(i64, i64), String> = HashMap::new();
    let mut next_index = 1usize;
    let mut elements = Vec::new();
    let mut failures = Vec::new();

    // Register ground posts before any other element so endpoints drawn on a
    // ground symbol resolve to the shared reference node regardless of line
    // order. Elements with missing geometry are reported in the main loop.
    for record in &pending {
        if record.element.kind == "ground" {
            if let Ok(posts) = post_points(&record.element) {
                for post in posts {
                    node_ids.insert(post, "gnd".to_string());
                }
            }
        }
    }
    for (index, record) in pending.into_iter().enumerate() {
        let mut element = record.element;
        let posts = match post_points(&element) {
            Ok(posts) => posts,
            Err(reason) => {
                failures.push(GeometryFailure {
                    line: record.line,
                    type_token: record.type_token,
                    reason,
                });
                continue;
            }
        };
        let nodes = match element.kind.as_str() {
            "ground" => vec!["gnd".to_string()],
            _ => posts
                .iter()
                .map(|p| node_for(*p, &mut node_ids, &mut next_index))
                .collect(),
        };
        element.nodes = nodes;
        element.id = format!("e{}", index + 1);
        elements.push(element);
    }
    (elements, failures)
}
