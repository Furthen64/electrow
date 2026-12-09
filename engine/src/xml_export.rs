//! CircuitJS XML export for the subset supported by the XML importer.

use crate::circuit_doc::{CircuitDocument, CircuitElement, Geometry};
use crate::models;

#[derive(Clone, Debug, PartialEq)]
pub struct XmlExport {
    pub text: String,
    pub skipped: Vec<SkippedElement>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SkippedElement {
    pub id: String,
    pub reason: String,
}

fn number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    format!("{value:?}")
}

fn param(element: &CircuitElement, key: &str, default: f64) -> Result<f64, String> {
    let value = element.params.get(key).copied().unwrap_or(default);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{key} is not finite"))
    }
}

fn binary(value: f64, name: &str) -> Result<bool, String> {
    match value {
        0.0 => Ok(false),
        1.0 => Ok(true),
        _ => Err(format!("{name} must be 0 or 1")),
    }
}

fn positive(value: f64, name: &str) -> Result<f64, String> {
    if value > 0.0 {
        Ok(value)
    } else {
        Err(format!("{name} must be positive"))
    }
}

fn non_negative(value: f64, name: &str) -> Result<f64, String> {
    if value >= 0.0 {
        Ok(value)
    } else {
        Err(format!("{name} must be non-negative"))
    }
}

fn require_default_parameters(element: &CircuitElement, keys: &[&str]) -> Result<(), String> {
    let defaults = models::model_spec(&element.kind)
        .map(|spec| spec.default_params())
        .unwrap_or_default();
    for key in keys {
        let value = param(element, key, *defaults.get(*key).unwrap_or(&0.0))?;
        let default = defaults.get(*key).copied().unwrap_or(0.0);
        if !close(value, default) {
            return Err(format!("{key} is not represented by CircuitJS XML"));
        }
    }
    Ok(())
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn attrs(tag: &str, geometry: &Geometry, attributes: &[(&str, String)]) -> String {
    let mut result = format!(
        "  <{tag} x=\"{} {} {} {}\" f=\"{}\"",
        geometry.x1, geometry.y1, geometry.x2, geometry.y2, geometry.flags
    );
    for (name, value) in attributes {
        result.push_str(&format!(" {name}=\"{}\"", escape(value)));
    }
    result.push_str("/>\n");
    result
}

fn attr_num(name: &str, value: f64) -> (&str, String) {
    (name, number(value))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-10 * a.abs().max(b.abs()).max(1e-300)
}

fn matching_preset<'a>(kind: &str, element: &'a CircuitElement) -> Option<&'static str> {
    let defaults = models::model_spec(kind)?.default_params();
    let display_keys = ["color_r", "color_g", "color_b", "max_brightness_current_a"];
    models::presets_for(kind).iter().find_map(|preset| {
        let matching_params = preset
            .params
            .iter()
            .filter(|(key, _)| !(kind == "zener" && *key == "breakdown_v"))
            .collect::<Vec<_>>();
        let accepted_key = |key: &str| {
            matching_params.iter().any(|(preset_key, _)| **preset_key == *key)
                || (kind == "led" && display_keys.contains(&key))
                || (kind == "zener" && key == "breakdown_v")
        };
        (element.params.keys().all(|key| accepted_key(key))
            && matching_params.iter().all(|(key, value)| {
                element
                    .params
                    .get(*key)
                    .copied()
                    .or_else(|| defaults.get(*key).copied())
                    .is_some_and(|stored| close(stored, *value))
            }))
        .then_some(preset.name)
    })
}

fn custom_bjt_model(element: &CircuitElement) -> Result<Option<(String, String)>, String> {
    if element.kind != "bjt" { return Ok(None); }
    let defaults = models::model_spec("bjt").unwrap().default_params();
    let is_a = param(element, "is_a", defaults["is_a"])?;
    let emission = param(element, "emission", defaults["emission"])?;
    let model_spec = models::model_spec("bjt").unwrap();
    for (key, value) in [("is_a", is_a), ("emission", emission)] {
        let spec = model_spec.params.iter().find(|parameter| parameter.key == key).unwrap();
        if models::check_model_param_value("bjt", spec, value).is_some() {
            return Err(format!("invalid BJT {key} model parameter"));
        }
    }
    if close(is_a, defaults["is_a"]) && close(emission, defaults["emission"]) { return Ok(None); }
    let name = format!("electrow-{}", element.id);
    let definition = format!(
        "  <tm nm=\"{}\" f=\"0\" is=\"{}\" ikf=\"0\" ise=\"0\" ne=\"1.5\" ikr=\"0\" isc=\"0\" nc=\"2\" nf=\"{}\" nr=\"1\" vaf=\"0\" var=\"0\" br=\"1\"/>\n",
        escape(&name), number(is_a), number(emission));
    Ok(Some((name, definition)))
}

fn encode_element(element: &CircuitElement, geometry: &Geometry) -> Result<String, String> {
    let p = |name, default| param(element, name, default);
    let numeric = |tag: &str, entries: &[(&str, f64)]| {
        let attributes: Vec<_> = entries
            .iter()
            .map(|(key, value)| {
                if matches!(*key, "wf" | "wi" | "pn") {
                    (*key, (*value as i64).to_string())
                } else {
                    attr_num(key, *value)
                }
            })
            .collect();
        Ok(attrs(tag, geometry, &attributes))
    };
    match element.kind.as_str() {
        "wire" => Ok(attrs("w", geometry, &[])),
        "ground" => Ok(attrs("g", geometry, &[])),
        "resistor" => numeric(
            "r",
            &[("r", positive(p("resistance_ohm", 100.0)?, "resistance")?)],
        ),
        "voltage_rail" => numeric("R", &[("maxv", p("voltage_v", 5.0)?), ("wf", 0.0)]),
        "clock_source" => {
            let mut g = geometry.clone();
            g.flags |= 1;
            let frequency = positive(p("frequency_hz", 100.0)?, "frequency")?;
            let duty = p("duty_cycle", 0.5)?;
            if !(0.0..=1.0).contains(&duty) {
                return Err("duty_cycle must be between 0 and 1".to_string());
            }
            let values = [
                attr_num("maxv", p("amplitude_v", 5.0)?),
                attr_num("bias", p("bias_v", 0.0)?),
                attr_num("fr", frequency),
                attr_num("phaseShift", p("phase_rad", 0.0)?),
                attr_num("dutyCycle", duty),
                ("wf", "2".to_string()),
            ];
            Ok(attrs("R", &g, &values))
        }
        "noise_source" => {
            let amplitude = p("amplitude_v", 5.0)?;
            let bias = p("bias_v", 0.0)?;
            let seed = p("noise_seed", 1.0)?;
            positive(amplitude, "noise amplitude")?;
            numeric(
                "R",
                &[
                    ("maxv", amplitude),
                    ("bias", bias),
                    ("seed", seed),
                    ("wf", 6.0),
                ],
            )
        }
        "voltage_source" => numeric("v", &[("maxv", p("voltage_v", 5.0)?), ("wf", 0.0)]),
        "sine_source" | "square_source" | "triangle_source" | "sawtooth_source"
        | "pulse_source" => {
            let waveform = match element.kind.as_str() {
                "sine_source" => 1.0,
                "square_source" => 2.0,
                "triangle_source" => 3.0,
                "sawtooth_source" => 4.0,
                _ => 5.0,
            };
            let frequency = positive(p("frequency_hz", 1.0)?, "frequency")?;
            let mut values = vec![
                ("maxv", p("amplitude_v", 5.0)?),
                ("bias", p("bias_v", 0.0)?),
                ("fr", frequency),
                ("phaseShift", p("phase_rad", 0.0)?),
                ("wf", waveform),
            ];
            if waveform == 2.0 {
                let duty = p("duty_cycle", 0.5)?;
                if !(0.0..=1.0).contains(&duty) {
                    return Err("duty_cycle must be between 0 and 1".to_string());
                }
                values.push(("dutyCycle", duty));
            } else if waveform == 5.0 {
                let duty = p("pulse_width_s", 0.0)? * frequency;
                if !(0.0..=1.0).contains(&duty) {
                    return Err("pulse width must be within one period".to_string());
                }
                values.push(("dutyCycle", duty));
            }
            numeric("v", &values)
        }
        "current_source" => {
            let current = p("current_a", 0.01)?;
            let max_voltage = p("max_voltage_v", 0.0)?;
            if current == 0.0 {
                return Err("zero current is imported as 0.01 A by CircuitJS".to_string());
            }
            if max_voltage < 0.0 {
                return Err("compliance voltage must be non-negative".to_string());
            }
            numeric("i", &[("cu", current), ("mv", max_voltage)])
        }
        "capacitor" => {
            let polarized = p("polarized", 0.0)?;
            if polarized != 0.0 && polarized != 1.0 {
                return Err("polarized must be 0 or 1".to_string());
            }
            let capacitance = positive(p("capacitance_f", 1e-6)?, "capacitance")?;
            let initial_voltage = p("initial_voltage_v", 0.0)?;
            let series_resistance =
                non_negative(p("series_resistance_ohm", 0.0)?, "series resistance")?;
            if polarized == 1.0 {
                let max_reverse_voltage =
                    non_negative(p("max_reverse_voltage_v", 1.0)?, "max reverse voltage")?;
                numeric(
                    "pc",
                    &[
                        ("c", capacitance),
                        ("iv", initial_voltage),
                        ("sr", series_resistance),
                        ("mv", max_reverse_voltage),
                    ],
                )
            } else {
                numeric(
                    "c",
                    &[
                        ("c", capacitance),
                        ("iv", initial_voltage),
                        ("sr", series_resistance),
                    ],
                )
            }
        }
        "inductor" => {
            let mut g = geometry.clone();
            g.flags = (g.flags & !2) | if p("integration_mode", 0.0)? == 1.0 { 2 } else { 0 };
            Ok(attrs("l", &g, &[
                attr_num("l", positive(p("inductance_h", 1e-3)?, "inductance")?),
                attr_num("ic", p("initial_current_a", 0.0)?),
                attr_num("isat", p("saturation_current_a", 0.0)?),
            ]))
        }
        "diode" | "led" | "zener" => {
            let model = matching_preset(&element.kind, element);
            let defaults = models::model_spec(&element.kind).unwrap().default_params();
            let mut custom_definition = String::new();
            let xml_model = if let Some(model) = model {
                if model.starts_with("default") { "default".to_string() } else { model.to_string() }
            } else {
                if element.params.keys().any(|key| !defaults.contains_key(key)) {
                    return Err(format!("{} has unknown model parameters", element.kind));
                }
                let mut model_values = Vec::new();
                for spec in models::model_spec(&element.kind).unwrap().params {
                    let value = p(spec.key, *defaults.get(spec.key).unwrap())?;
                    if let Some(reason) = models::check_model_param_value(&element.kind, spec, value) {
                        return Err(format!("{}: {reason}", spec.key));
                    }
                    model_values.push((spec.key, value));
                }
                let name = format!("electrow-{}", element.id);
                custom_definition = format!(
                    "  <dm nm=\"{}\" f=\"0\" is=\"{}\" rs=\"{}\" n=\"{}\" bv=\"{}\"/>\n",
                    escape(&name),
                    number(model_values.iter().find(|(key, _)| *key == "is_a").unwrap().1),
                    number(model_values.iter().find(|(key, _)| *key == "series_resistance_ohm").unwrap().1),
                    number(model_values.iter().find(|(key, _)| *key == "emission").unwrap().1),
                    number(model_values.iter().find(|(key, _)| *key == "breakdown_v").unwrap().1),
                );
                name
            };
            let xml_model = if xml_model.starts_with("default") { "default" } else { &xml_model };
            let mut values = vec![("mo", xml_model.to_string())];
            if element.kind == "zener" {
                if let Some(value) = element.params.get("breakdown_v") {
                    if !value.is_finite() {
                        return Err("breakdown_v is not finite".to_string());
                    }
                    values.push(("zvoltage", number(positive(*value, "breakdown voltage")?)));
                }
            }
            if element.kind == "led" {
                let defaults = models::model_spec("led").unwrap().default_params();
                for (key, attribute) in [("color_r", "cr"), ("color_g", "cg"), ("color_b", "cb")] {
                    let value = p(key, *defaults.get(key).unwrap())?;
                    if !(0.0..=1.0).contains(&value) {
                        return Err(format!("{key} must be in [0, 1]"));
                    }
                    values.push((attribute, number(value)));
                }
                let max_current = positive(
                    p("max_brightness_current_a", *defaults.get("max_brightness_current_a").unwrap())?,
                    "maximum-brightness current",
                )?;
                values.push(("mbc", number(max_current)));
            }
            let element_xml = attrs(
                match element.kind.as_str() {
                    "led" => "LED",
                    "zener" => "Zener",
                    _ => "d",
                },
                geometry,
                &values
                    .iter()
                    .map(|(k, v)| (*k, v.clone()))
                    .collect::<Vec<_>>(),
            );
            Ok(format!("{custom_definition}{element_xml}"))
        }
        "tunnel_diode" => Ok(attrs("TunnelDiode", geometry, &[])),
        "switch" => {
            let closed = p("closed", 0.0)?;
            if closed != 0.0 && closed != 1.0 {
                return Err("switch closed state must be 0 or 1".to_string());
            }
            let mut values = vec![("p", if closed == 1.0 { "0" } else { "1" }.to_string())];
            values.push(("mm", if p("momentary", 0.0)? == 1.0 { "true" } else { "false" }.to_string()));
            if let Some(resistance) = element.params.get("resistance_ohm") {
                if !resistance.is_finite() || *resistance <= 0.0 {
                    return Err("switch resistance must be positive and finite".to_string());
                }
                values.push(("r", number(*resistance)));
            }
            Ok(attrs("s", geometry, &values))
        }
        "transformer" => {
            let inductance = positive(p("inductance_h", 4.0)?, "inductance")?;
            let ratio = positive(p("turns_ratio", 1.0)?, "turns ratio")?;
            let coupling = p("coupling_coefficient", 0.999)?;
            if coupling <= 0.0 || coupling >= 1.0 {
                return Err("coupling coefficient must be in (0, 1)".to_string());
            }
            let mut values = vec![
                ("in", number(inductance)),
                ("ra", number(ratio)),
                ("co", number(coupling)),
                ("c0", number(p("initial_primary_current_a", 0.0)?)),
                ("c1", number(p("initial_secondary_current_a", 0.0)? * if p("reverse_polarity", 0.0)? == 1.0 { -1.0 } else { 1.0 })),
            ];
            let flags = (geometry.flags & !(2 | 4))
                | if binary(p("backward_euler", 0.0)?, "backward_euler")? {
                    2
                } else {
                    0
                }
                | if binary(p("reverse_polarity", 0.0)?, "reverse_polarity")? {
                    4
                } else {
                    0
                };
            values.push(("f", flags.to_string()));
            let mut out = format!(
                "  <T x=\"{} {} {} {}\"",
                geometry.x1, geometry.y1, geometry.x2, geometry.y2
            );
            for (key, value) in values {
                out.push_str(&format!(" {key}=\"{}\"", escape(&value)));
            }
            out.push_str("/>\n");
            Ok(out)
        }
        "tapped_transformer" => {
            let inductance = positive(p("inductance_h", 4.0)?, "inductance")?;
            let ratio = positive(p("turns_ratio", 1.0)?, "turns ratio")?;
            let coupling = p("coupling_coefficient", 0.99)?;
            if coupling <= 0.0 || coupling >= 1.0 {
                return Err("coupling coefficient must be in (0, 1)".to_string());
            }
            let flags = geometry.flags
                | if binary(p("backward_euler", 0.0)?, "backward_euler")? {
                    2
                } else {
                    0
                };
            numeric(
                "tt",
                &[
                    ("in", inductance),
                    ("ra", ratio),
                    ("co", coupling),
                    ("c0", 0.0),
                    ("c1", 0.0),
                    ("c2", 0.0),
                ],
            )
            .map(|mut line| {
                if flags != geometry.flags {
                    line = line.replacen(
                        &format!("f=\"{}\"", geometry.flags),
                        &format!("f=\"{flags}\""),
                        1,
                    );
                }
                line
            })
        }
        "custom_transformer" => {
            let description = element
                .winding_description
                .as_deref()
                .ok_or_else(|| "missing winding description".to_string())?;
            let winding = models::parse_custom_transformer_description(description)
                .map_err(|why| format!("invalid winding description: {why}"))?;
            if winding.node_count != element.nodes.len() {
                return Err("terminal count does not match winding description".to_string());
            }
            let flags = geometry.flags
                | if binary(p("backward_euler", 0.0)?, "backward_euler")? {
                    2
                } else {
                    0
                };
            let saved = std::iter::repeat_n("0", winding.windings.len())
                .collect::<Vec<_>>()
                .join(" ");
            let inductance = positive(p("inductance_h", 4.0)?, "inductance")?;
            let coupling = p("coupling_coefficient", 0.999)?;
            if coupling <= 0.0 || coupling >= 1.0 {
                return Err("coupling coefficient must be in (0, 1)".to_string());
            }
            let values = vec![
                ("in", number(inductance)),
                ("cc", number(coupling)),
                ("ds", description.to_string()),
                ("nc", winding.windings.len().to_string()),
                ("ci", saved),
            ];
            let mut g = geometry.clone();
            g.flags = flags;
            Ok(attrs("CustomTransformer", &g, &values))
        }
        "transmission_line" => {
            let delay = positive(p("delay_s", 1000.0 * 5e-6)?, "delay")?;
            let impedance = positive(
                p("characteristic_impedance_ohm", 75.0)?,
                "characteristic impedance",
            )?;
            let width = p("width", 32.0)?;
            if width <= 0.0 || width > 1_000_000.0 || width.fract() != 0.0 {
                return Err("width must be a positive integer no greater than 1000000".to_string());
            }
            numeric("tl", &[("de", delay), ("im", impedance), ("wi", width)])
        }
        "bjt" => {
            let pnp = p("pnp", 0.0)?;
            let pnp = binary(pnp, "BJT polarity")?;
            let model = custom_bjt_model(element)?;
            let mut attributes = vec![
                ("pn", if pnp { "-1".to_string() } else { "1".to_string() }),
                ("be", number(positive(p("beta", 100.0)?, "BJT beta")?)),
            ];
            if let Some((name, _)) = model { attributes.push(("mo", name)); }
            Ok(attrs("t", geometry, &attributes))
        }
        "mosfet" | "mosfet_body" => {
            require_default_parameters(element, &["max_vds_v", "max_id_a"])?;
            if p("pnp", 0.0)? != 0.0 {
                return Err("XML import does not preserve MOSFET polarity".to_string());
            }
            let body = element.kind == "mosfet_body";
            let diode = p("body_diode", if body { 1.0 } else { 0.0 })?;
            if diode != 0.0 && diode != 1.0 {
                return Err("body_diode must be 0 or 1".to_string());
            }
            if body && diode == 0.0 {
                return Err("body terminal requires body diodes in CircuitJS".to_string());
            }
            let mut g = geometry.clone();
            if diode != 0.0 {
                g.flags |= 32;
            } else {
                g.flags &= !32;
            }
            if body {
                g.flags |= 64;
            } else {
                g.flags &= !64;
            }
            let values = vec![
                ("vt", number(p("vt", 1.5)?)),
                ("be", number(positive(p("beta", 0.02)?, "MOSFET beta")?)),
            ];
            Ok(attrs("f", &g, &values))
        }
        "sweep_source" => {
            let logarithmic = binary(p("logarithmic", 0.0)?, "logarithmic")?;
            let bidirectional = binary(p("bidirectional", 0.0)?, "bidirectional")?;
            let min_frequency = positive(p("min_frequency_hz", 20.0)?, "minimum frequency")?;
            let max_frequency = positive(p("max_frequency_hz", 4000.0)?, "maximum frequency")?;
            if max_frequency <= min_frequency {
                return Err("maximum frequency must exceed minimum frequency".to_string());
            }
            let amplitude = positive(p("amplitude_v", 5.0)?, "amplitude")?;
            let sweep_time = positive(p("sweep_time_s", 0.1)?, "sweep time")?;
            let line = numeric(
                "sw",
                &[
                    ("mi", min_frequency),
                    ("ma", max_frequency),
                    ("mv", amplitude),
                    ("sw", sweep_time),
                ],
            )?;
            let flags = (geometry.flags & !3)
                | if logarithmic { 1 } else { 0 }
                | if bidirectional { 2 } else { 0 };
            Ok(line.replacen(
                &format!("f=\"{}\"", geometry.flags),
                &format!("f=\"{flags}\""),
                1,
            ))
        }
        "am_source" | "fm_source" => {
            let carrier = positive(p("carrier_frequency_hz", 1000.0)?, "carrier frequency")?;
            let signal = positive(p("signal_frequency_hz", 40.0)?, "signal frequency")?;
            let amplitude = positive(p("amplitude_v", 5.0)?, "amplitude")?;
            let mut values = vec![
                ("cf", number(carrier)),
                ("sf", number(signal)),
                ("mv", number(amplitude)),
            ];
            let tag = if element.kind == "am_source" {
                "AM"
            } else {
                "FM"
            };
            if tag == "FM" {
                values.push(("dv", number(p("deviation_hz", 200.0)?)));
            }
            Ok(attrs(tag, geometry, &values))
        }
        other => Err(format!(
            "kind {other:?} is not supported by CircuitJS XML export"
        )),
    }
}

pub fn export_xml(document: &CircuitDocument) -> XmlExport {
    let options = &document.options;
    let flags = (options.flags & !(64 | 128))
        | if options.adjust_time_step { 64 } else { 0 }
        | if options.auto_dc_on_reset { 128 } else { 0 };
    let mut text = format!(
        "<circuit f=\"{flags}\" ts=\"{}\" vr=\"{}\" mts=\"{}\">\n",
        number(options.max_time_step_s),
        number(options.voltage_range),
        number(options.min_time_step_s)
    );
    let mut skipped = Vec::new();
    let mut warnings = vec![
        "CircuitJS XML does not preserve Electrow element IDs or node labels; connectivity is reconstructed from geometry."
            .to_string(),
    ];
    for element in &document.elements {
        let Some(geometry) = &element.geometry else {
            skipped.push(SkippedElement {
                id: element.id.clone(),
                reason: "missing geometry".to_string(),
            });
            continue;
        };
        if [geometry.x1, geometry.y1, geometry.x2, geometry.y2]
            .iter()
            .any(|coord| coord.saturating_abs() > 1_000_000)
        {
            skipped.push(SkippedElement {
                id: element.id.clone(),
                reason: "coordinates out of range".to_string(),
            });
            continue;
        }
        match encode_element(element, geometry) {
            Ok(line) => {
                if let Ok(Some((_, model))) = custom_bjt_model(element) {
                    text.push_str(&model);
                }
                if matches!(
                    element.kind.as_str(),
                    "tapped_transformer" | "custom_transformer"
                ) {
                    warnings.push(format!(
                        "element {}: XML winding-current state is exported as zero; runtime winding currents are unavailable",
                        element.id
                    ));
                }
                text.push_str(&line);
            }
            Err(reason) => skipped.push(SkippedElement {
                id: element.id.clone(),
                reason,
            }),
        }
    }
    text.push_str("</circuit>\n");
    XmlExport {
        text,
        skipped,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit_doc::CircuitOptions;
    use std::collections::HashMap;

    fn element(
        id: &str,
        kind: &str,
        description: Option<&str>,
        params: &[(&str, f64)],
    ) -> CircuitElement {
        CircuitElement {
            id: id.into(),
            kind: kind.into(),
            nodes: if kind == "custom_transformer" {
                vec!["a".into(), "b".into(), "c".into(), "d".into(), "e".into()]
            } else {
                vec!["a".into(), "b".into()]
            },
            params: params
                .iter()
                .map(|(k, v)| ((*k).into(), *v))
                .collect::<HashMap<_, _>>(),
            geometry: Some(Geometry {
                x1: 0,
                y1: 0,
                x2: 100,
                y2: 0,
                flags: 0,
            }),
            winding_description: description.map(str::to_string),
            relay_id: None,
        }
    }

    #[test]
    fn magnetic_elements_export_and_round_trip() {
        let mut custom = element(
            "custom",
            "custom_transformer",
            Some("1+1:2"),
            &[
                ("inductance_h", 2.5),
                ("coupling_coefficient", 0.98),
                ("backward_euler", 1.0),
            ],
        );
        custom.nodes = vec!["a".into(), "b".into(), "c".into(), "d".into(), "e".into()];
        let document = CircuitDocument {
            options: CircuitOptions::default(),
            elements: vec![
                element(
                    "tt",
                    "tapped_transformer",
                    None,
                    &[
                        ("inductance_h", 3.0),
                        ("turns_ratio", 2.0),
                        ("coupling_coefficient", 0.95),
                    ],
                ),
                custom,
                element(
                    "tl",
                    "transmission_line",
                    None,
                    &[
                        ("delay_s", 0.002),
                        ("characteristic_impedance_ohm", 60.0),
                        ("width", 48.0),
                    ],
                ),
            ],
            ..CircuitDocument::default()
        };
        let exported = export_xml(&document);
        assert!(exported.text.contains("<tt "));
        assert!(exported.text.contains("<CustomTransformer "));
        assert!(exported.text.contains("ds=\"1+1:2\" nc=\"3\" ci=\"0 0 0\""));
        assert!(exported.text.contains("<tl "));
        assert!(exported.skipped.is_empty());
        let parsed = crate::xml_import::parse_xml_import(&exported.text).unwrap();
        assert_eq!(parsed.document.elements.len(), 3);
        assert_eq!(parsed.document.elements[0].kind, "tapped_transformer");
        assert_eq!(parsed.document.elements[0].params["inductance_h"], 3.0);
        assert_eq!(parsed.document.elements[0].params["turns_ratio"], 2.0);
        assert_eq!(
            parsed.document.elements[0].geometry.as_ref().unwrap().x2,
            100
        );
        assert_eq!(
            parsed.document.elements[1].winding_description.as_deref(),
            Some("1+1:2")
        );
        assert_eq!(parsed.document.elements[1].nodes.len(), 5);
        assert_eq!(parsed.document.elements[1].params["inductance_h"], 2.5);
        assert_eq!(parsed.document.elements[2].params["width"], 48.0);
        assert_eq!(parsed.document.elements[2].params["delay_s"], 0.002);
        assert_eq!(parsed.document.elements[2].geometry.as_ref().unwrap().y2, 0);
        assert!(exported
            .warnings
            .iter()
            .any(|warning| warning.contains("winding-current state is exported as zero")));
    }

    #[test]
    fn inductor_initial_current_integration_and_saturation_round_trip() {
        for mode in [0.0, 1.0] {
            let mut inductor = element("l1", "inductor", None, &[
                ("inductance_h", 0.1), ("initial_current_a", -0.3),
                ("integration_mode", mode),
            ]);
            inductor.geometry.as_mut().unwrap().flags = if mode == 0.0 { 2 } else { 0 };
            let mut document = CircuitDocument {
                elements: vec![inductor], ..CircuitDocument::default()
            };
            let exported = export_xml(&document);
            assert!(exported.skipped.is_empty());
            let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
            assert_eq!(imported.document.elements[0].params["initial_current_a"], -0.3);
            assert_eq!(imported.document.elements[0].params["integration_mode"], mode);
            document.elements[0].params.insert("saturation_current_a".to_string(), 0.5);
            let exported = export_xml(&document);
            assert!(exported.skipped.is_empty());
            let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
            assert_eq!(imported.document.elements[0].params["saturation_current_a"], 0.5);
        }
    }

    #[test]
    fn capacitor_configuration_round_trips() {
        let document = CircuitDocument {
            elements: vec![element(
                "c1",
                "capacitor",
                None,
                &[
                    ("capacitance_f", 1e-6),
                    ("initial_voltage_v", 2.5),
                    ("series_resistance_ohm", 12.0),
                ],
            )],
            ..CircuitDocument::default()
        };
        let exported = export_xml(&document);
        assert!(exported.skipped.is_empty());
        assert!(exported.text.contains("iv=\"2.5\" sr=\"12.0\""));
        let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
        let capacitor = &imported.document.elements[0];
        assert_eq!(capacitor.params.get("initial_voltage_v"), Some(&2.5));
        assert_eq!(capacitor.params.get("series_resistance_ohm"), Some(&12.0));
    }

    #[test]
    fn attributes_are_escaped_and_unrepresentable_elements_are_reported() {
        assert_eq!(escape("a&b<c>\"'"), "a&amp;b&lt;c&gt;&quot;&apos;");
        let mut custom = element(
            "custom",
            "custom_transformer",
            Some("1&<:2"),
            &[("inductance_h", 2.5), ("coupling_coefficient", 0.98)],
        );
        custom.nodes = vec!["a".into(), "b".into(), "c".into(), "d".into()];
        let unsupported = element("unknown", "vactrol", None, &[]);
        let mut lossy_bjt = element("bjt", "bjt", None, &[("beta", 100.0), ("is_a", 1e-10)]);
        lossy_bjt.params.insert("emission".into(), 1.0);
        let lossy_line = element(
            "line",
            "transmission_line",
            None,
            &[
                ("delay_s", 0.001),
                ("characteristic_impedance_ohm", 75.0),
                ("width", 32.5),
            ],
        );
        let output = export_xml(&CircuitDocument {
            elements: vec![custom, unsupported, lossy_bjt, lossy_line],
            ..CircuitDocument::default()
        });
        assert_eq!(output.skipped.len(), 3);
        assert!(output
            .skipped
            .iter()
            .any(|entry| entry.id == "custom"
                && entry.reason.contains("invalid winding description")));
        assert!(output.skipped.iter().any(|entry| entry.id == "unknown"));
        assert!(!output.skipped.iter().any(|entry| entry.id == "bjt"));
        assert!(output.text.contains("<tm nm=\"electrow-bjt\""));
        assert!(output
            .skipped
            .iter()
            .any(|entry| entry.id == "line" && entry.reason.contains("integer")));
    }

    #[test]
    fn xml_import_supported_kinds_are_exported_or_explicitly_skipped() {
        let kinds = [
            "wire",
            "ground",
            "resistor",
            "voltage_rail",
            "clock_source",
            "noise_source",
            "voltage_source",
            "sine_source",
            "square_source",
            "triangle_source",
            "sawtooth_source",
            "pulse_source",
            "current_source",
            "capacitor",
            "inductor",
            "transformer",
            "tapped_transformer",
            "custom_transformer",
            "transmission_line",
            "diode",
            "led",
            "zener",
            "tunnel_diode",
            "switch",
            "bjt",
            "mosfet",
            "mosfet_body",
            "sweep_source",
            "am_source",
            "fm_source",
        ];
        let elements: Vec<CircuitElement> = kinds
            .iter()
            .enumerate()
            .map(|(index, kind)| {
                let spec = models::model_spec(kind).unwrap();
                let winding_description = (*kind == "custom_transformer")
                    .then(|| models::default_custom_transformer_description(5).unwrap());
                let terminal_count = winding_description
                    .as_deref()
                    .and_then(|description| {
                        models::parse_custom_transformer_description(description).ok()
                    })
                    .map(|parsed| parsed.node_count)
                    .unwrap_or(spec.terminals.len());
                CircuitElement {
                    id: format!("e{index}"),
                    kind: (*kind).to_string(),
                    nodes: (0..terminal_count)
                        .map(|terminal| format!("n{index}_{terminal}"))
                        .collect(),
                    params: spec.default_params(),
                    geometry: Some(Geometry {
                        x1: index as i64 * 100,
                        y1: 0,
                        x2: index as i64 * 100 + 50,
                        y2: 50,
                        flags: 0,
                    }),
                    winding_description,
                    relay_id: None,
                }
            })
            .collect();
        let expected_params: Vec<_> = elements
            .iter()
            .map(|element: &CircuitElement| element.params.clone())
            .collect();
        let exported = export_xml(&CircuitDocument {
            elements,
            ..CircuitDocument::default()
        });
        assert!(
            exported
                .skipped
                .iter()
                .all(|entry| entry.id == "e19" && entry.reason.contains("XML-importable preset")),
            "{:?}",
            exported.skipped
        );
        let expected = kinds
            .iter()
            .enumerate()
            .filter(|(index, _)| {
                !exported
                    .skipped
                    .iter()
                    .any(|entry| entry.id == format!("e{index}"))
            })
            .map(|(index, kind)| (*kind, expected_params[index].clone()))
            .collect::<Vec<_>>();
        let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        assert_eq!(imported.document.elements.len(), expected.len());
        for (element, (expected_kind, expected_params)) in
            imported.document.elements.iter().zip(expected)
        {
            assert_eq!(element.kind, expected_kind);
            let defaults = models::model_spec(expected_kind)
                .map(|spec| spec.default_params())
                .unwrap_or_default();
            for (key, expected) in &expected_params {
                let actual = element
                    .params
                    .get(key)
                    .or_else(|| defaults.get(key))
                    .copied();
                assert_eq!(
                    actual,
                    Some(*expected),
                    "{}.{key} from XML: {}",
                    element.kind,
                    exported.text
                );
            }
            assert!(element
                .params
                .keys()
                .all(|key| expected_params.contains_key(key)));
        }
    }
}
