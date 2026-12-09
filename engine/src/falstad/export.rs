//! Falstad text-dump export for the supported subset.
//!
//! The exporter writes the same dump layout the importer reads: one `$`
//! header line followed by one element line per element. Elements with no
//! geometry or with kinds the reference dump cannot represent are listed
//! in `skipped` with a reason instead of being silently dropped or
//! substituted. Every record it writes re-imports to the same parameters.

use crate::circuit_doc::{CircuitDocument, CircuitElement, Geometry};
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
            preset.params.iter().any(|(preset_key, _)| *preset_key == key)
                || (kind == "led" && display_keys.contains(&key))
        };
        if params.keys().any(|key| !accepted(key)) {
            continue;
        }
        let matches = preset.params.iter().all(|(key, value)| {
            params.get(*key).copied().or_else(|| defaults.get(*key).copied())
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
        return Err(SkipOrEmit::Skip("unknown diode model parameters cannot be exported".to_string()));
    }
    let mut values = HashMap::new();
    for spec in models::model_spec(&element.kind).unwrap().params {
        let value = param(element, spec.key)
            .or_else(|| defaults.get(spec.key).copied())
            .ok_or_else(|| SkipOrEmit::Skip(format!("missing {} model parameter", spec.key)))?;
        if models::check_model_param_value(&element.kind, spec, value).is_some() {
            return Err(SkipOrEmit::Skip(format!("invalid {} model parameter", spec.key)));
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
    let is_a = param(element, "is_a").or_else(|| defaults.get("is_a").copied())
        .ok_or_else(|| SkipOrEmit::Skip("missing BJT saturation current".to_string()))?;
    let emission = param(element, "emission").or_else(|| defaults.get("emission").copied())
        .ok_or_else(|| SkipOrEmit::Skip("missing BJT emission coefficient".to_string()))?;
    let spec = models::model_spec("bjt").unwrap();
    for key in ["is_a", "emission"] {
        let value = if key == "is_a" { is_a } else { emission };
        let parameter = spec.params.iter().find(|parameter| parameter.key == key).unwrap();
        if models::check_model_param_value("bjt", parameter, value).is_some() {
            return Err(SkipOrEmit::Skip(format!("invalid BJT {key} model parameter")));
        }
    }
    let default_is = defaults["is_a"];
    let default_emission = defaults["emission"];
    if is_close(is_a, default_is) && is_close(emission, default_emission) {
        return Ok(None);
    }
    let name = escape_custom_description(&format!("electrow-{}", element.id));
    let line = format!("32 {name} 0 {} 0 0 1.5 0 0 2 {} 1 0 0 1", fmt_number(is_a), fmt_number(emission));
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
                param(element, key).or_else(|| defaults.get(key).copied()).unwrap_or(0.0)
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
            param(element, key).or_else(|| defaults.get(key).copied()).unwrap_or(0.0)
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
            fmt_number(color[0]), fmt_number(color[1]), fmt_number(color[2]), fmt_number(max_current)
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

fn emit_element_line(element: &CircuitElement) -> Result<String, SkipOrEmit> {
    let geometry = element
        .geometry
        .as_ref()
        .ok_or_else(|| SkipOrEmit::Skip("missing geometry".to_string()))?;
    geometry_line_checks(geometry)?;

    match element.kind.as_str() {
        "scr" => {
            let unsupported_params = [
                ("gate_forward_voltage_v", 0.6),
                ("on_voltage_v", 1.0),
                ("on_resistance_ohm", 1.0),
                ("off_conductance_s", 1e-9),
            ];
            if unsupported_params.iter().any(|(key, default)| {
                param(element, key).is_some_and(|value| (value - default).abs() > 1e-12 * default.abs().max(1.0))
            }) {
                return Err(SkipOrEmit::Skip("custom SCR branch parameters cannot be represented in Falstad text".to_string()));
            }
            let trigger = param(element, "gate_trigger_current_a").unwrap_or(1e-3);
            let holding = param(element, "holding_current_a").unwrap_or(5e-3);
            let gate_resistance = param(element, "gate_resistance_ohm").unwrap_or(100.0);
            if !trigger.is_finite() || trigger <= 0.0 || !holding.is_finite() || holding <= 0.0
                || !gate_resistance.is_finite() || gate_resistance <= 0.0
            {
                return Err(SkipOrEmit::Skip("SCR threshold and gate resistance parameters must be positive".to_string()));
            }
            Ok(format!(
                "177 {} {} {} {} {} 0 0 {} {} {}",
                geometry.x1, geometry.y1, geometry.x2, geometry.y2,
                geometry.flags | 1,
                fmt_number(trigger), fmt_number(holding), fmt_number(gate_resistance)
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
                | if param(element, "integration_mode").unwrap_or(0.0) == 1.0 { 2 } else { 0 };
            Ok(format!(
                "l {} {} {} {} {} {} 0 {} {}",
                geometry.x1, geometry.y1, geometry.x2, geometry.y2, flags,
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
                fmt_number(param(element, "initial_secondary_current_a").unwrap_or(0.0) * if flags & 4 != 0 { -1.0 } else { 1.0 }),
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
            let model_suffix = model.as_ref().map(|(name, _)| format!(" {name}")).unwrap_or_default();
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
                geometry.x1, geometry.y1, geometry.x2, geometry.y2,
                if param(element, "momentary").unwrap_or(0.0) == 1.0 { "true" } else { "false" }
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
        match emit_element_line(element) {
            Ok(line) => {
                if let Ok(Some((_, model_line))) = custom_diode_model_line(element) {
                    lines.push(model_line);
                }
                if let Ok(Some((_, model_line))) = custom_bjt_model_line(element) {
                    lines.push(model_line);
                }
                lines.push(line);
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
            let mut inductor = el("inductor", "l1", 0, 0, 100, 0,
                HashMap::from([
                    ("inductance_h".to_string(), 0.1),
                    ("initial_current_a".to_string(), -0.3),
                    ("integration_mode".to_string(), mode),
                ]));
            // Parameter state overrides stale imported geometry flags.
            inductor.geometry.as_mut().unwrap().flags = if mode == 0.0 { 2 } else { 0 };
            let exported = export_falstad_text(&document(vec![inductor.clone()]));
            assert!(exported.skipped.is_empty());
            let imported = crate::falstad::parse_falstad_text(&exported.text).unwrap();
            let params = &imported.document.elements[0].params;
            assert_eq!(params["initial_current_a"], -0.3);
            assert_eq!(params["integration_mode"], mode);
            inductor.params.insert("saturation_current_a".to_string(), 0.5);
            let exported = export_falstad_text(&document(vec![inductor]));
            assert!(exported.skipped.is_empty());
            let imported = crate::falstad::parse_falstad_text(&exported.text).unwrap();
            assert_eq!(imported.document.elements[0].params["saturation_current_a"], 0.5);
        }
    }

    #[test]
    fn text_switch_export_explicitly_skips_unrepresentable_contact_resistance() {
        let switch = el("switch", "sw", 0, 0, 100, 0, HashMap::from([
            ("closed".to_string(), 1.0), ("resistance_ohm".to_string(), 0.2),
        ]));
        let exported = export_falstad_text(&document(vec![switch]));
        assert_eq!(exported.skipped.len(), 1);
        assert!(exported.skipped[0].reason.contains("contact resistance"));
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
        let diode = import.document.elements.iter().find(|element| element.kind == "diode").unwrap();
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
