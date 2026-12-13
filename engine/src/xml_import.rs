//! Reference-format XML import (CircuitJS1 XML, the reference app's native format).
//!
//! Shape (from reference snapshots):
//!   <circuit f=".." ts=".." ic=".." cb=".." vr=".." pb=".." mts=".." st="..">
//!     <tag x="x1 y1 x2 y2" f=".." ...attrs/>
//!   </circuit>
//!
//! Each supported element maps onto the Electrow component set with the
//! same model semantics as the text import, including geometry-derived posts
//! for BJTs, MOSFETs, tapped/custom transformers and transmission lines.
//! Unsupported tags (scopes, hints, custom logic, subcircuits, models,
//! adjustables, test data) are collected as `UnsupportedRecord`s, never
//! silently dropped.

use crate::circuit_doc::{
    CircuitDocument, CircuitElement, CircuitOptions, DocDiagnostic, Geometry, UnsupportedRecord,
};
use crate::falstad::RawElement;
use crate::import_common::{
    assign_nodes, ImportedBjtModel, ImportedDiodeModel, ImportedMosfetModel, PendingRecord,
};
use std::collections::HashMap;

const MAX_XML_BYTES: usize = 4 * 1024 * 1024;
const MAX_ELEMENTS: usize = 4096;
const MAX_XML_DEPTH: usize = 64;

#[derive(Clone, Debug)]
struct XmlNode {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlNode>,
}

impl XmlNode {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn attr_f64(&self, name: &str) -> Option<f64> {
        self.attr(name).and_then(|v| v.parse::<f64>().ok())
    }

    fn attr_i64(&self, name: &str) -> Option<i64> {
        self.attr(name).and_then(|v| v.parse::<i64>().ok())
    }
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

struct XmlParser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> XmlParser<'a> {
    fn skip_ws(&mut self) {
        let mut i = self.pos;
        let bytes = self.text.as_bytes();
        while i < bytes.len()
            && (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n' || bytes[i] == b'\r')
        {
            i += 1;
        }
        self.pos = i;
    }

    fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    fn fail<T>(&self, code: &'static str, message: impl Into<String>) -> Result<T, DocDiagnostic> {
        Err(DocDiagnostic::err(code, message))
    }

    fn parse_name(&mut self) -> Result<String, DocDiagnostic> {
        let rest = self.rest();
        let mut i = 0;
        let bytes = rest.as_bytes();
        while i < bytes.len() {
            let c = bytes[i];
            if c.is_ascii_alphabetic()
                || c == b'_'
                || c == b':'
                || c == b'.'
                || c == b'-'
                || (i > 0 && c.is_ascii_digit())
            {
                i += 1;
            } else {
                break;
            }
        }
        if i == 0 {
            return self.fail("invalid_xml", "expected a name");
        }
        let name = rest[..i].to_string();
        self.pos += i;
        Ok(name)
    }

    fn parse_quoted(&mut self) -> Result<String, DocDiagnostic> {
        let rest = self.rest();
        let quote = rest.chars().next().unwrap_or('\0');
        if quote != '"' && quote != '\'' {
            return self.fail("invalid_xml", "expected a quoted attribute value");
        }
        self.pos += 1;
        let rest = self.rest();
        let end = match rest.find(quote) {
            Some(end) => end,
            None => return self.fail("invalid_xml", "unterminated quoted attribute value"),
        };
        let value = unescape(&rest[..end]);
        self.pos += end + 1;
        Ok(value)
    }

    fn skip_ignorable(&mut self) -> Result<(), DocDiagnostic> {
        loop {
            self.skip_ws();
            let rest = self.rest();
            if rest.starts_with("<?") {
                match rest.find("?>") {
                    Some(end) => {
                        self.pos += end + 2;
                        continue;
                    }
                    None => return self.fail("invalid_xml", "unterminated processing instruction"),
                }
            }
            if rest.starts_with("<!--") {
                match rest.find("-->") {
                    Some(end) => {
                        self.pos += end + 3;
                        continue;
                    }
                    None => return self.fail("invalid_xml", "unterminated comment"),
                }
            }
            if rest.starts_with("<!") {
                match rest.find('>') {
                    Some(end) => {
                        self.pos += end + 1;
                        continue;
                    }
                    None => return self.fail("invalid_xml", "unterminated declaration"),
                }
            }
            return Ok(());
        }
    }

    fn parse_element(&mut self, depth: usize) -> Result<XmlNode, DocDiagnostic> {
        if depth > MAX_XML_DEPTH {
            return self.fail("invalid_xml", "maximum element nesting depth exceeded");
        }
        self.skip_ignorable()?;
        let rest = self.rest();
        if !rest.starts_with('<') {
            return self.fail("invalid_xml", "expected an element");
        }
        if rest.starts_with("</") {
            return self.fail("invalid_xml", "unexpected closing tag");
        }
        self.pos += 1;
        let tag = self.parse_name()?;

        let mut attrs: Vec<(String, String)> = Vec::new();
        let mut self_closing = false;
        loop {
            self.skip_ws();
            let rest = self.rest();
            if rest.starts_with("/>") {
                self.pos += 2;
                self_closing = true;
                break;
            }
            if let Some(rest) = rest.strip_prefix('>') {
                let _ = rest;
                self.pos += 1;
                break;
            }
            if rest.starts_with("<") || rest.is_empty() {
                return self.fail("invalid_xml", "expected an attribute name or '>'");
            }
            let name = self.parse_name()?;
            self.skip_ws();
            if !self.rest().starts_with('=') {
                return self.fail("invalid_xml", "expected '=' after attribute name");
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.parse_quoted()?;
            attrs.push((name, value));
        }

        if self_closing {
            return Ok(XmlNode {
                tag,
                attrs,
                children: Vec::new(),
            });
        }

        let mut children = Vec::new();
        loop {
            self.skip_ws();
            let rest = self.rest();
            if rest.is_empty() {
                return self.fail("invalid_xml", "unterminated element: EOF in <{tag}>");
            }
            if rest.starts_with("</") {
                self.pos += 2;
                let closing = self.parse_name()?;
                self.skip_ws();
                if !self.rest().starts_with('>') {
                    return self.fail("invalid_xml", "expected '>' after closing tag");
                }
                self.pos += 1;
                if closing != tag {
                    return self.fail(
                        "invalid_xml",
                        format!("mismatched closing tag </{closing}>, expected </{tag}>"),
                    );
                }
                return Ok(XmlNode {
                    tag,
                    attrs,
                    children,
                });
            }
            if rest.starts_with("<!--") {
                match rest.find("-->") {
                    Some(end) => {
                        self.pos += end + 3;
                        continue;
                    }
                    None => return self.fail("invalid_xml", "unterminated comment"),
                }
            }
            if rest.starts_with('<') {
                let child = self.parse_element(depth + 1)?;
                children.push(child);
                continue;
            }
            // Text content: reference ignores it, as does the text importer.
            let end = rest.find('<').unwrap_or(rest.len());
            self.pos += end;
        }
    }
}

fn parse_document(text: &str) -> Result<XmlNode, DocDiagnostic> {
    let mut parser = XmlParser { text, pos: 0 };
    parser.skip_ignorable()?;
    let rest = parser.rest();
    if rest.is_empty() {
        return Err(DocDiagnostic::err("invalid_xml", "empty document"));
    }
    if !rest.starts_with('<') || rest.starts_with("</") {
        return Err(DocDiagnostic::err(
            "invalid_xml",
            "expected the root element",
        ));
    }
    let root = parser.parse_element(0)?;
    parser.skip_ignorable()?;
    if !parser.rest().is_empty() {
        return Err(DocDiagnostic::err(
            "invalid_xml",
            format!("unexpected trailing content at {}", parser.pos),
        ));
    }
    Ok(root)
}

struct ElementOutcome {
    element: Option<CircuitElement>,
    unsupported: Option<UnsupportedRecord>,
    warnings: Vec<String>,
}

#[derive(Debug)]
pub struct XmlImport {
    pub document: CircuitDocument,
    pub unsupported: Vec<UnsupportedRecord>,
    pub warnings: Vec<String>,
}

fn geometry_from_attr(
    tag: &str,
    index: usize,
    node: &XmlNode,
) -> Result<Geometry, UnsupportedRecord> {
    let Some(x) = node.attr("x") else {
        return Err(UnsupportedRecord {
            line: index,
            type_token: tag.to_string(),
            reason: "missing position attribute".to_string(),
        });
    };
    let parts: Vec<&str> = x.split_whitespace().collect();
    let points: Vec<i64> = parts
        .iter()
        .map(|p| p.parse::<i64>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| UnsupportedRecord {
            line: index,
            type_token: tag.to_string(),
            reason: format!("bad position attribute {x:?}"),
        })?;
    if points.len() != 4 {
        return Err(UnsupportedRecord {
            line: index,
            type_token: tag.to_string(),
            reason: format!("bad position attribute {x:?}"),
        });
    }
    Ok(Geometry {
        x1: points[0],
        y1: points[1],
        x2: points[2],
        y2: points[3],
        flags: node.attr_i64("f").unwrap_or(0) as u32,
    })
}

fn make_element(
    _tag: &str,
    kind: &str,
    geometry: Geometry,
    params: HashMap<String, f64>,
) -> CircuitElement {
    CircuitElement {
        id: String::new(),
        kind: kind.to_string(),
        nodes: Vec::new(),
        params,
        geometry: Some(geometry),
        winding_description: None,
        relay_id: None,
        control_element_id: None,
    }
}

fn parse_capacitor_xml(
    node: &XmlNode,
    index: usize,
    tag: &str,
    geometry: Geometry,
    params: &mut HashMap<String, f64>,
    warnings: &mut Vec<String>,
    polarized: bool,
) -> Result<CircuitElement, UnsupportedRecord> {
    let unsupported = |reason: &str| UnsupportedRecord {
        line: index,
        type_token: tag.to_string(),
        reason: reason.to_string(),
    };
    let Some(capacitance) = node.attr_f64("c") else {
        return Err(unsupported("missing capacitance attribute"));
    };
    let parse_optional = |name| -> Result<f64, UnsupportedRecord> {
        node.attr(name)
            .map(|value| {
                value.parse::<f64>().map_err(|_| {
                    unsupported(&format!("invalid capacitor attribute {name}={value:?}"))
                })
            })
            .transpose()
            .map(|value| value.unwrap_or(0.0))
    };
    let initial_voltage = parse_optional("iv")?;
    let series_resistance = parse_optional("sr")?;
    let saved_voltage = parse_optional("vd")?;
    let max_reverse_voltage = if polarized {
        match node.attr("mv") {
            Some(value) => value
                .parse::<f64>()
                .map_err(|_| unsupported(&format!("invalid capacitor attribute mv={value:?}")))?,
            None => {
                warnings.push(format!(
                    "element {index}: polarized capacitor max reverse voltage is missing"
                ));
                1.0
            }
        }
    } else {
        1.0
    };
    if !capacitance.is_finite()
        || capacitance <= 0.0
        || !initial_voltage.is_finite()
        || !series_resistance.is_finite()
        || series_resistance < 0.0
        || !saved_voltage.is_finite()
        || !max_reverse_voltage.is_finite()
        || max_reverse_voltage < 0.0
    {
        return Err(unsupported("invalid capacitor parameter"));
    }
    params.insert("capacitance_f".to_string(), capacitance);
    params.insert("initial_voltage_v".to_string(), initial_voltage);
    params.insert("series_resistance_ohm".to_string(), series_resistance);
    if saved_voltage != 0.0 {
        warnings.push(format!(
            "element {index}: capacitor saved transient voltage is not imported"
        ));
    }
    if polarized {
        params.insert("polarized".to_string(), 1.0);
        params.insert("max_reverse_voltage_v".to_string(), max_reverse_voltage);
    } else if node.attr("mv").is_some() {
        warnings.push(format!(
            "element {index}: capacitor max reverse voltage without polarized variant is not imported"
        ));
    }
    Ok(make_element(tag, "capacitor", geometry, params.clone()))
}

/// Parse root options attributes (f, ts, ic, cb, vr, pb, mts, st).
/// Mirrors CircuitLoader.readOptions/readCircuitFlags.
fn parse_options(root: &XmlNode) -> Result<(CircuitOptions, Vec<String>), DocDiagnostic> {
    let mut warnings = Vec::new();
    let flags = root.attr_i64("f").unwrap_or(0) as u32;

    let max_time_step_s = match root.attr_f64("ts") {
        Some(ts) => {
            if !ts.is_finite() || ts <= 0.0 || ts > 1.0 {
                return Err(DocDiagnostic::err(
                    "invalid_options",
                    format!("maxTimeStep must be in (0, 1]; got {ts}"),
                ));
            }
            ts
        }
        None => CircuitOptions::default().max_time_step_s,
    };

    let min_time_step_s = root
        .attr_f64("mts")
        .unwrap_or(CircuitOptions::default().min_time_step_s);

    let voltage_range = root
        .attr_f64("vr")
        .unwrap_or_else(|| CircuitOptions::default().voltage_range);

    if root.attr_i64("st").is_some() {
        warnings.push("solver type is not imported".to_string());
    }

    let options = CircuitOptions {
        flags,
        max_time_step_s,
        adjust_time_step: (flags & 64) != 0,
        auto_dc_on_reset: (flags & 128) != 0,
        voltage_range,
        min_time_step_s,
        ..CircuitOptions::default()
    };
    crate::circuit_doc::validate_circuit_options(&options)?;
    Ok((options, warnings))
}

fn process_element(
    tag: &str,
    index: usize,
    node: &XmlNode,
    max_time_step_s: f64,
    grid_size: i64,
    diode_models: &std::collections::HashMap<String, ImportedDiodeModel>,
    bjt_models: &std::collections::HashMap<String, ImportedBjtModel>,
    mosfet_models: &std::collections::HashMap<String, ImportedMosfetModel>,
) -> ElementOutcome {
    if !node.children.is_empty() {
        return ElementOutcome {
            element: None,
            unsupported: Some(UnsupportedRecord {
                line: index,
                type_token: tag.to_string(),
                reason: "unexpected nested content".to_string(),
            }),
            warnings: Vec::new(),
        };
    }
    let mut geometry = match geometry_from_attr(tag, index, node) {
        Ok(geometry) => geometry,
        Err(record) => {
            return ElementOutcome {
                element: None,
                unsupported: Some(record),
                warnings: Vec::new(),
            };
        }
    };
    let flags = geometry.flags;
    let mut params = HashMap::new();
    let mut warnings = Vec::new();

    fn unsupported<T>(
        line: usize,
        tag: &str,
        reason: impl Into<String>,
    ) -> Result<T, UnsupportedRecord> {
        Err(UnsupportedRecord {
            line,
            type_token: tag.to_string(),
            reason: reason.into(),
        })
    }

    let number_attr = |name: &str, default: f64| -> Result<f64, UnsupportedRecord> {
        match node.attr(name) {
            None => Ok(default),
            Some(value) => value.parse::<f64>().map_err(|_| UnsupportedRecord {
                line: index,
                type_token: tag.to_string(),
                reason: format!("invalid {name} attribute {value:?}"),
            }),
        }
    };
    let integer_attr = |name: &str, default: i64| -> Result<i64, UnsupportedRecord> {
        match node.attr(name) {
            None => Ok(default),
            Some(value) => value.parse::<i64>().map_err(|_| UnsupportedRecord {
                line: index,
                type_token: tag.to_string(),
                reason: format!("invalid {name} attribute {value:?}"),
            }),
        }
    };

    let built = (|| -> Result<CircuitElement, UnsupportedRecord> {
        match tag {
            "sw" => {
                let min_frequency = node.attr_f64("mi").unwrap_or(20.0);
                let max_frequency = node.attr_f64("ma").unwrap_or(4000.0);
                let amplitude = node.attr_f64("mv").unwrap_or(5.0);
                let sweep_time = node.attr_f64("sw").unwrap_or(0.1);
                if !min_frequency.is_finite()
                    || !max_frequency.is_finite()
                    || !amplitude.is_finite()
                    || !sweep_time.is_finite()
                    || min_frequency <= 0.0
                    || max_frequency <= min_frequency
                    || amplitude <= 0.0
                    || sweep_time <= 0.0
                {
                    return unsupported(index, tag, "invalid sweep frequencies, amplitude or time");
                }
                params.insert("min_frequency_hz".to_string(), min_frequency);
                params.insert("max_frequency_hz".to_string(), max_frequency);
                params.insert("amplitude_v".to_string(), amplitude);
                params.insert("sweep_time_s".to_string(), sweep_time);
                params.insert(
                    "logarithmic".to_string(),
                    if flags & 1 != 0 { 1.0 } else { 0.0 },
                );
                params.insert(
                    "bidirectional".to_string(),
                    if flags & 2 != 0 { 1.0 } else { 0.0 },
                );
                Ok(make_element("sw", "sweep_source", geometry, params))
            }
            "AM" | "FM" => {
                let carrier =
                    node.attr_f64("cf")
                        .unwrap_or(if tag == "AM" { 1000.0 } else { 800.0 });
                let signal = node.attr_f64("sf").unwrap_or(40.0);
                let amplitude = node.attr_f64("mv").unwrap_or(5.0);
                if !carrier.is_finite()
                    || carrier <= 0.0
                    || !signal.is_finite()
                    || signal <= 0.0
                    || !amplitude.is_finite()
                    || amplitude <= 0.0
                {
                    return unsupported(
                        index,
                        tag,
                        "carrier/signal frequency and amplitude must be positive and finite",
                    );
                }
                params.insert("carrier_frequency_hz".to_string(), carrier);
                params.insert("signal_frequency_hz".to_string(), signal);
                params.insert("amplitude_v".to_string(), amplitude);
                if tag == "FM" {
                    let deviation = node.attr_f64("dv").unwrap_or(200.0);
                    if !deviation.is_finite() {
                        return unsupported(index, tag, "non-finite frequency deviation");
                    }
                    params.insert("deviation_hz".to_string(), deviation);
                }
                Ok(make_element(
                    tag,
                    if tag == "AM" {
                        "am_source"
                    } else {
                        "fm_source"
                    },
                    geometry,
                    params,
                ))
            }
            "T" => {
                let inductance = node.attr_f64("in").unwrap_or(4.0);
                let ratio = node.attr_f64("ra").unwrap_or(1.0);
                let coupling = node.attr_f64("co").unwrap_or(0.999);
                let primary_current = node.attr_f64("c0").unwrap_or(0.0);
                let secondary_current = node.attr_f64("c1").unwrap_or(0.0);
                let saturation = node.attr_f64("isat").unwrap_or(0.0);
                if !inductance.is_finite()
                    || inductance <= 0.0
                    || !ratio.is_finite()
                    || ratio <= 0.0
                    || !coupling.is_finite()
                    || coupling <= 0.0
                    || coupling >= 1.0
                {
                    return unsupported(
                        index,
                        tag,
                        "invalid transformer inductance, turns ratio or coupling coefficient",
                    );
                }
                if !primary_current.is_finite()
                    || !secondary_current.is_finite()
                    || !saturation.is_finite()
                {
                    return unsupported(index, tag, "non-finite transformer current");
                }
                if saturation > 0.0 {
                    warnings.push(format!(
                        "element {index}: transformer core saturation is not imported"
                    ));
                }
                params.insert("inductance_h".to_string(), inductance);
                params.insert("turns_ratio".to_string(), ratio);
                params.insert("coupling_coefficient".to_string(), coupling);
                params.insert("initial_primary_current_a".to_string(), primary_current);
                params.insert(
                    "initial_secondary_current_a".to_string(),
                    if flags & 4 != 0 {
                        -secondary_current
                    } else {
                        secondary_current
                    },
                );
                params.insert(
                    "reverse_polarity".to_string(),
                    if flags & 4 != 0 { 1.0 } else { 0.0 },
                );
                params.insert(
                    "backward_euler".to_string(),
                    if flags & 2 != 0 { 1.0 } else { 0.0 },
                );
                Ok(make_element("T", "transformer", geometry, params))
            }
            "tt" => {
                let inductance = number_attr("in", 4.0)?;
                let ratio = number_attr("ra", 1.0)?;
                let coupling = number_attr("co", 0.99)?;
                let currents = ["c0", "c1", "c2"]
                    .map(|name| number_attr(name, 0.0))
                    .into_iter()
                    .collect::<Result<Vec<_>, _>>()?;
                if !inductance.is_finite()
                    || inductance <= 0.0
                    || !ratio.is_finite()
                    || ratio <= 0.0
                    || !coupling.is_finite()
                    || coupling <= 0.0
                    || coupling >= 1.0
                    || currents.iter().any(|current| !current.is_finite())
                {
                    return unsupported(index, tag, "invalid tapped-transformer parameters");
                }
                if currents.iter().any(|current| *current != 0.0) {
                    warnings.push(format!(
                        "element {index}: tapped-transformer saved currents are not imported"
                    ));
                }
                params.insert("inductance_h".to_string(), inductance);
                params.insert("turns_ratio".to_string(), ratio);
                params.insert("coupling_coefficient".to_string(), coupling);
                params.insert(
                    "backward_euler".to_string(),
                    if flags & 2 != 0 { 1.0 } else { 0.0 },
                );
                Ok(make_element("tt", "tapped_transformer", geometry, params))
            }
            "CustomTransformer" => {
                let inductance = number_attr("in", 4.0)?;
                let coupling = number_attr("cc", 0.999)?;
                let description = node.attr("ds").unwrap_or("1,1:1").to_string();
                let parsed = crate::models::parse_custom_transformer_description(&description)
                    .map_err(|reason| UnsupportedRecord {
                        line: index,
                        type_token: tag.to_string(),
                        reason: format!("invalid winding description: {reason}"),
                    })?;
                let coil_count = integer_attr("nc", parsed.windings.len() as i64)?;
                if coil_count != parsed.windings.len() as i64 {
                    return unsupported(
                        index,
                        tag,
                        "coil count does not match winding description",
                    );
                }
                if !inductance.is_finite()
                    || inductance <= 0.0
                    || !coupling.is_finite()
                    || coupling <= 0.0
                    || coupling >= 1.0
                {
                    return unsupported(index, tag, "invalid custom-transformer parameters");
                }
                if let Some(saved_currents) = node.attr("ci") {
                    let currents = saved_currents
                        .split_whitespace()
                        .map(str::parse::<f64>)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|_| UnsupportedRecord {
                            line: index,
                            type_token: tag.to_string(),
                            reason: "invalid saved winding currents".to_string(),
                        })?;
                    if currents.iter().any(|current| !current.is_finite()) {
                        return unsupported(index, tag, "non-finite saved winding current");
                    }
                    if !currents.is_empty() && currents.len() != parsed.windings.len() {
                        warnings.push(format!(
                            "element {index}: saved winding-current count does not match description"
                        ));
                    }
                    if currents.iter().any(|current| *current != 0.0) {
                        warnings.push(format!(
                            "element {index}: custom-transformer saved currents are not imported"
                        ));
                    }
                }
                params.insert("inductance_h".to_string(), inductance);
                params.insert("coupling_coefficient".to_string(), coupling);
                params.insert(
                    "backward_euler".to_string(),
                    if flags & 2 != 0 { 1.0 } else { 0.0 },
                );
                let mut element =
                    make_element("CustomTransformer", "custom_transformer", geometry, params);
                element.winding_description = Some(description);
                Ok(element)
            }
            "tl" => {
                let delay = number_attr("de", 1000.0 * max_time_step_s)?;
                let impedance = number_attr("im", 75.0)?;
                let width = integer_attr("wi", 32)?;
                if !delay.is_finite()
                    || delay <= 0.0
                    || !impedance.is_finite()
                    || impedance <= 0.0
                    || width <= 0
                    || width > 1_000_000
                {
                    return unsupported(index, tag, "invalid transmission-line parameters");
                }
                params.insert("delay_s".to_string(), delay);
                params.insert("characteristic_impedance_ohm".to_string(), impedance);
                params.insert("width".to_string(), width as f64);
                Ok(make_element("tl", "transmission_line", geometry, params))
            }
            "w" => Ok(make_element("w", "wire", geometry, params)),
            "g" => Ok(make_element("g", "ground", geometry, params)),
            "R" => {
                let waveform = node.attr_i64("wf").unwrap_or(0);
                let max_voltage = node.attr_f64("maxv").unwrap_or(5.0);
                let bias = node.attr_f64("bias").unwrap_or(0.0);
                if waveform == 0 {
                    params.insert("voltage_v".to_string(), max_voltage + bias);
                    Ok(make_element("R", "voltage_rail", geometry, params))
                } else if waveform == 6 {
                    let seed = node.attr_f64("seed").unwrap_or(1.0);
                    if !max_voltage.is_finite()
                        || max_voltage <= 0.0
                        || !bias.is_finite()
                        || !seed.is_finite()
                    {
                        return unsupported(
                            index,
                            tag,
                            "noise amplitude must be positive and bias/seed finite",
                        );
                    }
                    params.insert("amplitude_v".to_string(), max_voltage);
                    params.insert("bias_v".to_string(), bias);
                    params.insert("noise_seed".to_string(), seed);
                    Ok(make_element("R", "noise_source", geometry, params))
                } else if waveform == 2 && flags & 1 != 0 {
                    params.insert("amplitude_v".to_string(), max_voltage);
                    params.insert(
                        "frequency_hz".to_string(),
                        node.attr_f64("fr").unwrap_or(100.0).max(1e-12),
                    );
                    params.insert("bias_v".to_string(), bias);
                    params.insert(
                        "phase_rad".to_string(),
                        node.attr_f64("phaseShift").unwrap_or(0.0),
                    );
                    params.insert(
                        "duty_cycle".to_string(),
                        node.attr_f64("dutyCycle").unwrap_or(0.5),
                    );
                    Ok(make_element("R", "clock_source", geometry, params))
                } else {
                    unsupported(
                        index,
                        tag,
                        format!("unsupported rail waveform ({waveform})"),
                    )
                }
            }
            "r" => {
                let Some(resistance) = node.attr_f64("r") else {
                    return unsupported(index, tag, "missing resistance attribute");
                };
                params.insert("resistance_ohm".to_string(), resistance);
                Ok(make_element("r", "resistor", geometry, params))
            }
            "v" => {
                let waveform = node.attr_i64("wf").unwrap_or(0);
                let max_voltage = node.attr_f64("maxv").ok_or_else(|| UnsupportedRecord {
                    line: index,
                    type_token: tag.to_string(),
                    reason: "missing maxv attribute".to_string(),
                })?;
                let bias = node.attr_f64("bias").unwrap_or(0.0);
                if let Some(ir) = node.attr_f64("ir") {
                    if ir > 0.0 {
                        warnings.push(format!(
                            "element {index}: internal resistance is not imported"
                        ));
                    }
                }
                if node.attr_f64("riseTime").is_some() {
                    warnings.push(format!("element {index}: rise time is not imported"));
                }
                if waveform == 0 {
                    params.insert("voltage_v".to_string(), max_voltage + bias);
                    return Ok(make_element("v", "voltage_source", geometry, params));
                }
                let frequency = node.attr_f64("fr").unwrap_or(1.0).max(1e-12);
                let phase = node.attr_f64("phaseShift").unwrap_or(0.0);
                let duty_attr = node.attr_f64("dutyCycle");
                let (ac_kind, mut ac_params) = match waveform {
                    1 => ("sine_source", HashMap::new()),
                    2 => ("square_source", HashMap::new()),
                    3 => ("triangle_source", HashMap::new()),
                    4 => ("sawtooth_source", HashMap::new()),
                    5 => ("pulse_source", HashMap::new()),
                    6 => ("noise_source", HashMap::new()),
                    _ => {
                        return unsupported(
                            index,
                            tag,
                            format!("unsupported voltage source waveform ({waveform})"),
                        );
                    }
                };
                ac_params.insert("amplitude_v".to_string(), max_voltage);
                ac_params.insert("frequency_hz".to_string(), frequency);
                ac_params.insert("bias_v".to_string(), bias);
                if waveform == 6 {
                    ac_params.remove("frequency_hz");
                    ac_params.insert("noise_seed".to_string(), 1.0);
                    return Ok(make_element("v", "noise_source", geometry, ac_params));
                }
                if phase != 0.0 {
                    ac_params.insert("phase_rad".to_string(), phase);
                }
                if waveform == 2 {
                    ac_params.insert(
                        "duty_cycle".to_string(),
                        duty_attr.unwrap_or(0.5).clamp(0.0, 1.0),
                    );
                } else if waveform == 5 {
                    let default_duty = 1.0 / (2.0 * std::f64::consts::PI);
                    let duty = duty_attr.unwrap_or(default_duty).clamp(0.0, 1.0);
                    ac_params.insert("pulse_width_s".to_string(), duty / frequency);
                }
                return Ok(make_element("v", ac_kind, geometry, ac_params));
            }
            "i" => {
                let Some(current) = node.attr_f64("cu") else {
                    return unsupported(index, tag, "missing current attribute");
                };
                let max_voltage = node.attr_f64("mv").unwrap_or(0.0);
                if !current.is_finite() || !max_voltage.is_finite() || max_voltage < 0.0 {
                    return unsupported(index, tag, "invalid current or compliance voltage");
                }
                params.insert(
                    "current_a".to_string(),
                    if current == 0.0 { 0.01 } else { current },
                );
                if max_voltage > 0.0 {
                    params.insert("max_voltage_v".to_string(), max_voltage);
                }
                Ok(make_element("i", "current_source", geometry, params))
            }
            "c" => parse_capacitor_xml(
                node,
                index,
                tag,
                geometry,
                &mut params,
                &mut warnings,
                false,
            ),
            "pc" => {
                parse_capacitor_xml(node, index, tag, geometry, &mut params, &mut warnings, true)
            }
            "pt" => {
                if node.attr_i64("li").unwrap_or(0) != 0 {
                    return unsupported(
                        index,
                        tag,
                        "linked potentiometer sliders are not imported",
                    );
                }
                let resistance = node.attr_f64("ma").unwrap_or(0.0);
                let position = node.attr_f64("po").unwrap_or(0.5);
                if resistance <= 0.0 || !resistance.is_finite() || !(0.0..=1.0).contains(&position)
                {
                    return unsupported(index, tag, "invalid potentiometer resistance/position");
                }
                let offset =
                    match crate::import_common::potentiometer_geometry(&mut geometry, grid_size) {
                        Ok(offset) => offset,
                        Err(reason) => return unsupported(index, tag, reason),
                    };
                params.insert("resistance_ohm".to_string(), resistance);
                params.insert(
                    "wiper_ratio".to_string(),
                    crate::import_common::potentiometer_wiper_ratio(position),
                );
                params.insert("wiper_pin_offset".to_string(), offset);
                if node.attr("sl").is_some() {
                    warnings.push(format!(
                        "element {index}: potentiometer slider label is not imported"
                    ));
                }
                Ok(make_element(tag, "potentiometer", geometry, params))
            }
            "l" => {
                let Some(inductance) = node.attr_f64("l") else {
                    return unsupported(index, tag, "missing inductance attribute");
                };
                params.insert("inductance_h".to_string(), inductance);
                params.insert(
                    "integration_mode".to_string(),
                    if flags & 2 != 0 { 1.0 } else { 0.0 },
                );
                if let Some(initial) = node.attr_f64("ic") {
                    params.insert("initial_current_a".to_string(), initial);
                }
                if let Some(saturation) = node.attr_f64("isat") {
                    if !saturation.is_finite() || saturation < 0.0 {
                        return unsupported(index, tag, "invalid saturation current");
                    }
                    params.insert("saturation_current_a".to_string(), saturation);
                }
                let mut anything = false;
                for attr in ["i"] {
                    if let Some(value) = node.attr_f64(attr) {
                        if value != 0.0 {
                            anything = true;
                        }
                    }
                }
                if anything {
                    warnings.push(format!(
                        "element {index}: inductor initial state is not imported"
                    ));
                }
                if ["flags", "be", "backwardEuler"].iter().any(|attribute| {
                    node.attr(attribute)
                        .is_some_and(|value| value != "0" && value != "false")
                }) {
                    warnings.push(format!(
                        "element {index}: inductor saturation/integration settings are not imported"
                    ));
                }
                Ok(make_element("l", "inductor", geometry, params))
            }
            "d" | "LED" | "Zener" => {
                let kind = match tag {
                    "LED" => "led",
                    "Zener" => "zener",
                    _ => "diode",
                };
                let name = match node.attr("mo") {
                    Some("default") | None => match kind {
                        "led" => "default-led",
                        "zener" => "default-zener",
                        _ => "default",
                    },
                    Some(name) => name,
                };
                if let Some(model) = diode_models.get(name) {
                    if kind == "zener" && model.breakdown_v <= 0.0 {
                        return unsupported(index, tag, format!("custom Zener model {name:?} must have a positive breakdown voltage"));
                    }
                    model.apply_to(&mut params);
                    if model.flags != 0 {
                        warnings.push(format!(
                            "element {index}: custom diode model UI flags are not imported"
                        ));
                    }
                    if model.forward_current_a != 0.0 {
                        warnings.push(format!(
                            "element {index}: custom diode model forward-current hint is editor-only and is not imported"
                        ));
                    }
                } else if let Some(preset) = crate::models::preset_by_name(kind, name) {
                    for (key, value) in preset.params {
                        params.insert(key.to_string(), *value);
                    }
                } else {
                    return unsupported(
                        index,
                        tag,
                        format!("diode model {name:?} is not supported"),
                    );
                }
                if kind == "zener" {
                    if let Some(voltage) = node.attr_f64("zvoltage") {
                        params.insert("breakdown_v".to_string(), voltage);
                    }
                    if node.attr_f64("fwdrop").is_some() {
                        warnings.push(format!("element {index}: forward drop is not imported"));
                    }
                }
                if kind == "led" {
                    for (attribute, key, default) in [
                        ("cr", "color_r", 1.0),
                        ("cg", "color_g", 0.0),
                        ("cb", "color_b", 0.0),
                    ] {
                        let value = number_attr(attribute, default)?;
                        if !(0.0..=1.0).contains(&value) {
                            return unsupported(
                                index,
                                tag,
                                format!("LED {attribute} must be in [0, 1]"),
                            );
                        }
                        params.insert(key.to_string(), value);
                    }
                    let max_current = number_attr("mbc", 0.01)?;
                    if max_current <= 0.0 || !max_current.is_finite() {
                        return unsupported(index, tag, "LED mbc must be positive");
                    }
                    params.insert("max_brightness_current_a".to_string(), max_current);
                }
                Ok(make_element(tag, kind, geometry, params))
            }
            "TunnelDiode" => Ok(make_element(tag, "tunnel_diode", geometry, params)),
            "as" | "as2" => {
                let ron = number_attr("ron", 20.0)?;
                let roff = number_attr("roff", 1e10)?;
                let threshold = number_attr("th", 2.5)?;
                if !ron.is_finite()
                    || ron <= 0.0
                    || !roff.is_finite()
                    || roff <= 0.0
                    || !threshold.is_finite()
                {
                    return unsupported(
                        index,
                        tag,
                        "invalid analog-switch resistance or threshold",
                    );
                }
                params.insert("on_resistance_ohm".to_string(), ron);
                params.insert("off_resistance_ohm".to_string(), roff);
                params.insert("threshold_on_v".to_string(), threshold);
                params.insert("threshold_off_v".to_string(), threshold);
                params.insert(
                    "invert_control".to_string(),
                    if geometry.flags & 1 != 0 { 1.0 } else { 0.0 },
                );
                params.insert(
                    "pulldown".to_string(),
                    if geometry.flags & 2 != 0 { 1.0 } else { 0.0 },
                );
                if tag == "as2" {
                    params.insert("swap_poles".to_string(), 1.0);
                }
                Ok(make_element(
                    tag,
                    if tag == "as" {
                        "analog_switch_spst"
                    } else {
                        "analog_switch_spdt"
                    },
                    geometry,
                    params,
                ))
            }
            "Timer" => Ok(make_element(tag, "timer_555", geometry, params)),
            "Monostable" => {
                let delay = number_attr("dl", 0.01)?;
                if !delay.is_finite() || delay <= 0.0 {
                    return unsupported(index, tag, "monostable period must be positive");
                }
                let retriggerable = match node.attr("rt").unwrap_or("false") {
                    "true" => 1.0,
                    "false" => 0.0,
                    _ => return unsupported(index, tag, "Monostable rt must be true or false"),
                };
                params.insert("retriggerable".to_string(), retriggerable);
                params.insert("delay_s".to_string(), delay);
                Ok(make_element(tag, "monostable", geometry, params))
            }
            "PhaseComp" => {
                let high_voltage = number_attr("hv", 5.0)?;
                if !high_voltage.is_finite() || high_voltage <= 0.0 {
                    return unsupported(
                        index,
                        tag,
                        "phase-comparator high voltage must be positive",
                    );
                }
                params.insert("high_voltage_v".to_string(), high_voltage);
                warnings.push(format!(
                    "element {index}: CircuitJS phase-comparator output is approximated with Electrow's finite output resistance"
                ));
                Ok(make_element(tag, "phase_comparator", geometry, params))
            }
            "VCO" => {
                if let Some(high_voltage) = node.attr_f64("hv") {
                    if !high_voltage.is_finite() || high_voltage <= 0.0 {
                        return unsupported(index, tag, "VCO high voltage must be positive");
                    }
                    warnings.push(format!(
                        "element {index}: VCO custom chip high-voltage setting does not affect its fixed 5 V oscillator levels and is not modeled"
                    ));
                }
                Ok(make_element(tag, "vco", geometry, params))
            }
            "OpAmp" => {
                let max_output = number_attr("ma", 15.0)?;
                let min_output = number_attr("mi", -15.0)?;
                let gain = number_attr("ga", 100_000.0)?;
                if min_output >= max_output || gain <= 0.0 || gain > 1e6 {
                    return unsupported(index, tag, "invalid op-amp limits or gain");
                }
                params.insert("output_max_v".to_string(), max_output);
                params.insert("output_min_v".to_string(), min_output);
                params.insert("open_loop_gain".to_string(), gain);
                warnings.push(format!(
                    "element {index}: CircuitJS op-amp dynamics are approximated by Electrow's finite-bandwidth model"
                ));
                Ok(make_element(tag, "opamp", geometry, params))
            }
            "OpAmpReal" => {
                let slew_v_per_us = number_attr("slr", 0.6)?;
                let current_limit = number_attr("cl", 0.0231)?;
                let model_type = integer_attr("mt", 0)?;
                if !slew_v_per_us.is_finite()
                    || !current_limit.is_finite()
                    || slew_v_per_us <= 0.0
                    || current_limit <= 0.0
                {
                    return unsupported(index, tag, "invalid real op-amp settings");
                }
                if !(0..=2).contains(&model_type) {
                    return unsupported(
                        index,
                        tag,
                        "real op-amp model type must be LM741 (0), LM324 (1), or LM324 v2 (2)",
                    );
                }
                params.insert("slew_rate_v_per_s".to_string(), slew_v_per_us * 1e6);
                params.insert("output_current_limit_a".to_string(), current_limit);
                if (current_limit - 0.0231).abs() > 1e-9 {
                    warnings.push(format!(
                        "element {index}: real op-amp output current limit uses Electrow's hard current-clamp approximation"
                    ));
                }
                if node
                    .attr("vd")
                    .is_some_and(|value| value != "0" && value != "0.0")
                {
                    warnings.push(format!(
                        "element {index}: real op-amp internal capacitor state is not imported"
                    ));
                }
                warnings.push(format!(
                    "element {index}: CircuitJS {} transistor-level op-amp behavior is approximated by Electrow's powered-op-amp model",
                    match model_type {
                        0 => "LM741",
                        1 => "LM324",
                        _ => "LM324 v2",
                    }
                ));
                Ok(make_element(tag, "opamp_powered", geometry, params))
            }
            "CC2" | "CC2Neg" | "CCII" => {
                let default_gain = if tag == "CC2Neg" { -1.0 } else { 1.0 };
                let gain = number_attr("ga", default_gain)?;
                if gain.abs() > 1e6 {
                    return unsupported(index, tag, "current-conveyor gain magnitude exceeds 1e6");
                }
                params.insert("gain".to_string(), gain);
                Ok(make_element(tag, "current_conveyor", geometry, params))
            }
            "nor" => {
                // CircuitJS's Norton amplifier is a composite (two diodes,
                // a CCCS and an op-amp) with three exposed terminals. The
                // default composite implements a 100 kΩ transimpedance.
                if geometry.x1 != geometry.x2 && geometry.y1 != geometry.y2 {
                    return unsupported(
                        index,
                        tag,
                        "diagonal Norton-amplifier geometry is unsupported",
                    );
                }
                if geometry.x1 == geometry.x2 && geometry.y1 == geometry.y2 {
                    return unsupported(index, tag, "zero-length Norton-amplifier geometry");
                }
                params.insert("transimpedance_ohm".to_string(), 100_000.0);
                warnings.push(format!(
                    "element {index}: CircuitJS Norton-amplifier diode/CCCS/op-amp composite is approximated by Electrow's three-terminal transimpedance model"
                ));
                Ok(make_element(tag, "norton_amp", geometry, params))
            }
            "AnalogMux" => {
                let select_bits = integer_attr("sb", 2)?;
                let kind = match select_bits {
                    1 => "analog_mux_2to1_single_ended",
                    2 => "analog_mux_4to1",
                    3 => "analog_mux_8to1",
                    4 => "analog_mux_16to1",
                    5 => "analog_mux_32to1",
                    6 => "analog_mux_64to1",
                    _ => {
                        return unsupported(
                            index,
                            tag,
                            "CircuitJS analog muxes with one to six select bits are supported",
                        );
                    }
                };
                let ron = number_attr("ron", 20.0)?;
                let roff = number_attr("rof", 1e10)?;
                let threshold = number_attr("thr", 2.5)?;
                if !ron.is_finite()
                    || ron <= 0.0
                    || !roff.is_finite()
                    || roff <= 0.0
                    || !threshold.is_finite()
                {
                    return unsupported(index, tag, "invalid analog-mux resistance or threshold");
                }
                params.insert("on_resistance_ohm".to_string(), ron);
                params.insert("off_resistance_ohm".to_string(), roff);
                params.insert("threshold_on_v".to_string(), threshold);
                params.insert("threshold_off_v".to_string(), threshold);
                Ok(make_element(tag, kind, geometry, params))
            }
            "OTA" => {
                let positive_supply = number_attr("pv", 9.0)?;
                let negative_supply = number_attr("nv", -9.0)?;
                if !(5.0..=20.0).contains(&positive_supply)
                    || !(-20.0..=-5.0).contains(&negative_supply)
                {
                    return unsupported(
                        index,
                        tag,
                        "OTA supplies must be in [5, 20] V and [-20, -5] V",
                    );
                }
                params.insert("positive_supply_v".to_string(), positive_supply);
                params.insert("negative_supply_v".to_string(), negative_supply);
                warnings.push(format!(
                    "element {index}: CircuitJS OTA transistor composite is approximated by Electrow's five-terminal current-controlled model; output compliance and device details are simplified"
                ));
                Ok(make_element(tag, "ota_circuitjs", geometry, params))
            }
            "Optocoupler" => {
                let ctr = number_attr("ctr", 1.0)?;
                if ctr <= 0.0 {
                    return unsupported(index, tag, "optocoupler CTR must be positive");
                }
                params.insert("current_transfer_ratio".to_string(), ctr);
                Ok(make_element(tag, "phototransistor_opto", geometry, params))
            }
            "DelayBuffer" => {
                let delay = number_attr("dl", 0.001)?;
                let threshold = number_attr("th", 2.5)?;
                let high_voltage = number_attr("hv", 5.0)?;
                if delay < 0.0 || high_voltage < 0.0 {
                    return unsupported(index, tag, "delay and high voltage must be nonnegative");
                }
                params.insert("delay_s".to_string(), delay);
                params.insert("threshold_v".to_string(), threshold);
                params.insert("high_voltage_v".to_string(), high_voltage);
                Ok(make_element(tag, "delay_buffer", geometry, params))
            }
            "s" => {
                let position = node.attr_i64("p").unwrap_or(0);
                if !matches!(position, 0 | 1) {
                    return unsupported(index, tag, "unsupported SPST switch position");
                }
                params.insert("closed".to_string(), if position == 0 { 1.0 } else { 0.0 });
                if let Some(resistance) = node.attr_f64("r") {
                    if resistance.is_finite() && resistance > 0.0 {
                        params.insert("resistance_ohm".to_string(), resistance);
                    } else {
                        warnings.push(format!(
                            "element {index}: invalid switch resistance is not imported"
                        ));
                    }
                }
                if let Some(momentary) = node.attr("mm") {
                    match momentary {
                        "true" => {
                            params.insert("momentary".to_string(), 1.0);
                        }
                        "false" => {
                            params.insert("momentary".to_string(), 0.0);
                        }
                        _ => return unsupported(index, tag, "invalid switch momentary flag"),
                    }
                }
                if node.attr("lab").is_some() || node.attr("key").is_some() {
                    warnings.push(format!(
                        "element {index}: switch label/keyShortcut is not imported"
                    ));
                }
                Ok(make_element("s", "switch", geometry, params))
            }
            "VCVS" | "VCCS" | "CCVS" | "CCCS" => {
                let kind = match tag {
                    "VCVS" => "vcvs",
                    "VCCS" => "vccs",
                    "CCVS" => "ccvs",
                    _ => "cccs",
                };
                let input_count = integer_attr("ic", 2)?;
                if matches!(kind, "vcvs" | "vccs") && !(1..=8).contains(&input_count)
                    || matches!(kind, "ccvs" | "cccs") && input_count != 2
                {
                    return unsupported(index, tag, "invalid controlled-source input count");
                }
                let default_expression = if matches!(kind, "ccvs" | "cccs") {
                    "2*a"
                } else {
                    ".1*(a-b)"
                };
                let expression = node.attr("ex").unwrap_or(default_expression);
                let raw = RawElement {
                    line: index,
                    type_token: tag.to_string(),
                    x1: geometry.x1,
                    y1: geometry.y1,
                    x2: geometry.x2,
                    y2: geometry.y2,
                    flags: geometry.flags,
                    tokens: vec![input_count.to_string(), expression.to_string()],
                };
                let (input_count, coefficients, offset) =
                    crate::falstad::controlled_source_parameters(&raw, kind)?;
                let gain = coefficients.first().copied().unwrap_or(0.0);
                params.insert("gain".to_string(), gain);
                if matches!(kind, "vcvs" | "vccs") {
                    params.insert("input_count".to_string(), input_count as f64);
                    if input_count >= 2 {
                        params.insert("input_b_trim".to_string(), gain + coefficients[1]);
                    }
                    for (input, coefficient) in coefficients.iter().enumerate().skip(2) {
                        let key = format!("input_{}_gain", (b'a' + input as u8) as char);
                        params.insert(key, *coefficient);
                    }
                }
                params.insert(
                    if matches!(kind, "vcvs" | "ccvs") {
                        "offset_v"
                    } else {
                        "offset_a"
                    }
                    .to_string(),
                    offset,
                );
                Ok(make_element(tag, kind, geometry, params))
            }
            "t" => {
                let pnp = node.attr_i64("pn").unwrap_or(1);
                if pnp != -1 && pnp != 1 {
                    return unsupported(index, tag, format!("bad pnp attribute {pnp:?}"));
                }
                params.insert("pnp".to_string(), if pnp == -1 { 1.0 } else { 0.0 });
                let beta = node.attr_f64("be").ok_or_else(|| UnsupportedRecord {
                    line: index,
                    type_token: tag.to_string(),
                    reason: "missing beta attribute".to_string(),
                })?;
                params.insert("beta".to_string(), beta);
                if let Some(name) = node.attr("mo") {
                    if name != "default" {
                        let Some(model) = bjt_models.get(name) else {
                            return unsupported(
                                index,
                                tag,
                                format!("custom BJT model {name:?} has no supported definition"),
                            );
                        };
                        model.apply_to(&mut params);
                        if model.flags != 0 {
                            warnings
                                .push(format!("element {index}: BJT model flags are not imported"));
                        }
                        if model.unsupported_fields
                            || model.emission_reverse != model.emission_forward
                            || model.beta_reverse != 1.0
                        {
                            warnings.push(format!("element {index}: BJT model reverse gain, leakage, Early effect and other unsupported model-card fields are not simulated"));
                        }
                    }
                }
                if node.attr("vbe").is_some() || node.attr("vbc").is_some() {
                    warnings.push(format!(
                        "element {index}: BJT initial state (vbe/vbc) is not imported"
                    ));
                }
                Ok(make_element("t", "bjt", geometry, params))
            }
            "j" => {
                let model = node.attr("mo");
                if model.is_some_and(|name| name != "default-jfet") {
                    return unsupported(
                        index,
                        tag,
                        format!("JFET model {:?} is not supported", model.unwrap()),
                    );
                }
                let threshold = number_attr("vt", -4.0)?.abs();
                let beta = number_attr("be", 0.00125)?;
                if threshold <= 0.0 || beta <= 0.0 || !threshold.is_finite() || !beta.is_finite() {
                    return unsupported(index, tag, "invalid JFET threshold or beta");
                }
                let idss = 0.5 * beta * threshold * threshold;
                if !idss.is_finite() || idss <= 0.0 || idss > 1e6 || threshold > 1e6 {
                    return unsupported(index, tag, "JFET parameters are outside model limits");
                }
                params.insert("pinch_off_v".to_string(), threshold);
                params.insert("idss_a".to_string(), idss);
                params.insert(
                    "p_channel".to_string(),
                    if flags & 1 != 0 { 1.0 } else { 0.0 },
                );
                Ok(make_element(tag, "jfet", geometry, params))
            }
            "f" => {
                const FLAG_DIGITAL_LEGACY: u32 = 4;
                const FLAG_HIDE_BULK_LEGACY: u32 = 16;
                const FLAG_BODY_DIODE_LEGACY: u32 = 32;
                const FLAG_BODY_TERMINAL_LEGACY: u32 = 64;
                const FLAG_SHOW_BODY_DIODE_LEGACY: u32 = 128;
                let mut kind = "mosfet";
                match node.attr("mo") {
                    Some("default") => {
                        // The modern default model includes body diodes.
                        params.insert("body_diode".to_string(), 1.0);
                    }
                    Some("default-nodiode") => {
                        params.insert("body_diode".to_string(), 0.0);
                    }
                    Some("default-body") => {
                        params.insert("body_diode".to_string(), 1.0);
                        kind = "mosfet_body";
                    }
                    Some(name) => {
                        let Some(model) = mosfet_models.get(name) else {
                            return unsupported(
                                index,
                                tag,
                                format!("custom MOSFET model {name:?} has no supported definition"),
                            );
                        };
                        model.apply_to(&mut params);
                        if model.body_terminal {
                            kind = "mosfet_body";
                        }
                        if model.flags != 0 {
                            warnings.push(format!(
                                "element {index}: custom MOSFET model flags are not imported"
                            ));
                        }
                        if model.unsupported_fields {
                            warnings.push(format!("element {index}: MOSFET channel-length modulation, gate capacitances and display options are not simulated"));
                        }
                    }
                    None => {
                        // Legacy inline vt/be (pre-model circuit files).
                        let vt = node.attr_f64("vt").unwrap_or(1.5);
                        let beta = node.attr_f64("be").unwrap_or(0.02);
                        params.insert("vt".to_string(), vt);
                        params.insert("beta".to_string(), beta);
                        let body_diode = flags & FLAG_BODY_DIODE_LEGACY != 0;
                        let body_terminal = flags & FLAG_BODY_TERMINAL_LEGACY != 0;
                        if body_diode {
                            params.insert("body_diode".to_string(), 1.0);
                        }
                        if body_terminal && body_diode {
                            kind = "mosfet_body";
                        } else if body_terminal {
                            warnings.push(format!(
                                "element {index}: MOSFET body terminal without a body diode is not imported"
                            ));
                        }
                    }
                }
                if node.attr("la").is_some()
                    || node.attr("cgs").is_some()
                    || node.attr("cgd").is_some()
                {
                    warnings.push(format!("element {index}: MOSFET Early voltage and gate capacitances are not imported"));
                }
                if flags & (FLAG_DIGITAL_LEGACY | FLAG_HIDE_BULK_LEGACY) != 0 {
                    warnings.push(format!(
                        "element {index}: MOSFET bulk/digital display option is not imported"
                    ));
                }
                if flags & FLAG_SHOW_BODY_DIODE_LEGACY != 0 {
                    warnings.push(format!(
                        "element {index}: MOSFET body-diode symbol display is not imported"
                    ));
                }
                let pnp_flag = (flags & 1) != 0;
                params.insert("pnp".to_string(), if pnp_flag { 1.0 } else { 0.0 });
                Ok(make_element("f", kind, geometry, params))
            }
            _ => {
                return unsupported(index, tag, format!("unsupported element {tag:?}"));
            }
        }
    })();

    match built {
        Ok(element) => ElementOutcome {
            element: Some(element),
            unsupported: None,
            warnings,
        },
        Err(record) => ElementOutcome {
            element: None,
            unsupported: Some(record),
            warnings,
        },
    }
}

pub fn parse_xml_import(text: &str) -> Result<XmlImport, DocDiagnostic> {
    if text.len() > MAX_XML_BYTES {
        return Err(DocDiagnostic::err(
            "document_too_large",
            format!(
                "XML document is {} bytes, limit is {MAX_XML_BYTES}",
                text.len()
            ),
        ));
    }
    let root = parse_document(text)?;
    if root.tag != "circuit" {
        return Err(DocDiagnostic::err(
            "invalid_xml",
            format!("root element is <{}>; expected <circuit>", root.tag),
        ));
    }
    let (options, mut warnings) = parse_options(&root)?;

    let mut pending = Vec::new();
    let mut unsupported = Vec::new();

    let mut diode_models = std::collections::HashMap::<String, ImportedDiodeModel>::new();
    let mut bjt_models = std::collections::HashMap::<String, ImportedBjtModel>::new();
    let mut mosfet_models = std::collections::HashMap::<String, ImportedMosfetModel>::new();
    for (index, child) in root
        .children
        .iter()
        .enumerate()
        .filter(|(_, child)| child.tag == "dm")
    {
        let parse_number = |attribute: &str, default: Option<f64>| -> Result<f64, String> {
            match child.attr(attribute) {
                Some(value) => value
                    .parse::<f64>()
                    .map_err(|_| format!("invalid {attribute} attribute {value:?}")),
                None => default.ok_or_else(|| format!("missing {attribute} attribute")),
            }
        };
        let parsed = (|| -> Result<ImportedDiodeModel, String> {
            let name = child
                .attr("nm")
                .ok_or_else(|| "missing nm attribute".to_string())?
                .to_string();
            let flags = child
                .attr("f")
                .unwrap_or("0")
                .parse::<u32>()
                .map_err(|_| "invalid f attribute".to_string())?;
            let model = ImportedDiodeModel {
                name,
                flags,
                saturation_current_a: parse_number("is", None)?,
                series_resistance_ohm: parse_number("rs", Some(0.0))?,
                emission: parse_number("n", Some(1.0))?,
                breakdown_v: parse_number("bv", Some(0.0))?,
                forward_current_a: parse_number("fi", Some(0.0))?,
            };
            if !child.children.is_empty() {
                return Err("nested content in custom diode model".to_string());
            }
            model.validate()?;
            Ok(model)
        })();
        match parsed {
            Ok(model) => {
                if diode_models.contains_key(&model.name) {
                    unsupported.push(UnsupportedRecord {
                        line: index + 1,
                        type_token: "dm".to_string(),
                        reason: "duplicate custom diode model name".to_string(),
                    });
                } else {
                    diode_models.insert(model.name.clone(), model);
                }
            }
            Err(reason) => unsupported.push(UnsupportedRecord {
                line: index + 1,
                type_token: "dm".to_string(),
                reason,
            }),
        }
    }

    for (index, child) in root
        .children
        .iter()
        .enumerate()
        .filter(|(_, child)| child.tag == "tm")
    {
        let attr_number = |attribute: &str, default: f64| -> Result<f64, String> {
            match child.attr(attribute) {
                Some(value) => value
                    .parse::<f64>()
                    .map_err(|_| format!("invalid {attribute} attribute {value:?}")),
                None => Ok(default),
            }
        };
        let parsed = (|| -> Result<ImportedBjtModel, String> {
            let name = child
                .attr("nm")
                .ok_or_else(|| "missing nm attribute".to_string())?
                .to_string();
            let flags = child
                .attr("f")
                .unwrap_or("0")
                .parse::<u32>()
                .map_err(|_| "invalid f attribute".to_string())?;
            let unsupported_fields = ["ikf", "ise", "ne", "ikr", "isc", "nc", "vaf", "var"]
                .iter()
                .any(|key| child.attr_f64(key).unwrap_or(0.0) != 0.0);
            let model = ImportedBjtModel {
                name,
                flags,
                saturation_current_a: attr_number("is", 1e-13)?,
                emission_forward: attr_number("nf", 1.0)?,
                emission_reverse: attr_number("nr", 1.0)?,
                beta_reverse: attr_number("br", 1.0)?,
                unsupported_fields,
            };
            if !child.children.is_empty() {
                return Err("nested content in custom BJT model".to_string());
            }
            model.validate()?;
            Ok(model)
        })();
        match parsed {
            Ok(model) if bjt_models.contains_key(&model.name) => {
                unsupported.push(UnsupportedRecord {
                    line: index + 1,
                    type_token: "tm".to_string(),
                    reason: "duplicate custom BJT model name".to_string(),
                })
            }
            Ok(model) => {
                bjt_models.insert(model.name.clone(), model);
            }
            Err(reason) => unsupported.push(UnsupportedRecord {
                line: index + 1,
                type_token: "tm".to_string(),
                reason,
            }),
        }
    }

    for (index, child) in root
        .children
        .iter()
        .enumerate()
        .filter(|(_, child)| child.tag == "mm")
    {
        let attr_number = |attribute: &str, default: f64| -> Result<f64, String> {
            match child.attr(attribute) {
                Some(value) => value
                    .parse::<f64>()
                    .map_err(|_| format!("invalid {attribute} attribute {value:?}")),
                None => Ok(default),
            }
        };
        let attr_bool = |attribute: &str, default: bool| -> Result<bool, String> {
            match child.attr(attribute) {
                Some("0") => Ok(false),
                Some("1") => Ok(true),
                Some(value) => Err(format!("invalid {attribute} boolean attribute {value:?}")),
                None => Ok(default),
            }
        };
        let parsed = (|| -> Result<ImportedMosfetModel, String> {
            let name = child
                .attr("nm")
                .ok_or_else(|| "missing nm attribute".to_string())?
                .to_string();
            let flags = child
                .attr("f")
                .unwrap_or("0")
                .parse::<u32>()
                .map_err(|_| "invalid f attribute".to_string())?;
            let lambda = attr_number("la", 0.0)?;
            let cap_gs = attr_number("cgs", 0.0)?;
            let cap_gd = attr_number("cgd", 0.0)?;
            if [lambda, cap_gs, cap_gd]
                .iter()
                .any(|value| !value.is_finite())
            {
                return Err("MOSFET model lambda and capacitances must be finite".to_string());
            }
            let known_attributes = [
                "nm", "f", "vt", "be", "la", "cgs", "cgd", "sb", "dsy", "bd", "bt", "sbd",
            ];
            let model = ImportedMosfetModel {
                name,
                flags,
                threshold_v: attr_number("vt", 1.5)?,
                beta_a_per_v2: attr_number("be", 0.02)?,
                show_bulk: attr_bool("sb", true)?,
                body_diode: attr_bool("bd", true)?,
                body_terminal: attr_bool("bt", false)?,
                unsupported_fields: lambda != 0.0
                    || cap_gs != 0.0
                    || cap_gd != 0.0
                    || attr_bool("dsy", false)?
                    || attr_bool("sbd", false)?
                    || child
                        .attrs
                        .iter()
                        .any(|(key, _)| !known_attributes.contains(&key.as_str())),
            };
            if !child.children.is_empty() {
                return Err("nested content in custom MOSFET model".to_string());
            }
            model.validate()?;
            Ok(model)
        })();
        match parsed {
            Ok(model) if mosfet_models.contains_key(&model.name) => {
                unsupported.push(UnsupportedRecord {
                    line: index + 1,
                    type_token: "mm".to_string(),
                    reason: "duplicate custom MOSFET model name".to_string(),
                })
            }
            Ok(model) => {
                mosfet_models.insert(model.name.clone(), model);
            }
            Err(reason) => unsupported.push(UnsupportedRecord {
                line: index + 1,
                type_token: "mm".to_string(),
                reason,
            }),
        }
    }

    for (index, child) in root.children.iter().enumerate() {
        if child.tag == "dm" || child.tag == "tm" || child.tag == "mm" {
            continue;
        }
        let outcome = process_element(
            &child.tag,
            index + 1,
            child,
            options.max_time_step_s,
            if options.flags & 2 != 0 { 8 } else { 16 },
            &diode_models,
            &bjt_models,
            &mosfet_models,
        );
        warnings.extend(outcome.warnings);
        if let Some(record) = outcome.unsupported {
            unsupported.push(record);
            continue;
        }
        let Some(element) = outcome.element else {
            continue;
        };
        if pending.len() + 1 > MAX_ELEMENTS {
            unsupported.push(UnsupportedRecord {
                line: index + 1,
                type_token: child.tag.clone(),
                reason: format!("element limit of {MAX_ELEMENTS} exceeded"),
            });
            continue;
        }
        pending.push(PendingRecord {
            line: index + 1,
            type_token: child.tag.clone(),
            element,
        });
    }

    let (elements, failures) = assign_nodes(pending);
    for failure in failures {
        unsupported.push(UnsupportedRecord {
            line: failure.line,
            type_token: failure.type_token,
            reason: failure.reason,
        });
    }

    let document = CircuitDocument {
        circuit_id: String::new(),
        title: None,
        options,
        elements,
    };

    Ok(XmlImport {
        document,
        unsupported,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT_DIVIDER: &str = "\
$ 1 5.0E-6 10 63 10.0 62
v 112 368 112 48 0 0 0.0 10.0 0.0
w 112 48 240 48 0
r 240 48 240 208 0 10000
r 240 208 240 368 0 10000
w 112 368 240 368 0
";

    const XML_DIVIDER: &str = r#"<circuit f="1" ts="5.0E-6" vr="10.0">
  <v x="112 368 112 48" f="0" wf="0" maxv="10.0" bias="0.0"/>
  <w x="112 48 240 48" f="0"/>
  <r x="240 48 240 208" f="0" r="10000"/>
  <r x="240 208 240 368" f="0" r="10000"/>
  <w x="112 368 240 368" f="0"/>
</circuit>"#;

    #[test]
    fn xml_matches_text_import_for_divider() {
        let text = crate::falstad::parse_falstad_text(TEXT_DIVIDER).unwrap();
        let xml = parse_xml_import(XML_DIVIDER).unwrap();
        assert_eq!(text.document, xml.document);
    }

    #[test]
    fn xml_options_and_elements() {
        let import = parse_xml_import(XML_DIVIDER).unwrap();
        assert_eq!(import.document.options.max_time_step_s, 5.0e-6);
        assert_eq!(import.document.options.voltage_range, 10.0);
        assert_eq!(import.document.options.flags, 1);
        assert_eq!(import.document.elements.len(), 5);
        assert_eq!(import.document.elements[1].kind, "wire");
        assert_eq!(
            import.document.elements[2].params.get("resistance_ohm"),
            Some(&10000.0)
        );
    }

    #[test]
    fn delay_buffer_xml_preserves_delay_threshold_and_output_level() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <DelayBuffer x="100 100 180 100" f="0" dl="0.002" th="1.8" hv="3.3"/>
</circuit>"#;
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let buffer = &import.document.elements[0];
        assert_eq!(buffer.kind, "delay_buffer");
        assert_eq!(buffer.params.get("delay_s"), Some(&0.002));
        assert_eq!(buffer.params.get("threshold_v"), Some(&1.8));
        assert_eq!(buffer.params.get("high_voltage_v"), Some(&3.3));

        let exported = crate::xml_export::export_xml(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<DelayBuffer "));
        assert!(exported.text.contains("dl=\"0.002\""));
        assert!(exported.text.contains("th=\"1.8\""));
        assert!(exported.text.contains("hv=\"3.3\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].params, buffer.params);
    }

    #[test]
    fn optocoupler_xml_import_preserves_ctr_scale() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <Optocoupler x="100 100 180 100" f="0" ctr="0.72"/>
</circuit>"#;
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let opto = &import.document.elements[0];
        assert_eq!(opto.kind, "phototransistor_opto");
        assert_eq!(opto.nodes.len(), 4);
        assert_eq!(opto.params.get("current_transfer_ratio"), Some(&0.72));

        let exported = crate::xml_export::export_xml(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<Optocoupler "));
        assert!(exported.text.contains("ctr=\"0.72\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(
            reparsed.document.elements[0]
                .params
                .get("current_transfer_ratio"),
            Some(&0.72)
        );
    }

    #[test]
    fn ccii_xml_round_trip_preserves_pin_order_and_signed_gain() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <CC2 x="100 100 196 132" f="0" ga="-1"/>
</circuit>"#;
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let ccii = &import.document.elements[0];
        assert_eq!(ccii.kind, "current_conveyor");
        assert_eq!(ccii.nodes.len(), 3);
        assert_eq!(ccii.params.get("gain"), Some(&-1.0));
        let geometry = ccii.geometry.clone().expect("imported CCII geometry");
        assert_eq!(
            (
                geometry.x1,
                geometry.y1,
                geometry.x2,
                geometry.y2,
                geometry.flags
            ),
            (100, 100, 196, 132, 0)
        );

        let exported = crate::xml_export::export_xml(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<CC2 "));
        assert!(exported.text.contains("ga=\"-1"));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, ccii.nodes);
        assert_eq!(reparsed.document.elements[0].params["gain"], -1.0);
        assert_eq!(reparsed.document.elements[0].geometry, ccii.geometry);
    }

    #[test]
    fn analog_mux_xml_round_trip_preserves_chip_posts_and_settings() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <AnalogMux x="100 100 196 100" f="0" sb="2" ron="20" rof="10000000000" thr="2.5"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let mux = &imported.document.elements[0];
        assert_eq!(mux.kind, "analog_mux_4to1");
        assert_eq!(mux.nodes.len(), 7);
        assert_eq!(mux.params["on_resistance_ohm"], 20.0);
        assert_eq!(mux.params["off_resistance_ohm"], 1e10);
        assert_eq!(
            crate::import_common::post_points(mux).unwrap(),
            vec![
                (100, 100),
                (100, 132),
                (100, 164),
                (100, 196),
                (164, 260),
                (196, 260),
                (228, 100),
            ]
        );
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<AnalogMux "));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].params, mux.params);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn analog_mux_2to1_single_ended_xml_round_trip_preserves_posts_and_settings() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <AnalogMux x="100 100 164 100" f="0" sb="1" ron="20" rof="10000000000" thr="2.5"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let mux = &imported.document.elements[0];
        assert_eq!(mux.kind, "analog_mux_2to1_single_ended");
        assert_eq!(mux.nodes.len(), 4);
        assert_eq!(
            crate::import_common::post_points(mux).unwrap(),
            vec![(100, 100), (100, 132), (164, 196), (196, 100)]
        );
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("sb=\"1\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, mux.kind);
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].params, mux.params);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn analog_mux_8to1_xml_round_trip_preserves_chip_posts_and_select_count() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <AnalogMux x="100 100 196 100" f="0" sb="3" ron="20" rof="10000000000" thr="2.5"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let mux = &imported.document.elements[0];
        assert_eq!(mux.kind, "analog_mux_8to1");
        assert_eq!(mux.nodes.len(), 12);
        assert_eq!(
            crate::import_common::post_points(mux).unwrap(),
            vec![
                (100, 100),
                (100, 132),
                (100, 164),
                (100, 196),
                (100, 228),
                (100, 260),
                (100, 292),
                (100, 324),
                (164, 388),
                (196, 388),
                (228, 388),
                (260, 100),
            ]
        );
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("sb=\"3\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, "analog_mux_8to1");
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn analog_mux_16to1_xml_round_trip_preserves_chip_posts_and_select_count() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <AnalogMux x="100 100 196 100" f="0" sb="4" ron="20" rof="10000000000" thr="2.5"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let mux = &imported.document.elements[0];
        assert_eq!(mux.kind, "analog_mux_16to1");
        assert_eq!(mux.nodes.len(), 21);
        assert_eq!(
            crate::import_common::post_points(mux).unwrap(),
            vec![
                (100, 100),
                (100, 132),
                (100, 164),
                (100, 196),
                (100, 228),
                (100, 260),
                (100, 292),
                (100, 324),
                (100, 356),
                (100, 388),
                (100, 420),
                (100, 452),
                (100, 484),
                (100, 516),
                (100, 548),
                (100, 580),
                (164, 644),
                (196, 644),
                (228, 644),
                (260, 644),
                (292, 100),
            ]
        );
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("sb=\"4\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, "analog_mux_16to1");
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn analog_mux_32to1_xml_round_trip_preserves_chip_posts_and_select_count() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <AnalogMux x="100 100 292 100" f="0" sb="5" ron="20" rof="10000000000" thr="2.5"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let mux = &imported.document.elements[0];
        assert_eq!(mux.kind, "analog_mux_32to1");
        assert_eq!(mux.nodes.len(), 38);
        let posts = crate::import_common::post_points(mux).unwrap();
        assert_eq!(posts.len(), 38);
        assert_eq!(&posts[..3], &[(100, 100), (100, 132), (100, 164)]);
        assert_eq!(
            &posts[32..37],
            &[
                (164, 1156),
                (196, 1156),
                (228, 1156),
                (260, 1156),
                (292, 1156)
            ]
        );
        assert_eq!(posts[37], (324, 100));
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("sb=\"5\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, mux.kind);
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].params, mux.params);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn analog_mux_64to1_xml_round_trip_preserves_chip_posts_and_select_count() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <AnalogMux x="100 100 324 100" f="0" sb="6" ron="20" rof="10000000000" thr="2.5"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let mux = &imported.document.elements[0];
        assert_eq!(mux.kind, "analog_mux_64to1");
        assert_eq!(mux.nodes.len(), 71);
        let posts = crate::import_common::post_points(mux).unwrap();
        assert_eq!(posts.len(), 71);
        assert_eq!(&posts[..3], &[(100, 100), (100, 132), (100, 164)]);
        assert_eq!(
            &posts[64..70],
            &[
                (164, 2180),
                (196, 2180),
                (228, 2180),
                (260, 2180),
                (292, 2180),
                (324, 2180),
            ]
        );
        assert_eq!(posts[70], (356, 100));
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("sb=\"6\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, mux.kind);
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].params, mux.params);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn timer_xml_round_trip_preserves_flags_and_all_terminals() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <Timer x="100 100 196 260" f="6"/>
</circuit>"#;
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let timer = &import.document.elements[0];
        assert_eq!(timer.kind, "timer_555");
        assert_eq!(timer.nodes.len(), 8);
        let exported = crate::xml_export::export_xml(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<Timer "));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, timer.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, timer.geometry);
    }

    #[test]
    fn monostable_xml_round_trip_preserves_timing_and_pin_geometry() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <Monostable x="100 100 164 164" f="1024" rt="true" dl="0.025"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let mono = &imported.document.elements[0];
        assert_eq!(mono.kind, "monostable");
        assert_eq!(mono.nodes.len(), 3);
        assert_eq!(mono.params["retriggerable"], 1.0);
        assert_eq!(mono.params["delay_s"], 0.025);
        let posts = crate::import_common::post_points(mono).unwrap();
        assert_eq!(posts, vec![(196, 100), (100, 100), (100, 132)]);
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<Monostable "));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, mono.nodes);
        assert_eq!(reparsed.document.elements[0].params, mono.params);
        assert_eq!(reparsed.document.elements[0].geometry, mono.geometry);
    }

    #[test]
    fn phase_comparator_xml_round_trip_preserves_custom_level_and_posts() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <PhaseComp x="100 100 164 164" f="8192" hv="12"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        assert!(imported
            .warnings
            .iter()
            .any(|warning| warning.contains("finite output resistance")));
        let phase = &imported.document.elements[0];
        assert_eq!(phase.kind, "phase_comparator");
        assert_eq!(phase.nodes.len(), 3);
        assert_eq!(phase.params["high_voltage_v"], 12.0);
        assert_eq!(
            crate::import_common::post_points(phase).unwrap(),
            vec![(100, 100), (100, 132), (196, 100)]
        );
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<PhaseComp "));
        assert!(exported.text.contains("hv=\"12.0\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, phase.nodes);
        assert_eq!(reparsed.document.elements[0].params, phase.params);
        assert_eq!(reparsed.document.elements[0].geometry, phase.geometry);
    }

    #[test]
    fn vco_xml_round_trip_preserves_pin_order_and_geometry() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <VCO x="100 100 132 228" f="0"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let vco = &imported.document.elements[0];
        assert_eq!(vco.kind, "vco");
        assert_eq!(vco.nodes.len(), 6);
        assert_eq!(
            crate::import_common::post_points(vco).unwrap(),
            vec![
                (100, 100),
                (100, 196),
                (196, 100),
                (196, 132),
                (196, 164),
                (196, 196),
            ]
        );
        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<VCO "));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, vco.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, vco.geometry);
    }

    #[test]
    fn norton_composite_xml_import_maps_default_transfer_and_pin_geometry() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="5">
  <nor x="192 192 336 192" f="1"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        assert!(imported
            .warnings
            .iter()
            .any(|warning| warning.contains("composite is approximated")));
        let amp = &imported.document.elements[0];
        assert_eq!(amp.kind, "norton_amp");
        assert_eq!(amp.nodes.len(), 3);
        assert_eq!(amp.params["transimpedance_ohm"], 100_000.0);
        assert_eq!(
            crate::import_common::post_points(amp).unwrap(),
            vec![(192, 208), (192, 176), (336, 192)]
        );

        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("<nor x=\"192 192 336 192\" f=\"1\"/>"));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, amp.nodes);
        assert_eq!(reparsed.document.elements[0].params, amp.params);
        assert_eq!(reparsed.document.elements[0].geometry, amp.geometry);
    }

    #[test]
    fn ota_composite_xml_round_trip_preserves_five_posts_and_supplies() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="18">
  <OTA x="512 528 624 528" f="0" pv="12" nv="-15"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        assert!(imported
            .warnings
            .iter()
            .any(|warning| warning.contains("transistor composite is approximated")));
        let ota = &imported.document.elements[0];
        assert_eq!(ota.kind, "ota_circuitjs");
        assert_eq!(ota.nodes.len(), 5);
        assert_eq!(ota.params["positive_supply_v"], 12.0);
        assert_eq!(ota.params["negative_supply_v"], -15.0);
        assert_eq!(
            crate::import_common::post_points(ota).unwrap(),
            vec![(512, 496), (512, 560), (512, 528), (608, 496), (624, 528)]
        );

        let exported = crate::xml_export::export_xml(&imported.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("<OTA x=\"512 528 624 528\" f=\"0\" pv=\"12.0\" nv=\"-15.0\"/>"));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, ota.nodes);
        assert_eq!(reparsed.document.elements[0].params, ota.params);
        assert_eq!(reparsed.document.elements[0].geometry, ota.geometry);
    }

    #[test]
    fn opamp_xml_round_trip_preserves_gain_limits_flags_and_pin_polarity() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <OpAmp x="100 100 300 100" f="8" ma="12" mi="-9" ga="50000"/>
</circuit>"#;
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let opamp = &import.document.elements[0];
        assert_eq!(opamp.kind, "opamp");
        assert_eq!(opamp.nodes.len(), 3);
        assert_eq!(opamp.params["open_loop_gain"], 50_000.0);
        assert_eq!(opamp.params["output_max_v"], 12.0);
        assert_eq!(opamp.params["output_min_v"], -9.0);
        let exported = crate::xml_export::export_xml(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<OpAmp "));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, opamp.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, opamp.geometry);
        assert_eq!(reparsed.document.elements[0].params, opamp.params);
    }

    #[test]
    fn real_opamp_xml_imports_supply_pins_and_slew_rate() {
        let xml = r#"<circuit f="0" ts="0.000005" vr="10">
  <OpAmpReal x="304 368 432 368" f="0" slr="0.6" cl="0.0231" mt="0"/>
</circuit>"#;
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert!(import
            .warnings
            .iter()
            .any(|warning| warning.contains("transistor-level")));
        let opamp = &import.document.elements[0];
        assert_eq!(opamp.kind, "opamp_powered");
        assert_eq!(opamp.nodes.len(), 5);
        assert_eq!(opamp.params["slew_rate_v_per_s"], 600_000.0);
        assert_eq!(opamp.params["output_current_limit_a"], 0.0231);
        assert_eq!(
            crate::import_common::post_points(opamp).unwrap(),
            vec![(304, 384), (304, 352), (432, 368), (368, 336), (368, 400)]
        );

        for (model_type, model_name) in [(1, "LM324"), (2, "LM324 v2")] {
            let xml = format!(
                r#"<circuit f="0"><OpAmpReal x="304 368 432 368" f="0" cl="0.02" mt="{model_type}"/></circuit>"#
            );
            let imported = parse_xml_import(&xml).unwrap();
            assert!(
                imported.unsupported.is_empty(),
                "{:?}",
                imported.unsupported
            );
            assert!(imported
                .warnings
                .iter()
                .any(|warning| warning.contains(model_name)));
            assert_eq!(imported.document.elements[0].kind, "opamp_powered");
            assert_eq!(imported.document.elements[0].nodes.len(), 5);
            assert_eq!(
                imported.document.elements[0].params["output_current_limit_a"],
                0.02
            );
        }

        let invalid = parse_xml_import(
            r#"<circuit f="0"><OpAmpReal x="304 368 432 368" f="0" mt="3"/></circuit>"#,
        )
        .unwrap();
        assert_eq!(invalid.unsupported.len(), 1);
        assert!(invalid.unsupported[0].reason.contains("model type must be"));
    }

    #[test]
    fn xml_unsupported_tag_is_reported() {
        let xml =
            "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <o x=\"0 0 10 10\" f=\"0\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert_eq!(import.document.elements.len(), 0);
        assert_eq!(import.unsupported.len(), 1);
        assert_eq!(import.unsupported[0].type_token, "o");
    }

    #[test]
    fn relay_xml_tags_are_reported_as_unsupported_not_dropped() {
        let import = parse_xml_import(include_str!(
            "../../tests/fixtures/14-relay-xml-unsupported.xml"
        ))
        .unwrap();
        assert_eq!(import.document.elements.len(), 0);
        assert_eq!(
            import
                .unsupported
                .iter()
                .map(|record| record.type_token.as_str())
                .collect::<Vec<_>>(),
            ["relay", "relaycoil", "relaycontact"]
        );
    }

    #[test]
    fn polarized_capacitor_xml_record_round_trips() {
        let import = parse_xml_import(include_str!(
            "../../tests/fixtures/16-polarized-capacitor-xml.xml"
        ))
        .unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.document.elements.len(), 1);
        let capacitor = &import.document.elements[0];
        assert_eq!(capacitor.kind, "capacitor");
        assert_eq!(capacitor.params.get("polarized"), Some(&1.0));
        assert_eq!(capacitor.params.get("max_reverse_voltage_v"), Some(&3.0));
        assert_eq!(capacitor.params.get("capacitance_f"), Some(&1e-6));
        assert_eq!(capacitor.params.get("initial_voltage_v"), Some(&2.5));
        assert_eq!(capacitor.params.get("series_resistance_ohm"), Some(&12.0));

        let exported = crate::xml_export::export_xml(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("<pc "));
        assert!(exported.text.contains("mv=\"3.0\""));
        let reparsed = parse_xml_import(&exported.text).unwrap();
        assert_eq!(
            reparsed.document.elements[0]
                .params
                .get("max_reverse_voltage_v"),
            Some(&3.0)
        );
        assert_eq!(
            reparsed.document.elements[0].params.get("polarized"),
            Some(&1.0)
        );
    }

    #[test]
    fn xml_element_missing_position_is_reported() {
        let xml =
            "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <r f=\"0\" r=\"1000\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert_eq!(import.document.elements.len(), 0);
        assert_eq!(import.unsupported.len(), 1);
        assert!(import.unsupported[0].reason.contains("position"));
    }

    #[test]
    fn xml_malformed_document_rejected() {
        let err = parse_xml_import("<circuit><r x=\"0 0 1 1\" r=\"1000\"/>").unwrap_err();
        assert_eq!(err.code, "invalid_xml");
    }

    #[test]
    fn xml_root_must_be_circuit() {
        let err = parse_xml_import("<not-circuit/>").unwrap_err();
        assert_eq!(err.code, "invalid_xml");
    }

    #[test]
    fn xml_rejects_bad_options() {
        let err = parse_xml_import("<circuit f=\"0\" ts=\"5.0E-6\" vr=\"0\"/>").unwrap_err();
        assert_eq!(err.code, "invalid_options");
    }

    #[test]
    fn xml_zero_length_element_is_reported() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\"><r x=\"100 100 100 100\" f=\"0\" r=\"1000\"/></circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert!(import.document.elements.is_empty());
        assert_eq!(import.unsupported.len(), 1);
        assert!(import.unsupported[0].reason.contains("zero-length"));
    }

    #[test]
    fn xml_rejects_deep_nesting_and_trailing_content() {
        let nested = format!(
            "<circuit>{}</circuit>",
            format_args!("{}{}", "<a>".repeat(100), "</a>".repeat(100))
        );
        let err = parse_xml_import(&nested).expect_err("deep nesting must be rejected");
        assert_eq!(err.code, "invalid_xml");

        let trailing = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\"/><extra/>";
        let err = parse_xml_import(trailing).expect_err("trailing content must be rejected");
        assert_eq!(err.code, "invalid_xml");
    }

    #[test]
    fn xml_rejects_non_finite_and_inverted_options() {
        for root in [
            "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"inf\"/>",
            "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\" mts=\"NaN\"/>",
            "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\" mts=\"-1\"/>",
            "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\" mts=\"1e-3\"/>",
            "<circuit f=\"0\" ts=\"1e7\" vr=\"10\"/>",
        ] {
            let err = parse_xml_import(root).expect_err("invalid options must be rejected");
            assert_eq!(err.code, "invalid_options");
        }
    }

    #[test]
    fn xml_rejects_oversized_document() {
        let big = format!(
            "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">{{\"pad\":\"{}\"}}</circuit>",
            "a".repeat(MAX_XML_BYTES)
        );
        assert!(parse_xml_import(&big).is_err());
    }

    #[test]
    fn xml_bjt_imports_pnp_beta_and_warns_on_state() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <t x=\"100 100 100 200\" f=\"0\" pn=\"-1\" be=\"50\" mo=\"default\" vbe=\"0.6\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert_eq!(import.document.elements.len(), 1);
        let bjt = &import.document.elements[0];
        assert_eq!(bjt.params.get("pnp"), Some(&1.0));
        assert_eq!(bjt.params.get("beta"), Some(&50.0));
        assert_eq!(bjt.nodes.len(), 3);
        assert!(!import.warnings.is_empty());
    }

    #[test]
    fn xml_bjt_custom_model_is_reported() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <t x=\"100 100 100 200\" f=\"0\" pn=\"1\" be=\"100\" mo=\"custom\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert_eq!(import.document.elements.len(), 0);
        assert_eq!(import.unsupported.len(), 1);
        assert!(import.unsupported[0].reason.contains("custom BJT model"));
    }

    #[test]
    fn xml_mosfet_modern_model_default() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <f x=\"100 100 100 200\" f=\"1\" mo=\"default\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert_eq!(import.document.elements.len(), 1);
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.params.get("pnp"), Some(&1.0));
        assert_eq!(mosfet.params.get("body_diode"), Some(&1.0));
        assert_eq!(mosfet.nodes.len(), 3);
    }

    #[test]
    fn xml_mosfet_legacy_vt_be_and_legacy_flags() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <f x=\"100 100 100 200\" f=\"1\" vt=\"2.0\" be=\"0.03\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert_eq!(import.document.elements.len(), 1);
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.params.get("vt"), Some(&2.0));
        assert_eq!(mosfet.params.get("beta"), Some(&0.03));
        assert_eq!(mosfet.params.get("pnp"), Some(&1.0));
    }

    #[test]
    fn xml_mosfet_legacy_body_diode_and_bulk_are_imported() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <f x=\"100 100 100 200\" f=\"32\" vt=\"1.5\" be=\"0.02\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert_eq!(import.unsupported.len(), 0);
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.kind, "mosfet");
        assert_eq!(mosfet.params.get("body_diode"), Some(&1.0));

        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <f x=\"100 100 100 200\" f=\"96\" vt=\"1.5\" be=\"0.02\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.kind, "mosfet_body");
        assert_eq!(mosfet.nodes.len(), 4);
        assert_eq!(mosfet.params.get("body_diode"), Some(&1.0));

        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <f x=\"100 100 100 200\" f=\"0\" mo=\"default-body\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.kind, "mosfet_body");
        assert_eq!(mosfet.nodes.len(), 4);

        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <f x=\"100 100 100 200\" f=\"0\" mo=\"default-nodiode\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.kind, "mosfet");
        assert_eq!(mosfet.params.get("body_diode"), Some(&0.0));
    }

    #[test]
    fn xml_imports_ac_voltage_source_records() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <v x=\"0 0 0 100\" f=\"0\" wf=\"1\" fr=\"100\" maxv=\"5.0\" bias=\"1.0\" phaseShift=\"1.5708\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        let source = &import.document.elements[0];
        assert_eq!(source.kind, "sine_source");
        assert_eq!(source.params.get("amplitude_v"), Some(&5.0));
        assert_eq!(source.params.get("frequency_hz"), Some(&100.0));
        assert_eq!(source.params.get("bias_v"), Some(&1.0));
        assert_eq!(source.params.get("phase_rad"), Some(&1.5708));

        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <v x=\"0 0 0 100\" f=\"0\" wf=\"2\" fr=\"10\" maxv=\"3.0\" bias=\"2.0\" dutyCycle=\"0.25\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        let source = &import.document.elements[0];
        assert_eq!(source.kind, "square_source");
        assert_eq!(source.params.get("duty_cycle"), Some(&0.25));
        assert_eq!(source.params.get("bias_v"), Some(&2.0));

        // Pulse: no dutyCycle attribute -> reference default 1/(2*pi).
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <v x=\"0 0 0 100\" f=\"0\" wf=\"5\" fr=\"1000\" maxv=\"2.0\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        let source = &import.document.elements[0];
        assert_eq!(source.kind, "pulse_source");
        let default_duty = 1.0 / (2.0 * std::f64::consts::PI);
        let width = source.params.get("pulse_width_s").copied().unwrap();
        assert!((width * 1000.0 - default_duty).abs() < 1e-12);

        // DC ignores frequency-like attributes.
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <v x=\"0 0 0 100\" f=\"0\" wf=\"0\" fr=\"40\" maxv=\"4.0\" bias=\"6.0\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        let source = &import.document.elements[0];
        assert_eq!(source.kind, "voltage_source");
        assert_eq!(source.params.get("voltage_v"), Some(&10.0));
    }

    #[test]
    fn xml_imports_single_terminal_rails_and_clock() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n\
          <R x=\"0 0 0 100\" f=\"0\" wf=\"0\" maxv=\"9\" bias=\"0\"/>\n\
          <R x=\"100 0 100 100\" f=\"1\" wf=\"2\" fr=\"100\" maxv=\"2.5\" bias=\"2.5\" dutyCycle=\"0.25\"/>\n\
        </circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let rail = &import.document.elements[0];
        assert_eq!(rail.kind, "voltage_rail");
        assert_eq!(rail.nodes.len(), 1);
        assert_eq!(rail.params.get("voltage_v"), Some(&9.0));
        let clock = &import.document.elements[1];
        assert_eq!(clock.kind, "clock_source");
        assert_eq!(clock.nodes.len(), 1);
        assert_eq!(clock.params.get("frequency_hz"), Some(&100.0));
        assert_eq!(clock.params.get("duty_cycle"), Some(&0.25));
    }

    #[test]
    fn xml_imports_sweep_source_attributes_and_flag_bits() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n\
          <sw x=\"0 0 0 100\" f=\"3\" mi=\"10\" ma=\"2000\" mv=\"3.5\" sw=\"0.25\"/>\n\
        </circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let sweep = &import.document.elements[0];
        assert_eq!(sweep.kind, "sweep_source");
        assert_eq!(sweep.nodes.len(), 1);
        assert_eq!(sweep.params.get("min_frequency_hz"), Some(&10.0));
        assert_eq!(sweep.params.get("max_frequency_hz"), Some(&2000.0));
        assert_eq!(sweep.params.get("amplitude_v"), Some(&3.5));
        assert_eq!(sweep.params.get("sweep_time_s"), Some(&0.25));
        assert_eq!(sweep.params.get("logarithmic"), Some(&1.0));
        assert_eq!(sweep.params.get("bidirectional"), Some(&1.0));
    }

    #[test]
    fn xml_imports_modulated_noise_and_limited_current_sources() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n\
          <AM x=\"0 0 0 100\" f=\"0\" cf=\"1000\" sf=\"40\" mv=\"5\"/>\n\
          <FM x=\"100 0 100 100\" f=\"0\" cf=\"800\" sf=\"40\" mv=\"4\" dv=\"200\"/>\n\
          <R x=\"200 0 200 100\" f=\"0\" wf=\"6\" maxv=\"3\" bias=\"1.5\" seed=\"13\"/>\n\
          <v x=\"300 0 300 100\" f=\"0\" wf=\"6\" maxv=\"2\" bias=\"-1\"/>\n\
          <i x=\"400 0 400 100\" f=\"0\" cu=\"0.001\" mv=\"6\"/>\n\
        </circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.document.elements.len(), 5);
        let am = &import.document.elements[0];
        assert_eq!(am.kind, "am_source");
        assert_eq!(am.params.get("carrier_frequency_hz"), Some(&1000.0));
        assert_eq!(am.params.get("signal_frequency_hz"), Some(&40.0));
        let fm = &import.document.elements[1];
        assert_eq!(fm.kind, "fm_source");
        assert_eq!(fm.params.get("deviation_hz"), Some(&200.0));
        let rail_noise = &import.document.elements[2];
        assert_eq!(rail_noise.kind, "noise_source");
        assert_eq!(rail_noise.params.get("noise_seed"), Some(&13.0));
        assert_eq!(rail_noise.nodes.len(), 1);
        let voltage_noise = &import.document.elements[3];
        assert_eq!(voltage_noise.kind, "noise_source");
        assert_eq!(voltage_noise.params.get("bias_v"), Some(&-1.0));
        let current = &import.document.elements[4];
        assert_eq!(current.params.get("max_voltage_v"), Some(&6.0));
    }

    #[test]
    fn xml_imports_capacitor_configuration_but_not_saved_state() {
        let xml = r#"<circuit f="0" ts="5.0E-6" vr="10">
  <c x="0 0 0 100" f="0" c="0.000001" iv="2.5" sr="12" vd="4"/>
</circuit>"#;
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let capacitor = &import.document.elements[0];
        assert_eq!(capacitor.params.get("initial_voltage_v"), Some(&2.5));
        assert_eq!(capacitor.params.get("series_resistance_ohm"), Some(&12.0));
        assert_eq!(import.warnings.len(), 1);
        assert!(import.warnings[0].contains("saved transient voltage"));
    }

    #[test]
    fn xml_imports_transformer_attributes_and_state() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <T x=\"0 0 100 0\" f=\"4\" in=\"0.01\" ra=\"2\" co=\"0.998\" wi=\"32\" c0=\"0.05\" c1=\"-0.02\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let transformer = &import.document.elements[0];
        assert_eq!(transformer.kind, "transformer");
        assert_eq!(transformer.nodes.len(), 4);
        assert_eq!(transformer.params.get("inductance_h"), Some(&0.01));
        assert_eq!(transformer.params.get("turns_ratio"), Some(&2.0));
        assert_eq!(transformer.params.get("coupling_coefficient"), Some(&0.998));
        assert_eq!(
            transformer.params.get("initial_primary_current_a"),
            Some(&0.05)
        );
        assert_eq!(
            transformer.params.get("initial_secondary_current_a"),
            Some(&0.02)
        );
        assert_eq!(transformer.params.get("reverse_polarity"), Some(&1.0));
        assert_eq!(transformer.params.get("backward_euler"), Some(&0.0));
    }

    #[test]
    fn xml_inductor_reports_unimported_saved_state_and_saturation_settings() {
        let xml = include_str!("../../tests/fixtures/17-inductor-unsupported-state-xml.xml");
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        assert_eq!(imported.document.elements.len(), 1);
        assert_eq!(imported.document.elements[0].kind, "inductor");
        assert_eq!(
            imported.document.elements[0]
                .params
                .get("initial_current_a"),
            Some(&0.2)
        );
        assert!(imported
            .warnings
            .iter()
            .any(|warning| warning.contains("saturation/integration settings are not imported")));
    }

    #[test]
    fn xml_imports_magnetics_and_preserves_document_round_trip() {
        let xml = r#"<circuit f="0" ts="5.0E-6" vr="10">
  <tt x="0 0 100 0" f="3" in="0.5" ra="2" co="0.98" c0="0.1"/>
  <CustomTransformer x="200 0 300 100" f="3" in="2" cc="0.97" ds="1+1:-2" nc="3" ci="0 0.1 0"/>
  <tl x="400 0 600 0" f="0" de="0.002" im="50" wi="40"/>
  <r x="100 0 100 -32" f="0" r="100"/>
  <r x="200 0 200 32" f="0" r="200"/>
  <r x="400 40 600 40" f="0" r="300"/>
</circuit>"#;
        let import = parse_xml_import(xml).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.warnings.len(), 2, "{:?}", import.warnings);
        assert_eq!(import.document.elements.len(), 6);

        let tapped = &import.document.elements[0];
        assert_eq!(tapped.kind, "tapped_transformer");
        assert_eq!(tapped.nodes.len(), 5);
        assert_eq!(tapped.geometry.as_ref().unwrap().flags, 3);
        assert_eq!(tapped.params.get("inductance_h"), Some(&0.5));
        assert_eq!(tapped.params.get("turns_ratio"), Some(&2.0));
        assert_eq!(tapped.params.get("coupling_coefficient"), Some(&0.98));
        assert_eq!(tapped.params.get("backward_euler"), Some(&1.0));

        let custom = &import.document.elements[1];
        assert_eq!(custom.kind, "custom_transformer");
        assert_eq!(custom.nodes.len(), 5);
        assert_eq!(custom.winding_description.as_deref(), Some("1+1:-2"));
        assert_eq!(custom.params.get("inductance_h"), Some(&2.0));
        assert_eq!(custom.params.get("coupling_coefficient"), Some(&0.97));
        assert_eq!(custom.params.get("backward_euler"), Some(&1.0));

        let line = &import.document.elements[2];
        assert_eq!(line.kind, "transmission_line");
        assert_eq!(line.nodes.len(), 4);
        assert_eq!(line.params.get("delay_s"), Some(&0.002));
        assert_eq!(line.params.get("characteristic_impedance_ohm"), Some(&50.0));
        assert_eq!(line.params.get("width"), Some(&40.0));

        let tapped_load = &import.document.elements[3];
        let custom_load = &import.document.elements[4];
        let line_load = &import.document.elements[5];
        assert_eq!(tapped.nodes[2], tapped_load.nodes[0]);
        assert_eq!(tapped.nodes[3], tapped_load.nodes[1]);
        assert_eq!(custom.nodes[1], custom_load.nodes[0]);
        assert_eq!(custom.nodes[2], custom_load.nodes[1]);
        assert_eq!(line.nodes[0], line_load.nodes[0]);
        assert_eq!(line.nodes[1], line_load.nodes[1]);

        let mut document = import.document.clone();
        document.circuit_id = "xml-round-trip".to_string();
        let serialized = crate::circuit_doc::document_to_json(&document).to_json();
        let round_trip = crate::circuit_doc::parse_document(&serialized).unwrap();
        assert_eq!(round_trip, document);
    }

    #[test]
    fn xml_magnetics_defaults_and_invalid_attributes_are_handled() {
        let defaults = parse_xml_import(
            r#"<circuit f="0" ts="5.0E-6" vr="10">
  <tt x="0 0 100 0" f="0"/>
  <CustomTransformer x="200 0 300 0" f="0"/>
  <tl x="400 0 600 0" f="0"/>
</circuit>"#,
        )
        .unwrap();
        assert!(
            defaults.unsupported.is_empty(),
            "{:?}",
            defaults.unsupported
        );
        assert_eq!(defaults.document.elements[0].params["inductance_h"], 4.0);
        assert_eq!(
            defaults.document.elements[0].params["coupling_coefficient"],
            0.99
        );
        assert_eq!(
            defaults.document.elements[1].winding_description.as_deref(),
            Some("1,1:1")
        );
        assert_eq!(defaults.document.elements[1].nodes.len(), 6);
        assert_eq!(defaults.document.elements[2].params["delay_s"], 5e-3);
        assert_eq!(defaults.document.elements[2].params["width"], 32.0);

        let invalid = parse_xml_import(
            r#"<circuit f="0" ts="5.0E-6" vr="10">
  <tt x="0 0 100 0" f="0" co="1"/>
  <CustomTransformer x="200 0 300 0" f="0" ds="1:1" nc="3"/>
  <tl x="400 0 600 0" f="0" de="not-a-number"/>
  <CustomTransformer x="500 0 600 0" f="0" ds="1:1" nc="2" ci="0 NaN"/>
</circuit>"#,
        )
        .unwrap();
        assert!(invalid.document.elements.is_empty());
        assert_eq!(invalid.unsupported.len(), 4);
    }

    #[test]
    fn xml_switch_imports_position_and_resistance() {
        let xml = "<circuit f=\"0\" ts=\"5.0E-6\" vr=\"10\">\n  <s x=\"0 0 100 0\" f=\"0\" p=\"1\" r=\"0.05\"/>\n</circuit>";
        let import = parse_xml_import(xml).unwrap();
        let switch = &import.document.elements[0];
        assert_eq!(switch.params.get("closed"), Some(&0.0));
        assert_eq!(switch.params.get("resistance_ohm"), Some(&0.05));
    }

    #[test]
    fn xml_imports_linear_controlled_source_chips_and_source_link() {
        let xml = r#"<circuit f="0" ts="5.0E-6" vr="10">
  <v x="100 100 100 132" f="0" wf="0" maxv="1"/>
  <VCVS x="200 100 264 100" f="0" ic="2" ex=".1*a+.2*b+2"/>
  <VCCS x="300 100 364 100" f="0" ic="2" ex="-.1*a-.2*b+.02"/>
  <VCVS x="400 100 464 100" f="0" ic="3" ex="2*a+3*b+4*c+1"/>
  <VCVS x="500 100 564 100" f="0" ic="8" ex="a+b+c+d+e+f+g+h"/>
  <CCVS x="100 100 164 100" f="2" ic="2" ex="2*a+3"/>
  <CCCS x="100 100 164 100" f="2" ic="2" ex="-2*a+4"/>
</circuit>"#;
        let imported = parse_xml_import(xml).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let vcvs = imported
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vcvs")
            .unwrap();
        assert!((vcvs.params["gain"] - 0.1).abs() < 1e-12);
        assert!((vcvs.params["input_b_trim"] - 0.3).abs() < 1e-12);
        assert_eq!(vcvs.params["offset_v"], 2.0);
        let vccs = imported
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vccs")
            .unwrap();
        assert_eq!(vccs.params["gain"], 0.1);
        assert!((vccs.params["input_b_trim"] - 0.3).abs() < 1e-12);
        assert_eq!(vccs.params["offset_a"], -0.02);
        let three_input = imported
            .document
            .elements
            .iter()
            .find(|element| {
                element.kind == "vcvs" && element.params.get("input_count") == Some(&3.0)
            })
            .unwrap();
        assert_eq!(three_input.params["gain"], 2.0);
        assert_eq!(three_input.params["input_b_trim"], 5.0);
        assert_eq!(three_input.params["input_c_gain"], 4.0);
        assert_eq!(three_input.nodes.len(), 5);
        let eight_input = imported
            .document
            .elements
            .iter()
            .find(|element| {
                element.kind == "vcvs" && element.params.get("input_count") == Some(&8.0)
            })
            .unwrap();
        assert_eq!(eight_input.nodes.len(), 10);
        assert_eq!(eight_input.params["input_h_gain"], 1.0);
        let ccvs = imported
            .document
            .elements
            .iter()
            .find(|element| element.kind == "ccvs")
            .unwrap();
        assert_eq!(ccvs.params["gain"], 2.0);
        assert_eq!(ccvs.params["offset_v"], 3.0);
        assert_eq!(ccvs.control_element_id.as_deref(), Some("e1"));
        let cccs = imported
            .document
            .elements
            .iter()
            .find(|element| element.kind == "cccs")
            .unwrap();
        assert_eq!(cccs.params["gain"], 2.0);
        assert_eq!(cccs.params["offset_a"], -4.0);
        assert_eq!(cccs.control_element_id.as_deref(), Some("e1"));
    }
}
