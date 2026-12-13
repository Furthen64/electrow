//! Shared import pipeline: post-geometry computation, coordinate merging
//! and node-id assignment. Used by the Falstad text and reference-XML
//! importers so both produce identical documents for equivalent files.

use crate::circuit_doc::{CircuitElement, Geometry};
use std::collections::{HashMap, HashSet};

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
        if !self.saturation_current_a.is_finite()
            || !(1e-30..=1e6).contains(&self.saturation_current_a)
        {
            return Err("BJT saturation current must be in [1e-30, 1e6] A".to_string());
        }
        for (label, value) in [
            ("forward emission", self.emission_forward),
            ("reverse emission", self.emission_reverse),
        ] {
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
            return Err(
                "MOSFET body terminal requires visible bulk and body-diode model behavior"
                    .to_string(),
            );
        }
        Ok(())
    }

    pub(crate) fn apply_to(&self, params: &mut std::collections::HashMap<String, f64>) {
        params.insert("vt".to_string(), self.threshold_v);
        params.insert("beta".to_string(), self.beta_a_per_v2);
        params.insert(
            "body_diode".to_string(),
            if self.show_bulk && self.body_diode {
                1.0
            } else {
                0.0
            },
        );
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
        if !self.forward_current_a.is_finite() || !(0.0..=1e6).contains(&self.forward_current_a) {
            return Err("forward-current hint must be in [0, 1e6] A".to_string());
        }
        Ok(())
    }

    pub(crate) fn apply_to(&self, params: &mut std::collections::HashMap<String, f64>) {
        params.insert("is_a".to_string(), self.saturation_current_a);
        params.insert(
            "series_resistance_ohm".to_string(),
            self.series_resistance_ohm,
        );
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
        if geometry.flags & 1 != 0 {
            length = dx.abs() as f64;
        }
    } else {
        dir = sign(dy) * sign(dx);
        x2 = x1;
        if geometry.flags & 1 != 0 {
            length = dy.abs() as f64;
        }
    }
    if dir == 0 {
        dir = 1;
    }
    if length <= 16.0 || grid <= 0 {
        return Vec::new();
    }
    let lead2 = interp_point((x1, y1), (x2, y2), (length + 16.0) / (2.0 * length));
    let lead_len = (length - 16.0) / 2.0;
    let gate_len = grid as f64 + lead_len.rem_euclid(grid as f64);
    if lead_len < gate_len || lead_len <= 0.0 {
        return Vec::new();
    }
    let f = gate_len / lead_len;
    let px = (x2 - lead2.0) as f64;
    let py = (y2 - lead2.1) as f64;
    let perp_x = py;
    let perp_y = -px;
    let norm = (perp_x * perp_x + perp_y * perp_y).sqrt();
    if norm <= 0.0 {
        return Vec::new();
    }
    let gx = (lead2.0 as f64 * (1.0 - f)
        + x2 as f64 * f
        + (2 * grid * dir) as f64 * perp_x / norm
        + 0.48)
        .floor() as i64;
    let gy = (lead2.1 as f64 * (1.0 - f)
        + y2 as f64 * f
        + (2 * grid * dir) as f64 * perp_y / norm
        + 0.48)
        .floor() as i64;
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

pub(crate) fn potentiometer_geometry(
    geometry: &mut Geometry,
    grid: i64,
) -> Result<f64, &'static str> {
    if !coords_in_range(geometry) {
        return Err("potentiometer coordinates out of range");
    }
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
    if length == 0 {
        return Err("zero-length potentiometer");
    }
    if offset == 0 {
        offset = if geometry.flags & 4 != 0 { grid } else { -grid };
    }
    Ok(offset as f64)
}

pub(crate) const CONTROLLED_CHIP_FLIP_FLAGS: u32 = (1 << 10) | (1 << 11) | (1 << 12);
const GRID_PINS: u32 = 1 << 16;

/// CircuitJS uses its own pin spacing. Bridge displaced pins back to their
/// Electrow grid positions with short wires in the exported schematic.
pub(crate) fn element_for_circuitjs(
    element: &CircuitElement,
) -> Option<(CircuitElement, Vec<Geometry>)> {
    let geometry = element.geometry.as_ref()?;
    if geometry.flags & GRID_PINS == 0 {
        return None;
    }
    let mut chip = element.clone();
    chip.geometry = Some(Geometry {
        flags: geometry.flags & !GRID_PINS,
        ..geometry.clone()
    });
    let mut posts = post_points(&chip).ok()?;
    let hidden_control = matches!(chip.kind.as_str(), "analog_switch_spst" | "analog_switch_spdt");
    if hidden_control {
        let control = posts.pop()?;
        // Electrow exposes the control reference as a pin while CircuitJS
        // grounds it internally. Reserve its grid location during placement.
        posts.insert(0, control);
        let reference = if geometry.y1 == geometry.y2 {
            (control.0 + 16, control.1)
        } else {
            (control.0, control.1 + 16)
        };
        posts.insert(1, reference);
    }
    let leads = posts
        .iter()
        .copied()
        .zip(grid_posts(&posts))
        .enumerate()
        .filter_map(|(index, ((x1, y1), (x2, y2)))| {
            if hidden_control && index == 1 {
                return None;
            }
            ((x1, y1) != (x2, y2)).then_some(Geometry {
                x1,
                y1,
                x2,
                y2,
                flags: 0,
            })
        })
        .collect();
    Some((chip, leads))
}

fn grid_posts(posts: &[(i64, i64)]) -> Vec<(i64, i64)> {
    // Match the schematic editor's terminal assignment, including ties.
    const GRID: i64 = 20;
    let snap = |value: i64| (value + GRID / 2).div_euclid(GRID) * GRID;
    let mut locations: HashMap<_, _> = posts
        .iter()
        .copied()
        .filter(|&(x, y)| x % GRID == 0 && y % GRID == 0)
        .map(|point| (point, point))
        .collect();
    let mut occupied: HashSet<_> = locations.keys().copied().collect();
    posts
        .iter()
        .map(|&point| {
            if let Some(&location) = locations.get(&point) {
                return location;
            }
            let (x, y) = (snap(point.0), snap(point.1));
            let mut best = (x, y);
            let mut distance = i64::MAX;
            let mut radius: i64 = 0;
            while (radius * GRID - GRID / 2).max(0).pow(2) <= distance {
                for dx in -radius..=radius {
                    for dy in -radius..=radius {
                        if dx.abs().max(dy.abs()) != radius {
                            continue;
                        }
                        let candidate = (x + dx * GRID, y + dy * GRID);
                        let next = (candidate.0 - point.0).pow(2) + (candidate.1 - point.1).pow(2);
                        if next < distance && !occupied.contains(&candidate) {
                            best = candidate;
                            distance = next;
                        }
                    }
                }
                radius += 1;
            }
            locations.insert(point, best);
            occupied.insert(best);
            best
        })
        .collect()
}

fn controlled_chip_spacing(geometry: &Geometry, allowed_flags: u32) -> Result<i64, String> {
    if geometry.flags & !(allowed_flags | CONTROLLED_CHIP_FLIP_FLAGS) != 0 {
        return Err("unsupported controlled-source orientation flags".to_string());
    }
    Ok(if geometry.flags & 1 != 0 { 16 } else { 32 })
}

fn controlled_chip_pin_post(
    geometry: &Geometry,
    size_y: i64,
    side: usize,
    position: i64,
) -> (i64, i64) {
    const SIDE_FLIP_XY: [usize; 4] = [2, 3, 0, 1];
    let spacing = if geometry.flags & 1 != 0 { 16 } else { 32 };
    let size_x = 2;
    let (flipped_size_x, flipped_size_y) = if geometry.flags & (1 << 12) != 0 {
        (size_y, size_x)
    } else {
        (size_x, size_y)
    };
    let side = if geometry.flags & (1 << 12) != 0 {
        SIDE_FLIP_XY[side]
    } else {
        side
    };
    let (mut dx, mut dy, mut dax, mut day, mut sx, mut sy) = match side {
        0 => (1, 0, 0, -1, 0, 0),
        1 => (1, 0, 0, 1, 0, flipped_size_y * spacing - spacing),
        2 => (0, 1, -1, 0, 0, 0),
        _ => (0, 1, 1, 0, flipped_size_x * spacing - spacing, 0),
    };
    let mut px = geometry.x1 + spacing;
    let mut py = geometry.y1;
    if geometry.flags & (1 << 10) != 0 {
        dx = -dx;
        dax = -dax;
        px += spacing * (flipped_size_x - 1);
        sx = -sx;
    }
    if geometry.flags & (1 << 11) != 0 {
        dy = -dy;
        day = -day;
        py += spacing * (flipped_size_y - 1);
        sy = -sy;
    }
    let xa = px + spacing * dx * position + sx;
    let ya = py + spacing * dy * position + sy;
    (xa + spacing * dax, ya + spacing * day)
}

pub(crate) fn controlled_current_input_posts(
    element: &CircuitElement,
) -> Result<[(i64, i64); 2], String> {
    let geometry = element
        .geometry
        .as_ref()
        .ok_or_else(|| "missing geometry".to_string())?;
    if !coords_in_range(geometry) {
        return Err(format!("coordinate outside ±{MAX_COORD}"));
    }
    controlled_chip_spacing(geometry, 3)?;
    Ok([
        controlled_chip_pin_post(geometry, 2, 2, 0),
        controlled_chip_pin_post(geometry, 2, 2, 1),
    ])
}

pub(crate) fn post_points(element: &CircuitElement) -> Result<Vec<(i64, i64)>, String> {
    let geometry = element
        .geometry
        .as_ref()
        .ok_or_else(|| "missing geometry".to_string())?;
    if !coords_in_range(geometry) {
        return Err(format!("coordinate outside ±{MAX_COORD}"));
    }
    match element.kind.as_str() {
        "ota_circuitjs" => {
            if geometry.flags != 0 {
                return Err("unsupported CircuitJS OTA orientation flags".to_string());
            }
            let dx = geometry.x2 - geometry.x1;
            let dy = geometry.y2 - geometry.y1;
            if (dx == 0) == (dy == 0) {
                return Err(
                    "CircuitJS OTA requires nonzero horizontal or vertical geometry".to_string(),
                );
            }
            let distance = ((dx * dx + dy * dy) as f64).sqrt();
            let start = (geometry.x1, geometry.y1);
            let end = (geometry.x2, geometry.y2);
            let total_width = 94.0;
            let (lead1, lead2, point2bis) = if distance > total_width {
                let lead1 = interp_point(start, end, 1.0 - total_width / distance);
                (lead1, end, end)
            } else {
                let lead2 = interp_point(start, end, total_width / distance);
                (start, lead2, lead2)
            };
            let direction = if dy == 0 { dx.signum() } else { dy.signum() } as f64;
            let inputs = interp_point2(start, point2bis, 0.0, 32.0 * direction);
            let bias = interp_point2(lead1, lead2, 1.0 - 16.0 / total_width, 32.0)[0];
            Ok(vec![inputs[0], inputs[1], start, bias, point2bis])
        }
        "norton_amp" => {
            if geometry.flags & !3 != 0 {
                return Err("unsupported Norton-amplifier orientation flags".to_string());
            }
            if geometry.x1 == geometry.x2 && geometry.y1 == geometry.y2 {
                return Err("zero-length Norton amplifier".to_string());
            }
            if geometry.x1 != geometry.x2 && geometry.y1 != geometry.y2 {
                return Err("diagonal Norton-amplifier geometry is unsupported".to_string());
            }
            let half_height = if geometry.flags & 2 != 0 { 8.0 } else { 16.0 };
            let swap = if geometry.flags & 1 != 0 { -1.0 } else { 1.0 };
            let start = (geometry.x1, geometry.y1);
            let end = (geometry.x2, geometry.y2);
            let inputs = interp_point2(start, end, 0.0, half_height * swap);
            Ok(vec![inputs[0], inputs[1], end])
        }
        "vco" => {
            // CircuitJS VCOElm has four rows, with Vi/Vo on the west and
            // C/C/R1/R2 on the east. Its oscillator levels remain fixed at 5 V.
            let small = geometry.flags & 1 != 0;
            let cspc = if small { 8 } else { 16 };
            let spacing = 2 * cspc;
            let flip_x = geometry.flags & (1 << 10) != 0;
            let flip_y = geometry.flags & (1 << 11) != 0;
            let flip_xy = geometry.flags & (1 << 12) != 0;
            let size_x = if flip_xy { 4 } else { 2 };
            let size_y = if flip_xy { 2 } else { 4 };
            let width = size_x * spacing;
            let height = size_y * spacing;
            let x0 = geometry.x1 + spacing;
            let y0 = geometry.y1;
            let pin_post = |position: i64, mut side: i64| {
                if flip_xy {
                    side = [2, 3, 0, 1][side as usize];
                }
                let (mut dx, mut dy, mut dax, mut day, mut sx, mut sy) = match side {
                    0 => (1, 0, 0, -1, 0, 0),
                    1 => (1, 0, 0, 1, 0, height - spacing),
                    2 => (0, 1, -1, 0, 0, 0),
                    _ => (0, 1, 1, 0, width - spacing, 0),
                };
                let (mut px, mut py) = (x0, y0);
                if flip_x {
                    dx = -dx;
                    dax = -dax;
                    px += spacing * (size_x - 1);
                    sx = -sx;
                }
                if flip_y {
                    dy = -dy;
                    day = -day;
                    py += spacing * (size_y - 1);
                    sy = -sy;
                }
                (
                    px + spacing * dx * position + sx + dax * spacing,
                    py + spacing * dy * position + sy + day * spacing,
                )
            };
            Ok(vec![
                pin_post(0, 2),
                pin_post(3, 2),
                pin_post(0, 3),
                pin_post(1, 3),
                pin_post(2, 3),
                pin_post(3, 3),
            ])
        }
        "phase_comparator" => {
            // CircuitJS PhaseCompElm is a 2×2 ChipElm with two west-side
            // inputs and one east-side output.
            let small = geometry.flags & 1 != 0;
            let cspc = if small { 8 } else { 16 };
            let spacing = 2 * cspc;
            let flip_x = geometry.flags & (1 << 10) != 0;
            let flip_y = geometry.flags & (1 << 11) != 0;
            let flip_xy = geometry.flags & (1 << 12) != 0;
            let width = 2 * spacing;
            let height = 2 * spacing;
            let x0 = geometry.x1 + spacing;
            let y0 = geometry.y1;
            let pin_post = |position: i64, mut side: i64| {
                if flip_xy {
                    side = [2, 3, 0, 1][side as usize];
                }
                let (mut dx, mut dy, mut dax, mut day, mut sx, mut sy) = match side {
                    0 => (1, 0, 0, -1, 0, 0),
                    1 => (1, 0, 0, 1, 0, height - spacing),
                    2 => (0, 1, -1, 0, 0, 0),
                    _ => (0, 1, 1, 0, width - spacing, 0),
                };
                let (mut px, mut py) = (x0, y0);
                if flip_x {
                    dx = -dx;
                    dax = -dax;
                    px += spacing;
                    sx = -sx;
                }
                if flip_y {
                    dy = -dy;
                    day = -day;
                    py += spacing;
                    sy = -sy;
                }
                (
                    px + spacing * dx * position + sx + dax * spacing,
                    py + spacing * dy * position + sy + day * spacing,
                )
            };
            Ok(vec![pin_post(0, 2), pin_post(1, 2), pin_post(0, 3)])
        }
        "monostable" => {
            // CircuitJS MonostableElm is a 2×2 chip: trigger enters at the
            // west side of row 0 and Q/Q̅ leave the east side of rows 0/1.
            let small = geometry.flags & 1 != 0;
            let cspc = if small { 8 } else { 16 };
            let spacing = 2 * cspc;
            let flip_x = geometry.flags & (1 << 10) != 0;
            let flip_y = geometry.flags & (1 << 11) != 0;
            let flip_xy = geometry.flags & (1 << 12) != 0;
            let size_x = 2;
            let size_y = 2;
            let width = size_x * spacing;
            let height = size_y * spacing;
            let x0 = geometry.x1 + spacing;
            let y0 = geometry.y1;
            let pin_post = |position: i64, mut side: i64| {
                if flip_xy {
                    side = [2, 3, 0, 1][side as usize];
                }
                let (mut dx, mut dy, mut dax, mut day, mut sx, mut sy) = match side {
                    0 => (1, 0, 0, -1, 0, 0),
                    1 => (1, 0, 0, 1, 0, height - spacing),
                    2 => (0, 1, -1, 0, 0, 0),
                    _ => (0, 1, 1, 0, width - spacing, 0),
                };
                let (mut px, mut py) = (x0, y0);
                if flip_x {
                    dx = -dx;
                    dax = -dax;
                    px += spacing * (size_x - 1);
                    sx = -sx;
                }
                if flip_y {
                    dy = -dy;
                    day = -day;
                    py += spacing * (size_y - 1);
                    sy = -sy;
                }
                (
                    px + spacing * dx * position + sx + dax * spacing,
                    py + spacing * dy * position + sy + day * spacing,
                )
            };
            Ok(vec![pin_post(0, 2), pin_post(0, 3), pin_post(1, 3)])
        }
        "current_conveyor" => {
            // CircuitJS CC2Elm uses a 2×3 chip footprint; X and Y are on
            // the west side and Z is on the east side. Reproduce ChipElm's
            // flag-aware post calculation so imported wires remain attached.
            let small = geometry.flags & 1 != 0;
            let cspc = if small { 8 } else { 16 };
            let spacing = 2 * cspc;
            let flip_x = geometry.flags & (1 << 10) != 0;
            let flip_y = geometry.flags & (1 << 11) != 0;
            let flip_xy = geometry.flags & (1 << 12) != 0;
            let size_x = if flip_xy { 3 } else { 2 };
            let size_y = if flip_xy { 2 } else { 3 };
            let width = size_x * spacing;
            let height = size_y * spacing;
            let x0 = geometry.x1 + spacing;
            let y0 = geometry.y1;

            let pin_post = |position: i64, mut side: i64| {
                if flip_xy {
                    side = [2, 3, 0, 1][side as usize];
                }
                let (mut dx, mut dy, mut dax, mut day, mut sx, mut sy) = match side {
                    0 => (1, 0, 0, -1, 0, 0),
                    1 => (1, 0, 0, 1, 0, height - spacing),
                    2 => (0, 1, -1, 0, 0, 0),
                    _ => (0, 1, 1, 0, width - spacing, 0),
                };
                let mut px = x0;
                let mut py = y0;
                if flip_x {
                    dx = -dx;
                    dax = -dax;
                    px += spacing * (size_x - 1);
                    sx = -sx;
                }
                if flip_y {
                    dy = -dy;
                    day = -day;
                    py += spacing * (size_y - 1);
                    sy = -sy;
                }
                (
                    px + spacing * dx * position + sx + dax * spacing,
                    py + spacing * dy * position + sy + day * spacing,
                )
            };
            Ok(vec![pin_post(0, 2), pin_post(2, 2), pin_post(1, 3)])
        }
        "analog_mux_2to1_single_ended"
        | "analog_mux_4to1"
        | "analog_mux_8to1"
        | "analog_mux_16to1"
        | "analog_mux_32to1"
        | "analog_mux_64to1" => {
            // CircuitJS AnalogMuxElm places data inputs west, select bits
            // south and the output east.
            let select_bits = match element.kind.as_str() {
                "analog_mux_16to1" => 4,
                "analog_mux_32to1" => 5,
                "analog_mux_64to1" => 6,
                "analog_mux_8to1" => 3,
                "analog_mux_2to1_single_ended" => 1,
                _ => 2,
            };
            let input_count = 1_i64 << select_bits;
            let small = geometry.flags & 1 != 0;
            let spacing = if small { 16 } else { 32 };
            let flip_x = geometry.flags & (1 << 10) != 0;
            let flip_y = geometry.flags & (1 << 11) != 0;
            let flip_xy = geometry.flags & (1 << 12) != 0;
            let size_x = if flip_xy {
                input_count + 1
            } else {
                select_bits + 1
            };
            let size_y = if flip_xy {
                select_bits + 1
            } else {
                input_count + 1
            };
            let width = size_x * spacing;
            let height = size_y * spacing;
            let x0 = geometry.x1 + spacing;
            let y0 = geometry.y1;
            let pin_post = |position: i64, mut side: i64| {
                if flip_xy {
                    side = [2, 3, 0, 1][side as usize];
                }
                let (mut dx, mut dy, mut dax, mut day, mut sx, mut sy) = match side {
                    0 => (1, 0, 0, -1, 0, 0),
                    1 => (1, 0, 0, 1, 0, height - spacing),
                    2 => (0, 1, -1, 0, 0, 0),
                    _ => (0, 1, 1, 0, width - spacing, 0),
                };
                let mut px = x0;
                let mut py = y0;
                if flip_x {
                    dx = -dx;
                    dax = -dax;
                    px += spacing * (size_x - 1);
                    sx = -sx;
                }
                if flip_y {
                    dy = -dy;
                    day = -day;
                    py += spacing * (size_y - 1);
                    sy = -sy;
                }
                (
                    px + spacing * dx * position + sx + dax * spacing,
                    py + spacing * dy * position + sy + day * spacing,
                )
            };
            let mut posts: Vec<_> = (0..input_count).map(|i| pin_post(i, 2)).collect();
            for bit in 0..select_bits {
                posts.push(pin_post(bit + 1, 1));
            }
            posts.push(pin_post(0, 3));
            Ok(posts)
        }
        "opamp" => {
            // OpAmpElm posts 0/1 are the negative/positive inputs, offset
            // perpendicular to the element axis. Its FLAG_SWAP bit flips
            // those positions; return Electrow's positive/negative order.
            let dx = geometry.x2 - geometry.x1;
            let dy = geometry.y2 - geometry.y1;
            if dx == 0 && dy == 0 {
                return Err("zero-length op-amp".to_string());
            }
            let size = if geometry.flags & 2 != 0 { 1.0 } else { 2.0 };
            let mut offset = 8.0
                * size
                * if dy == 0 {
                    dx.signum() as f64
                } else {
                    dy.signum() as f64
                };
            if geometry.flags & 1 != 0 {
                offset = -offset;
            }
            let norm = ((dx * dx + dy * dy) as f64).sqrt();
            let round_ref = |v: f64| (v + 0.48).floor() as i64;
            let negative = (
                round_ref(geometry.x1 as f64 + offset * dy as f64 / norm),
                round_ref(geometry.y1 as f64 - offset * dx as f64 / norm),
            );
            let positive = (
                round_ref(geometry.x1 as f64 - offset * dy as f64 / norm),
                round_ref(geometry.y1 as f64 + offset * dx as f64 / norm),
            );
            Ok(vec![positive, negative, (geometry.x2, geometry.y2)])
        }
        "opamp_powered" => {
            // OpAmpRealElm's external nodes are negative input, positive
            // input, output, positive rail and negative rail. Its rail posts
            // sit one symbol height beyond the supply lines and are placed
            // at the reference's grid-adjusted center position.
            let dx = geometry.x2 - geometry.x1;
            let dy = geometry.y2 - geometry.y1;
            if dx == 0 && dy == 0 {
                return Err("zero-length powered op-amp".to_string());
            }
            let distance = ((dx * dx + dy * dy) as f64).sqrt();
            let sign = if dy == 0 { dx.signum() } else { dy.signum() } as f64;
            let offset = 16.0 * sign;
            let input_offset = if geometry.flags & 2 != 0 {
                -offset
            } else {
                offset
            };
            let round_ref = |v: f64| (v + 0.48).floor() as i64;
            let negative = (
                round_ref(geometry.x1 as f64 + input_offset * dy as f64 / distance),
                round_ref(geometry.y1 as f64 - input_offset * dx as f64 / distance),
            );
            let positive = (
                round_ref(geometry.x1 as f64 - input_offset * dy as f64 / distance),
                round_ref(geometry.y1 as f64 + input_offset * dx as f64 / distance),
            );

            let op_width = 32.0_f64.min(distance / 2.0).floor();
            let lead_length = op_width * 2.0;
            let interp = |fraction: f64| {
                (
                    round_ref(geometry.x1 as f64 + dx as f64 * fraction),
                    round_ref(geometry.y1 as f64 + dy as f64 * fraction),
                )
            };
            let mut lead1 = if distance < lead_length || lead_length == 0.0 {
                (geometry.x1, geometry.y1)
            } else {
                interp((distance - lead_length) / (2.0 * distance))
            };
            let mut lead2 = if distance < lead_length || lead_length == 0.0 {
                (geometry.x2, geometry.y2)
            } else {
                interp((distance + lead_length) / (2.0 * distance))
            };
            let grid_adjust = |coord: i64, flip: bool| {
                let round = if flip { 1 } else { -1 };
                let target = (coord + round + 8) & !15;
                target - coord
            };
            let flip_x = geometry.flags & 4 != 0;
            let flip_y = geometry.flags & 8 != 0;
            let midpoint = (
                (geometry.x1 + geometry.x2) / 2,
                (geometry.y1 + geometry.y2) / 2,
            );
            let adj_x = grid_adjust(midpoint.0, flip_x);
            let adj_y = grid_adjust(midpoint.1, flip_y);
            lead1.0 += adj_x;
            lead1.1 += adj_y;
            lead2.0 += adj_x;
            lead2.1 += adj_y;
            let rail_position = 0.5 - ((distance / 2.0) % 16.0) / lead_length.max(1.0);
            let rail_posts = |offset: f64| {
                let line_dx = (lead2.0 - lead1.0) as f64;
                let line_dy = (lead2.1 - lead1.1) as f64;
                let line_length = line_dx.hypot(line_dy).max(1.0);
                let g = offset / line_length;
                (
                    round_ref(
                        lead1.0 as f64 * (1.0 - rail_position)
                            + lead2.0 as f64 * rail_position
                            + g * line_dy,
                    ),
                    round_ref(
                        lead1.1 as f64 * (1.0 - rail_position) + lead2.1 as f64 * rail_position
                            - g * line_dx,
                    ),
                )
            };
            let rail1 = rail_posts(offset * 2.0);
            let rail2 = rail_posts(-offset * 2.0);
            // Convert Falstad's stored electrical order (negative, positive)
            // into Electrow's named powered-op-amp order.
            Ok(vec![
                positive,
                negative,
                (geometry.x2, geometry.y2),
                rail1,
                rail2,
            ])
        }
        "analog_switch_spst" | "analog_switch_spdt" => {
            let dx = geometry.x2 - geometry.x1;
            let dy = geometry.y2 - geometry.y1;
            if dx == 0 && dy == 0 {
                return Err("zero-length analog switch".to_string());
            }
            let distance = ((dx * dx + dy * dy) as f64).sqrt();
            let round_ref = |v: f64| (v + 0.48).floor() as i64;
            let interp = |fraction: f64| {
                (
                    round_ref(geometry.x1 as f64 + dx as f64 * fraction),
                    round_ref(geometry.y1 as f64 + dy as f64 * fraction),
                )
            };
            let (mut lead1, mut lead2) = if distance < 32.0 {
                ((geometry.x1, geometry.y1), (geometry.x2, geometry.y2))
            } else {
                (
                    interp((distance - 32.0) / (2.0 * distance)),
                    interp((distance + 32.0) / (2.0 * distance)),
                )
            };
            let flip_x = geometry.flags & 4 != 0;
            let flip_y = geometry.flags & 8 != 0;
            let flipped = geometry.flags & 16 != 0;
            let grid_adjust = |coord: i64, flip: bool| {
                let round = if flip { 1 } else { -1 };
                ((coord + round + 8) & !15) - coord
            };
            let mid = (
                (geometry.x1 + geometry.x2) / 2,
                (geometry.y1 + geometry.y2) / 2,
            );
            let (adj_x, adj_y) = (grid_adjust(mid.0, flip_x), grid_adjust(mid.1, flip_y));
            lead1.0 += adj_x;
            lead1.1 += adj_y;
            lead2.0 += adj_x;
            lead2.1 += adj_y;
            let openhs = if (flip_x != flip_y) != flipped {
                -16.0
            } else {
                16.0
            };
            let interp2 = |a: (i64, i64), b: (i64, i64), fraction: f64, offset: f64| {
                let vx = (b.0 - a.0) as f64;
                let vy = (b.1 - a.1) as f64;
                let length = vx.hypot(vy).max(1.0);
                let g = offset / length;
                (
                    round_ref(a.0 as f64 * (1.0 - fraction) + b.0 as f64 * fraction + g * vy),
                    round_ref(a.1 as f64 * (1.0 - fraction) + b.1 as f64 * fraction - g * vx),
                )
            };
            if element.kind == "analog_switch_spst" {
                Ok(vec![
                    (geometry.x1, geometry.y1),
                    (geometry.x2, geometry.y2),
                    interp2(lead1, lead2, 0.5, -openhs),
                ])
            } else {
                let pole_a = interp2(
                    (geometry.x1, geometry.y1),
                    (geometry.x2, geometry.y2),
                    1.0,
                    openhs,
                );
                let pole_b = interp2(
                    (geometry.x1, geometry.y1),
                    (geometry.x2, geometry.y2),
                    1.0,
                    -openhs,
                );
                let control = interp2(lead1, lead2, 0.5, openhs);
                Ok(vec![(geometry.x1, geometry.y1), pole_a, pole_b, control])
            }
        }
        "timer_555" => {
            // CircuitJS TimerElm uses a 3×5 ChipElm footprint. Its optional
            // reset and ground pins change the post count, but Electrow keeps
            // a fixed eight-terminal model; absent pins are tied in
            // assign_nodes below.
            let small = geometry.flags & 1 != 0;
            let cspc = if small { 8 } else { 16 };
            let spacing = 2 * cspc;
            let flip_x = geometry.flags & (1 << 10) != 0;
            let flip_y = geometry.flags & (1 << 11) != 0;
            let flip_xy = geometry.flags & (1 << 12) != 0;
            let size_x = if flip_xy { 5 } else { 3 };
            let size_y = if flip_xy { 3 } else { 5 };
            let width = size_x * spacing;
            let height = size_y * spacing;
            let x0 = geometry.x1 + spacing;
            let y0 = geometry.y1;
            let pin_post = |position: i64, mut side: i64| {
                if flip_xy {
                    side = [2, 3, 0, 1][side as usize];
                }
                let (mut dx, mut dy, mut dax, mut day, mut sx, mut sy) = match side {
                    0 => (1, 0, 0, -1, 0, 0),
                    1 => (1, 0, 0, 1, 0, height - spacing),
                    2 => (0, 1, -1, 0, 0, 0),
                    _ => (0, 1, 1, 0, width - spacing, 0),
                };
                let mut px = x0;
                let mut py = y0;
                if flip_x {
                    dx = -dx;
                    dax = -dax;
                    px += spacing * (size_x - 1);
                    sx = -sx;
                }
                if flip_y {
                    dy = -dy;
                    day = -day;
                    py += spacing * (size_y - 1);
                    sy = -sy;
                }
                (
                    px + spacing * dx * position + sx + dax * spacing,
                    py + spacing * dy * position + sy + day * spacing,
                )
            };
            let mut posts = vec![
                pin_post(1, 2), // discharge
                pin_post(3, 2), // trigger
                pin_post(4, 2), // threshold
                pin_post(1, 0), // VCC
                pin_post(1, 1), // control
                pin_post(2, 3), // output
            ];
            let has_reset = geometry.flags & 2 != 0 || geometry.flags & 4 != 0;
            let has_ground = geometry.flags & 4 != 0;
            posts.push(if has_reset { pin_post(1, 3) } else { posts[3] });
            posts.push(if has_ground { pin_post(2, 1) } else { posts[3] });
            Ok(posts)
        }
        "phototransistor_opto" => {
            // CircuitJS type 407 is a fixed 2×2 chip with 32 px pin spacing
            // and a 96 px span between the two terminal pairs.
            let flip_x = geometry.flags & (1 << 10) != 0;
            let flip_y = geometry.flags & (1 << 11) != 0;
            let left_x = geometry.x1 + if flip_x { 64 } else { 0 };
            let right_x = geometry.x1 + if flip_x { 0 } else { 96 };
            let top_y = geometry.y1 + if flip_y { 32 } else { 0 };
            let bottom_y = geometry.y1 + if flip_y { 0 } else { 32 };
            Ok(vec![
                (left_x, top_y),
                (left_x, bottom_y),
                (right_x, top_y),
                (right_x, bottom_y),
            ])
        }
        "vcvs" | "vccs" => {
            let grid_flag = if element.kind == "vcvs" { GRID_PINS } else { 0 };
            controlled_chip_spacing(geometry, 1 | grid_flag)?;
            let input_count = element.params.get("input_count").copied().unwrap_or(2.0);
            if !(1.0..=8.0).contains(&input_count) || input_count.fract() != 0.0 {
                return Err("unsupported controlled-source input count".to_string());
            }
            let input_count = input_count as usize;
            // CircuitJS VCVS/VCCS pin order is A, B, C+, C-. Electrow's
            // four-terminal controlled sources order output pins first.
            let chip_height = input_count.max(2) as i64;
            let mut posts = vec![
                controlled_chip_pin_post(geometry, chip_height, 3, 0),
                controlled_chip_pin_post(geometry, chip_height, 3, 1),
            ];
            posts.extend(
                (0..input_count)
                    .map(|input| controlled_chip_pin_post(geometry, chip_height, 2, input as i64)),
            );
            Ok(posts)
        }
        "ccvs" | "cccs" => {
            controlled_chip_spacing(geometry, 3)?;
            Ok(vec![
                controlled_chip_pin_post(geometry, 2, 3, 0),
                controlled_chip_pin_post(geometry, 2, 3, 1),
            ])
        }
        "potentiometer" => {
            let start = (geometry.x1, geometry.y1);
            let end = (geometry.x2, geometry.y2);
            if start == end {
                return Err("zero-length potentiometer".to_string());
            }
            let offset = element
                .params
                .get("wiper_pin_offset")
                .copied()
                .unwrap_or(0.0);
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
    let mut current_control_links = Vec::new();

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
        let control_posts = if matches!(element.kind.as_str(), "cccs" | "ccvs") {
            match controlled_current_input_posts(&element) {
                Ok(posts) => Some(posts),
                Err(reason) => {
                    failures.push(GeometryFailure {
                        line: record.line,
                        type_token: record.type_token,
                        reason,
                    });
                    continue;
                }
            }
        } else {
            None
        };
        let mut nodes = match element.kind.as_str() {
            "ground" => vec!["gnd".to_string()],
            _ => posts
                .iter()
                .map(|p| node_for(*p, &mut node_ids, &mut next_index))
                .collect(),
        };
        if element.kind == "timer_555" {
            let flags = element.geometry.as_ref().map(|g| g.flags).unwrap_or(0);
            if flags & 2 == 0 && flags & 4 == 0 {
                nodes[6] = nodes[3].clone();
            }
            if flags & 4 == 0 {
                nodes[7] = "gnd".to_string();
            }
        }
        if element.kind == "analog_switch_spst" {
            nodes = vec![
                node_for(posts[2], &mut node_ids, &mut next_index),
                "gnd".to_string(),
                node_for(posts[0], &mut node_ids, &mut next_index),
                node_for(posts[1], &mut node_ids, &mut next_index),
            ];
        } else if element.kind == "analog_switch_spdt" {
            nodes = vec![
                node_for(posts[3], &mut node_ids, &mut next_index),
                "gnd".to_string(),
                node_for(posts[0], &mut node_ids, &mut next_index),
                node_for(posts[1], &mut node_ids, &mut next_index),
                node_for(posts[2], &mut node_ids, &mut next_index),
            ];
        }
        element.nodes = nodes;
        element.id = format!("e{}", index + 1);
        if let Some(control_posts) = control_posts {
            let control_nodes =
                control_posts.map(|post| node_for(post, &mut node_ids, &mut next_index));
            current_control_links.push((
                element.id.clone(),
                control_nodes,
                record.line,
                record.type_token,
            ));
        }
        elements.push(element);
    }

    let voltage_sources: HashMap<(String, String), String> = elements
        .iter()
        .filter(|element| {
            matches!(element.kind.as_str(), "voltage_source" | "vcvs") && element.nodes.len() >= 2
        })
        .map(|element| {
            (
                (element.nodes[0].clone(), element.nodes[1].clone()),
                element.id.clone(),
            )
        })
        .collect();
    let mut invalid_controls = std::collections::HashSet::new();
    for (element_id, nodes, line, type_token) in current_control_links {
        if let Some(source_id) = voltage_sources.get(&(nodes[0].clone(), nodes[1].clone())) {
            if let Some(element) = elements.iter_mut().find(|element| element.id == element_id) {
                element.control_element_id = Some(source_id.clone());
            }
        } else {
            invalid_controls.insert(element_id);
            failures.push(GeometryFailure {
                line,
                type_token,
                reason: format!("current-control pins {:?} do not match an imported voltage-source branch in the same orientation", nodes),
            });
        }
    }
    elements.retain(|element| !invalid_controls.contains(&element.id));
    (elements, failures)
}

#[cfg(test)]
mod potentiometer_tests {
    use super::*;

    #[test]
    fn current_conveyor_chip_posts_match_circuitjs_pin_order() {
        let element = CircuitElement {
            id: "ccii".to_string(),
            kind: "current_conveyor".to_string(),
            nodes: vec![],
            params: HashMap::new(),
            geometry: Some(Geometry {
                x1: 100,
                y1: 100,
                x2: 196,
                y2: 132,
                flags: 0,
            }),
            winding_description: None,
            relay_id: None,
            control_element_id: None,
        };
        assert_eq!(
            post_points(&element).unwrap(),
            vec![(100, 100), (100, 164), (196, 132)]
        );
    }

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
            let mut geometry = Geometry {
                x1: 0,
                y1: 0,
                x2,
                y2,
                flags,
            };
            let offset = potentiometer_geometry(&mut geometry, grid).unwrap();
            assert_eq!((geometry.x2, geometry.y2), end);
            let element = CircuitElement {
                id: "pot".to_string(),
                kind: "potentiometer".to_string(),
                nodes: vec![],
                params: HashMap::from([("wiper_pin_offset".to_string(), offset)]),
                geometry: Some(geometry),
                winding_description: None,
                relay_id: None,
                control_element_id: None,
            };
            assert_eq!(post_points(&element).unwrap()[2], expected_wiper);
        }
    }
}
