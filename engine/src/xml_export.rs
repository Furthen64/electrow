//! CircuitJS XML export for the subset supported by the XML importer.

use crate::circuit_doc::{CircuitDocument, CircuitElement, Geometry};
use crate::import_common::{
    controlled_current_input_posts, post_points, element_for_circuitjs, CONTROLLED_CHIP_FLIP_FLAGS,
};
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

fn attr_bool(name: &str, value: bool) -> (&str, String) {
    (name, value.to_string())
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
            matching_params
                .iter()
                .any(|(preset_key, _)| **preset_key == *key)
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
    if element.kind != "bjt" {
        return Ok(None);
    }
    let defaults = models::model_spec("bjt").unwrap().default_params();
    let is_a = param(element, "is_a", defaults["is_a"])?;
    let emission = param(element, "emission", defaults["emission"])?;
    let model_spec = models::model_spec("bjt").unwrap();
    for (key, value) in [("is_a", is_a), ("emission", emission)] {
        let spec = model_spec
            .params
            .iter()
            .find(|parameter| parameter.key == key)
            .unwrap();
        if models::check_model_param_value("bjt", spec, value).is_some() {
            return Err(format!("invalid BJT {key} model parameter"));
        }
    }
    if close(is_a, defaults["is_a"]) && close(emission, defaults["emission"]) {
        return Ok(None);
    }
    let name = format!("electrow-{}", element.id);
    let definition = format!(
        "  <tm nm=\"{}\" f=\"0\" is=\"{}\" ikf=\"0\" ise=\"0\" ne=\"1.5\" ikr=\"0\" isc=\"0\" nc=\"2\" nf=\"{}\" nr=\"1\" vaf=\"0\" var=\"0\" br=\"1\"/>\n",
        escape(&name), number(is_a), number(emission));
    Ok(Some((name, definition)))
}

fn encode_element(
    element: &CircuitElement,
    geometry: &Geometry,
    elements: &[CircuitElement],
) -> Result<String, String> {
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
        "ota_circuitjs" => {
            if geometry.flags != 0 {
                return Err("CircuitJS OTA orientation flags are unsupported".to_string());
            }
            numeric(
                "OTA",
                &[
                    ("pv", p("positive_supply_v", 9.0)?),
                    ("nv", p("negative_supply_v", -9.0)?),
                ],
            )
        }
        "norton_amp" => {
            if geometry.flags & !3 != 0 {
                return Err(
                    "Norton-amplifier orientation flags are not represented by CircuitJS XML"
                        .to_string(),
                );
            }
            let transimpedance = p("transimpedance_ohm", 100_000.0)?;
            if !close(transimpedance, 100_000.0) {
                return Err("CircuitJS Norton-amplifier composite only supports its default 100 kΩ transimpedance".to_string());
            }
            Ok(attrs("nor", geometry, &[]))
        }
        "vcvs" | "vccs" | "ccvs" | "cccs" => {
            let current_controlled = matches!(element.kind.as_str(), "ccvs" | "cccs");
            let allowed_flags =
                (if current_controlled { 3 } else { 1 }) | CONTROLLED_CHIP_FLIP_FLAGS;
            if geometry.flags & !allowed_flags != 0 {
                return Err(
                    "controlled-source orientation flags are not represented by CircuitJS XML"
                        .to_string(),
                );
            }
            let gain = p("gain", 1.0)?;
            if gain.abs() > 1e12 {
                return Err("gain is outside the supported finite range".to_string());
            }
            let offset = if matches!(element.kind.as_str(), "vcvs" | "ccvs") {
                p("offset_v", 0.0)?
            } else {
                p("offset_a", 0.0)?
            };
            if !offset.is_finite() || offset.abs() > 1e12 {
                return Err(
                    "controlled-source offset is outside the supported finite range".to_string(),
                );
            }
            let constant = if matches!(element.kind.as_str(), "vccs" | "cccs") {
                -offset
            } else {
                offset
            };
            let coefficient = match element.kind.as_str() {
                "vccs" | "cccs" => -gain,
                _ => gain,
            };
            let input_b_trim = if matches!(element.kind.as_str(), "vcvs" | "vccs") {
                p("input_b_trim", 0.0)?
            } else {
                0.0
            };
            if input_b_trim.abs() > 1e12 {
                return Err(
                    "controlled-source input B coefficient exceeds the supported range".to_string(),
                );
            }
            let input_count = if current_controlled {
                2
            } else {
                p("input_count", 2.0)? as usize
            };
            let with_constant = |base: String| {
                if constant < 0.0 {
                    format!("{}-{}", base, number(-constant))
                } else {
                    format!("{}+{}", base, number(constant))
                }
            };
            let expression = if matches!(element.kind.as_str(), "vcvs" | "vccs") {
                let coefficient = if element.kind == "vccs" { -gain } else { gain };
                if input_count == 2 && input_b_trim == 0.0 {
                    let base = format!("{}*(a-b)", number(coefficient));
                    if constant == 0.0 {
                        base
                    } else {
                        with_constant(base)
                    }
                } else {
                    let mut terms = Vec::new();
                    for input in 0..input_count {
                        let native = if input == 0 {
                            gain
                        } else if input == 1 {
                            -gain + input_b_trim
                        } else {
                            let key = format!("input_{}_gain", (b'a' + input as u8) as char);
                            element.params.get(&key).copied().unwrap_or(0.0)
                        };
                        let value = if element.kind == "vccs" {
                            -native
                        } else {
                            native
                        };
                        if value == 0.0 {
                            continue;
                        }
                        let magnitude =
                            format!("{}*{}", number(value.abs()), (b'a' + input as u8) as char);
                        terms.push(if terms.is_empty() {
                            if value < 0.0 {
                                format!("-{magnitude}")
                            } else {
                                magnitude
                            }
                        } else if value < 0.0 {
                            format!("-{magnitude}")
                        } else {
                            format!("+{magnitude}")
                        });
                    }
                    if constant != 0.0 || terms.is_empty() {
                        terms.push(if terms.is_empty() {
                            number(constant)
                        } else if constant < 0.0 {
                            format!("-{}", number(-constant))
                        } else {
                            format!("+{}", number(constant))
                        });
                    }
                    terms.concat()
                }
            } else {
                if constant == 0.0 {
                    format!("{}*a", number(coefficient))
                } else {
                    with_constant(format!("{}*a", number(coefficient)))
                }
            };
            let mut g = geometry.clone();
            if current_controlled {
                let control_id = element
                    .control_element_id
                    .as_deref()
                    .ok_or_else(|| "missing controlling voltage-source reference".to_string())?;
                let source = elements
                    .iter()
                    .find(|candidate| candidate.id == control_id)
                    .ok_or_else(|| {
                        "controlling voltage-source reference does not exist".to_string()
                    })?;
                if !matches!(source.kind.as_str(), "voltage_source" | "vcvs") {
                    return Err(
                        "controlling reference must be a voltage source or VCVS".to_string()
                    );
                }
                let source_posts = post_points(source)?;
                let control_posts = controlled_current_input_posts(element)?;
                if source_posts.get(..2) != Some(&control_posts[..]) {
                    return Err("current-control pins must coincide with the referenced voltage source or VCVS output pins in the same orientation".to_string());
                }
                // CircuitJS resolves the current input from this flag and the
                // chip's A+/A- pins, so retain the reference's SPICE-style mode.
                g.flags |= 2;
            }
            Ok(attrs(
                match element.kind.as_str() {
                    "vcvs" => "VCVS",
                    "vccs" => "VCCS",
                    "ccvs" => "CCVS",
                    _ => "CCCS",
                },
                &g,
                &[("ic", input_count.to_string()), ("ex", expression)],
            ))
        }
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
            g.flags = (g.flags & !2)
                | if p("integration_mode", 0.0)? == 1.0 {
                    2
                } else {
                    0
                };
            Ok(attrs(
                "l",
                &g,
                &[
                    attr_num("l", positive(p("inductance_h", 1e-3)?, "inductance")?),
                    attr_num("ic", p("initial_current_a", 0.0)?),
                    attr_num("isat", p("saturation_current_a", 0.0)?),
                ],
            ))
        }
        "diode" | "led" | "zener" => {
            let model = matching_preset(&element.kind, element);
            let defaults = models::model_spec(&element.kind).unwrap().default_params();
            let mut custom_definition = String::new();
            let xml_model = if let Some(model) = model {
                if model.starts_with("default") {
                    "default".to_string()
                } else {
                    model.to_string()
                }
            } else {
                if element.params.keys().any(|key| !defaults.contains_key(key)) {
                    return Err(format!("{} has unknown model parameters", element.kind));
                }
                let mut model_values = Vec::new();
                for spec in models::model_spec(&element.kind).unwrap().params {
                    let value = p(spec.key, *defaults.get(spec.key).unwrap())?;
                    if let Some(reason) =
                        models::check_model_param_value(&element.kind, spec, value)
                    {
                        return Err(format!("{}: {reason}", spec.key));
                    }
                    model_values.push((spec.key, value));
                }
                let name = format!("electrow-{}", element.id);
                custom_definition = format!(
                    "  <dm nm=\"{}\" f=\"0\" is=\"{}\" rs=\"{}\" n=\"{}\" bv=\"{}\"/>\n",
                    escape(&name),
                    number(
                        model_values
                            .iter()
                            .find(|(key, _)| *key == "is_a")
                            .unwrap()
                            .1
                    ),
                    number(
                        model_values
                            .iter()
                            .find(|(key, _)| *key == "series_resistance_ohm")
                            .unwrap()
                            .1
                    ),
                    number(
                        model_values
                            .iter()
                            .find(|(key, _)| *key == "emission")
                            .unwrap()
                            .1
                    ),
                    number(
                        model_values
                            .iter()
                            .find(|(key, _)| *key == "breakdown_v")
                            .unwrap()
                            .1
                    ),
                );
                name
            };
            let xml_model = if xml_model.starts_with("default") {
                "default"
            } else {
                &xml_model
            };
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
                    p(
                        "max_brightness_current_a",
                        *defaults.get("max_brightness_current_a").unwrap(),
                    )?,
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
        "analog_switch_spst" | "analog_switch_spdt" => {
            let ron = positive(p("on_resistance_ohm", 1.0)?, "switch on resistance")?;
            let roff = positive(p("off_resistance_ohm", 1e9)?, "switch off resistance")?;
            let on = p("threshold_on_v", 2.0)?;
            let off = p("threshold_off_v", 0.8)?;
            if !on.is_finite() || on != off {
                return Err(
                    "CircuitJS uses one analog-switch threshold; hysteresis cannot be exported"
                        .to_string(),
                );
            }
            let invert = p("invert_control", 0.0)? == 1.0;
            let pulldown = p("pulldown", 0.0)? == 1.0;
            let swap = p("swap_poles", 0.0)? == 1.0;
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
            let tag = if element.kind == "analog_switch_spdt" {
                "as2"
            } else {
                "as"
            };
            let mut switch_geometry = geometry.clone();
            switch_geometry.flags = flags;
            Ok(attrs(
                tag,
                &switch_geometry,
                &[
                    attr_num("ron", ron),
                    attr_num("roff", roff),
                    attr_num("th", on),
                ],
            ))
        }
        "analog_mux_2to1_single_ended"
        | "analog_mux_4to1"
        | "analog_mux_8to1"
        | "analog_mux_16to1"
        | "analog_mux_32to1"
        | "analog_mux_64to1" => {
            let ron = positive(p("on_resistance_ohm", 1.0)?, "mux on resistance")?;
            let roff = positive(p("off_resistance_ohm", 1e9)?, "mux off resistance")?;
            let on = p("threshold_on_v", 2.0)?;
            let off = p("threshold_off_v", 0.8)?;
            if !on.is_finite() || on != off {
                return Err(
                    "CircuitJS uses one analog-mux threshold; hysteresis cannot be exported"
                        .to_string(),
                );
            }
            let select_bits = match element.kind.as_str() {
                "analog_mux_16to1" => "4",
                "analog_mux_32to1" => "5",
                "analog_mux_64to1" => "6",
                "analog_mux_8to1" => "3",
                "analog_mux_2to1_single_ended" => "1",
                _ => "2",
            };
            Ok(attrs(
                "AnalogMux",
                geometry,
                &[
                    ("sb", select_bits.to_string()),
                    attr_num("ron", ron),
                    attr_num("rof", roff),
                    attr_num("thr", on),
                ],
            ))
        }
        "delay_buffer" => {
            let delay = non_negative(p("delay_s", 0.001)?, "delay")?;
            let threshold = p("threshold_v", 2.5)?;
            let high_voltage = non_negative(p("high_voltage_v", 5.0)?, "high voltage")?;
            Ok(attrs(
                "DelayBuffer",
                geometry,
                &[
                    attr_num("dl", delay),
                    attr_num("th", threshold),
                    attr_num("hv", high_voltage),
                ],
            ))
        }
        "phototransistor_opto" => {
            let ctr = positive(p("current_transfer_ratio", 1.0)?, "optocoupler CTR")?;
            Ok(attrs("Optocoupler", geometry, &[attr_num("ctr", ctr)]))
        }
        "current_conveyor" => {
            let gain = p("gain", 1.0)?;
            if gain.abs() > 1e6 {
                return Err("current-conveyor gain magnitude exceeds 1e6".to_string());
            }
            Ok(attrs("CC2", geometry, &[attr_num("ga", gain)]))
        }
        "timer_555" => {
            require_default_parameters(element, &[])?;
            Ok(attrs("Timer", geometry, &[]))
        }
        "monostable" => {
            require_default_parameters(
                element,
                &["threshold_v", "high_voltage_v", "output_resistance_ohm"],
            )?;
            let delay = positive(p("delay_s", 0.01)?, "monostable period")?;
            let retriggerable = p("retriggerable", 0.0)?;
            if !matches!(retriggerable, 0.0 | 1.0) {
                return Err("monostable retriggerable must be 0 or 1".to_string());
            }
            Ok(attrs(
                "Monostable",
                geometry,
                &[attr_bool("rt", retriggerable == 1.0), attr_num("dl", delay)],
            ))
        }
        "phase_comparator" => {
            require_default_parameters(element, &["output_resistance_ohm"])?;
            let high_voltage =
                positive(p("high_voltage_v", 5.0)?, "phase-comparator high voltage")?;
            let attributes = if close(high_voltage, 5.0) {
                vec![]
            } else {
                vec![attr_num("hv", high_voltage)]
            };
            Ok(attrs("PhaseComp", geometry, &attributes))
        }
        "vco" => {
            if geometry.flags & (1 << 13) != 0 {
                return Err(
                    "CircuitJS VCO custom chip voltage is not modeled; export with the default 5 V chip level".to_string(),
                );
            }
            Ok(attrs("VCO", geometry, &[]))
        }
        "opamp" => {
            require_default_parameters(
                element,
                &[
                    "output_resistance_ohm",
                    "gain_bandwidth_hz",
                    "slew_rate_v_per_s",
                    "invert_inputs",
                ],
            )?;
            let max_output = p("output_max_v", 15.0)?;
            let min_output = p("output_min_v", -15.0)?;
            let gain = p("open_loop_gain", 100_000.0)?;
            if min_output >= max_output || !(0.0..=1e6).contains(&gain) || gain == 0.0 {
                return Err("op-amp limits or gain are outside the CircuitJS format".to_string());
            }
            Ok(attrs(
                "OpAmp",
                geometry,
                &[
                    attr_num("ma", max_output),
                    attr_num("mi", min_output),
                    attr_num("ga", gain),
                ],
            ))
        }
        "switch" => {
            let closed = p("closed", 0.0)?;
            if closed != 0.0 && closed != 1.0 {
                return Err("switch closed state must be 0 or 1".to_string());
            }
            let mut values = vec![("p", if closed == 1.0 { "0" } else { "1" }.to_string())];
            values.push((
                "mm",
                if p("momentary", 0.0)? == 1.0 {
                    "true"
                } else {
                    "false"
                }
                .to_string(),
            ));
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
                (
                    "c1",
                    number(
                        p("initial_secondary_current_a", 0.0)?
                            * if p("reverse_polarity", 0.0)? == 1.0 {
                                -1.0
                            } else {
                                1.0
                            },
                    ),
                ),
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
                (
                    "pn",
                    if pnp {
                        "-1".to_string()
                    } else {
                        "1".to_string()
                    },
                ),
                ("be", number(positive(p("beta", 100.0)?, "BJT beta")?)),
            ];
            if let Some((name, _)) = model {
                attributes.push(("mo", name));
            }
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
        let grid_element = element_for_circuitjs(element);
        let element = grid_element.as_ref().map_or(element, |(chip, _)| chip);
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
        match encode_element(element, geometry, &document.elements) {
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
                if let Some((_, leads)) = grid_element {
                    for lead in leads {
                        text.push_str(&attrs("w", &lead, &[]));
                    }
                }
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
            control_element_id: None,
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
            let mut inductor = element(
                "l1",
                "inductor",
                None,
                &[
                    ("inductance_h", 0.1),
                    ("initial_current_a", -0.3),
                    ("integration_mode", mode),
                ],
            );
            inductor.geometry.as_mut().unwrap().flags = if mode == 0.0 { 2 } else { 0 };
            let mut document = CircuitDocument {
                elements: vec![inductor],
                ..CircuitDocument::default()
            };
            let exported = export_xml(&document);
            assert!(exported.skipped.is_empty());
            let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
            assert_eq!(
                imported.document.elements[0].params["initial_current_a"],
                -0.3
            );
            assert_eq!(
                imported.document.elements[0].params["integration_mode"],
                mode
            );
            document.elements[0]
                .params
                .insert("saturation_current_a".to_string(), 0.5);
            let exported = export_xml(&document);
            assert!(exported.skipped.is_empty());
            let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
            assert_eq!(
                imported.document.elements[0].params["saturation_current_a"],
                0.5
            );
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
    fn controlled_source_xml_round_trip_preserves_gain_signs_and_branch_link() {
        let mut source = element("sense", "voltage_source", None, &[("voltage_v", 1.0)]);
        source.geometry = Some(Geometry {
            x1: 100,
            y1: 100,
            x2: 100,
            y2: 132,
            flags: 0,
        });
        source.nodes = vec!["sense+".into(), "sense-".into()];

        let mut vcvs = element("vcvs", "vcvs", None, &[("gain", 2.0), ("offset_v", 1.25)]);
        vcvs.geometry.as_mut().unwrap().x1 = 300;
        vcvs.nodes = vec!["vo+".into(), "vo-".into(), "in+".into(), "in-".into()];
        let mut vccs = element("vccs", "vccs", None, &[("gain", -0.5), ("offset_a", 0.02)]);
        vccs.geometry.as_mut().unwrap().x1 = 400;
        vccs.nodes = vec!["io+".into(), "io-".into(), "cin+".into(), "cin-".into()];

        let current_geometry = Geometry {
            x1: 100,
            y1: 100,
            x2: 164,
            y2: 100,
            flags: 0,
        };
        let mut ccvs = element("ccvs", "ccvs", None, &[("gain", 4.0), ("offset_v", -3.0)]);
        ccvs.geometry = Some(current_geometry.clone());
        ccvs.nodes = vec!["co+".into(), "co-".into()];
        ccvs.control_element_id = Some("sense".into());
        let mut cccs = element("cccs", "cccs", None, &[("gain", -3.0), ("offset_a", -0.04)]);
        cccs.geometry = Some(current_geometry);
        cccs.nodes = vec!["ci+".into(), "ci-".into()];
        cccs.control_element_id = Some("sense".into());

        let document = CircuitDocument {
            elements: vec![source, vcvs, vccs, ccvs, cccs],
            ..CircuitDocument::default()
        };
        let exported = export_xml(&document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<VCVS "));
        assert!(exported.text.contains("<VCCS "));
        assert!(exported.text.contains("<CCVS "));
        assert!(exported.text.contains("<CCCS "));
        assert!(exported.text.contains("ex=\"4.0*a-3.0\""));

        let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let params_by_kind: HashMap<_, _> = imported
            .document
            .elements
            .iter()
            .filter(|item| matches!(item.kind.as_str(), "vcvs" | "vccs" | "ccvs" | "cccs"))
            .map(|item| (item.kind.as_str(), item))
            .collect();
        assert_eq!(params_by_kind["vcvs"].params["gain"], 2.0);
        assert_eq!(params_by_kind["vcvs"].params["offset_v"], 1.25);
        assert_eq!(params_by_kind["vccs"].params["gain"], -0.5);
        assert_eq!(params_by_kind["vccs"].params["offset_a"], 0.02);
        assert_eq!(params_by_kind["ccvs"].params["gain"], 4.0);
        assert_eq!(params_by_kind["ccvs"].params["offset_v"], -3.0);
        assert_eq!(params_by_kind["cccs"].params["gain"], -3.0);
        assert_eq!(params_by_kind["cccs"].params["offset_a"], -0.04);
        assert_eq!(
            params_by_kind["ccvs"].control_element_id.as_deref(),
            Some("e1")
        );
        assert_eq!(
            params_by_kind["cccs"].control_element_id.as_deref(),
            Some("e1")
        );
    }

    #[test]
    fn grid_aligned_vcvs_keeps_output_connected_in_both_circuitjs_formats() {
        let mut chip = element("chip", "vcvs", None, &[]);
        chip.nodes = vec!["out".into(), "ref".into(), "a".into(), "b".into()];
        chip.geometry.as_mut().unwrap().flags = 1 << 16;
        let mut load = element("load", "resistor", None, &[("resistance_ohm", 1000.0)]);
        load.nodes = vec!["out".into(), "end".into()];
        load.geometry.as_mut().unwrap().x1 = 100;
        load.geometry.as_mut().unwrap().x2 = 160;
        let document = CircuitDocument {
            elements: vec![chip, load],
            ..CircuitDocument::default()
        };
        let xml = export_xml(&document);
        let text = crate::falstad::export_falstad_text(&document);
        assert!(xml.skipped.is_empty());
        assert!(text.skipped.is_empty());
        let xml = crate::xml_import::parse_xml_import(&xml.text).unwrap();
        let text = crate::falstad::parse_falstad_text(&text.text).unwrap();
        assert!(xml.unsupported.is_empty());
        assert!(text.unsupported.is_empty());
        for document in [xml.document, text.document] {
            let chip = document.elements.iter().find(|e| e.kind == "vcvs").unwrap();
            let load = document.elements.iter().find(|e| e.kind == "resistor").unwrap();
            assert!(document.elements.iter().any(|e| {
                e.kind == "wire" && e.nodes == [chip.nodes[0].clone(), load.nodes[0].clone()]
            }));
        }
    }

    #[test]
    fn controlled_voltage_sources_round_trip_independent_affine_inputs() {
        let mut vcvs = element(
            "vcvs",
            "vcvs",
            None,
            &[
                ("input_count", 3.0),
                ("gain", 2.0),
                ("input_b_trim", 5.0),
                ("input_c_gain", 4.0),
                ("offset_v", 1.0),
            ],
        );
        vcvs.nodes = vec![
            "o+".into(),
            "o-".into(),
            "i+".into(),
            "i-".into(),
            "ic".into(),
        ];
        let mut vccs = element(
            "vccs",
            "vccs",
            None,
            &[("gain", 0.25), ("input_b_trim", 0.75), ("offset_a", -0.125)],
        );
        vccs.nodes = vec!["io+".into(), "io-".into(), "ii+".into(), "ii-".into()];
        let exported = export_xml(&CircuitDocument {
            elements: vec![vcvs, vccs],
            ..CircuitDocument::default()
        });
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("ex=\"2.0*a+3.0*b+4.0*c+1.0\""));
        assert!(exported.text.contains("ex=\"-0.25*a-0.5*b+0.125\""));
        let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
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

    #[test]
    fn controlled_voltage_xml_round_trips_chip_flip_flags_and_pin_positions() {
        let cases = [
            (1024, 100, [(100, 100), (100, 132), (196, 100), (196, 132)]),
            (2048, 300, [(396, 132), (396, 100), (300, 132), (300, 100)]),
            (4096, 500, [(532, 164), (564, 164), (532, 68), (564, 68)]),
        ];
        let elements = cases
            .iter()
            .enumerate()
            .map(|(index, (flags, x, _))| {
                let mut source = element(
                    &format!("vcvs{index}"),
                    "vcvs",
                    None,
                    &[("input_count", 2.0), ("gain", 0.1)],
                );
                source.nodes = vec!["o+".into(), "o-".into(), "a".into(), "b".into()];
                source.geometry = Some(Geometry {
                    x1: *x,
                    y1: 100,
                    x2: *x + 64,
                    y2: 100,
                    flags: *flags,
                });
                source
            })
            .collect();
        let exported = export_xml(&CircuitDocument {
            elements,
            ..CircuitDocument::default()
        });
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        let imported = crate::xml_import::parse_xml_import(&exported.text).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        for ((flags, _, expected), element) in cases.iter().zip(&imported.document.elements) {
            assert_eq!(element.geometry.as_ref().unwrap().flags, *flags);
            assert_eq!(post_points(element).unwrap(), *expected);
        }
    }

    #[test]
    fn controlled_current_xml_export_skips_a_geometrically_unlinked_reference() {
        let mut source = element("sense", "voltage_source", None, &[("voltage_v", 1.0)]);
        source.geometry = Some(Geometry {
            x1: 100,
            y1: 100,
            x2: 100,
            y2: 132,
            flags: 0,
        });
        let mut ccvs = element("ccvs", "ccvs", None, &[("gain", 1.0)]);
        ccvs.geometry = Some(Geometry {
            x1: 200,
            y1: 100,
            x2: 264,
            y2: 100,
            flags: 0,
        });
        ccvs.control_element_id = Some("sense".into());
        let document = CircuitDocument {
            elements: vec![source, ccvs],
            ..CircuitDocument::default()
        };

        let exported = export_xml(&document);
        assert_eq!(exported.skipped.len(), 1);
        assert_eq!(exported.skipped[0].id, "ccvs");
        assert!(
            exported.skipped[0].reason.contains("must coincide"),
            "{}",
            exported.skipped[0].reason
        );
        assert!(!exported.text.contains("<CCVS "));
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
            "delay_buffer",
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
                    control_element_id: None,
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
