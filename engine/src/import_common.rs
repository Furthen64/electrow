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
pub(crate) struct ImportedDiodeModel {
    pub name: String,
    pub flags: u32,
    pub saturation_current_a: f64,
    pub series_resistance_ohm: f64,
    pub emission: f64,
    pub breakdown_v: f64,
    pub forward_current_a: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct ImportedBjtModel {
    pub name: String,
    pub flags: u32,
    pub saturation_current_a: f64,
    pub emission_forward: f64,
    pub emission_reverse: f64,
    pub beta_reverse: f64,
    pub unsupported_fields: bool,
}

impl ImportedBjtModel {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.name.is_empty() || self.name.len() > 128 {
            return Err("model name must contain 1 to 128 bytes".to_string());
        }
        if !self.saturation_current_a.is_finite() || !(1e-30..=1e6).contains(&self.saturation_current_a) {
            return Err("BJT saturation current must be in [1e-30, 1e6] A".to_string());
        }
        for (label, value) in [("forward emission", self.emission_forward), ("reverse emission", self.emission_reverse)] {
            if !value.is_finite() || !(1e-3..=100.0).contains(&value) {
                return Err(format!("BJT {label} coefficient must be in [1e-3, 100]"));
            }
        }
        if !self.beta_reverse.is_finite() || !(1e-3..=1e6).contains(&self.beta_reverse) {
            return Err("BJT reverse beta must be in [1e-3, 1e6]".to_string());
        }
        Ok(())
    }

    pub(crate) fn apply_to(&self, params: &mut std::collections::HashMap<String, f64>) {
        params.insert("is_a".to_string(), self.saturation_current_a);
        params.insert("emission".to_string(), self.emission_forward);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ImportedMosfetModel {
    pub name: String,
    pub flags: u32,
    pub threshold_v: f64,
    pub beta_a_per_v2: f64,
    pub show_bulk: bool,
    pub body_diode: bool,
    pub body_terminal: bool,
    pub unsupported_fields: bool,
}

impl ImportedMosfetModel {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.name.is_empty() || self.name.len() > 128 {
            return Err("model name must contain 1 to 128 bytes".to_string());
        }
        if self.flags & 1 != 0 {
            return Err("JFET model cards cannot be applied to a MOSFET element".to_string());
        }
        if !self.threshold_v.is_finite() || self.threshold_v.abs() > 1e6 {
            return Err("MOSFET threshold must be finite and within ±1e6 V".to_string());
        }
        if !self.beta_a_per_v2.is_finite() || !(1e-12..=1e6).contains(&self.beta_a_per_v2) {
            return Err("MOSFET beta must be in [1e-12, 1e6] A/V²".to_string());
        }
        if self.body_terminal && (!self.show_bulk || !self.body_diode) {
            return Err("MOSFET body terminal requires visible bulk and body-diode model behavior".to_string());
        }
        Ok(())
    }

    pub(crate) fn apply_to(&self, params: &mut std::collections::HashMap<String, f64>) {
        params.insert("vt".to_string(), self.threshold_v);
        params.insert("beta".to_string(), self.beta_a_per_v2);
        params.insert("body_diode".to_string(), if self.show_bulk && self.body_diode { 1.0 } else { 0.0 });
    }
}

impl ImportedDiodeModel {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.name.is_empty() || self.name.len() > 128 {
            return Err("model name must contain 1 to 128 bytes".to_string());
        }
        if !self.saturation_current_a.is_finite()
            || !(1e-30..=1e6).contains(&self.saturation_current_a)
        {
            return Err("saturation current must be in [1e-30, 1e6] A".to_string());
        }
        if !self.series_resistance_ohm.is_finite()
            || !(0.0..=1e9).contains(&self.series_resistance_ohm)
        {
            return Err("series resistance must be in [0, 1e9] ohms".to_string());
        }
        if !self.emission.is_finite() || !(1e-3..=100.0).contains(&self.emission) {
            return Err("emission coefficient must be in [1e-3, 100]".to_string());
        }
        if !self.breakdown_v.is_finite() || !(0.0..=1e6).contains(&self.breakdown_v) {
            return Err("breakdown voltage must be in [0, 1e6] V".to_string());
        }
        if !self.forward_current_a.is_finite()
            || !(0.0..=1e6).contains(&self.forward_current_a)
        {
            return Err("forward-current hint must be in [0, 1e6] A".to_string());
        }
        Ok(())
    }

    pub(crate) fn apply_to(&self, params: &mut std::collections::HashMap<String, f64>) {
        params.insert("is_a".to_string(), self.saturation_current_a);
        params.insert("series_resistance_ohm".to_string(), self.series_resistance_ohm);
        params.insert("emission".to_string(), self.emission);
        params.insert("breakdown_v".to_string(), self.breakdown_v);
    }
}

pub(crate) fn unescape_reference_name(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            result.push(character);
            continue;
        }
        match characters.next() {
            Some('p') => result.push('+'),
            Some('s') => result.push(' '),
            Some('n') => result.push('\n'),
            Some('r') => result.push('\r'),
            Some('q') => result.push('='),
            Some('h') => result.push('#'),
            Some('a') => result.push('&'),
            Some('\\') => result.push('\\'),
            Some(other) => result.push(other),
            None => result.push('\\'),
        }
    }
    result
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

/// SCRElm has endpoint anode/cathode posts and one snapped gate post on a
/// perpendicular lead from the cathode side. Mirrors its setPoints geometry.
fn scr_posts(geometry: &Geometry, grid: i64) -> Vec<(i64, i64)> {
    let (x1, y1) = (geometry.x1, geometry.y1);
    let (mut x2, mut y2) = (geometry.x2, geometry.y2);
    let dx = x2 - x1;
    let dy = y2 - y1;
    let mut length = ((dx as f64).powi(2) + (dy as f64).powi(2)).sqrt();
    let mut dir;
    if dx.abs() > dy.abs() {
        dir = -sign(dx) * sign(dy);
        y2 = y1;
        if geometry.flags & 1 != 0 { length = dx.abs() as f64; }
    } else {
        dir = sign(dy) * sign(dx);
        x2 = x1;
        if geometry.flags & 1 != 0 { length = dy.abs() as f64; }
    }
    if dir == 0 { dir = 1; }
    if length <= 16.0 || grid <= 0 { return Vec::new(); }
    let lead2 = interp_point((x1, y1), (x2, y2), (length + 16.0) / (2.0 * length));
    let lead_len = (length - 16.0) / 2.0;
    let gate_len = grid as f64 + lead_len.rem_euclid(grid as f64);
    if lead_len < gate_len || lead_len <= 0.0 { return Vec::new(); }
    let f = gate_len / lead_len;
    let px = (x2 - lead2.0) as f64;
    let py = (y2 - lead2.1) as f64;
    let perp_x = py;
    let perp_y = -px;
    let norm = (perp_x * perp_x + perp_y * perp_y).sqrt();
    if norm <= 0.0 { return Vec::new(); }
    let gx = (lead2.0 as f64 * (1.0 - f) + x2 as f64 * f + (2 * grid * dir) as f64 * perp_x / norm + 0.48).floor() as i64;
    let gy = (lead2.1 as f64 * (1.0 - f) + y2 as f64 * f + (2 * grid * dir) as f64 * perp_y / norm + 0.48).floor() as i64;
    let snap = |value: i64| ((value as f64 / grid as f64).round() as i64) * grid;
    vec![(x1, y1), (x2, y2), (snap(gx), snap(gy))]
}

fn mosfet_body_posts(x1: i64, y1: i64, x2: i64, y2: i64, flags: u32) -> Vec<(i64, i64)> {
    let posts = mosfet_posts(x1, y1, x2, y2, flags);
    if posts.is_empty() {
        return posts;
    }
    let body = interp_point(posts[1], posts[2], 0.5);
    vec![posts[0], posts[1], posts[2], body]
}

fn transformer_posts(geometry: &Geometry) -> Vec<(i64, i64)> {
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
    let posts = vec![
        first,
        second,
        interp_point2(first, second, 0.0, offset)[0],
        interp_point2(first, second, 1.0, offset)[0],
    ];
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

pub(crate) fn potentiometer_wiper_ratio(position: f64) -> f64 {
    let slider = ((position - 0.005) / 0.0099).round().clamp(0.0, 100.0);
    1.0 - (0.005 + 0.0099 * slider)
}

pub(crate) fn potentiometer_geometry(geometry: &mut Geometry, grid: i64) -> Result<f64, &'static str> {
    if !coords_in_range(geometry) { return Err("potentiometer coordinates out of range"); }
    let dx = geometry.x2 - geometry.x1;
    let dy = geometry.y2 - geometry.y1;
    let horizontal = (dx.abs() > dy.abs()) != (geometry.flags & 2 != 0);
    let (length, mut offset) = if horizontal {
        geometry.y2 = geometry.y1;
        let length = dx.signum() * ((dx.abs() + 2 * grid - 1) / (2 * grid)) * 2 * grid;
        geometry.x2 = geometry.x1 + length;
        (length, if dx < 0 { -dy } else { dy })
    } else {
        geometry.x2 = geometry.x1;
        let length = dy.signum() * ((dy.abs() + 2 * grid - 1) / (2 * grid)) * 2 * grid;
        geometry.y2 = geometry.y1 + length;
        (length, if dy > 0 { -dx } else { dx })
    };
    if length == 0 { return Err("zero-length potentiometer"); }
    if offset == 0 { offset = if geometry.flags & 4 != 0 { grid } else { -grid }; }
    Ok(offset as f64)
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
        "potentiometer" => {
            let start = (geometry.x1, geometry.y1);
            let end = (geometry.x2, geometry.y2);
            if start == end { return Err("zero-length potentiometer".to_string()); }
            let offset = element.params.get("wiper_pin_offset").copied().unwrap_or(0.0);
            let wiper = interp_point2(start, end, 0.5, -offset)[0];
            Ok(vec![start, end, wiper])
        }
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
        "mosfet" | "mosfet_body" | "jfet" => {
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
        "scr" => {
            let posts = scr_posts(geometry, 16);
            if posts.is_empty() {
                return Err("zero-length or too-short SCR geometry".to_string());
            }
            Ok(posts)
        }
        "transformer" => {
            let posts = transformer_posts(geometry);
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

#[cfg(test)]
mod potentiometer_tests {
    use super::*;

    #[test]
    fn loaded_slider_positions_follow_reference_quantization() {
        for (position, ratio) in [(0.0, 0.995), (0.25, 0.7475), (0.5, 0.5), (1.0, 0.005)] {
            assert!((potentiometer_wiper_ratio(position) - ratio).abs() < 1e-12);
        }
    }

    #[test]
    fn grid_rounding_orientation_and_offset_flags_preserve_reference_posts() {
        for (x2, y2, flags, grid, end, expected_wiper) in [
            (100, 0, 0, 16, (128, 0), (64, -16)),
            (100, 0, 4, 16, (128, 0), (64, 16)),
            (100, 0, 0, 8, (112, 0), (56, -8)),
            (-100, 0, 0, 16, (-128, 0), (-64, 16)),
            (0, 100, 0, 16, (0, 128), (16, 64)),
            (0, -100, 0, 16, (0, -128), (-16, -64)),
            (128, 32, 0, 16, (128, 0), (64, 32)),
            (32, 128, 0, 16, (0, 128), (32, 64)),
            (100, 32, 2, 16, (0, 32), (100, 16)),
        ] {
            let mut geometry = Geometry { x1: 0, y1: 0, x2, y2, flags };
            let offset = potentiometer_geometry(&mut geometry, grid).unwrap();
            assert_eq!((geometry.x2, geometry.y2), end);
            let element = CircuitElement {
                id: "pot".to_string(), kind: "potentiometer".to_string(), nodes: vec![],
                params: HashMap::from([("wiper_pin_offset".to_string(), offset)]),
                geometry: Some(geometry), winding_description: None, relay_id: None,
            };
            assert_eq!(post_points(&element).unwrap()[2], expected_wiper);
        }
    }
}
