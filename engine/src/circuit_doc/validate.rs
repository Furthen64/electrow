//! Schema validation (format, version, ids, options, elements, params).

use super::types::{CircuitOptions, DocDiagnostic, MAX_ELEMENTS, MAX_ID_LEN, MAX_TITLE_LEN};
use super::CIRCUIT_DOC_FORMAT;
use crate::json::Value;
use crate::models;
use std::collections::HashSet;

pub fn parse_document_value(value: &Value, diagnostics: &mut Vec<DocDiagnostic>) {
    if !matches!(value, Value::Object(_)) {
        diagnostics.push(DocDiagnostic::err(
            "invalid_document",
            "document must be a JSON object",
        ));
        return;
    }

    let format = value.get("format").and_then(Value::as_str);
    if format != Some(CIRCUIT_DOC_FORMAT) {
        diagnostics.push(DocDiagnostic::err(
            "invalid_format",
            format!("format must be {CIRCUIT_DOC_FORMAT:?}"),
        ));
    }

    let version = value.get("version").and_then(Value::as_u64);
    match version {
        Some(1) => {}
        Some(other) => diagnostics.push(DocDiagnostic::err(
            "unsupported_version",
            format!("unsupported document version {other} (expected 1)"),
        )),
        None => diagnostics.push(DocDiagnostic::err(
            "missing_version",
            "version must be a number",
        )),
    }

    match value.get("circuit_id").and_then(Value::as_str) {
        Some(id) if !id.is_empty() && id.len() <= MAX_ID_LEN => {}
        Some(_) => diagnostics.push(DocDiagnostic::err(
            "invalid_circuit_id",
            "circuit_id must be a non-empty string of at most 128 chars",
        )),
        None => diagnostics.push(DocDiagnostic::err(
            "invalid_circuit_id",
            "circuit_id must be a non-empty string",
        )),
    }

    if let Some(title) = value.get("title") {
        match title.as_str() {
            Some(t) if t.len() <= MAX_TITLE_LEN => {}
            Some(_) => diagnostics.push(DocDiagnostic::err(
                "invalid_title",
                format!("title must be at most {MAX_TITLE_LEN} chars"),
            )),
            None => diagnostics.push(DocDiagnostic::err(
                "invalid_title",
                "title must be a string",
            )),
        }
    }

    validate_options(value.get("options"), diagnostics);

    let elements = value.get("elements").and_then(Value::as_array);
    match elements {
        Some(values) => {
            if values.len() > MAX_ELEMENTS {
                diagnostics.push(DocDiagnostic::err(
                    "too_many_elements",
                    format!(
                        "document has {} elements, limit is {MAX_ELEMENTS}",
                        values.len()
                    ),
                ));
            }
            let mut seen = HashSet::new();
            let mut relay_members: std::collections::HashMap<&str, (usize, usize)> =
                std::collections::HashMap::new();
            let by_id: std::collections::HashMap<&str, &Value> = values
                .iter()
                .filter_map(|element| Some((element.get("id")?.as_str()?, element)))
                .collect();
            for (index, element) in values.iter().enumerate() {
                validate_element(element, index, &mut seen, diagnostics);
                if let Some(control_id) = element.get("control_element_id").and_then(Value::as_str)
                {
                    let controlled_kind = matches!(
                        element.get("kind").and_then(Value::as_str),
                        Some("cccs" | "ccvs")
                    );
                    let source_kind = by_id
                        .get(control_id)
                        .and_then(|source| source.get("kind"))
                        .and_then(Value::as_str)
                        .is_some_and(|kind| matches!(kind, "voltage_source" | "vcvs"));
                    if !controlled_kind || !source_kind {
                        diagnostics.push(DocDiagnostic::for_element(
                            "invalid_control_element_id",
                            "control_element_id must reference a voltage_source or VCVS and is only valid on CCCS/CCVS elements",
                            element.get("id").and_then(Value::as_str).unwrap_or(""),
                        ));
                    }
                } else if matches!(
                    element.get("kind").and_then(Value::as_str),
                    Some("cccs" | "ccvs")
                ) {
                    diagnostics.push(DocDiagnostic::for_element(
                        "missing_control_element_id",
                        "CCCS/CCVS requires control_element_id referencing a voltage source or VCVS",
                        element.get("id").and_then(Value::as_str).unwrap_or(""),
                    ));
                }
                if let (Some(kind), Some(relay_id)) = (
                    element.get("kind").and_then(Value::as_str),
                    element.get("relay_id").and_then(Value::as_str),
                ) {
                    let pair = relay_members.entry(relay_id).or_default();
                    match kind {
                        "relay_coil" => pair.0 += 1,
                        "relay_contact" => pair.1 += 1,
                        _ => {}
                    }
                }
            }
            for (relay_id, (coils, contacts)) in relay_members {
                if coils != 1 || contacts != 1 {
                    diagnostics.push(DocDiagnostic::err(
                        "invalid_relay_pair",
                        format!("relay_id {relay_id:?} must identify exactly one coil and one contact set"),
                    ));
                }
            }
        }
        None => diagnostics.push(DocDiagnostic::err(
            "missing_elements",
            "elements must be an array",
        )),
    }
}

/// Validate already-parsed options, shared by the Falstad text and XML importers.
pub fn validate_circuit_options(options: &CircuitOptions) -> Result<(), DocDiagnostic> {
    if !options.max_time_step_s.is_finite()
        || options.max_time_step_s <= 0.0
        || options.max_time_step_s > 1.0
    {
        return Err(DocDiagnostic::err(
            "invalid_options",
            "max_time_step_s must be in (0, 1]",
        ));
    }
    if !options.min_time_step_s.is_finite()
        || options.min_time_step_s <= 0.0
        || options.min_time_step_s > options.max_time_step_s
    {
        return Err(DocDiagnostic::err(
            "invalid_options",
            "min_time_step_s must be in (0, max_time_step_s]",
        ));
    }
    if !options.voltage_range.is_finite()
        || options.voltage_range <= 0.0
        || options.voltage_range > 1e6
    {
        return Err(DocDiagnostic::err(
            "invalid_options",
            "voltage_range must be in (0, 1e6]",
        ));
    }
    Ok(())
}

fn validate_options(value: Option<&Value>, diagnostics: &mut Vec<DocDiagnostic>) {
    let Some(value) = value else { return };
    if !matches!(value, Value::Object(_)) {
        diagnostics.push(DocDiagnostic::err(
            "invalid_options",
            "options must be an object",
        ));
        return;
    }
    for key in [
        "max_time_step_s",
        "min_time_step_s",
        "voltage_range",
        "flags",
    ] {
        if let Some(field) = value.get(key) {
            if field.as_f64().is_none() {
                diagnostics.push(DocDiagnostic::err(
                    "invalid_options",
                    format!("options.{key} must be a number"),
                ));
            }
        }
    }
    for key in ["automatic_refs", "adjust_time_step", "auto_dc_on_reset"] {
        if let Some(field) = value.get(key) {
            if !matches!(field, Value::Bool(_)) {
                diagnostics.push(DocDiagnostic::err(
                    "invalid_options",
                    format!("options.{key} must be a boolean"),
                ));
            }
        }
    }
    if let Some(flags) = value.get("flags").and_then(Value::as_u64) {
        if flags > u32::MAX as u64 {
            diagnostics.push(DocDiagnostic::err(
                "invalid_options",
                "options.flags must fit in u32",
            ));
        }
    }
    let max = value
        .get("max_time_step_s")
        .and_then(Value::as_f64)
        .unwrap_or(5e-6);
    let min = value
        .get("min_time_step_s")
        .and_then(Value::as_f64)
        .unwrap_or(50e-12);
    if !max.is_finite() || max <= 0.0 || max > 1.0 {
        diagnostics.push(DocDiagnostic::err(
            "invalid_options",
            "options.max_time_step_s must be in (0, 1]",
        ));
    }
    if !min.is_finite() || min <= 0.0 || min > max {
        diagnostics.push(DocDiagnostic::err(
            "invalid_options",
            "options.min_time_step_s must be in (0, max_time_step_s]",
        ));
    }
    if let Some(range) = value.get("voltage_range").and_then(Value::as_f64) {
        if !range.is_finite() || range <= 0.0 || range > 1e6 {
            diagnostics.push(DocDiagnostic::err(
                "invalid_options",
                "options.voltage_range must be in (0, 1e6]",
            ));
        }
    }
}

fn validate_element(
    element: &Value,
    index: usize,
    seen: &mut HashSet<String>,
    diagnostics: &mut Vec<DocDiagnostic>,
) {
    let Some(id) = element.get("id").and_then(Value::as_str) else {
        diagnostics.push(DocDiagnostic::err(
            "missing_id",
            format!("element #{index}: id must be a non-empty string"),
        ));
        return;
    };
    if id.is_empty() || id.len() > MAX_ID_LEN {
        diagnostics.push(DocDiagnostic::for_element(
            "invalid_id",
            "id must be a non-empty string of at most 128 chars",
            id,
        ));
        return;
    }
    if !seen.insert(id.to_string()) {
        diagnostics.push(DocDiagnostic::for_element(
            "duplicate_id",
            format!("duplicate element id {id:?}"),
            id,
        ));
        return;
    }

    let Some(kind) = element.get("kind").and_then(Value::as_str) else {
        diagnostics.push(DocDiagnostic::for_element(
            "missing_kind",
            "kind must be a string",
            id,
        ));
        return;
    };
    let Some(spec) = models::model_spec(kind) else {
        diagnostics.push(DocDiagnostic::for_element(
            "unsupported_kind",
            format!("unsupported model kind {kind:?}"),
            id,
        ));
        return;
    };
    let relay_id = element.get("relay_id").and_then(Value::as_str);
    if element.get("relay_id").is_some()
        && !matches!(relay_id, Some(value) if !value.is_empty() && value.len() <= MAX_ID_LEN)
    {
        diagnostics.push(DocDiagnostic::for_element(
            "invalid_relay_id",
            "relay_id must be a non-empty string of at most 128 chars",
            id,
        ));
    }
    if matches!(kind, "relay_coil" | "relay_contact") && relay_id.is_none() {
        diagnostics.push(DocDiagnostic::for_element(
            "missing_relay_id",
            "paired relay coils and contacts require the same relay_id",
            id,
        ));
    }
    if !matches!(kind, "relay_coil" | "relay_contact") && relay_id.is_some() {
        diagnostics.push(DocDiagnostic::for_element(
            "unexpected_relay_id",
            "relay_id is only valid for relay_coil and relay_contact",
            id,
        ));
    }

    let Some(nodes) = element.get("nodes").and_then(Value::as_array) else {
        diagnostics.push(DocDiagnostic::for_element(
            "missing_nodes",
            "nodes must be an array of strings",
            id,
        ));
        return;
    };
    let expected_terminals = if matches!(kind, "vcvs" | "vccs") {
        let count = element
            .get("params")
            .and_then(|params| params.get("input_count"))
            .and_then(Value::as_f64)
            .unwrap_or(2.0);
        if !(1.0..=8.0).contains(&count) || count.fract() != 0.0 {
            diagnostics.push(DocDiagnostic::for_element(
                "invalid_parameter",
                "input_count must be an integer from 1 through 8",
                id,
            ));
            2
        } else {
            2 + count as usize
        }
    } else if kind == "custom_transformer" {
        match element.get("winding_description").and_then(Value::as_str) {
            Some(description) => match models::parse_custom_transformer_description(description) {
                Ok(parsed) => parsed.node_count,
                Err(reason) => {
                    diagnostics.push(DocDiagnostic::for_element(
                        "invalid_winding_description",
                        reason,
                        id,
                    ));
                    0
                }
            },
            None => {
                diagnostics.push(DocDiagnostic::for_element(
                    "missing_winding_description",
                    "custom_transformer requires a winding_description string",
                    id,
                ));
                0
            }
        }
    } else {
        if element.get("winding_description").is_some() {
            diagnostics.push(DocDiagnostic::for_element(
                "unexpected_winding_description",
                "winding_description is only valid for custom_transformer",
                id,
            ));
        }
        spec.terminals.len()
    };
    if nodes.len() != expected_terminals {
        diagnostics.push(DocDiagnostic::for_element(
            "wrong_terminal_count",
            format!(
                "expected {} terminals for {}, got {}",
                expected_terminals,
                kind,
                nodes.len()
            ),
            id,
        ));
    }
    for node in nodes {
        match node.as_str() {
            Some(node) if !node.is_empty() && node.len() <= MAX_ID_LEN => {}
            _ => {
                diagnostics.push(DocDiagnostic::for_element(
                    "invalid_node",
                    "each node must be a non-empty string of at most 128 chars",
                    id,
                ));
                break;
            }
        }
    }

    if let Some(params) = element.get("params") {
        if !matches!(params, Value::Object(_)) {
            diagnostics.push(DocDiagnostic::for_element(
                "invalid_params",
                "params must be an object",
                id,
            ));
        }
    }
    if let Some(Value::Object(entries)) = element.get("params") {
        for (key, value) in entries {
            let Some(number) = value.as_f64() else {
                diagnostics.push(DocDiagnostic::for_element(
                    "invalid_param",
                    format!("parameter {key:?} must be a finite number"),
                    id,
                ));
                continue;
            };
            let Some(param) = spec.param(key) else {
                diagnostics.push(DocDiagnostic::for_element(
                    "unknown_param",
                    format!("unknown parameter {key:?} for model {kind:?}"),
                    id,
                ));
                continue;
            };
            if let Some(reason) = models::check_model_param_value(kind, param, number) {
                diagnostics.push(DocDiagnostic::for_element(
                    "invalid_param",
                    format!("parameter {key:?} {reason}"),
                    id,
                ));
            }
            if matches!(kind, "relay_coil" | "relay_spdt") {
                let params = element.get("params");
                let pickup = params
                    .and_then(|p| p.get("pickup_current_a"))
                    .and_then(Value::as_f64)
                    .unwrap_or(0.02);
                let dropout = params
                    .and_then(|p| p.get("dropout_current_a"))
                    .and_then(Value::as_f64)
                    .unwrap_or(0.01);
                if pickup.is_finite() && dropout.is_finite() && dropout >= pickup {
                    diagnostics.push(DocDiagnostic::for_element(
                        "invalid_relay_hysteresis",
                        "dropout_current_a must be less than pickup_current_a",
                        id,
                    ));
                }
            }
        }
    }

    if let Some(geometry) = element.get("geometry") {
        if !matches!(geometry, Value::Object(_)) {
            diagnostics.push(DocDiagnostic::for_element(
                "invalid_geometry",
                "geometry must be an object",
                id,
            ));
            return;
        }
        if let Some(flags) = geometry.get("flags") {
            match flags.as_u64() {
                Some(flags) if flags <= u32::MAX as u64 => {}
                _ => diagnostics.push(DocDiagnostic::for_element(
                    "invalid_geometry",
                    "geometry.flags must be a non-negative integer within u32 range",
                    id,
                )),
            }
        }
        for key in ["x1", "y1", "x2", "y2"] {
            match geometry.get(key).and_then(Value::as_f64) {
                Some(value) if value.is_finite() && value.abs() <= 1e6 => {}
                _ => {
                    diagnostics.push(DocDiagnostic::for_element(
                        "invalid_geometry",
                        format!("geometry.{key} must be a finite number within [-1e6, 1e6]"),
                        id,
                    ));
                    break;
                }
            }
        }
    }
}
