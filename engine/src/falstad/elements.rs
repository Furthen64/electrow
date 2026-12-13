//! Per-kind parameter mapping: raw tokens → Electrow component parameters.

use crate::circuit_doc::{CircuitElement, Geometry};
use crate::falstad::parser::RawElement;
use crate::falstad::UnsupportedRecord;
use crate::import_common::{ImportedBjtModel, ImportedDiodeModel, CONTROLLED_CHIP_FLIP_FLAGS};
use std::collections::HashMap;

pub(crate) fn map_kind(raw: &RawElement) -> Option<&'static str> {
    match raw.type_token.as_str() {
        "w" => Some("wire"),
        "g" => Some("ground"),
        "r" => Some("resistor"),
        "R" => Some("voltage_rail"),
        "172" => Some("variable_rail"),
        "170" => Some("sweep_source"),
        "200" => Some("am_source"),
        "201" => Some("fm_source"),
        "n" => Some("noise_source"),
        "v" => Some("voltage_source"),
        "i" => Some("current_source"),
        "c" | "209" => Some("capacitor"),
        "l" => Some("inductor"),
        "174" => Some("potentiometer"),
        "a" => Some("opamp"),
        "409" => Some("opamp_powered"),
        "d" => Some("diode"),
        "162" => Some("led"),
        "175" => Some("tunnel_diode"),
        "z" => Some("zener"),
        "t" => Some("bjt"),
        "j" => Some("jfet"),
        "f" => Some("mosfet"),
        "s" => Some("switch"),
        "T" => Some("transformer"),
        "169" => Some("tapped_transformer"),
        "171" => Some("transmission_line"),
        "422" => Some("delay_buffer"),
        "432" => Some("analog_mux_4to1"),
        "212" => Some("vcvs"),
        "213" => Some("vccs"),
        "214" => Some("ccvs"),
        "215" => Some("cccs"),
        "406" => Some("custom_transformer"),
        "407" => Some("phototransistor_opto"),
        "177" => Some("scr"),
        "179" => Some("current_conveyor"),
        "402" => Some("ota_circuitjs"),
        "165" => Some("timer_555"),
        "194" => Some("monostable"),
        "161" => Some("phase_comparator"),
        "158" => Some("vco"),
        "159" => Some("analog_switch_spst"),
        "160" => Some("analog_switch_spdt"),
        _ => None,
    }
}

#[derive(Clone, Copy, Default)]
struct LinearExpr {
    constant: f64,
    inputs: [f64; 8],
}

impl LinearExpr {
    fn add(self, other: Self, sign: f64) -> Self {
        Self {
            constant: self.constant + sign * other.constant,
            inputs: std::array::from_fn(|index| self.inputs[index] + sign * other.inputs[index]),
        }
    }

    fn multiply(self, other: Self) -> Option<Self> {
        let self_has_input = self.inputs.iter().any(|coefficient| *coefficient != 0.0);
        let other_has_input = other.inputs.iter().any(|coefficient| *coefficient != 0.0);
        if self_has_input {
            if other_has_input {
                return None;
            }
            return Some(Self {
                constant: self.constant * other.constant,
                inputs: self.inputs.map(|coefficient| coefficient * other.constant),
            });
        }
        Some(Self {
            constant: self.constant * other.constant,
            inputs: other.inputs.map(|coefficient| self.constant * coefficient),
        })
    }

    fn divide(self, other: Self) -> Option<Self> {
        if other.inputs.iter().any(|coefficient| *coefficient != 0.0) || other.constant == 0.0 {
            return None;
        }
        Some(Self {
            constant: self.constant / other.constant,
            inputs: self.inputs.map(|coefficient| coefficient / other.constant),
        })
    }
}

struct LinearExprParser<'a> {
    input: &'a [u8],
    cursor: usize,
}

impl<'a> LinearExprParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input: input.as_bytes(),
            cursor: 0,
        }
    }

    fn spaces(&mut self) {
        while self
            .input
            .get(self.cursor)
            .is_some_and(u8::is_ascii_whitespace)
        {
            self.cursor += 1;
        }
    }

    fn parse(mut self) -> Option<LinearExpr> {
        let value = self.sum()?;
        self.spaces();
        (self.cursor == self.input.len()
            && value.constant.is_finite()
            && value.inputs.into_iter().all(f64::is_finite))
        .then_some(value)
    }

    fn sum(&mut self) -> Option<LinearExpr> {
        let mut value = self.product()?;
        loop {
            self.spaces();
            let sign = match self.input.get(self.cursor) {
                Some(b'+') => 1.0,
                Some(b'-') => -1.0,
                _ => return Some(value),
            };
            self.cursor += 1;
            value = value.add(self.product()?, sign);
        }
    }

    fn product(&mut self) -> Option<LinearExpr> {
        let mut value = self.unary()?;
        loop {
            self.spaces();
            match self.input.get(self.cursor) {
                Some(b'*') => {
                    self.cursor += 1;
                    value = value.multiply(self.unary()?)?;
                }
                Some(b'/') => {
                    self.cursor += 1;
                    value = value.divide(self.unary()?)?;
                }
                _ => return Some(value),
            }
        }
    }

    fn unary(&mut self) -> Option<LinearExpr> {
        self.spaces();
        match self.input.get(self.cursor) {
            Some(b'+') => {
                self.cursor += 1;
                self.unary()
            }
            Some(b'-') => {
                self.cursor += 1;
                Some(LinearExpr::default().add(self.unary()?, -1.0))
            }
            _ => self.primary(),
        }
    }

    fn primary(&mut self) -> Option<LinearExpr> {
        self.spaces();
        match self.input.get(self.cursor).copied()? {
            b'(' => {
                self.cursor += 1;
                let value = self.sum()?;
                self.spaces();
                if self.input.get(self.cursor) != Some(&b')') {
                    return None;
                }
                self.cursor += 1;
                Some(value)
            }
            b'a'..=b'h' => {
                let input = (self.input[self.cursor] - b'a') as usize;
                self.cursor += 1;
                let mut expression = LinearExpr::default();
                expression.inputs[input] = 1.0;
                Some(expression)
            }
            b'0'..=b'9' | b'.' => {
                let start = self.cursor;
                while self
                    .input
                    .get(self.cursor)
                    .is_some_and(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'E'))
                {
                    self.cursor += 1;
                }
                if self
                    .input
                    .get(self.cursor)
                    .is_some_and(|byte| matches!(byte, b'+' | b'-'))
                    && self.cursor > start
                    && matches!(self.input[self.cursor - 1], b'e' | b'E')
                {
                    self.cursor += 1;
                    while self.input.get(self.cursor).is_some_and(u8::is_ascii_digit) {
                        self.cursor += 1;
                    }
                }
                let value = std::str::from_utf8(&self.input[start..self.cursor])
                    .ok()?
                    .parse::<f64>()
                    .ok()?;
                value.is_finite().then_some(LinearExpr {
                    constant: value,
                    ..LinearExpr::default()
                })
            }
            _ => None,
        }
    }
}

pub(crate) fn controlled_source_parameters(
    raw: &RawElement,
    kind: &str,
) -> Result<(usize, Vec<f64>, f64), UnsupportedRecord> {
    match kind {
        "vcvs" | "vccs" => controlled_voltage_gain(raw, kind),
        "ccvs" | "cccs" => {
            controlled_current_gain(raw, kind).map(|(gain, offset)| (1, vec![gain], offset))
        }
        _ => Err(make_unsupported(
            raw,
            format!("unknown controlled-source kind {kind:?}"),
        )),
    }
}

fn controlled_voltage_gain(
    raw: &RawElement,
    kind: &str,
) -> Result<(usize, Vec<f64>, f64), UnsupportedRecord> {
    if raw.flags & !(1 | CONTROLLED_CHIP_FLIP_FLAGS) != 0 {
        return Err(make_unsupported(
            raw,
            "controlled-source orientation/custom-voltage flags are not mapped",
        ));
    }
    let input_count = raw
        .tokens
        .first()
        .and_then(|token| token.parse::<usize>().ok())
        .ok_or_else(|| make_unsupported(raw, "missing controlled-source input count"))?;
    if !(1..=8).contains(&input_count) {
        return Err(make_unsupported(
            raw,
            format!("{kind} expression has {input_count} inputs; this model supports one through eight voltage inputs"),
        ));
    }
    let expression = raw
        .tokens
        .get(1)
        .map(|token| crate::import_common::unescape_reference_name(token))
        .ok_or_else(|| make_unsupported(raw, "missing controlled-source expression"))?;
    let affine = LinearExprParser::new(&expression).parse().ok_or_else(|| {
        make_unsupported(
            raw,
            format!(
                "expression {expression:?} is nonlinear or uses unsupported variables/operators"
            ),
        )
    })?;
    let sign = if kind == "vccs" { -1.0 } else { 1.0 };
    if affine.inputs[input_count..]
        .iter()
        .any(|coefficient| *coefficient != 0.0)
    {
        return Err(make_unsupported(
            raw,
            format!("expression {expression:?} references an input beyond ic={input_count}"),
        ));
    }
    let coefficients: Vec<f64> = affine.inputs[..input_count]
        .iter()
        .map(|coefficient| sign * coefficient)
        .collect();
    if coefficients
        .iter()
        .any(|coefficient| !coefficient.is_finite() || coefficient.abs() > 1e12)
    {
        return Err(make_unsupported(
            raw,
            "controlled-source gain is outside the supported finite range",
        ));
    }
    if affine.constant.abs() > 1e12 {
        return Err(make_unsupported(
            raw,
            "controlled-source offset is outside the supported finite range",
        ));
    }
    Ok((input_count, coefficients, sign * affine.constant))
}

fn controlled_current_gain(raw: &RawElement, kind: &str) -> Result<(f64, f64), UnsupportedRecord> {
    if raw.flags & 2 == 0 {
        return Err(make_unsupported(raw, "current-controlled expression chip uses an internal zero-volt sensor; only explicit source-linked (SPICE-style) input pairs are imported"));
    }
    if raw.flags & !(3 | CONTROLLED_CHIP_FLIP_FLAGS) != 0 {
        return Err(make_unsupported(
            raw,
            "current-controlled source orientation flags are not mapped",
        ));
    }
    let input_count = raw
        .tokens
        .first()
        .and_then(|token| token.parse::<usize>().ok())
        .ok_or_else(|| make_unsupported(raw, "missing controlled-source input count"))?;
    if input_count != 2 {
        return Err(make_unsupported(raw, format!("{kind} expression has {input_count} current inputs; only one controlling branch maps to this model")));
    }
    let expression = raw
        .tokens
        .get(1)
        .map(|token| crate::import_common::unescape_reference_name(token))
        .ok_or_else(|| make_unsupported(raw, "missing controlled-source expression"))?;
    let affine = LinearExprParser::new(&expression).parse().ok_or_else(|| {
        make_unsupported(
            raw,
            format!(
                "expression {expression:?} is nonlinear or uses unsupported variables/operators"
            ),
        )
    })?;
    let tolerance = 1e-12 * affine.inputs[0].abs().max(1.0);
    if affine.inputs[1..]
        .iter()
        .any(|coefficient| coefficient.abs() > tolerance)
    {
        return Err(make_unsupported(
            raw,
            format!(
                "expression {expression:?} is not an affine gain of the first controlling current"
            ),
        ));
    }
    let gain = if kind == "cccs" {
        -affine.inputs[0]
    } else {
        affine.inputs[0]
    };
    if !gain.is_finite() || gain.abs() > 1e12 {
        return Err(make_unsupported(
            raw,
            "controlled-source gain is outside the supported finite range",
        ));
    }
    if affine.constant.abs() > 1e12 {
        return Err(make_unsupported(
            raw,
            "controlled-source offset is outside the supported finite range",
        ));
    }
    Ok((
        gain,
        if kind == "cccs" {
            -affine.constant
        } else {
            affine.constant
        },
    ))
}

pub(crate) fn make_unsupported(raw: &RawElement, reason: impl Into<String>) -> UnsupportedRecord {
    UnsupportedRecord {
        line: raw.line,
        type_token: raw.type_token.clone(),
        reason: reason.into(),
    }
}

fn parse_f64_token(
    raw: &RawElement,
    tokens: &[String],
    index: usize,
    field: &str,
) -> Result<f64, UnsupportedRecord> {
    let Some(token) = tokens.get(index) else {
        return Err(make_unsupported(raw, format!("missing token for {field}")));
    };
    token
        .parse::<f64>()
        .map_err(|_| make_unsupported(raw, format!("bad value for {field}: {token:?}")))
}

fn apply_diode_preset(kind: &str, name: &str, params: &mut HashMap<String, f64>) -> bool {
    let preset = match crate::models::preset_by_name(kind, name) {
        Some(preset) => preset,
        None => return false,
    };
    for (key, value) in preset.params {
        params.insert(key.to_string(), *value);
    }
    true
}

fn apply_forward_drop(
    raw: &RawElement,
    forward_drop: f64,
    emission: f64,
    params: &mut HashMap<String, f64>,
    warnings: &mut Vec<String>,
) {
    if !forward_drop.is_finite() || forward_drop <= 0.0 {
        warnings.push(format!(
            "line {}: forward drop {:?} could not be mapped; using the model default",
            raw.line, forward_drop
        ));
        return;
    }
    let thermal = emission * 0.025865;
    let exponent = (forward_drop / thermal).clamp(-100.0, 50.0);
    let saturation = 1.0 / (exponent.exp() - 1.0);
    if saturation.is_finite() && saturation > 0.0 {
        params.insert("is_a".to_string(), saturation);
        params.insert("emission".to_string(), emission);
        warnings.push(format!(
            "line {}: forward drop {} V mapped to is_a={} A at emission {}",
            raw.line, forward_drop, saturation, emission
        ));
    } else {
        warnings.push(format!(
            "line {}: forward drop {} V could not be mapped; using the model default",
            raw.line, forward_drop
        ));
    }
}

fn parse_diode_like(
    raw: &RawElement,
    kind: &str,
    params: &mut HashMap<String, f64>,
    warnings: &mut Vec<String>,
    diode_models: &HashMap<String, ImportedDiodeModel>,
) -> Result<(), UnsupportedRecord> {
    let model_flag = (raw.flags & 2) != 0;
    let forward_drop_flag = (raw.flags & 1) != 0;
    let mut index = 0usize;
    if model_flag {
        let name = raw
            .tokens
            .first()
            .cloned()
            .unwrap_or_else(|| "default".to_string());
        let name = crate::import_common::unescape_reference_name(&name).replace("%20", " ");
        if let Some(model) = diode_models.get(&name) {
            if kind == "zener" && model.breakdown_v <= 0.0 {
                return Err(make_unsupported(
                    raw,
                    format!("custom Zener model {name:?} must have a positive breakdown voltage"),
                ));
            }
            model.apply_to(params);
            if model.flags != 0 {
                warnings.push(format!(
                    "line {}: custom diode model UI flags are not imported",
                    raw.line
                ));
            }
            if model.forward_current_a != 0.0 {
                warnings.push(format!(
                    "line {}: custom diode model forward-current hint is editor-only and is not imported",
                    raw.line
                ));
            }
        } else if !apply_diode_preset(kind, &name, params) {
            return Err(make_unsupported(
                raw,
                format!("diode model {name:?} is not supported"),
            ));
        }
        index += 1;
    }
    let forward_drop = if forward_drop_flag {
        let value = parse_f64_token(raw, &raw.tokens, index, "forward drop")?;
        index += 1;
        Some(value)
    } else {
        None
    };
    if kind == "zener" && !model_flag {
        let voltage = parse_f64_token(raw, &raw.tokens, index, "zener voltage")?;
        params.insert("breakdown_v".to_string(), voltage);
    }
    if let Some(forward_drop) = forward_drop {
        let emission = params.get("emission").copied().unwrap_or(2.0);
        apply_forward_drop(raw, forward_drop, emission, params, warnings);
    }
    if kind == "led" {
        let remaining = raw.tokens.len().saturating_sub(index);
        if (1..3).contains(&remaining) {
            return Err(make_unsupported(raw, "incomplete LED color record"));
        }
        if remaining >= 3 {
            let names = ["color_r", "color_g", "color_b"];
            for (offset, name) in names.into_iter().enumerate() {
                let value = parse_f64_token(raw, &raw.tokens, index + offset, name)?;
                if !(0.0..=1.0).contains(&value) {
                    return Err(make_unsupported(
                        raw,
                        format!("LED {name} must be in [0, 1]"),
                    ));
                }
                params.insert(name.to_string(), value);
            }
            if remaining >= 4 {
                let max_current =
                    parse_f64_token(raw, &raw.tokens, index + 3, "maximum-brightness current")?;
                if !max_current.is_finite() || max_current <= 0.0 {
                    return Err(make_unsupported(
                        raw,
                        "LED maximum-brightness current must be positive",
                    ));
                }
                params.insert("max_brightness_current_a".to_string(), max_current);
            }
            if remaining > 4 {
                warnings.push(format!(
                    "line {}: LED trailing tokens are not imported",
                    raw.line
                ));
            }
        }
    }
    Ok(())
}

fn unescape_custom_description(value: &str) -> String {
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

fn parse_capacitor(
    raw: &RawElement,
    params: &mut HashMap<String, f64>,
    warnings: &mut Vec<String>,
    polarized: bool,
) -> Result<(), UnsupportedRecord> {
    let capacitance = parse_f64_token(raw, &raw.tokens, 0, "capacitance")?;
    let saved_voltage = raw
        .tokens
        .get(1)
        .map(|token| {
            token.parse::<f64>().map_err(|_| {
                make_unsupported(raw, format!("bad saved capacitor voltage {token:?}"))
            })
        })
        .transpose()?
        .unwrap_or(0.0);
    let initial_voltage = raw
        .tokens
        .get(2)
        .map(|token| {
            token.parse::<f64>().map_err(|_| {
                make_unsupported(raw, format!("bad initial capacitor voltage {token:?}"))
            })
        })
        .transpose()?
        .unwrap_or(0.0);
    let series_resistance = raw
        .tokens
        .get(3)
        .map(|token| {
            token.parse::<f64>().map_err(|_| {
                make_unsupported(raw, format!("bad capacitor series resistance {token:?}"))
            })
        })
        .transpose()?
        .unwrap_or(0.0);
    let max_reverse_voltage = if polarized {
        match raw.tokens.get(4) {
            Some(token) => token.parse::<f64>().map_err(|_| {
                make_unsupported(raw, format!("bad capacitor max reverse voltage {token:?}"))
            })?,
            None => {
                warnings.push(format!(
                    "line {}: polarized capacitor max reverse voltage token is missing",
                    raw.line
                ));
                1.0
            }
        }
    } else {
        1.0
    };
    if !capacitance.is_finite()
        || capacitance <= 0.0
        || !saved_voltage.is_finite()
        || !initial_voltage.is_finite()
        || !series_resistance.is_finite()
        || series_resistance < 0.0
        || !max_reverse_voltage.is_finite()
        || max_reverse_voltage < 0.0
    {
        return Err(make_unsupported(raw, "invalid capacitor parameter"));
    }
    params.insert("capacitance_f".to_string(), capacitance);
    params.insert("initial_voltage_v".to_string(), initial_voltage);
    if raw.flags & 4 != 0 {
        params.insert("series_resistance_ohm".to_string(), series_resistance);
    } else if series_resistance != 0.0 {
        warnings.push(format!(
            "line {}: capacitor series resistance without flag 4 is not imported",
            raw.line
        ));
    }
    if saved_voltage != 0.0 {
        warnings.push(format!(
            "line {}: capacitor saved transient voltage is not imported",
            raw.line
        ));
    }
    if polarized {
        params.insert("polarized".to_string(), 1.0);
        params.insert("max_reverse_voltage_v".to_string(), max_reverse_voltage);
    } else if raw.tokens.len() > 4 {
        warnings.push(format!(
            "line {}: capacitor trailing tokens are not imported",
            raw.line
        ));
    }
    Ok(())
}

pub(crate) fn parse_element(
    raw: &RawElement,
    warnings: &mut Vec<String>,
    grid_size: i64,
    diode_models: &HashMap<String, ImportedDiodeModel>,
    bjt_models: &HashMap<String, ImportedBjtModel>,
) -> Result<CircuitElement, UnsupportedRecord> {
    let mut kind = match map_kind(raw) {
        Some(kind) => kind,
        None => {
            let reason = match raw.type_token.as_str() {
                "212" | "213" | "214" | "215" => {
                    "CircuitJS controlled-source expression is outside the supported linear mapping"
                }
                _ => {
                    return Err(make_unsupported(
                        raw,
                        format!("unknown dump type {:?}", raw.type_token),
                    ))
                }
            };
            return Err(make_unsupported(raw, reason));
        }
    };

    let mut geometry = Geometry {
        x1: raw.x1,
        y1: raw.y1,
        x2: raw.x2,
        y2: raw.y2,
        flags: raw.flags,
    };
    let mut params: HashMap<String, f64> = HashMap::new();

    match kind {
        "wire" | "ground" => {}
        "phototransistor_opto" => {
            // CircuitJS stores this composite's internal diode/CCCS/transistor
            // model after the top-level record. The supported circuit model
            // recreates its documented default transfer curve; custom child
            // models and transient state are not represented by this mapping.
            params.insert("current_transfer_ratio".to_string(), 1.0);
            if !raw.tokens.is_empty() {
                warnings.push(format!(
                    "line {}: optocoupler internal composite data is approximated by the default phototransistor model",
                    raw.line
                ));
            }
        }
        "vcvs" | "vccs" => {
            let (input_count, coefficients, offset) = controlled_source_parameters(raw, kind)?;
            let gain = coefficients.first().copied().unwrap_or(0.0);
            params.insert("input_count".to_string(), input_count as f64);
            params.insert("gain".to_string(), gain);
            if input_count >= 2 {
                params.insert("input_b_trim".to_string(), gain + coefficients[1]);
            }
            for (index, coefficient) in coefficients.iter().enumerate().skip(2) {
                let key = format!("input_{}_gain", (b'a' + index as u8) as char);
                params.insert(key, *coefficient);
            }
            params.insert(
                if kind == "vcvs" {
                    "offset_v"
                } else {
                    "offset_a"
                }
                .to_string(),
                offset,
            );
        }
        "ccvs" | "cccs" => {
            let (_, coefficients, offset) = controlled_source_parameters(raw, kind)?;
            let gain = coefficients.first().copied().unwrap_or(0.0);
            params.insert("gain".to_string(), gain);
            params.insert(
                if kind == "ccvs" {
                    "offset_v"
                } else {
                    "offset_a"
                }
                .to_string(),
                offset,
            );
        }
        "current_conveyor" => {
            let gain = parse_f64_token(raw, &raw.tokens, 0, "current gain")?;
            if gain.abs() > 1e6 {
                return Err(make_unsupported(
                    raw,
                    "current-conveyor gain magnitude exceeds 1e6",
                ));
            }
            params.insert("gain".to_string(), gain);
        }
        "ota_circuitjs" => {
            if raw.flags != 0 {
                return Err(make_unsupported(
                    raw,
                    "CircuitJS OTA orientation flags are unsupported",
                ));
            }
            if !raw.tokens.is_empty() {
                for (token_index, parameter) in [(0, "negative_supply_v"), (1, "positive_supply_v")]
                {
                    if let Some(voltage) = raw
                        .tokens
                        .get(token_index)
                        .and_then(|token| token.split('_').nth(3))
                        .and_then(|value| value.parse::<f64>().ok())
                    {
                        if voltage.is_finite() {
                            params.insert(parameter.to_string(), voltage);
                        }
                    }
                }
            }
            warnings.push(format!(
                "line {}: CircuitJS OTA transistor-level behavior is approximated by Electrow's five-terminal current-controlled model; serialized child state is ignored",
                raw.line
            ));
        }
        "timer_555" => {
            if raw.tokens.len() > 8 {
                warnings.push(format!(
                    "line {}: 555 timer saved state values are not imported",
                    raw.line
                ));
            }
        }
        "monostable" => {
            if raw.tokens.len() < 2 {
                return Err(make_unsupported(
                    raw,
                    "monostable requires retriggerable and period fields",
                ));
            }
            let retriggerable = match raw.tokens[0].as_str() {
                "true" => 1.0,
                "false" => 0.0,
                _ => {
                    return Err(make_unsupported(
                        raw,
                        "monostable retriggerable field must be true or false",
                    ))
                }
            };
            let delay = parse_f64_token(raw, &raw.tokens, 1, "monostable period")?;
            if !delay.is_finite() || delay <= 0.0 {
                return Err(make_unsupported(raw, "monostable period must be positive"));
            }
            params.insert("retriggerable".to_string(), retriggerable);
            params.insert("delay_s".to_string(), delay);
            if raw.tokens.len() > 2 {
                warnings.push(format!(
                    "line {}: monostable saved pin voltages are not imported",
                    raw.line
                ));
            }
        }
        "phase_comparator" => {
            let mut index = 0;
            let high_voltage = if raw.flags & (1 << 13) != 0 {
                let value = parse_f64_token(raw, &raw.tokens, 0, "phase-comparator high voltage")?;
                index = 1;
                value
            } else {
                5.0
            };
            if !high_voltage.is_finite() || high_voltage <= 0.0 {
                return Err(make_unsupported(
                    raw,
                    "phase-comparator high voltage must be positive",
                ));
            }
            params.insert("high_voltage_v".to_string(), high_voltage);
            warnings.push(format!(
                "line {}: phase-comparator output resistance is approximated by Electrow's finite driver",
                raw.line
            ));
            if raw.tokens.len() > index {
                warnings.push(format!(
                    "line {}: phase-comparator saved pin voltages are not imported",
                    raw.line
                ));
            }
        }
        "vco" => {
            let mut index = 0;
            if raw.flags & (1 << 13) != 0 {
                let high_voltage = parse_f64_token(raw, &raw.tokens, 0, "VCO high voltage")?;
                if !high_voltage.is_finite() || high_voltage <= 0.0 {
                    return Err(make_unsupported(raw, "VCO high voltage must be positive"));
                }
                index = 1;
                warnings.push(format!(
                    "line {}: VCO custom chip high-voltage setting does not affect its fixed 5 V oscillator levels and is not modeled",
                    raw.line
                ));
            }
            if raw.tokens.len() > index {
                warnings.push(format!(
                    "line {}: VCO saved pin voltages are not imported",
                    raw.line
                ));
            }
        }
        "analog_switch_spst" | "analog_switch_spdt" => {
            let (ron, roff, threshold) = match raw.tokens.len() {
                0 => (20.0, 1e10, 2.5),
                3.. => (
                    parse_f64_token(raw, &raw.tokens, 0, "on resistance")?,
                    parse_f64_token(raw, &raw.tokens, 1, "off resistance")?,
                    parse_f64_token(raw, &raw.tokens, 2, "control threshold")?,
                ),
                _ => {
                    return Err(make_unsupported(
                        raw,
                        "switch requires ron, roff, and threshold",
                    ))
                }
            };
            if !ron.is_finite()
                || ron <= 0.0
                || !roff.is_finite()
                || roff <= 0.0
                || !threshold.is_finite()
            {
                return Err(make_unsupported(
                    raw,
                    "invalid analog-switch resistance or threshold",
                ));
            }
            params.insert("on_resistance_ohm".to_string(), ron);
            params.insert("off_resistance_ohm".to_string(), roff);
            params.insert("threshold_on_v".to_string(), threshold);
            params.insert("threshold_off_v".to_string(), threshold);
            params.insert(
                "invert_control".to_string(),
                if raw.flags & 1 != 0 { 1.0 } else { 0.0 },
            );
            params.insert(
                "pulldown".to_string(),
                if raw.flags & 2 != 0 { 1.0 } else { 0.0 },
            );
            if kind == "analog_switch_spdt" {
                params.insert("swap_poles".to_string(), 1.0);
            }
            if raw.tokens.len() > 3 {
                warnings.push(format!(
                    "line {}: analog-switch saved state values are not imported",
                    raw.line
                ));
            }
        }
        "analog_mux_4to1" => {
            let (select_bits, ron, roff, threshold) = match raw.tokens.len() {
                0 => (2, 20.0, 1e10, 2.5),
                4.. => (
                    raw.tokens[0].parse::<usize>().map_err(|_| {
                        make_unsupported(raw, "invalid analog-mux select-bit count")
                    })?,
                    parse_f64_token(raw, &raw.tokens, 1, "on resistance")?,
                    parse_f64_token(raw, &raw.tokens, 2, "off resistance")?,
                    parse_f64_token(raw, &raw.tokens, 3, "select threshold")?,
                ),
                _ => {
                    return Err(make_unsupported(
                        raw,
                        "analog mux requires select-bit count, ron, roff, and threshold",
                    ))
                }
            };
            if select_bits == 1 {
                kind = "analog_mux_2to1_single_ended";
            } else if select_bits == 5 {
                kind = "analog_mux_32to1";
            } else if select_bits == 6 {
                kind = "analog_mux_64to1";
            } else if select_bits == 3 {
                kind = "analog_mux_8to1";
            } else if select_bits == 4 {
                kind = "analog_mux_16to1";
            } else if select_bits != 2 {
                return Err(make_unsupported(
                    raw,
                    "CircuitJS analog muxes with one to six select bits are supported",
                ));
            }
            if !ron.is_finite()
                || ron <= 0.0
                || !roff.is_finite()
                || roff <= 0.0
                || !threshold.is_finite()
            {
                return Err(make_unsupported(
                    raw,
                    "invalid analog-mux resistance or threshold",
                ));
            }
            params.insert("on_resistance_ohm".to_string(), ron);
            params.insert("off_resistance_ohm".to_string(), roff);
            params.insert("threshold_on_v".to_string(), threshold);
            params.insert("threshold_off_v".to_string(), threshold);
            if raw.tokens.len() > 4 {
                warnings.push(format!(
                    "line {}: analog-mux saved pin voltages are not imported",
                    raw.line
                ));
            }
        }
        "opamp" => {
            let max_output = raw
                .tokens
                .first()
                .map(|_| parse_f64_token(raw, &raw.tokens, 0, "maximum output"))
                .transpose()?
                .unwrap_or(15.0);
            let min_output = raw
                .tokens
                .get(1)
                .map(|_| parse_f64_token(raw, &raw.tokens, 1, "minimum output"))
                .transpose()?
                .unwrap_or(-15.0);
            let gain = if raw.flags & 8 != 0 {
                raw.tokens
                    .get(5)
                    .map(|_| parse_f64_token(raw, &raw.tokens, 5, "open-loop gain"))
                    .transpose()?
                    .unwrap_or(100_000.0)
            } else if raw.flags & 4 != 0 {
                1_000.0
            } else {
                100_000.0
            };
            if !max_output.is_finite() || !min_output.is_finite() || min_output >= max_output {
                return Err(make_unsupported(raw, "invalid op-amp output limits"));
            }
            if !gain.is_finite() || gain <= 0.0 || gain > 1e6 {
                return Err(make_unsupported(raw, "invalid op-amp open-loop gain"));
            }
            params.insert("output_max_v".to_string(), max_output);
            params.insert("output_min_v".to_string(), min_output);
            params.insert("open_loop_gain".to_string(), gain);
            // CircuitJS keeps this value in the file but its current op-amp
            // implementation does not apply a gain-bandwidth pole.
            if raw.tokens.len() > 2 {
                warnings.push(format!(
                    "line {}: CircuitJS op-amp GBW and saved voltages are not simulated by the reference model; Electrow uses its finite-bandwidth approximation",
                    raw.line
                ));
            }
            if raw.tokens.len() > 6 {
                warnings.push(format!(
                    "line {}: op-amp trailing saved state is not imported",
                    raw.line
                ));
            }
        }
        "opamp_powered" => {
            let slew_v_per_us = raw
                .tokens
                .first()
                .map(|_| parse_f64_token(raw, &raw.tokens, 0, "slew rate"))
                .transpose()?
                .unwrap_or(0.6);
            if !slew_v_per_us.is_finite() || slew_v_per_us <= 0.0 {
                return Err(make_unsupported(raw, "invalid real op-amp slew rate"));
            }
            params.insert("slew_rate_v_per_s".to_string(), slew_v_per_us * 1e6);
            let mut current_limit = 0.0231;
            if raw.tokens.len() > 1
                && parse_f64_token(raw, &raw.tokens, 1, "internal capacitor state")?.abs() > 1e-12
            {
                warnings.push(format!(
                    "line {}: real op-amp internal capacitor state is not imported",
                    raw.line
                ));
            }
            if raw.tokens.len() > 2 {
                current_limit = parse_f64_token(raw, &raw.tokens, 2, "output current limit")?;
                if !current_limit.is_finite() || current_limit <= 0.0 {
                    return Err(make_unsupported(
                        raw,
                        "invalid real op-amp output current limit",
                    ));
                }
                if (current_limit - 0.0231).abs() > 1e-9 {
                    warnings.push(format!(
                        "line {}: real op-amp output current limit uses Electrow's hard current-clamp approximation",
                        raw.line
                    ));
                }
            }
            params.insert("output_current_limit_a".to_string(), current_limit);
            if raw.tokens.len() > 3 {
                let model_type = raw.tokens[3]
                    .parse::<i64>()
                    .map_err(|_| make_unsupported(raw, "invalid real op-amp model type"))?;
                if !(0..=2).contains(&model_type) {
                    return Err(make_unsupported(
                        raw,
                        "real op-amp model type must be LM741 (0), LM324 (1), or LM324 v2 (2)",
                    ));
                }
                let model_name = match model_type {
                    0 => "LM741",
                    1 => "LM324",
                    _ => "LM324 v2",
                };
                warnings.push(format!(
                    "line {}: CircuitJS {model_name} transistor model is reduced to Electrow's powered op-amp approximation",
                    raw.line
                ));
            }
            if raw.tokens.len() > 4 {
                warnings.push(format!(
                    "line {}: embedded real op-amp transistor model is reduced to the powered op-amp approximation",
                    raw.line
                ));
            }
        }
        "resistor" => {
            let resistance = parse_f64_token(raw, &raw.tokens, 0, "resistance")?;
            params.insert("resistance_ohm".to_string(), resistance);
        }
        "voltage_rail" | "variable_rail" => {
            let waveform: i64 = raw
                .tokens
                .first()
                .ok_or_else(|| make_unsupported(raw, "rail record is missing waveform"))?
                .parse()
                .map_err(|_| {
                    make_unsupported(raw, format!("bad rail waveform token {:?}", raw.tokens[0]))
                })?;
            let frequency = parse_f64_token(raw, &raw.tokens, 1, "frequency/current voltage")?;
            let max_voltage = parse_f64_token(raw, &raw.tokens, 2, "maxVoltage")?;
            let bias = raw
                .tokens
                .get(3)
                .map(|token| {
                    token
                        .parse::<f64>()
                        .map_err(|_| make_unsupported(raw, format!("bad bias token {token:?}")))
                })
                .transpose()?
                .unwrap_or(0.0);
            if kind == "variable_rail" {
                if waveform != 7 {
                    return Err(make_unsupported(
                        raw,
                        format!("unsupported variable rail waveform ({waveform})"),
                    ));
                }
                params.insert("min_voltage_v".to_string(), bias);
                params.insert("max_voltage_v".to_string(), max_voltage);
                params.insert("voltage_v".to_string(), frequency);
                if raw.tokens.len() > 6 {
                    warnings.push(format!(
                        "line {}: variable rail slider label is not imported",
                        raw.line
                    ));
                }
            } else if waveform == 6 {
                kind = "noise_source";
                params.insert("amplitude_v".to_string(), max_voltage);
                params.insert("bias_v".to_string(), bias);
                params.insert("noise_seed".to_string(), 1.0);
            } else if waveform == 0 {
                params.insert("voltage_v".to_string(), max_voltage + bias);
            } else if waveform == 2 && raw.flags & 1 != 0 {
                kind = "clock_source";
                params.insert("amplitude_v".to_string(), max_voltage);
                params.insert("frequency_hz".to_string(), frequency);
                params.insert("bias_v".to_string(), bias);
                params.insert(
                    "phase_rad".to_string(),
                    raw.tokens
                        .get(4)
                        .map(|token| token.parse::<f64>())
                        .transpose()
                        .map_err(|_| make_unsupported(raw, "bad clock phase"))?
                        .unwrap_or(0.0),
                );
                params.insert(
                    "duty_cycle".to_string(),
                    raw.tokens
                        .get(5)
                        .map(|token| token.parse::<f64>())
                        .transpose()
                        .map_err(|_| make_unsupported(raw, "bad clock duty cycle"))?
                        .unwrap_or(0.5),
                );
            } else {
                return Err(make_unsupported(
                    raw,
                    format!("unsupported rail waveform ({waveform})"),
                ));
            }
        }
        "sweep_source" => {
            let min_frequency = parse_f64_token(raw, &raw.tokens, 0, "minimum frequency")?;
            let max_frequency = parse_f64_token(raw, &raw.tokens, 1, "maximum frequency")?;
            let amplitude = parse_f64_token(raw, &raw.tokens, 2, "maximum voltage")?;
            let sweep_time = parse_f64_token(raw, &raw.tokens, 3, "sweep time")?;
            if min_frequency <= 0.0
                || max_frequency <= min_frequency
                || amplitude <= 0.0
                || sweep_time <= 0.0
            {
                return Err(make_unsupported(
                    raw,
                    "sweep frequencies, amplitude and time must be positive, with max frequency above min frequency",
                ));
            }
            params.insert("min_frequency_hz".to_string(), min_frequency);
            params.insert("max_frequency_hz".to_string(), max_frequency);
            params.insert("amplitude_v".to_string(), amplitude);
            params.insert("sweep_time_s".to_string(), sweep_time);
            params.insert(
                "logarithmic".to_string(),
                if raw.flags & 1 != 0 { 1.0 } else { 0.0 },
            );
            params.insert(
                "bidirectional".to_string(),
                if raw.flags & 2 != 0 { 1.0 } else { 0.0 },
            );
        }
        "am_source" | "fm_source" => {
            let carrier = parse_f64_token(raw, &raw.tokens, 0, "carrier frequency")?;
            let signal = parse_f64_token(raw, &raw.tokens, 1, "signal frequency")?;
            let amplitude = parse_f64_token(raw, &raw.tokens, 2, "maximum voltage")?;
            if carrier <= 0.0 || signal <= 0.0 || !carrier.is_finite() || !signal.is_finite() {
                return Err(make_unsupported(
                    raw,
                    "carrier and signal frequencies must be positive and finite",
                ));
            }
            if !amplitude.is_finite() || amplitude <= 0.0 {
                return Err(make_unsupported(
                    raw,
                    "maximum voltage must be positive and finite",
                ));
            }
            params.insert("carrier_frequency_hz".to_string(), carrier);
            params.insert("signal_frequency_hz".to_string(), signal);
            params.insert("amplitude_v".to_string(), amplitude);
            if kind == "fm_source" {
                let deviation = parse_f64_token(raw, &raw.tokens, 3, "frequency deviation")?;
                if !deviation.is_finite() {
                    return Err(make_unsupported(raw, "non-finite frequency deviation"));
                }
                params.insert("deviation_hz".to_string(), deviation);
            }
        }
        "noise_source" => {
            let max_voltage = parse_f64_token(raw, &raw.tokens, 2, "maximum voltage")?;
            let bias = raw
                .tokens
                .get(3)
                .map(|token| {
                    token
                        .parse::<f64>()
                        .map_err(|_| make_unsupported(raw, format!("bad bias token {token:?}")))
                })
                .transpose()?
                .unwrap_or(0.0);
            let seed = raw
                .tokens
                .get(4)
                .and_then(|token| token.parse::<f64>().ok())
                .filter(|value| value.is_finite())
                .unwrap_or(1.0);
            if !max_voltage.is_finite() || max_voltage <= 0.0 || !bias.is_finite() {
                return Err(make_unsupported(
                    raw,
                    "noise amplitude must be positive and bias finite",
                ));
            }
            params.insert("amplitude_v".to_string(), max_voltage);
            params.insert("bias_v".to_string(), bias);
            params.insert("noise_seed".to_string(), seed);
        }
        "voltage_source" => {
            // Dump layout: [waveform, frequency, maxVoltage, bias, phaseShift?, dutyCycle?].
            if raw.tokens.len() < 3 {
                return Err(make_unsupported(
                    raw,
                    "voltage source dump is missing waveform/frequency/maxVoltage",
                ));
            }
            let waveform: i64 = raw.tokens[0].parse().map_err(|_| {
                make_unsupported(raw, format!("bad waveform token {:?}", raw.tokens[0]))
            })?;
            let frequency = raw
                .tokens
                .get(1)
                .map(|token| {
                    token.parse::<f64>().map_err(|_| {
                        make_unsupported(raw, format!("bad frequency token {token:?}"))
                    })
                })
                .transpose()?
                .unwrap_or(1.0)
                .max(1e-12);
            let max_voltage = parse_f64_token(raw, &raw.tokens, 2, "maxVoltage")?;
            let bias = raw
                .tokens
                .get(3)
                .map(|token| {
                    token
                        .parse::<f64>()
                        .map_err(|_| make_unsupported(raw, format!("bad bias token {token:?}")))
                })
                .transpose()?
                .unwrap_or(0.0);
            if waveform == 0 {
                // Legacy DC record: maxVoltage and bias are stored separately
                // but voltage_v is a single total.
                params.insert("voltage_v".to_string(), max_voltage + bias);
                return Ok(CircuitElement {
                    id: String::new(), // assigned by caller
                    kind: kind.to_string(),
                    nodes: Vec::new(),
                    params,
                    geometry: Some(geometry),
                    winding_description: None,
                    relay_id: None,
                    control_element_id: None,
                });
            }
            let phase = raw
                .tokens
                .get(4)
                .map(|token| {
                    token.parse::<f64>().map_err(|_| {
                        make_unsupported(raw, format!("bad phaseShift token {token:?}"))
                    })
                })
                .transpose()?
                .unwrap_or(0.0);
            let duty_cycle = raw
                .tokens
                .get(5)
                .map(|token| {
                    token.parse::<f64>().map_err(|_| {
                        make_unsupported(raw, format!("bad dutyCycle token {token:?}"))
                    })
                })
                .transpose()?;
            let (ac_kind, mut ac_params) = match waveform {
                1 => ("sine_source", HashMap::new()),
                2 => ("square_source", HashMap::new()),
                3 => ("triangle_source", HashMap::new()),
                4 => ("sawtooth_source", HashMap::new()),
                5 => ("pulse_source", HashMap::new()),
                6 => ("noise_source", HashMap::new()),
                _ => {
                    return Err(make_unsupported(
                        raw,
                        format!("unsupported voltage source waveform ({waveform})"),
                    ));
                }
            };
            ac_params.insert("amplitude_v".to_string(), max_voltage);
            ac_params.insert("frequency_hz".to_string(), frequency);
            ac_params.insert("bias_v".to_string(), bias);
            if ac_kind == "noise_source" {
                ac_params.remove("frequency_hz");
                ac_params.insert("noise_seed".to_string(), 1.0);
                return Ok(CircuitElement {
                    id: String::new(),
                    kind: ac_kind.to_string(),
                    nodes: Vec::new(),
                    params: ac_params,
                    geometry: Some(geometry),
                    winding_description: None,
                    relay_id: None,
                    control_element_id: None,
                });
            }
            if phase != 0.0 {
                ac_params.insert("phase_rad".to_string(), phase);
            }
            if waveform == 2 {
                // Square: default duty 0.5.
                ac_params.insert(
                    "duty_cycle".to_string(),
                    duty_cycle.unwrap_or(0.5).clamp(0.0, 1.0),
                );
            } else if waveform == 5 {
                // Pulse: default duty per the reference (1/(2*pi)); width is
                // stored as seconds.
                let default_duty = 1.0 / (2.0 * std::f64::consts::PI);
                let duty = duty_cycle.unwrap_or(default_duty).clamp(0.0, 1.0);
                ac_params.insert("pulse_width_s".to_string(), duty / frequency);
            }
            return Ok(CircuitElement {
                id: String::new(), // assigned by caller
                kind: ac_kind.to_string(),
                nodes: Vec::new(),
                params: ac_params,
                geometry: Some(geometry),
                winding_description: None,
                relay_id: None,
                control_element_id: None,
            });
        }
        "current_source" => {
            let current = parse_f64_token(raw, &raw.tokens, 0, "current")?;
            let max_voltage = parse_f64_token(raw, &raw.tokens, 1, "maxVoltage")?;
            if max_voltage < 0.0 || !max_voltage.is_finite() || !current.is_finite() {
                return Err(make_unsupported(
                    raw,
                    "invalid current or compliance voltage",
                ));
            }
            params.insert(
                "current_a".to_string(),
                if current == 0.0 { 0.01 } else { current },
            );
            if max_voltage > 0.0 {
                params.insert("max_voltage_v".to_string(), max_voltage);
            }
        }
        "capacitor" => {
            parse_capacitor(raw, &mut params, warnings, raw.type_token == "209")?;
        }
        "potentiometer" => {
            let resistance = parse_f64_token(raw, &raw.tokens, 0, "resistance")?;
            let position = parse_f64_token(raw, &raw.tokens, 1, "position")?;
            if resistance <= 0.0 || !(0.0..=1.0).contains(&position) {
                return Err(make_unsupported(
                    raw,
                    "invalid potentiometer resistance/position",
                ));
            }
            let offset = crate::import_common::potentiometer_geometry(&mut geometry, grid_size)
                .map_err(|reason| make_unsupported(raw, reason))?;
            params.insert("resistance_ohm".to_string(), resistance);
            params.insert(
                "wiper_ratio".to_string(),
                crate::import_common::potentiometer_wiper_ratio(position),
            );
            params.insert("wiper_pin_offset".to_string(), offset);
            if raw.tokens.len() > 2 {
                warnings.push(format!(
                    "line {}: potentiometer slider label is not imported",
                    raw.line
                ));
            }
        }
        "inductor" => {
            let inductance = parse_f64_token(raw, &raw.tokens, 0, "inductance")?;
            params.insert("inductance_h".to_string(), inductance);
            params.insert(
                "integration_mode".to_string(),
                if raw.flags & 2 != 0 { 1.0 } else { 0.0 },
            );
            if raw.tokens.len() > 2 {
                let initial = parse_f64_token(raw, &raw.tokens, 2, "configured initial current")?;
                params.insert("initial_current_a".to_string(), initial);
            }
            if raw.tokens.len() > 3 {
                let saturation = parse_f64_token(raw, &raw.tokens, 3, "saturation current")?;
                if saturation < 0.0 {
                    return Err(make_unsupported(raw, "negative saturation current"));
                }
                params.insert("saturation_current_a".to_string(), saturation);
            }
            warnings.push(format!(
                "line {}: inductor saved transient state is not imported",
                raw.line
            ));
        }
        "diode" | "led" | "zener" => {
            parse_diode_like(raw, kind, &mut params, warnings, diode_models)?
        }
        "tunnel_diode" => {
            if !raw.tokens.is_empty() {
                warnings.push(format!(
                    "line {}: tunnel-diode trailing tokens are not imported",
                    raw.line
                ));
            }
        }
        "jfet" => {
            // JfetElm uses the MOSFET legacy vt/beta fields, but its threshold
            // is negative and it has no bulk or body diode. In the saturated
            // region IDSS = beta * |VTO|^2 / 2.
            let threshold = parse_f64_token(raw, &raw.tokens, 0, "JFET threshold")?;
            let beta = parse_f64_token(raw, &raw.tokens, 1, "JFET beta")?;
            let pinch_off = threshold.abs();
            if pinch_off <= 0.0 || beta <= 0.0 || !pinch_off.is_finite() || !beta.is_finite() {
                return Err(make_unsupported(raw, "invalid JFET threshold or beta"));
            }
            let idss = 0.5 * beta * pinch_off * pinch_off;
            if !idss.is_finite() || idss <= 0.0 || idss > 1e6 || pinch_off > 1e6 {
                return Err(make_unsupported(
                    raw,
                    "JFET parameters are outside model limits",
                ));
            }
            params.insert("pinch_off_v".to_string(), pinch_off);
            params.insert("idss_a".to_string(), idss);
            params.insert(
                "p_channel".to_string(),
                if raw.flags & 1 != 0 { 1.0 } else { 0.0 },
            );
        }
        "bjt" => {
            // Canonical dump: [pnp, lastvbe, lastvbc, beta, modelName?]
            // Legacy/short dumps: [pnp, beta] or [pnp].
            let pnp_token = raw
                .tokens
                .first()
                .cloned()
                .unwrap_or_else(|| "1".to_string());
            let pnp: i64 = pnp_token
                .parse()
                .map_err(|_| make_unsupported(raw, format!("bad pnp token {pnp_token:?}")))?;
            if pnp != -1 && pnp != 1 {
                return Err(make_unsupported(
                    raw,
                    format!("bad pnp token {pnp_token:?}"),
                ));
            }
            params.insert("pnp".to_string(), if pnp == -1 { 1.0 } else { 0.0 });
            let rest = raw.tokens.get(1..).unwrap_or(&[]);
            // Numeric tokens before the (optional) trailing model name.
            let mut numeric: Vec<f64> = Vec::new();
            let mut model_name: Option<String> = None;
            for token in rest {
                if let Ok(value) = token.parse::<f64>() {
                    numeric.push(value);
                } else {
                    model_name = Some(
                        crate::import_common::unescape_reference_name(token).replace("%20", " "),
                    );
                }
            }
            let beta = if numeric.len() >= 3 {
                // [vbe, vbc, beta, ...]
                numeric[2]
            } else if let Some(&beta) = numeric.first() {
                // [beta] (legacy/short dump)
                beta
            } else {
                return Err(make_unsupported(raw, "missing beta token"));
            };
            params.insert("beta".to_string(), beta);
            if let Some(name) = model_name {
                if name != "default" {
                    let Some(model) = bjt_models.get(&name) else {
                        return Err(make_unsupported(
                            raw,
                            format!("custom BJT model {name:?} has no supported definition"),
                        ));
                    };
                    model.apply_to(&mut params);
                    if model.flags != 0 {
                        warnings.push(format!(
                            "line {}: BJT model flags are not imported",
                            raw.line
                        ));
                    }
                    if model.unsupported_fields
                        || model.emission_reverse != model.emission_forward
                        || model.beta_reverse != 1.0
                    {
                        warnings.push(format!("line {}: BJT model reverse gain, leakage, Early effect and other unsupported model-card fields are not simulated", raw.line));
                    }
                }
            }
            if numeric.len() >= 2 {
                warnings.push(format!(
                    "line {}: BJT initial state (last vbe/vbc) is not imported",
                    raw.line
                ));
            }
        }
        "mosfet" => {
            // Old-style text dumps: [vt, beta]; flags carry the legacy bits.
            let vt = parse_f64_token(raw, &raw.tokens, 0, "vt")?;
            let beta = parse_f64_token(raw, &raw.tokens, 1, "beta")?;
            let pnp_flag = (raw.flags & 1) != 0;
            params.insert("pnp".to_string(), if pnp_flag { 1.0 } else { 0.0 });
            params.insert("vt".to_string(), vt);
            params.insert("beta".to_string(), beta);
            // Legacy flags packed into the element's flags field (old files).
            const FLAG_DIGITAL_LEGACY: u32 = 4;
            const FLAG_HIDE_BULK_LEGACY: u32 = 16;
            const FLAG_BODY_DIODE_LEGACY: u32 = 32;
            const FLAG_BODY_TERMINAL_LEGACY: u32 = 64;
            const FLAG_SHOW_BODY_DIODE_LEGACY: u32 = 128;
            let flags = raw.flags;
            let body_diode = flags & FLAG_BODY_DIODE_LEGACY != 0;
            let body_terminal = flags & FLAG_BODY_TERMINAL_LEGACY != 0;
            if body_diode {
                params.insert("body_diode".to_string(), 1.0);
            }
            if body_terminal && body_diode {
                kind = "mosfet_body";
            } else if body_terminal && !body_diode {
                warnings.push(format!(
                    "line {}: MOSFET body terminal without a body diode is not imported",
                    raw.line
                ));
            }
            if flags & (FLAG_DIGITAL_LEGACY | FLAG_HIDE_BULK_LEGACY) != 0 {
                warnings.push(format!(
                    "line {}: MOSFET bulk/digital display option is not imported",
                    raw.line
                ));
            }
            if flags & FLAG_SHOW_BODY_DIODE_LEGACY != 0 {
                warnings.push(format!(
                    "line {}: MOSFET body-diode symbol display is not imported",
                    raw.line
                ));
            }
        }
        "transformer" => {
            let inductance = parse_f64_token(raw, &raw.tokens, 0, "primary inductance")?;
            let ratio = parse_f64_token(raw, &raw.tokens, 1, "turns ratio")?;
            let primary_current = parse_f64_token(raw, &raw.tokens, 2, "primary current")?;
            let secondary_current = parse_f64_token(raw, &raw.tokens, 3, "secondary current")?;
            let coupling = raw
                .tokens
                .get(4)
                .map(|token| {
                    token
                        .parse::<f64>()
                        .map_err(|_| make_unsupported(raw, "bad coupling coefficient"))
                })
                .transpose()?
                .unwrap_or(0.999);
            let saturation = raw
                .tokens
                .get(5)
                .map(|token| {
                    token
                        .parse::<f64>()
                        .map_err(|_| make_unsupported(raw, "bad saturation current"))
                })
                .transpose()?
                .unwrap_or(0.0);
            if !inductance.is_finite()
                || inductance <= 0.0
                || !ratio.is_finite()
                || ratio <= 0.0
                || !coupling.is_finite()
                || coupling <= 0.0
                || coupling >= 1.0
            {
                return Err(make_unsupported(
                    raw,
                    "invalid transformer inductance, turns ratio or coupling coefficient",
                ));
            }
            if !primary_current.is_finite()
                || !secondary_current.is_finite()
                || !saturation.is_finite()
            {
                return Err(make_unsupported(raw, "non-finite transformer current"));
            }
            if saturation > 0.0 {
                warnings.push(format!(
                    "line {}: transformer core saturation is not imported",
                    raw.line
                ));
            }
            params.insert("inductance_h".to_string(), inductance);
            params.insert("turns_ratio".to_string(), ratio);
            params.insert("coupling_coefficient".to_string(), coupling);
            params.insert("initial_primary_current_a".to_string(), primary_current);
            params.insert(
                "initial_secondary_current_a".to_string(),
                if raw.flags & 4 != 0 {
                    -secondary_current
                } else {
                    secondary_current
                },
            );
            params.insert(
                "reverse_polarity".to_string(),
                if raw.flags & 4 != 0 { 1.0 } else { 0.0 },
            );
            params.insert(
                "backward_euler".to_string(),
                if raw.flags & 2 != 0 { 1.0 } else { 0.0 },
            );
        }
        "tapped_transformer" => {
            let inductance = parse_f64_token(raw, &raw.tokens, 0, "primary inductance")?;
            let ratio = parse_f64_token(raw, &raw.tokens, 1, "turns ratio")?;
            let coupling = raw
                .tokens
                .get(5)
                .map(|token| {
                    token
                        .parse::<f64>()
                        .map_err(|_| make_unsupported(raw, "bad coupling coefficient"))
                })
                .transpose()?
                .unwrap_or(0.99);
            if !inductance.is_finite()
                || inductance <= 0.0
                || !ratio.is_finite()
                || ratio <= 0.0
                || !coupling.is_finite()
                || coupling <= 0.0
                || coupling >= 1.0
            {
                return Err(make_unsupported(
                    raw,
                    "invalid tapped-transformer inductance, turns ratio or coupling",
                ));
            }
            for index in 2..5 {
                if let Some(token) = raw.tokens.get(index) {
                    let current = token.parse::<f64>().map_err(|_| {
                        make_unsupported(raw, "bad tapped-transformer saved current")
                    })?;
                    if !current.is_finite() {
                        return Err(make_unsupported(
                            raw,
                            "non-finite tapped-transformer saved current",
                        ));
                    }
                    if current != 0.0 {
                        warnings.push(format!(
                            "line {}: tapped-transformer saved winding current is not imported",
                            raw.line
                        ));
                        break;
                    }
                }
            }
            params.insert("inductance_h".to_string(), inductance);
            params.insert("turns_ratio".to_string(), ratio);
            params.insert("coupling_coefficient".to_string(), coupling);
            params.insert(
                "backward_euler".to_string(),
                if raw.flags & 2 != 0 { 1.0 } else { 0.0 },
            );
        }
        "custom_transformer" => {
            let inductance = parse_f64_token(raw, &raw.tokens, 0, "base inductance")?;
            let coupling = parse_f64_token(raw, &raw.tokens, 1, "coupling coefficient")?;
            let encoded_description = raw
                .tokens
                .get(2)
                .ok_or_else(|| make_unsupported(raw, "missing winding description"))?;
            let description = unescape_custom_description(encoded_description);
            let parsed = crate::models::parse_custom_transformer_description(&description)
                .map_err(|reason| make_unsupported(raw, reason))?;
            let coil_count: usize = raw
                .tokens
                .get(3)
                .ok_or_else(|| make_unsupported(raw, "missing winding count"))?
                .parse()
                .map_err(|_| make_unsupported(raw, "bad winding count"))?;
            if coil_count != parsed.windings.len() {
                return Err(make_unsupported(
                    raw,
                    "winding count does not match the winding description",
                ));
            }
            if raw.tokens.len() != 4 + coil_count {
                return Err(make_unsupported(
                    raw,
                    "custom-transformer saved-current count does not match the winding count",
                ));
            }
            if !inductance.is_finite()
                || inductance <= 0.0
                || !coupling.is_finite()
                || coupling <= 0.0
                || coupling >= 1.0
            {
                return Err(make_unsupported(
                    raw,
                    "invalid custom-transformer inductance or coupling",
                ));
            }
            for token in raw.tokens.iter().skip(4).take(coil_count) {
                let current = token
                    .parse::<f64>()
                    .map_err(|_| make_unsupported(raw, "bad custom-transformer saved current"))?;
                if !current.is_finite() {
                    return Err(make_unsupported(
                        raw,
                        "non-finite custom-transformer saved current",
                    ));
                }
                if current != 0.0 {
                    warnings.push(format!(
                        "line {}: custom-transformer saved winding current is not imported",
                        raw.line
                    ));
                    break;
                }
            }
            params.insert("inductance_h".to_string(), inductance);
            params.insert("coupling_coefficient".to_string(), coupling);
            params.insert(
                "backward_euler".to_string(),
                if raw.flags & 2 != 0 { 1.0 } else { 0.0 },
            );
            let element = CircuitElement {
                id: String::new(),
                kind: kind.to_string(),
                nodes: Vec::new(),
                params,
                geometry: Some(geometry),
                winding_description: Some(description),
                relay_id: None,
                control_element_id: None,
            };
            return Ok(element);
        }
        "transmission_line" => {
            let delay = parse_f64_token(raw, &raw.tokens, 0, "delay")?;
            let impedance = parse_f64_token(raw, &raw.tokens, 1, "characteristic impedance")?;
            let width = parse_f64_token(raw, &raw.tokens, 2, "line width")?;
            let loss = raw
                .tokens
                .get(3)
                .map(|token| {
                    token
                        .parse::<f64>()
                        .map_err(|_| make_unsupported(raw, "bad transmission-line loss"))
                })
                .transpose()?
                .unwrap_or(0.0);
            if !delay.is_finite()
                || delay <= 0.0
                || !impedance.is_finite()
                || impedance <= 0.0
                || !width.is_finite()
                || width <= 0.0
                || !loss.is_finite()
            {
                return Err(make_unsupported(raw, "invalid transmission-line parameter"));
            }
            if loss != 0.0 {
                warnings.push(format!(
                    "line {}: transmission-line losses are not imported",
                    raw.line
                ));
            }
            params.insert("delay_s".to_string(), delay);
            params.insert("characteristic_impedance_ohm".to_string(), impedance);
            params.insert("width".to_string(), width);
        }
        "delay_buffer" => {
            let delay = parse_f64_token(raw, &raw.tokens, 0, "delay")?;
            let threshold = raw
                .tokens
                .get(1)
                .map(|token| token.parse::<f64>())
                .transpose()
                .map_err(|_| make_unsupported(raw, "bad delay-buffer threshold"))?
                .unwrap_or(2.5);
            let high_voltage = raw
                .tokens
                .get(2)
                .map(|token| token.parse::<f64>())
                .transpose()
                .map_err(|_| make_unsupported(raw, "bad delay-buffer high voltage"))?
                .unwrap_or(5.0);
            if !delay.is_finite()
                || delay < 0.0
                || !threshold.is_finite()
                || !high_voltage.is_finite()
                || high_voltage < 0.0
            {
                return Err(make_unsupported(raw, "invalid delay-buffer parameter"));
            }
            params.insert("delay_s".to_string(), delay);
            params.insert("threshold_v".to_string(), threshold);
            params.insert("high_voltage_v".to_string(), high_voltage);
        }
        "scr" => {
            // SCRElm.dump(): last Vak, last Vag, triggerI, holdingI, gresistance.
            if raw.tokens.len() < 5 {
                return Err(make_unsupported(
                    raw,
                    "SCR record is missing saved voltages or thresholds",
                ));
            }
            let saved_vak = parse_f64_token(raw, &raw.tokens, 0, "saved anode-cathode voltage")?;
            let saved_vag = parse_f64_token(raw, &raw.tokens, 1, "saved anode-gate voltage")?;
            let trigger = parse_f64_token(raw, &raw.tokens, 2, "gate trigger current")?;
            let holding = parse_f64_token(raw, &raw.tokens, 3, "holding current")?;
            let gate_resistance = parse_f64_token(raw, &raw.tokens, 4, "gate resistance")?;
            if !trigger.is_finite()
                || trigger <= 0.0
                || !holding.is_finite()
                || holding <= 0.0
                || !gate_resistance.is_finite()
                || gate_resistance <= 0.0
            {
                return Err(make_unsupported(
                    raw,
                    "SCR trigger current, holding current and gate resistance must be positive",
                ));
            }
            params.insert("gate_trigger_current_a".to_string(), trigger);
            params.insert("holding_current_a".to_string(), holding);
            params.insert("gate_resistance_ohm".to_string(), gate_resistance);
            if saved_vak != 0.0 || saved_vag != 0.0 {
                warnings.push(format!(
                    "line {}: SCR saved transient voltages are not imported",
                    raw.line
                ));
            }
            if raw.tokens.len() > 5 {
                warnings.push(format!(
                    "line {}: SCR trailing tokens are not imported",
                    raw.line
                ));
            }
        }
        "switch" => {
            let position_token = raw
                .tokens
                .first()
                .cloned()
                .unwrap_or_else(|| "0".to_string());
            let position: i64 = match position_token.as_str() {
                "true" => 1,
                "false" => 0,
                other => other.parse().map_err(|_| {
                    make_unsupported(raw, format!("bad switch position token {other:?}"))
                })?,
            };
            if !matches!(position, 0 | 1) {
                return Err(make_unsupported(raw, "unsupported SPST switch position"));
            }
            params.insert("closed".to_string(), if position == 0 { 1.0 } else { 0.0 });
            if let Some(momentary) = raw.tokens.get(1) {
                match momentary.as_str() {
                    "true" => {
                        params.insert("momentary".to_string(), 1.0);
                    }
                    "false" => {
                        params.insert("momentary".to_string(), 0.0);
                    }
                    _ => return Err(make_unsupported(raw, "invalid switch momentary flag")),
                }
            }
            if raw.tokens.len() > 2 {
                warnings.push(format!("line {}: switch label is not imported", raw.line));
            }
        }
        _ => unreachable!(),
    }

    Ok(CircuitElement {
        id: String::new(), // assigned by caller
        kind: kind.to_string(),
        nodes: Vec::new(),
        params,
        geometry: Some(geometry),
        winding_description: None,
        relay_id: None,
        control_element_id: None,
    })
}
