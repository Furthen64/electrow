//! Falstad text-dump export for the supported subset.
//!
//! The exporter writes the same dump layout the importer reads: one `$`
//! header line followed by one element line per element. Elements with no
//! geometry or with kinds the reference dump cannot represent are listed
//! in `skipped` with a reason instead of being silently dropped or
//! substituted. Every record it writes re-imports to the same parameters.

use crate::circuit_doc::{CircuitDocument, CircuitElement, Geometry};
use crate::import_common::{element_for_circuitjs, CONTROLLED_CHIP_FLIP_FLAGS};
use crate::models;
use std::collections::HashMap;

/// An element that could not be exported to Falstad text.
#[derive(Clone, Debug, PartialEq)]
pub struct SkippedElement {
    pub id: String,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FalstadExport {
    pub text: String,
    pub skipped: Vec<SkippedElement>,
    pub warnings: Vec<String>,
}

fn fmt_number(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let text = format!("{value:?}");
    // `{:?}` renders integral f64 values with a trailing ".0"; strip it.
    if text.ends_with(".0") {
        text[..text.len() - 2].to_string()
    } else {
        text
    }
}

fn param(element: &CircuitElement, key: &str) -> Option<f64> {
    element
        .params
        .get(key)
        .copied()
        .filter(|value| value.is_finite())
}

fn is_close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * a.abs().max(b.abs()).max(1e-300)
}

fn default_params(kind: &str) -> HashMap<String, f64> {
    models::model_spec(kind)
        .map(|spec| spec.default_params())
        .unwrap_or_default()
}

/// Preset path: the stored parameters match a named preset exactly.
fn match_preset(kind: &str, params: &HashMap<String, f64>) -> Option<&'static str> {
    let defaults = default_params(kind);
    for preset in models::presets_for(kind) {
        let display_keys = ["color_r", "color_g", "color_b", "max_brightness_current_a"];
        let accepted = |key: &str| {
            preset
                .params
                .iter()
                .any(|(preset_key, _)| *preset_key == key)
                || (kind == "led" && display_keys.contains(&key))
        };
        if params.keys().any(|key| !accepted(key)) {
            continue;
        }
        let matches = preset.params.iter().all(|(key, value)| {
            params
                .get(*key)
                .copied()
                .or_else(|| defaults.get(*key).copied())
                .is_some_and(|stored| is_close(stored, *value))
        });
        if matches {
            return Some(preset.name);
        }
    }
    None
}

fn escape_custom_description(description: &str) -> String {
    description
        .replace('\\', "\\\\")
        .replace('+', "\\p")
        .replace(' ', "\\s")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('=', "\\q")
        .replace('#', "\\h")
        .replace('&', "\\a")
}

enum SkipOrEmit {
    Skip(String),
}

fn geometry_line_checks(geometry: &Geometry) -> Result<(), SkipOrEmit> {
    for coord in [geometry.x1, geometry.y1, geometry.x2, geometry.y2] {
        if coord.saturating_abs() > 1_000_000 {
            return Err(SkipOrEmit::Skip("coordinates out of range".to_string()));
        }
    }
    Ok(())
}

fn custom_diode_model_line(
    element: &CircuitElement,
) -> Result<Option<(String, String)>, SkipOrEmit> {
    if !matches!(element.kind.as_str(), "diode" | "led" | "zener")
        || match_preset(&element.kind, &element.params).is_some()
    {
        return Ok(None);
    }
    let defaults = default_params(&element.kind);
    let display_keys = ["color_r", "color_g", "color_b", "max_brightness_current_a"];
    if element.params.keys().any(|key| {
        !defaults.contains_key(key)
            && !(element.kind == "led" && display_keys.contains(&key.as_str()))
    }) {
        return Err(SkipOrEmit::Skip(
            "unknown diode model parameters cannot be exported".to_string(),
        ));
    }
    let mut values = HashMap::new();
    for spec in models::model_spec(&element.kind).unwrap().params {
        let value = param(element, spec.key)
            .or_else(|| defaults.get(spec.key).copied())
            .ok_or_else(|| SkipOrEmit::Skip(format!("missing {} model parameter", spec.key)))?;
        if models::check_model_param_value(&element.kind, spec, value).is_some() {
            return Err(SkipOrEmit::Skip(format!(
                "invalid {} model parameter",
                spec.key
            )));
        }
        values.insert(spec.key, value);
    }
    let name = escape_custom_description(&format!("electrow-{}", element.id));
    let record = format!(
        "34 {name} 0 {} {} {} {} 0",
        fmt_number(values["is_a"]),
        fmt_number(values["series_resistance_ohm"]),
        fmt_number(values["emission"]),
        fmt_number(values["breakdown_v"]),
    );
    Ok(Some((name, record)))
}

fn custom_bjt_model_line(element: &CircuitElement) -> Result<Option<(String, String)>, SkipOrEmit> {
    if element.kind != "bjt" {
        return Ok(None);
    }
    let defaults = default_params("bjt");
    let is_a = param(element, "is_a")
        .or_else(|| defaults.get("is_a").copied())
        .ok_or_else(|| SkipOrEmit::Skip("missing BJT saturation current".to_string()))?;
    let emission = param(element, "emission")
        .or_else(|| defaults.get("emission").copied())
        .ok_or_else(|| SkipOrEmit::Skip("missing BJT emission coefficient".to_string()))?;
    let spec = models::model_spec("bjt").unwrap();
    for key in ["is_a", "emission"] {
        let value = if key == "is_a" { is_a } else { emission };
        let parameter = spec
            .params
            .iter()
            .find(|parameter| parameter.key == key)
            .unwrap();
        if models::check_model_param_value("bjt", parameter, value).is_some() {
            return Err(SkipOrEmit::Skip(format!(
                "invalid BJT {key} model parameter"
            )));
        }
    }
    let default_is = defaults["is_a"];
    let default_emission = defaults["emission"];
    if is_close(is_a, default_is) && is_close(emission, default_emission) {
        return Ok(None);
    }
    let name = escape_custom_description(&format!("electrow-{}", element.id));
    let line = format!(
        "32 {name} 0 {} 0 0 1.5 0 0 2 {} 1 0 0 1",
        fmt_number(is_a),
        fmt_number(emission)
    );
    Ok(Some((name, line)))
}

fn diode_export_line(element: &CircuitElement, geometry: &Geometry) -> Result<String, SkipOrEmit> {
    let token = match element.kind.as_str() {
        "diode" => "d",
        "led" => "162",
        "zener" => "z",
        _ => unreachable!(),
    };
    let (x1, y1, x2, y2) = (geometry.x1, geometry.y1, geometry.x2, geometry.y2);
    if let Some(name) = match_preset(&element.kind, &element.params) {
        if element.kind == "led" {
            let defaults = default_params("led");
            let color = ["color_r", "color_g", "color_b"].map(|key| {
                param(element, key)
                    .or_else(|| defaults.get(key).copied())
                    .unwrap_or(0.0)
            });
            let max_current = param(element, "max_brightness_current_a")
                .or_else(|| defaults.get("max_brightness_current_a").copied())
                .unwrap_or(0.01);
            if color.iter().any(|value| !(0.0..=1.0).contains(value))
                || !max_current.is_finite()
                || max_current <= 0.0
            {
                return Err(SkipOrEmit::Skip("invalid LED display settings".to_string()));
            }
            return Ok(format!(
                "{token} {x1} {y1} {x2} {y2} 2 {name} {} {} {} {}",
                fmt_number(color[0]),
                fmt_number(color[1]),
                fmt_number(color[2]),
                fmt_number(max_current)
            ));
        }
        return Ok(format!("{token} {x1} {y1} {x2} {y2} 2 {name}"));
    }
    let (name, _) = custom_diode_model_line(element)?
        .ok_or_else(|| SkipOrEmit::Skip("diode model parameters are not exportable".to_string()))?;
    if element.kind == "led" {
        let defaults = default_params("led");
        let color = ["color_r", "color_g", "color_b"].map(|key| {
            param(element, key)
                .or_else(|| defaults.get(key).copied())
                .unwrap_or(0.0)
        });
        let max_current = param(element, "max_brightness_current_a")
            .or_else(|| defaults.get("max_brightness_current_a").copied())
            .unwrap_or(0.01);
        if color.iter().any(|value| !(0.0..=1.0).contains(value))
            || !max_current.is_finite()
            || max_current <= 0.0
        {
            return Err(SkipOrEmit::Skip("invalid LED display settings".to_string()));
        }
        return Ok(format!(
            "{token} {x1} {y1} {x2} {y2} 2 {name} {} {} {} {}",
            fmt_number(color[0]),
            fmt_number(color[1]),
            fmt_number(color[2]),
            fmt_number(max_current)
        ));
    }
    Ok(format!("{token} {x1} {y1} {x2} {y2} 2 {name}"))
}

fn ac_voltage_source_line(
    element: &CircuitElement,
    geometry: &Geometry,
) -> Result<String, SkipOrEmit> {
    let (waveform, kind) = match element.kind.as_str() {
        "sine_source" => ("1", "sine"),
        "square_source" => ("2", "square"),
        "triangle_source" => ("3", "triangle"),
        "sawtooth_source" => ("4", "sawtooth"),
        _ => unreachable!(),
    };
    let frequency = param(element, "frequency_hz").unwrap_or(1.0);
    let amplitude = param(element, "amplitude_v").unwrap_or(0.0);
    let bias = param(element, "bias_v").unwrap_or(0.0);
    let phase = param(element, "phase_rad").unwrap_or(0.0);
    if frequency <= 0.0 {
        return Err(SkipOrEmit::Skip("frequency must be positive".to_string()));
    }
    let (x1, y1, x2, y2) = (geometry.x1, geometry.y1, geometry.x2, geometry.y2);
    let (fx, fy, fz, fw) = (x1, y1, x2, y2);
    let f_freq = fmt_number(frequency);
    let f_amp = fmt_number(amplitude);
    let f_bias = fmt_number(bias);
    let f_phase = fmt_number(phase);
    if kind == "square" {
        let duty = param(element, "duty_cycle").unwrap_or(0.5);
        if !(0.0..=1.0).contains(&duty) {
            return Err(SkipOrEmit::Skip(
                "duty cycle must be between 0 and 1".to_string(),
            ));
        }
        let f_duty = fmt_number(duty);
        if phase.abs() < f64::EPSILON && (duty - 0.5).abs() < f64::EPSILON {
            return Ok(format!(
                "v {fx} {fy} {fz} {fw} 0 2 {f_freq} {f_amp} {f_bias}"
            ));
        }
        return Ok(format!(
            "v {fx} {fy} {fz} {fw} 0 2 {f_freq} {f_amp} {f_bias} {f_phase} {f_duty}"
        ));
    }
    if phase.abs() > f64::EPSILON {
        Ok(format!(
            "v {fx} {fy} {fz} {fw} 0 {waveform} {f_freq} {f_amp} {f_bias} {f_phase}"
        ))
    } else {
        Ok(format!(
            "v {fx} {fy} {fz} {fw} 0 {waveform} {f_freq} {f_amp} {f_bias}"
        ))
    }
}

fn pulse_source_line(element: &CircuitElement, geometry: &Geometry) -> Result<String, SkipOrEmit> {
    let frequency = param(element, "frequency_hz").unwrap_or(1.0);
    let amplitude = param(element, "amplitude_v").unwrap_or(0.0);
    let bias = param(element, "bias_v").unwrap_or(0.0);
    let phase = param(element, "phase_rad").unwrap_or(0.0);
    if frequency <= 0.0 {
        return Err(SkipOrEmit::Skip("frequency must be positive".to_string()));
    }
    let width = param(element, "pulse_width_s").unwrap_or(0.0);
    let duty = width * frequency;
    if width < 0.0 || duty > 1.0 {
        return Err(SkipOrEmit::Skip(
            "pulse width exceeds one period".to_string(),
        ));
    }
    let (x1, y1, x2, y2) = (geometry.x1, geometry.y1, geometry.x2, geometry.y2);
    let f_freq = fmt_number(frequency);
    let f_amp = fmt_number(amplitude);
    let f_bias = fmt_number(bias);
    let default_duty = 1.0 / (2.0 * std::f64::consts::PI);
    let phase_is_zero = phase.abs() < f64::EPSILON;
    let duty_is_default = (duty - default_duty).abs() < 1e-12;
    if phase_is_zero && duty_is_default {
        return Ok(format!(
            "v {x1} {y1} {x2} {y2} 0 5 {f_freq} {f_amp} {f_bias}"
        ));
    }
    let f_phase = fmt_number(phase);
    let f_duty = fmt_number(duty);
    Ok(format!(
        "v {x1} {y1} {x2} {y2} 0 5 {f_freq} {f_amp} {f_bias} {f_phase} {f_duty}"
    ))
}

fn controlled_source_text_line(
    element: &CircuitElement,
    elements: &[CircuitElement],
    geometry: &Geometry,
) -> Result<String, SkipOrEmit> {
    let allowed_flags = if matches!(element.kind.as_str(), "ccvs" | "cccs") {
        3 | CONTROLLED_CHIP_FLIP_FLAGS
    } else {
        1 | CONTROLLED_CHIP_FLIP_FLAGS
    };
    if geometry.flags & !allowed_flags != 0 {
        return Err(SkipOrEmit::Skip(
            "controlled-source orientation flags cannot be represented in Falstad text".to_string(),
        ));
    }
    let gain = param(element, "gain").unwrap_or(1.0);
    let offset = match element.kind.as_str() {
        "vcvs" | "ccvs" => param(element, "offset_v").unwrap_or(0.0),
        _ => param(element, "offset_a").unwrap_or(0.0),
    };
    if gain.abs() > 1e12 || offset.abs() > 1e12 {
        return Err(SkipOrEmit::Skip(
            "controlled-source gain or offset exceeds the supported range".to_string(),
        ));
    }
    let (coefficient, constant) = match element.kind.as_str() {
        "vccs" | "cccs" => (-gain, -offset),
        _ => (gain, offset),
    };
    let input_b_trim = if matches!(element.kind.as_str(), "vcvs" | "vccs") {
        param(element, "input_b_trim").unwrap_or(0.0)
    } else {
        0.0
    };
    if input_b_trim.abs() > 1e12 {
        return Err(SkipOrEmit::Skip(
            "controlled-source input B coefficient exceeds the supported range".to_string(),
        ));
    }
    let input_count = param(element, "input_count").unwrap_or(2.0) as usize;
    let (input_type, input) = if matches!(element.kind.as_str(), "vcvs" | "vccs") {
        (
            if element.kind == "vcvs" { "212" } else { "213" },
            if input_b_trim == 0.0 { "(a-b)" } else { "" },
        )
    } else {
        let control_id = element.control_element_id.as_deref().ok_or_else(|| {
            SkipOrEmit::Skip("missing controlling voltage-source reference".to_string())
        })?;
        let source = elements
            .iter()
            .find(|candidate| candidate.id == control_id)
            .ok_or_else(|| {
                SkipOrEmit::Skip("controlling voltage-source reference does not exist".to_string())
            })?;
        if !matches!(source.kind.as_str(), "voltage_source" | "vcvs") {
            return Err(SkipOrEmit::Skip(
                "controlling reference must be a voltage source or VCVS".to_string(),
            ));
        }
        let source_posts = crate::import_common::post_points(source).map_err(|reason| {
            SkipOrEmit::Skip(format!("invalid controlling source geometry: {reason}"))
        })?;
        let control_posts =
            crate::import_common::controlled_current_input_posts(element).map_err(|reason| {
                SkipOrEmit::Skip(format!("invalid current-control geometry: {reason}"))
            })?;
        if source_posts.get(..2) != Some(&control_posts[..]) {
            return Err(SkipOrEmit::Skip("current-control pins must coincide with the referenced voltage source or VCVS output pins in the same orientation".to_string()));
        }
        (if element.kind == "ccvs" { "214" } else { "215" }, "a")
    };
    let expression = if matches!(element.kind.as_str(), "vcvs" | "vccs") {
        let native_b = -gain + input_b_trim;
        if input_count == 2 && input_b_trim == 0.0 {
            let base = format!("{}*(a-b)", fmt_number(coefficient));
            if constant < 0.0 {
                format!("{base}-{}", fmt_number(-constant))
            } else if constant > 0.0 {
                format!("{base}+{}", fmt_number(constant))
            } else {
                base
            }
        } else {
            let mut terms = Vec::new();
            for input_index in 0..input_count {
                let native = match input_index {
                    0 => gain,
                    1 => native_b,
                    index => param(
                        element,
                        &format!("input_{}_gain", (b'a' + index as u8) as char),
                    )
                    .unwrap_or(0.0),
                };
                let value = if element.kind == "vccs" {
                    -native
                } else {
                    native
                };
                let variable = (b'a' + input_index as u8) as char;
                if value == 0.0 {
                    continue;
                }
                let term = format!("{}*{}", fmt_number(value.abs()), variable);
                terms.push(if terms.is_empty() {
                    if value < 0.0 {
                        format!("-{term}")
                    } else {
                        term
                    }
                } else if value < 0.0 {
                    format!("-{term}")
                } else {
                    format!("+{term}")
                });
            }
            if constant != 0.0 || terms.is_empty() {
                let term = fmt_number(constant.abs());
                terms.push(if terms.is_empty() {
                    if constant < 0.0 {
                        format!("-{term}")
                    } else {
                        term
                    }
                } else if constant < 0.0 {
                    format!("-{term}")
                } else {
                    format!("+{term}")
                });
            }
            terms.concat()
        }
    } else if constant == 0.0 {
        format!("{}*{}", fmt_number(coefficient), input)
    } else if constant < 0.0 {
        format!(
            "{}*{}-{}",
            fmt_number(coefficient),
            input,
            fmt_number(-constant)
        )
    } else {
        format!(
            "{}*{}+{}",
            fmt_number(coefficient),
            input,
            fmt_number(constant)
        )
    };
    let flags = if matches!(element.kind.as_str(), "ccvs" | "cccs") {
        geometry.flags | 2
    } else {
        geometry.flags
    };
    let count = if matches!(element.kind.as_str(), "vcvs" | "vccs") {
        input_count
    } else {
        2
    };
    Ok(format!(
        "{input_type} {} {} {} {} {flags} {count} {expression}",
        geometry.x1, geometry.y1, geometry.x2, geometry.y2
    ))
}

fn emit_element_line(
    element: &CircuitElement,
    elements: &[CircuitElement],
) -> Result<String, SkipOrEmit> {
    let geometry = element
        .geometry
        .as_ref()
        .ok_or_else(|| SkipOrEmit::Skip("missing geometry".to_string()))?;
    geometry_line_checks(geometry)?;

    match element.kind.as_str() {
        "vcvs" | "vccs" | "ccvs" | "cccs" => {
            controlled_source_text_line(element, elements, geometry)
        }
        "scr" => {
            let unsupported_params = [
                ("gate_forward_voltage_v", 0.6),
                ("on_voltage_v", 1.0),
                ("on_resistance_ohm", 1.0),
                ("off_conductance_s", 1e-9),
            ];
            if unsupported_params.iter().any(|(key, default)| {
                param(element, key)
                    .is_some_and(|value| (value - default).abs() > 1e-12 * default.abs().max(1.0))
            }) {
                return Err(SkipOrEmit::Skip(
                    "custom SCR branch parameters cannot be represented in Falstad text"
                        .to_string(),
                ));
            }
            let trigger = param(element, "gate_trigger_current_a").unwrap_or(1e-3);
            let holding = param(element, "holding_current_a").unwrap_or(5e-3);
            let gate_resistance = param(element, "gate_resistance_ohm").unwrap_or(100.0);
            if !trigger.is_finite()
                || trigger <= 0.0
                || !holding.is_finite()
                || holding <= 0.0
                || !gate_resistance.is_finite()
                || gate_resistance <= 0.0
            {
                return Err(SkipOrEmit::Skip(
                    "SCR threshold and gate resistance parameters must be positive".to_string(),
                ));
            }
            Ok(format!(
                "177 {} {} {} {} {} 0 0 {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags | 1,
                fmt_number(trigger),
                fmt_number(holding),
                fmt_number(gate_resistance)
            ))
        }
        "wire" => Ok(format!(
            "w {} {} {} {} 0",
            geometry.x1, geometry.y1, geometry.x2, geometry.y2
        )),
        "ground" => Ok(format!(
            "g {} {} {} {} 0",
            geometry.x1, geometry.y1, geometry.x1, geometry.y1
        )),
        "resistor" => {
            let resistance = param(element, "resistance_ohm").unwrap_or(0.0);
            if resistance <= 0.0 {
                return Err(SkipOrEmit::Skip(
                    "resistor resistance must be positive".to_string(),
                ));
            }
            Ok(format!(
                "r {} {} {} {} 0 {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                fmt_number(resistance)
            ))
        }
        "voltage_source" => {
            let voltage = param(element, "voltage_v").unwrap_or(0.0);
            Ok(format!(
                "v {} {} {} {} 0 0 1 {} 0",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                fmt_number(voltage)
            ))
        }
        "voltage_rail" => {
            let voltage = param(element, "voltage_v").unwrap_or(0.0);
            Ok(format!(
                "R {} {} {} {} {} 0 1 {} 0 0 0",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                fmt_number(voltage)
            ))
        }
        "variable_rail" => {
            let voltage = param(element, "voltage_v").unwrap_or(0.0);
            let maximum = param(element, "max_voltage_v").unwrap_or(5.0);
            let minimum = param(element, "min_voltage_v").unwrap_or(0.0);
            Ok(format!(
                "172 {} {} {} {} {} 7 {} {} {} 0 0 Voltage",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                fmt_number(voltage),
                fmt_number(maximum),
                fmt_number(minimum)
            ))
        }
        "clock_source" => {
            let frequency = param(element, "frequency_hz").unwrap_or(1.0);
            let amplitude = param(element, "amplitude_v").unwrap_or(0.0);
            let bias = param(element, "bias_v").unwrap_or(0.0);
            let phase = param(element, "phase_rad").unwrap_or(0.0);
            let duty = param(element, "duty_cycle").unwrap_or(0.5);
            if frequency <= 0.0 || !(0.0..=1.0).contains(&duty) {
                return Err(SkipOrEmit::Skip(
                    "invalid clock frequency or duty cycle".to_string(),
                ));
            }
            Ok(format!(
                "R {} {} {} {} {} 2 {} {} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags | 1,
                fmt_number(frequency),
                fmt_number(amplitude),
                fmt_number(bias),
                fmt_number(phase),
                fmt_number(duty)
            ))
        }
        "sweep_source" => {
            let min_frequency = param(element, "min_frequency_hz").unwrap_or(20.0);
            let max_frequency = param(element, "max_frequency_hz").unwrap_or(4000.0);
            let amplitude = param(element, "amplitude_v").unwrap_or(5.0);
            let sweep_time = param(element, "sweep_time_s").unwrap_or(0.1);
            if min_frequency <= 0.0
                || max_frequency <= min_frequency
                || amplitude <= 0.0
                || sweep_time <= 0.0
            {
                return Err(SkipOrEmit::Skip(
                    "invalid sweep frequencies, amplitude or time".to_string(),
                ));
            }
            let mut flags = geometry.flags & !3;
            if param(element, "logarithmic").unwrap_or(0.0) == 1.0 {
                flags |= 1;
            }
            if param(element, "bidirectional").unwrap_or(1.0) == 1.0 {
                flags |= 2;
            }
            Ok(format!(
                "170 {} {} {} {} {} {} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                flags,
                fmt_number(min_frequency),
                fmt_number(max_frequency),
                fmt_number(amplitude),
                fmt_number(sweep_time)
            ))
        }
        "sine_source" | "square_source" | "triangle_source" | "sawtooth_source" => {
            ac_voltage_source_line(element, geometry)
        }
        "pulse_source" => pulse_source_line(element, geometry),
        "am_source" | "fm_source" => {
            let carrier = param(element, "carrier_frequency_hz").unwrap_or(1000.0);
            let signal = param(element, "signal_frequency_hz").unwrap_or(40.0);
            let amplitude = param(element, "amplitude_v").unwrap_or(5.0);
            if carrier <= 0.0 || signal <= 0.0 || amplitude <= 0.0 {
                return Err(SkipOrEmit::Skip(
                    "modulated source frequencies and amplitude must be positive".to_string(),
                ));
            }
            let token = if element.kind == "am_source" {
                "200"
            } else {
                "201"
            };
            let flags = geometry.flags & !2;
            let base = format!(
                "{token} {} {} {} {} {flags} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                fmt_number(carrier),
                fmt_number(signal),
                fmt_number(amplitude)
            );
            if element.kind == "fm_source" {
                let deviation = param(element, "deviation_hz").unwrap_or(200.0);
                Ok(format!("{base} {}", fmt_number(deviation)))
            } else {
                Ok(base)
            }
        }
        "noise_source" => {
            let amplitude = param(element, "amplitude_v").unwrap_or(5.0);
            let bias = param(element, "bias_v").unwrap_or(0.0);
            let seed = param(element, "noise_seed").unwrap_or(1.0);
            if amplitude <= 0.0 {
                return Err(SkipOrEmit::Skip(
                    "noise amplitude must be positive".to_string(),
                ));
            }
            Ok(format!(
                "n {} {} {} {} {} 6 1 {} {} {} 0.5",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                fmt_number(amplitude),
                fmt_number(bias),
                fmt_number(seed)
            ))
        }
        "current_source" => {
            let current = param(element, "current_a").unwrap_or(0.0);
            let max_voltage = param(element, "max_voltage_v").unwrap_or(0.0);
            if max_voltage < 0.0 {
                return Err(SkipOrEmit::Skip(
                    "compliance voltage must be non-negative".to_string(),
                ));
            }
            Ok(format!(
                "i {} {} {} {} 0 {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                fmt_number(current),
                fmt_number(max_voltage)
            ))
        }
        "capacitor" => {
            let capacitance = param(element, "capacitance_f").unwrap_or(0.0);
            let initial_voltage = param(element, "initial_voltage_v").unwrap_or(0.0);
            let series_resistance = param(element, "series_resistance_ohm").unwrap_or(0.0);
            if element.params.contains_key("initial_voltage_v")
                && param(element, "initial_voltage_v").is_none()
            {
                return Err(SkipOrEmit::Skip(
                    "initial capacitor voltage must be finite".to_string(),
                ));
            }
            if element.params.contains_key("series_resistance_ohm")
                && param(element, "series_resistance_ohm").is_none()
            {
                return Err(SkipOrEmit::Skip(
                    "capacitor series resistance must be finite".to_string(),
                ));
            }
            if capacitance <= 0.0 || !capacitance.is_finite() {
                return Err(SkipOrEmit::Skip("capacitance must be positive".to_string()));
            }
            if series_resistance < 0.0 || !series_resistance.is_finite() {
                return Err(SkipOrEmit::Skip(
                    "capacitor series resistance must be non-negative".to_string(),
                ));
            }
            let polarized = param(element, "polarized").unwrap_or(0.0);
            if element.params.contains_key("polarized") && param(element, "polarized").is_none() {
                return Err(SkipOrEmit::Skip("polarized must be finite".to_string()));
            }
            if polarized != 0.0 && polarized != 1.0 {
                return Err(SkipOrEmit::Skip("polarized must be 0 or 1".to_string()));
            }
            let max_reverse_voltage = param(element, "max_reverse_voltage_v").unwrap_or(1.0);
            if element.params.contains_key("max_reverse_voltage_v")
                && param(element, "max_reverse_voltage_v").is_none()
            {
                return Err(SkipOrEmit::Skip(
                    "capacitor max reverse voltage must be finite".to_string(),
                ));
            }
            if max_reverse_voltage < 0.0 {
                return Err(SkipOrEmit::Skip(
                    "capacitor max reverse voltage must be non-negative".to_string(),
                ));
            }
            let mut flags = geometry.flags & !4;
            if series_resistance > 0.0 {
                flags |= 4;
            }
            let mut line = format!(
                "{} {} {} {} {} {} {} 0 {} {}",
                if polarized == 1.0 { "209" } else { "c" },
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                flags,
                fmt_number(capacitance),
                fmt_number(initial_voltage),
                fmt_number(series_resistance)
            );
            if polarized == 1.0 {
                line.push(' ');
                line.push_str(&fmt_number(max_reverse_voltage));
            }
            Ok(line)
        }
        "inductor" => {
            let inductance = param(element, "inductance_h").unwrap_or(0.0);
            if inductance <= 0.0 {
                return Err(SkipOrEmit::Skip("inductance must be positive".to_string()));
            }
            let flags = (geometry.flags & !2)
                | if param(element, "integration_mode").unwrap_or(0.0) == 1.0 {
                    2
                } else {
                    0
                };
            Ok(format!(
                "l {} {} {} {} {} {} 0 {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                flags,
                fmt_number(inductance),
                fmt_number(param(element, "initial_current_a").unwrap_or(0.0)),
                fmt_number(param(element, "saturation_current_a").unwrap_or(0.0))
            ))
        }
        "transformer" => {
            let inductance = param(element, "inductance_h").unwrap_or(0.0);
            let ratio = param(element, "turns_ratio").unwrap_or(1.0);
            let coupling = param(element, "coupling_coefficient").unwrap_or(0.999);
            if inductance <= 0.0 || ratio <= 0.0 || coupling <= 0.0 || coupling >= 1.0 {
                return Err(SkipOrEmit::Skip(
                    "invalid transformer inductance, turns ratio or coupling".to_string(),
                ));
            }
            let mut flags = geometry.flags & !(4 | 2);
            if param(element, "reverse_polarity").unwrap_or(0.0) == 1.0 {
                flags |= 4;
            }
            if param(element, "backward_euler").unwrap_or(0.0) == 1.0 {
                flags |= 2;
            }
            Ok(format!(
                "T {} {} {} {} {} {} {} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                flags,
                fmt_number(inductance),
                fmt_number(ratio),
                fmt_number(param(element, "initial_primary_current_a").unwrap_or(0.0)),
                fmt_number(
                    param(element, "initial_secondary_current_a").unwrap_or(0.0)
                        * if flags & 4 != 0 { -1.0 } else { 1.0 }
                ),
                fmt_number(coupling)
            ))
        }
        "tapped_transformer" => {
            let inductance = param(element, "inductance_h").unwrap_or(0.0);
            let ratio = param(element, "turns_ratio").unwrap_or(1.0);
            let coupling = param(element, "coupling_coefficient").unwrap_or(0.99);
            if inductance <= 0.0 || ratio <= 0.0 || coupling <= 0.0 || coupling >= 1.0 {
                return Err(SkipOrEmit::Skip(
                    "invalid tapped-transformer inductance, turns ratio or coupling".to_string(),
                ));
            }
            let mut flags = geometry.flags & !2;
            if param(element, "backward_euler").unwrap_or(0.0) == 1.0 {
                flags |= 2;
            }
            Ok(format!(
                "169 {} {} {} {} {} {} {} 0 0 0 {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                flags,
                fmt_number(inductance),
                fmt_number(ratio),
                fmt_number(coupling)
            ))
        }
        "custom_transformer" => {
            let inductance = param(element, "inductance_h").unwrap_or(0.0);
            let coupling = param(element, "coupling_coefficient").unwrap_or(0.999);
            let description = element
                .winding_description
                .as_deref()
                .ok_or_else(|| SkipOrEmit::Skip("missing winding description".to_string()))?;
            let parsed = models::parse_custom_transformer_description(description)
                .map_err(|reason| SkipOrEmit::Skip(reason.to_string()))?;
            if inductance <= 0.0 || coupling <= 0.0 || coupling >= 1.0 {
                return Err(SkipOrEmit::Skip(
                    "invalid custom-transformer inductance or coupling".to_string(),
                ));
            }
            if element.nodes.len() != parsed.node_count {
                return Err(SkipOrEmit::Skip(
                    "custom-transformer terminal count does not match its winding description"
                        .to_string(),
                ));
            }
            let mut flags = geometry.flags & !2;
            if param(element, "backward_euler").unwrap_or(0.0) == 1.0 {
                flags |= 2;
            }
            let saved_currents = std::iter::repeat_n("0", parsed.windings.len())
                .collect::<Vec<_>>()
                .join(" ");
            Ok(format!(
                "406 {} {} {} {} {} {} {} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                flags,
                fmt_number(inductance),
                fmt_number(coupling),
                escape_custom_description(description),
                parsed.windings.len(),
                saved_currents
            ))
        }
        "transmission_line" => {
            let delay = param(element, "delay_s").unwrap_or(0.0);
            let impedance = param(element, "characteristic_impedance_ohm").unwrap_or(0.0);
            let width = param(element, "width").unwrap_or(32.0);
            if delay <= 0.0 || impedance <= 0.0 || width <= 0.0 {
                return Err(SkipOrEmit::Skip(
                    "transmission-line delay, impedance and width must be positive".to_string(),
                ));
            }
            Ok(format!(
                "171 {} {} {} {} {} {} {} {} 0",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                fmt_number(delay),
                fmt_number(impedance),
                fmt_number(width)
            ))
        }
        "delay_buffer" => {
            let delay = param(element, "delay_s").unwrap_or(0.0);
            let threshold = param(element, "threshold_v").unwrap_or(2.5);
            let high_voltage = param(element, "high_voltage_v").unwrap_or(5.0);
            if delay < 0.0 || high_voltage < 0.0 {
                return Err(SkipOrEmit::Skip(
                    "delay-buffer delay and high voltage must be nonnegative".to_string(),
                ));
            }
            Ok(format!(
                "422 {} {} {} {} {} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                fmt_number(delay),
                fmt_number(threshold),
                fmt_number(high_voltage)
            ))
        }
        "current_conveyor" => {
            let gain = param(element, "gain").unwrap_or(1.0);
            if !gain.is_finite() || gain.abs() > 1e6 {
                return Err(SkipOrEmit::Skip(
                    "current-conveyor gain must be finite with magnitude at most 1e6".to_string(),
                ));
            }
            Ok(format!(
                "179 {} {} {} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                fmt_number(gain)
            ))
        }
        "timer_555" => Ok(format!(
            "165 {} {} {} {} {}",
            geometry.x1, geometry.y1, geometry.x2, geometry.y2, geometry.flags
        )),
        "monostable" => {
            let defaults = default_params("monostable");
            for key in ["threshold_v", "high_voltage_v", "output_resistance_ohm"] {
                let value = param(element, key)
                    .or_else(|| defaults.get(key).copied())
                    .unwrap_or(0.0);
                if !is_close(value, defaults.get(key).copied().unwrap_or(0.0)) {
                    return Err(SkipOrEmit::Skip(format!(
                        "{key} is not represented by CircuitJS text"
                    )));
                }
            }
            let retriggerable = param(element, "retriggerable").unwrap_or(0.0);
            let delay = param(element, "delay_s").unwrap_or(0.01);
            if !matches!(retriggerable, 0.0 | 1.0) || !delay.is_finite() || delay <= 0.0 {
                return Err(SkipOrEmit::Skip(
                    "monostable retriggerable must be 0 or 1 and period must be positive"
                        .to_string(),
                ));
            }
            Ok(format!(
                "194 {} {} {} {} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                if retriggerable == 1.0 {
                    "true"
                } else {
                    "false"
                },
                fmt_number(delay)
            ))
        }
        "phase_comparator" => {
            let defaults = default_params("phase_comparator");
            let resistance = param(element, "output_resistance_ohm")
                .or_else(|| defaults.get("output_resistance_ohm").copied())
                .unwrap_or(1.0);
            if !is_close(
                resistance,
                defaults
                    .get("output_resistance_ohm")
                    .copied()
                    .unwrap_or(1.0),
            ) {
                return Err(SkipOrEmit::Skip(
                    "output_resistance_ohm is not represented by CircuitJS; Electrow uses a finite driver approximation".to_string(),
                ));
            }
            let high_voltage = param(element, "high_voltage_v").unwrap_or(5.0);
            if !high_voltage.is_finite() || high_voltage <= 0.0 {
                return Err(SkipOrEmit::Skip(
                    "phase-comparator high voltage must be positive".to_string(),
                ));
            }
            let mut flags = geometry.flags & !(1 << 13);
            let voltage = if is_close(high_voltage, 5.0) {
                String::new()
            } else {
                flags |= 1 << 13;
                format!(" {}", fmt_number(high_voltage))
            };
            Ok(format!(
                "161 {} {} {} {} {}{}",
                geometry.x1, geometry.y1, geometry.x2, geometry.y2, flags, voltage
            ))
        }
        "vco" => {
            if geometry.flags & (1 << 13) != 0 {
                return Err(SkipOrEmit::Skip(
                    "CircuitJS VCO custom chip voltage is not modeled; export with the default 5 V chip level".to_string(),
                ));
            }
            Ok(format!(
                "158 {} {} {} {} {}",
                geometry.x1, geometry.y1, geometry.x2, geometry.y2, geometry.flags
            ))
        }
        "analog_switch_spst" | "analog_switch_spdt" => {
            let ron = param(element, "on_resistance_ohm").unwrap_or(1.0);
            let roff = param(element, "off_resistance_ohm").unwrap_or(1e9);
            let on = param(element, "threshold_on_v").unwrap_or(2.0);
            let off = param(element, "threshold_off_v").unwrap_or(0.8);
            let invert = param(element, "invert_control").unwrap_or(0.0) == 1.0;
            let pulldown = param(element, "pulldown").unwrap_or(0.0) == 1.0;
            let swap = param(element, "swap_poles").unwrap_or(0.0) == 1.0;
            if !ron.is_finite() || ron <= 0.0 || !roff.is_finite() || roff <= 0.0 {
                return Err(SkipOrEmit::Skip(
                    "analog-switch resistances must be finite and positive".to_string(),
                ));
            }
            if !on.is_finite() || on != off {
                return Err(SkipOrEmit::Skip(
                    "CircuitJS uses one analog-switch threshold; hysteresis cannot be exported"
                        .to_string(),
                ));
            }
            let mut flags = geometry.flags & !3;
            if if element.kind == "analog_switch_spdt" {
                invert == swap
            } else {
                invert
            } {
                flags |= 1;
            }
            if pulldown {
                flags |= 2;
            }
            let type_id = if element.kind == "analog_switch_spdt" {
                160
            } else {
                159
            };
            Ok(format!(
                "{type_id} {} {} {} {} {flags} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                fmt_number(ron),
                fmt_number(roff),
                fmt_number(on)
            ))
        }
        "analog_mux_2to1_single_ended"
        | "analog_mux_4to1"
        | "analog_mux_8to1"
        | "analog_mux_16to1"
        | "analog_mux_32to1"
        | "analog_mux_64to1" => {
            let ron = param(element, "on_resistance_ohm").unwrap_or(1.0);
            let roff = param(element, "off_resistance_ohm").unwrap_or(1e9);
            let on = param(element, "threshold_on_v").unwrap_or(2.0);
            let off = param(element, "threshold_off_v").unwrap_or(0.8);
            if !ron.is_finite() || ron <= 0.0 || !roff.is_finite() || roff <= 0.0 {
                return Err(SkipOrEmit::Skip(
                    "analog-mux resistances must be finite and positive".to_string(),
                ));
            }
            if !on.is_finite() || on != off {
                return Err(SkipOrEmit::Skip(
                    "CircuitJS uses one analog-mux threshold; hysteresis cannot be exported"
                        .to_string(),
                ));
            }
            let select_bits = match element.kind.as_str() {
                "analog_mux_16to1" => 4,
                "analog_mux_32to1" => 5,
                "analog_mux_64to1" => 6,
                "analog_mux_8to1" => 3,
                "analog_mux_2to1_single_ended" => 1,
                _ => 2,
            };
            Ok(format!(
                "432 {} {} {} {} {} {select_bits} {} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                fmt_number(ron),
                fmt_number(roff),
                fmt_number(on)
            ))
        }
        "opamp" => {
            let defaults = default_params("opamp");
            for key in [
                "output_resistance_ohm",
                "gain_bandwidth_hz",
                "slew_rate_v_per_s",
                "invert_inputs",
            ] {
                let expected = defaults.get(key).copied().unwrap_or(0.0);
                if !is_close(param(element, key).unwrap_or(expected), expected) {
                    return Err(SkipOrEmit::Skip(format!(
                        "op-amp {key} is not represented by CircuitJS"
                    )));
                }
            }
            let max_output = param(element, "output_max_v").unwrap_or(15.0);
            let min_output = param(element, "output_min_v").unwrap_or(-15.0);
            let gain = param(element, "open_loop_gain").unwrap_or(100_000.0);
            if min_output >= max_output || !(0.0..=1e6).contains(&gain) || gain == 0.0 {
                return Err(SkipOrEmit::Skip(
                    "op-amp limits or gain are outside the CircuitJS format".to_string(),
                ));
            }
            Ok(format!(
                "a {} {} {} {} {} {} {} 1000000 0 0 {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags,
                fmt_number(max_output),
                fmt_number(min_output),
                fmt_number(gain)
            ))
        }
        "diode" | "led" | "zener" => diode_export_line(element, geometry),
        "tunnel_diode" => Ok(format!(
            "175 {} {} {} {} {}",
            geometry.x1, geometry.y1, geometry.x2, geometry.y2, geometry.flags
        )),
        "bjt" => {
            let pnp = param(element, "pnp").unwrap_or(0.0);
            let beta = param(element, "beta").unwrap_or(0.0);
            if beta <= 0.0 {
                return Err(SkipOrEmit::Skip("BJT beta must be positive".to_string()));
            }
            let pnp_token = if pnp != 0.0 { "-1" } else { "1" };
            let model = custom_bjt_model_line(element)?;
            let model_suffix = model
                .as_ref()
                .map(|(name, _)| format!(" {name}"))
                .unwrap_or_default();
            Ok(format!(
                "t {} {} {} {} 0 {pnp_token} 0 0 {}{model_suffix}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                fmt_number(beta)
            ))
        }
        "mosfet" | "mosfet_body" => {
            let pnp = param(element, "pnp").unwrap_or(0.0);
            let vt = param(element, "vt").unwrap_or(0.0);
            let beta = param(element, "beta").unwrap_or(0.0);
            let body_diode =
                param(element, "body_diode").unwrap_or(if element.kind == "mosfet_body" {
                    1.0
                } else {
                    0.0
                });
            if beta <= 0.0 {
                return Err(SkipOrEmit::Skip("MOSFET beta must be positive".to_string()));
            }
            if element.kind == "mosfet_body" && body_diode == 0.0 {
                return Err(SkipOrEmit::Skip(
                    "Falstad body terminal requires body diodes".to_string(),
                ));
            }
            let mut flags = if pnp != 0.0 { 1 } else { 0 };
            if body_diode != 0.0 {
                flags |= 32;
            }
            if element.kind == "mosfet_body" {
                flags |= 64;
            }
            Ok(format!(
                "f {} {} {} {} {flags} {} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                fmt_number(vt),
                fmt_number(beta)
            ))
        }
        "switch" => {
            if param(element, "resistance_ohm").unwrap_or(1e-3) != 1e-3 {
                return Err(SkipOrEmit::Skip("custom switch contact resistance is not represented in the supported text record; use XML or Electrow JSON".to_string()));
            }
            let closed = param(element, "closed").unwrap_or(0.0);
            let position = if closed != 0.0 { 0 } else { 1 };
            Ok(format!(
                "s {} {} {} {} 0 {position} {}",
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                if param(element, "momentary").unwrap_or(0.0) == 1.0 {
                    "true"
                } else {
                    "false"
                }
            ))
        }
        _ => Err(SkipOrEmit::Skip(
            "element kind is not supported by Falstad text export".to_string(),
        )),
    }
}

/// Emit the Falstad text dump for a document. Elements that cannot be
/// exported are collected in `skipped` instead of being silently dropped.
pub fn export_falstad_text(document: &CircuitDocument) -> FalstadExport {
    let mut document = document.clone();
    document.options.flags = (if document.options.adjust_time_step {
        64
    } else {
        0
    }) | (if document.options.auto_dc_on_reset {
        128
    } else {
        0
    });

    let mut lines = Vec::new();
    lines.push(format!(
        "$ {} {} 1 1 {} 0 {}",
        document.options.flags,
        fmt_number(document.options.max_time_step_s),
        fmt_number(document.options.voltage_range),
        fmt_number(document.options.min_time_step_s),
    ));

    let mut skipped = Vec::new();

    for element in &document.elements {
        let grid_element = element_for_circuitjs(element);
        let element = grid_element.as_ref().map_or(element, |(chip, _)| chip);
        match emit_element_line(element, &document.elements) {
            Ok(line) => {
                if let Ok(Some((_, model_line))) = custom_diode_model_line(element) {
                    lines.push(model_line);
                }
                if let Ok(Some((_, model_line))) = custom_bjt_model_line(element) {
                    lines.push(model_line);
                }
                lines.push(line);
                if let Some((_, leads)) = grid_element {
                    lines.extend(leads.into_iter().map(|g| format!(
                        "w {} {} {} {} 0", g.x1, g.y1, g.x2, g.y2
                    )));
                }
            }
            Err(SkipOrEmit::Skip(reason)) => skipped.push(SkippedElement {
                id: element.id.clone(),
                reason,
            }),
        }
    }

    let text = lines.join("\n") + "\n";
    FalstadExport {
        text,
        skipped,
        warnings: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit_doc::{CircuitDocument, CircuitElement, CircuitOptions, Geometry};

    #[test]
    fn inductor_initial_current_integration_and_saturation_round_trip() {
        for mode in [0.0, 1.0] {
            let mut inductor = el(
                "inductor",
                "l1",
                0,
                0,
                100,
                0,
                HashMap::from([
                    ("inductance_h".to_string(), 0.1),
                    ("initial_current_a".to_string(), -0.3),
                    ("integration_mode".to_string(), mode),
                ]),
            );
            // Parameter state overrides stale imported geometry flags.
            inductor.geometry.as_mut().unwrap().flags = if mode == 0.0 { 2 } else { 0 };
            let exported = export_falstad_text(&document(vec![inductor.clone()]));
            assert!(exported.skipped.is_empty());
            let imported = crate::falstad::parse_falstad_text(&exported.text).unwrap();
            let params = &imported.document.elements[0].params;
            assert_eq!(params["initial_current_a"], -0.3);
            assert_eq!(params["integration_mode"], mode);
            inductor
                .params
                .insert("saturation_current_a".to_string(), 0.5);
            let exported = export_falstad_text(&document(vec![inductor]));
            assert!(exported.skipped.is_empty());
            let imported = crate::falstad::parse_falstad_text(&exported.text).unwrap();
            assert_eq!(
                imported.document.elements[0].params["saturation_current_a"],
                0.5
            );
        }
    }

    #[test]
    fn text_switch_export_explicitly_skips_unrepresentable_contact_resistance() {
        let switch = el(
            "switch",
            "sw",
            0,
            0,
            100,
            0,
            HashMap::from([
                ("closed".to_string(), 1.0),
                ("resistance_ohm".to_string(), 0.2),
            ]),
        );
        let exported = export_falstad_text(&document(vec![switch]));
        assert_eq!(exported.skipped.len(), 1);
        assert!(exported.skipped[0].reason.contains("contact resistance"));
    }

    #[test]
    fn controlled_sources_round_trip_text_gains_offsets_and_branch_links() {
        let mut voltage_source = el(
            "voltage_source",
            "sense",
            300,
            100,
            300,
            132,
            props(&[("voltage_v", 1.0)]),
        );
        voltage_source.nodes = vec!["sense+".into(), "sense-".into()];

        let mut vcvs = el(
            "vcvs",
            "vcvs",
            100,
            100,
            164,
            132,
            props(&[("gain", 2.0), ("offset_v", 1.25)]),
        );
        vcvs.nodes = vec!["out+".into(), "out-".into(), "in+".into(), "in-".into()];
        let mut vccs = el(
            "vccs",
            "vccs",
            200,
            100,
            264,
            132,
            props(&[("gain", -0.5), ("offset_a", 0.02)]),
        );
        vccs.nodes = vec!["out2+".into(), "out2-".into(), "in2+".into(), "in2-".into()];

        let mut ccvs = el(
            "ccvs",
            "ccvs",
            196,
            100,
            260,
            132,
            props(&[("gain", 4.0), ("offset_v", -3.0)]),
        );
        ccvs.nodes = vec!["ccvs+".into(), "ccvs-".into()];
        ccvs.control_element_id = Some("vcvs".into());
        let mut cccs = el(
            "cccs",
            "cccs",
            300,
            100,
            364,
            132,
            props(&[("gain", -3.0), ("offset_a", -0.04)]),
        );
        cccs.nodes = vec!["cccs+".into(), "cccs-".into()];
        cccs.control_element_id = Some("sense".into());

        let document = document(vec![voltage_source, vcvs, vccs, ccvs, cccs]);
        let exported = export_falstad_text(&document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("212 100 100 164 132 0 2 2*(a-b)+1.25"));
        assert!(exported
            .text
            .contains("213 200 100 264 132 0 2 0.5*(a-b)-0.02"));
        assert!(exported.text.contains("214 196 100 260 132 2 2 4*a-3"));
        assert!(exported.text.contains("215 300 100 364 132 2 2 3*a+0.04"));

        let imported = crate::falstad::parse_falstad_text(&exported.text).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let by_kind: HashMap<_, _> = imported
            .document
            .elements
            .iter()
            .filter(|item| matches!(item.kind.as_str(), "vcvs" | "vccs" | "ccvs" | "cccs"))
            .map(|item| (item.kind.as_str(), item))
            .collect();
        assert_eq!(by_kind["vcvs"].params["gain"], 2.0);
        assert_eq!(by_kind["vcvs"].params["offset_v"], 1.25);
        assert_eq!(by_kind["vccs"].params["gain"], -0.5);
        assert_eq!(by_kind["vccs"].params["offset_a"], 0.02);
        assert_eq!(by_kind["ccvs"].params["gain"], 4.0);
        assert_eq!(by_kind["ccvs"].params["offset_v"], -3.0);
        assert_eq!(by_kind["ccvs"].control_element_id.as_deref(), Some("e2"));
        assert_eq!(by_kind["cccs"].params["gain"], -3.0);
        assert_eq!(by_kind["cccs"].params["offset_a"], -0.04);
        assert_eq!(by_kind["cccs"].control_element_id.as_deref(), Some("e1"));
    }

    #[test]
    fn controlled_voltage_sources_round_trip_independent_affine_inputs() {
        let mut vcvs = el(
            "vcvs",
            "vcvs",
            100,
            100,
            164,
            100,
            props(&[
                ("input_count", 3.0),
                ("gain", 2.0),
                ("input_b_trim", 5.0),
                ("input_c_gain", 4.0),
                ("offset_v", 1.0),
            ]),
        );
        vcvs.nodes = vec![
            "o+".into(),
            "o-".into(),
            "i+".into(),
            "i-".into(),
            "ic".into(),
        ];
        let mut vccs = el(
            "vccs",
            "vccs",
            200,
            100,
            264,
            100,
            props(&[("gain", 0.25), ("input_b_trim", 0.75), ("offset_a", -0.125)]),
        );
        vccs.nodes = vec!["io+".into(), "io-".into(), "ii+".into(), "ii-".into()];
        let document = document(vec![vcvs, vccs]);
        let exported = export_falstad_text(&document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("212 100 100 164 100 0 3 2*a+3*b+4*c+1"));
        assert!(
            exported
                .text
                .contains("213 200 100 264 100 0 2 -0.25*a-0.5*b+0.125"),
            "{}",
            exported.text
        );
        let imported = crate::falstad::parse_falstad_text(&exported.text).unwrap();
        let parsed = imported
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vcvs")
            .unwrap();
        assert_eq!(parsed.params["gain"], 2.0);
        assert_eq!(parsed.params["input_b_trim"], 5.0);
        assert_eq!(parsed.params["input_c_gain"], 4.0);
        assert_eq!(parsed.nodes.len(), 5);
        assert_eq!(parsed.params["offset_v"], 1.0);
        let parsed_vccs = imported
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vccs")
            .unwrap();
        assert_eq!(parsed_vccs.params["gain"], 0.25);
        assert_eq!(parsed_vccs.params["input_b_trim"], 0.75);
        assert_eq!(parsed_vccs.params["offset_a"], -0.125);
    }

    fn document(elements: Vec<CircuitElement>) -> CircuitDocument {
        CircuitDocument {
            circuit_id: "test".to_string(),
            title: None,
            options: CircuitOptions::default(),
            elements,
        }
    }

    fn el(
        kind: &str,
        id: &str,
        x1: i64,
        y1: i64,
        x2: i64,
        y2: i64,
        mut params: HashMap<String, f64>,
    ) -> CircuitElement {
        CircuitElement {
            id: id.to_string(),
            kind: kind.to_string(),
            nodes: vec!["n1".to_string(), "n2".to_string()],
            params: {
                params.shrink_to_fit();
                params
            },
            geometry: Some(Geometry {
                x1,
                y1,
                x2,
                y2,
                flags: 0,
            }),
            winding_description: None,
            relay_id: None,
            control_element_id: None,
        }
    }

    fn props(pairs: &[(&str, f64)]) -> HashMap<String, f64> {
        pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    fn export_text(document: &CircuitDocument) -> FalstadExport {
        export_falstad_text(document)
    }

    #[test]
    fn emits_header_and_resistor() {
        let doc = document(vec![el(
            "resistor",
            "r1",
            0,
            0,
            100,
            0,
            props(&[("resistance_ohm", 10000.0)]),
        )]);
        let text = export_text(&doc).text;
        let mut lines = text.lines();
        assert!(lines.next().unwrap().starts_with("$ "));
        assert_eq!(lines.next().unwrap(), "r 0 0 100 0 0 10000");
    }

    #[test]
    fn dc_voltage_source_round_trips() {
        let doc = document(vec![el(
            "voltage_source",
            "v1",
            0,
            0,
            0,
            100,
            props(&[("voltage_v", 10.0)]),
        )]);
        let text = export_text(&doc).text;
        assert_eq!(text.lines().nth(1).unwrap(), "v 0 0 0 100 0 0 1 10 0");
        let import = crate::falstad::parse_falstad_text(&text).unwrap();
        let v = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "voltage_source")
            .unwrap();
        assert_eq!(v.params.get("voltage_v"), Some(&10.0));
    }

    #[test]
    fn ac_sources_round_trip_through_import() {
        for (kind, tokens) in [
            (
                "sine_source",
                vec![
                    ("frequency_hz", 1000.0),
                    ("amplitude_v", 2.5),
                    ("bias_v", 0.5),
                    ("phase_rad", 0.25),
                ],
            ),
            (
                "square_source",
                vec![
                    ("frequency_hz", 1000.0),
                    ("amplitude_v", 2.5),
                    ("duty_cycle", 0.7),
                ],
            ),
            (
                "triangle_source",
                vec![("frequency_hz", 1000.0), ("amplitude_v", 2.5)],
            ),
            (
                "sawtooth_source",
                vec![("frequency_hz", 1000.0), ("amplitude_v", 2.5)],
            ),
            (
                "pulse_source",
                vec![
                    ("frequency_hz", 1000.0),
                    ("amplitude_v", 2.5),
                    ("bias_v", 0.5),
                    ("pulse_width_s", 0.0002),
                ],
            ),
        ] {
            let doc = document(vec![el(kind, "v1", 0, 0, 0, 100, props(&tokens))]);
            let text = export_text(&doc).text;
            let import = crate::falstad::parse_falstad_text(&text).unwrap();
            let v = import
                .document
                .elements
                .iter()
                .find(|e| e.kind == kind)
                .unwrap();
            for (key, value) in &tokens {
                let stored = v.params.get(*key).copied().unwrap_or(0.0);
                assert!(
                    (stored - value).abs() < 1e-9,
                    "{kind}: {key} stored {stored}, expected {value}"
                );
            }
        }
    }

    #[test]
    fn rails_and_clock_round_trip_through_import() {
        for (kind, values) in [
            ("voltage_rail", props(&[("voltage_v", 9.0)])),
            (
                "variable_rail",
                props(&[
                    ("min_voltage_v", -2.0),
                    ("max_voltage_v", 8.0),
                    ("voltage_v", 3.5),
                ]),
            ),
            (
                "clock_source",
                props(&[
                    ("frequency_hz", 500.0),
                    ("amplitude_v", 2.5),
                    ("bias_v", 2.5),
                    ("phase_rad", 0.25),
                    ("duty_cycle", 0.4),
                ]),
            ),
        ] {
            let doc = document(vec![el(kind, "rail1", 0, 0, 0, 100, values.clone())]);
            let text = export_text(&doc).text;
            let import = crate::falstad::parse_falstad_text(&text).unwrap();
            let rail = import
                .document
                .elements
                .iter()
                .find(|element| element.kind == kind)
                .unwrap();
            for (key, value) in values {
                let stored = rail.params.get(&key).copied().unwrap_or(0.0);
                assert!(
                    (stored - value).abs() < 1e-9,
                    "{kind}: {key} stored {stored}, expected {value}"
                );
            }
        }
    }

    #[test]
    fn sweep_source_round_trips_supported_text_flags_and_parameters() {
        let doc = document(vec![el(
            "sweep_source",
            "sw1",
            0,
            0,
            0,
            100,
            props(&[
                ("min_frequency_hz", 10.0),
                ("max_frequency_hz", 2000.0),
                ("amplitude_v", 3.5),
                ("sweep_time_s", 0.25),
                ("logarithmic", 1.0),
                ("bidirectional", 1.0),
            ]),
        )]);
        let text = export_text(&doc).text;
        assert_eq!(
            text.lines().nth(1).unwrap(),
            "170 0 0 0 100 3 10 2000 3.5 0.25"
        );
        let import = crate::falstad::parse_falstad_text(&text).unwrap();
        let source = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "sweep_source")
            .unwrap();
        for (key, value) in [
            ("min_frequency_hz", 10.0),
            ("max_frequency_hz", 2000.0),
            ("amplitude_v", 3.5),
            ("sweep_time_s", 0.25),
            ("logarithmic", 1.0),
            ("bidirectional", 1.0),
        ] {
            assert_eq!(source.params.get(key), Some(&value));
        }
        assert_eq!(source.nodes.len(), 1);
    }

    #[test]
    fn modulated_noise_and_limited_current_sources_round_trip() {
        let cases = [
            (
                "am_source",
                props(&[
                    ("carrier_frequency_hz", 1000.0),
                    ("signal_frequency_hz", 40.0),
                    ("amplitude_v", 5.0),
                ]),
                "200 0 0 0 100 0 1000 40 5",
            ),
            (
                "fm_source",
                props(&[
                    ("carrier_frequency_hz", 800.0),
                    ("signal_frequency_hz", 40.0),
                    ("amplitude_v", 4.0),
                    ("deviation_hz", 200.0),
                ]),
                "201 0 0 0 100 0 800 40 4 200",
            ),
            (
                "noise_source",
                props(&[("amplitude_v", 3.0), ("bias_v", 1.5), ("noise_seed", 13.0)]),
                "n 0 0 0 100 0 6 1 3 1.5 13 0.5",
            ),
            (
                "current_source",
                props(&[("current_a", 0.002), ("max_voltage_v", 6.0)]),
                "i 0 0 0 100 0 0.002 6",
            ),
        ];
        for (kind, values, expected_line) in cases {
            let doc = document(vec![el(kind, "source1", 0, 0, 0, 100, values.clone())]);
            let exported = export_text(&doc);
            assert!(
                exported.skipped.is_empty(),
                "{kind}: {:?}",
                exported.skipped
            );
            assert_eq!(exported.text.lines().nth(1).unwrap(), expected_line);
            let import = crate::falstad::parse_falstad_text(&exported.text).unwrap();
            let element = import
                .document
                .elements
                .iter()
                .find(|element| element.kind == kind)
                .unwrap();
            for (key, value) in values {
                assert_eq!(element.params.get(&key), Some(&value), "{kind}: {key}");
            }
        }
    }

    #[test]
    fn transformer_round_trips_flags_and_parameters() {
        let mut element = el(
            "transformer",
            "tx1",
            0,
            0,
            0,
            100,
            props(&[
                ("inductance_h", 0.01),
                ("turns_ratio", 2.0),
                ("coupling_coefficient", 0.999),
                ("reverse_polarity", 1.0),
                ("backward_euler", 1.0),
                ("initial_primary_current_a", 0.1),
                ("initial_secondary_current_a", -0.05),
            ]),
        );
        element.geometry = Some(Geometry {
            x1: 0,
            y1: 0,
            x2: 0,
            y2: 100,
            flags: 8,
        });
        let doc = document(vec![element]);
        let exported = export_text(&doc);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert_eq!(
            exported.text.lines().nth(1).unwrap(),
            "T 0 0 0 100 14 0.01 2 0.1 0.05 0.999"
        );
        let import = crate::falstad::parse_falstad_text(&exported.text).unwrap();
        let transformer = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "transformer")
            .unwrap();
        for (key, value) in [
            ("inductance_h", 0.01),
            ("turns_ratio", 2.0),
            ("coupling_coefficient", 0.999),
            ("reverse_polarity", 1.0),
            ("backward_euler", 1.0),
            ("initial_primary_current_a", 0.1),
            ("initial_secondary_current_a", -0.05),
        ] {
            assert_eq!(transformer.params.get(key), Some(&value), "{key}");
        }
        assert_eq!(transformer.nodes.len(), 4);
    }

    #[test]
    fn exports_tapped_custom_transformers_and_transmission_lines() {
        let mut custom = el(
            "custom_transformer",
            "ct",
            0,
            0,
            100,
            0,
            props(&[
                ("inductance_h", 0.02),
                ("coupling_coefficient", 0.98),
                ("backward_euler", 1.0),
            ]),
        );
        custom.nodes = vec!["a".into(), "b".into(), "c".into(), "d".into(), "e".into()];
        custom.winding_description = Some("1+1:1".to_string());
        let doc = document(vec![
            el(
                "tapped_transformer",
                "tt",
                0,
                0,
                100,
                0,
                props(&[
                    ("inductance_h", 0.01),
                    ("turns_ratio", 2.0),
                    ("coupling_coefficient", 0.99),
                ]),
            ),
            custom,
            el(
                "transmission_line",
                "tl",
                0,
                100,
                100,
                100,
                props(&[
                    ("delay_s", 1e-3),
                    ("characteristic_impedance_ohm", 75.0),
                    ("width", 32.0),
                ]),
            ),
        ]);
        let exported = export_text(&doc);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("169 "));
        assert!(exported.text.contains("406 "));
        assert!(exported.text.contains("171 "));

        let imported = crate::falstad::parse_falstad_text(&exported.text).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let custom = imported
            .document
            .elements
            .iter()
            .find(|element| element.kind == "custom_transformer")
            .unwrap();
        assert_eq!(custom.winding_description.as_deref(), Some("1+1:1"));
        assert_eq!(custom.params.get("backward_euler"), Some(&1.0));
        let line = imported
            .document
            .elements
            .iter()
            .find(|element| element.kind == "transmission_line")
            .unwrap();
        assert_eq!(line.params.get("characteristic_impedance_ohm"), Some(&75.0));
    }

    #[test]
    fn pulse_duty_round_trip_is_exact() {
        let doc = document(vec![el(
            "pulse_source",
            "p1",
            0,
            0,
            0,
            100,
            props(&[
                ("frequency_hz", 1000.0),
                ("amplitude_v", 2.5),
                ("pulse_width_s", 0.0002),
            ]),
        )]);
        let text = export_text(&doc).text;
        // duty = width * frequency = 0.2; importer stores width = duty / frequency.
        let import = crate::falstad::parse_falstad_text(&text).unwrap();
        let p = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "pulse_source")
            .unwrap();
        let width = p.params.get("pulse_width_s").copied().unwrap();
        assert!((width - 0.0002).abs() < 1e-12);
    }

    #[test]
    fn b1_current_and_capacitor_round_trip() {
        let doc = document(vec![
            el(
                "current_source",
                "i1",
                0,
                0,
                0,
                100,
                props(&[("current_a", 0.01)]),
            ),
            el(
                "capacitor",
                "c1",
                100,
                0,
                100,
                100,
                props(&[
                    ("capacitance_f", 1e-6),
                    ("initial_voltage_v", 2.5),
                    ("series_resistance_ohm", 12.0),
                ]),
            ),
            el(
                "inductor",
                "l1",
                0,
                100,
                0,
                200,
                props(&[("inductance_h", 1e-3)]),
            ),
        ]);
        let text = export_text(&doc).text;
        let import = crate::falstad::parse_falstad_text(&text).unwrap();
        let i = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "current_source")
            .unwrap();
        assert_eq!(i.params.get("current_a"), Some(&0.01));
        let c = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "capacitor")
            .unwrap();
        assert!((c.params.get("capacitance_f").copied().unwrap() - 1e-6).abs() < 1e-15);
        assert_eq!(c.params.get("initial_voltage_v"), Some(&2.5));
        assert_eq!(c.params.get("series_resistance_ohm"), Some(&12.0));
        let l = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "inductor")
            .unwrap();
        assert!((l.params.get("inductance_h").copied().unwrap() - 1e-3).abs() < 1e-15);
    }

    #[test]
    fn switch_and_bjt_and_mosfet_round_trip() {
        let doc = document(vec![
            el("switch", "s1", 0, 0, 100, 0, props(&[("closed", 1.0)])),
            el(
                "bjt",
                "b1",
                0,
                100,
                100,
                100,
                props(&[("pnp", 0.0), ("beta", 200.0)]),
            ),
            el(
                "mosfet",
                "m1",
                0,
                200,
                100,
                200,
                props(&[("pnp", 0.0), ("vt", 1.5), ("beta", 2.0)]),
            ),
        ]);
        let text = export_text(&doc).text;
        let import = crate::falstad::parse_falstad_text(&text).unwrap();
        let s = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "switch")
            .unwrap();
        assert_eq!(s.params.get("closed"), Some(&1.0));
        let b = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "bjt")
            .unwrap();
        assert_eq!(b.params.get("beta"), Some(&200.0));
        assert_eq!(b.params.get("pnp"), Some(&0.0));
        let m = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "mosfet")
            .unwrap();
        assert_eq!(m.params.get("beta"), Some(&2.0));
        assert_eq!(m.params.get("vt"), Some(&1.5));
    }

    #[test]
    fn mosfet_body_diodes_and_bulk_terminal_round_trip() {
        let document = document(vec![
            el(
                "mosfet",
                "m0",
                0,
                0,
                100,
                0,
                props(&[
                    ("pnp", 1.0),
                    ("vt", 1.5),
                    ("beta", 0.02),
                    ("body_diode", 1.0),
                ]),
            ),
            el(
                "mosfet_body",
                "m1",
                100,
                100,
                100,
                200,
                props(&[
                    ("pnp", 0.0),
                    ("vt", 1.5),
                    ("beta", 0.02),
                    ("body_diode", 1.0),
                ]),
            ),
        ]);
        let export = export_text(&document);
        assert!(export.skipped.is_empty());
        assert!(export.text.contains("f 0 0 100 0 33 1.5 0.02"));
        assert!(export.text.contains("f 100 100 100 200 96 1.5 0.02"));

        let import = crate::falstad::parse_falstad_text(&export.text).unwrap();
        let three_terminal = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "mosfet")
            .unwrap();
        assert_eq!(three_terminal.params.get("pnp"), Some(&1.0));
        assert_eq!(three_terminal.params.get("body_diode"), Some(&1.0));
        let mosfet = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "mosfet_body")
            .unwrap();
        assert_eq!(mosfet.nodes.len(), 4);
        assert_eq!(mosfet.params.get("body_diode"), Some(&1.0));
    }

    #[test]
    fn diode_preset_round_trip() {
        let doc = document(vec![el(
            "diode",
            "d1",
            0,
            0,
            0,
            100,
            props(&[("is_a", 1.7143528192808883e-7), ("emission", 2.0)]),
        )]);
        let text = export_text(&doc).text;
        let import = crate::falstad::parse_falstad_text(&text).unwrap();
        let d = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "diode")
            .unwrap();
        assert!((d.params.get("is_a").copied().unwrap() - 1.7143528192808883e-7).abs() < 1e-25);
        assert!((d.params.get("emission").copied().unwrap() - 2.0).abs() < 1e-12);
    }

    #[test]
    fn custom_diode_parameters_are_emitted_as_model_records() {
        let doc = document(vec![el(
            "diode",
            "d1",
            0,
            0,
            0,
            100,
            props(&[("is_a", 1e-10), ("emission", 1.0)]),
        )]);
        let export = export_text(&doc);
        assert!(export.skipped.is_empty());
        assert!(export.text.contains("34 electrow-d1 0 1e-10"));
        let import = crate::falstad::parse_falstad_text(&export.text).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let diode = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "diode")
            .unwrap();
        assert_eq!(diode.params["is_a"], 1e-10);
        assert_eq!(diode.params["emission"], 1.0);
        assert_eq!(diode.params["series_resistance_ohm"], 0.0);
    }

    #[test]
    fn elements_missing_geometry_are_skipped() {
        let mut element = el(
            "resistor",
            "r1",
            0,
            0,
            100,
            0,
            props(&[("resistance_ohm", 10000.0)]),
        );
        element.geometry = None;
        let doc = document(vec![element]);
        let export = export_text(&doc);
        assert_eq!(export.skipped.len(), 1);
        assert_eq!(export.skipped[0].reason, "missing geometry");
    }

    #[test]
    fn unsupported_kinds_are_skipped() {
        let doc = document(vec![
            el("vactrol", "v1", 0, 0, 0, 100, HashMap::new()),
            el("relay_spdt", "relay", 0, 0, 80, 40, HashMap::new()),
        ]);
        let export = export_text(&doc);
        assert_eq!(export.skipped.len(), 2);
        assert!(export.skipped[0]
            .reason
            .contains("not supported by Falstad text export"));
    }

    #[test]
    fn header_reflects_options() {
        let mut doc = document(vec![]);
        doc.options.max_time_step_s = 1e-5;
        doc.options.min_time_step_s = 1e-8;
        doc.options.adjust_time_step = true;
        doc.options.voltage_range = 12.0;
        let text = export_text(&doc).text;
        let header = text.lines().next().unwrap();
        assert!(header.starts_with("$ 64 "));
        assert!(header.contains("1e-5") || header.contains("0.00001"));
        assert!(header.contains("12"));
        assert!(header.contains("1e-8") || header.contains("0.00000001"));
    }
}
