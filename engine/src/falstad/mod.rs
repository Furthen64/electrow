//! Falstad text-dump import.
//!
//! Format (from reference snapshots, see Docs/reference-analysis.md §5.1/§6):
//!   - One `$ flags maxTimeStep speed currentBar voltageRange [powerBar [minTimeStep]]` header line.
//!   - One element per line: `<type> <x1> <y1> <x2> <y2> <flags> [params...]`.
//!   - Type ids are either a single character (`r`, `v`, ...) or a numeric int.
//!
//! Supported elements map onto the Electrow component set (wire, ground,
//! resistor, voltage/current sources, capacitor, inductor, diode, switch,
//! BJT, MOSFET). Geometry is converted to connectivity by exact endpoint
//! coordinate matching, which is the same rule the reference renderer uses
//! for two-terminal elements (posts are the two endpoints). Unsupported or
//! malformed lines are collected as `UnsupportedRecord` diagnostics; they
//! never silently substitute a different model. BJT/MOSFET posts are
//! reconstructed from the stored endpoints plus flags; MOSFET bulk posts are
//! derived from the source/drain posts (see `import_common`).

mod elements;
pub(crate) use elements::controlled_source_parameters;
mod export;
mod parser;
pub(crate) use parser::RawElement;

pub use crate::circuit_doc::UnsupportedRecord;
use crate::import_common::{assign_nodes, ImportedBjtModel, ImportedDiodeModel, PendingRecord};
pub use export::{export_falstad_text, FalstadExport, SkippedElement};
use parser::{split_tokens, MAX_ELEMENTS, MAX_LINE_LEN, MAX_TEXT_BYTES};

use crate::circuit_doc::{CircuitDocument, CircuitOptions, DocDiagnostic};

#[derive(Clone, Debug)]
pub struct FalstadImport {
    pub document: CircuitDocument,
    pub unsupported: Vec<UnsupportedRecord>,
    /// Warnings about supported elements whose parameters were partially
    /// ignored (transient state the model does not store).
    pub warnings: Vec<String>,
}

/// Parse a Falstad text dump into a circuit document.
///
/// Unsupported records are collected, not fatal; the document carries the
/// supported elements and their explicit nodes. Fatal errors (oversized
/// input, unparseable options header, structurally broken lines) are
/// rejected through the returned error.
pub fn parse_falstad_text(text: &str) -> Result<FalstadImport, DocDiagnostic> {
    if text.len() > MAX_TEXT_BYTES {
        return Err(DocDiagnostic::err(
            "document_too_large",
            format!(
                "text dump is {} bytes, limit is {}",
                text.len(),
                MAX_TEXT_BYTES
            ),
        ));
    }

    let mut options = CircuitOptions::default();
    let mut saw_options = false;
    let mut raw_elements: Vec<RawElement> = Vec::new();
    let mut diode_models = std::collections::HashMap::<String, ImportedDiodeModel>::new();
    let mut bjt_models = std::collections::HashMap::<String, ImportedBjtModel>::new();
    let mut unsupported: Vec<UnsupportedRecord> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();

    for (index, raw_line) in text.lines().enumerate() {
        let line_no = index + 1;
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('$') {
            if saw_options {
                warnings.push(format!("line {line_no}: duplicate options line ignored"));
                continue;
            }
            saw_options = true;
            options = parser::parse_options_line(&split_tokens(line), line_no)?;
            continue;
        }
        if line.len() > MAX_LINE_LEN {
            return Err(DocDiagnostic::err(
                "line_too_long",
                format!("line {line_no}: exceeds {MAX_LINE_LEN} chars"),
            ));
        }
        let tokens = split_tokens(line);
        if tokens.first().is_some_and(|token| token == "34") {
            let parsed = (|| -> Result<ImportedDiodeModel, String> {
                if !(7..=8).contains(&tokens.len()) {
                    return Err(
                        "expected 34 name flags Is Rs emission breakdown [forwardCurrent]"
                            .to_string(),
                    );
                }
                let name =
                    crate::import_common::unescape_reference_name(&tokens[1]).replace("%20", " ");
                let flags = tokens[2]
                    .parse::<u32>()
                    .map_err(|_| format!("invalid flags token {:?}", tokens[2]))?;
                let number = |index: usize, label: &str| {
                    tokens[index]
                        .parse::<f64>()
                        .map_err(|_| format!("invalid {label} token {:?}", tokens[index]))
                };
                let model = ImportedDiodeModel {
                    name,
                    flags,
                    saturation_current_a: number(3, "saturation-current")?,
                    series_resistance_ohm: number(4, "series-resistance")?,
                    emission: number(5, "emission")?,
                    breakdown_v: number(6, "breakdown-voltage")?,
                    forward_current_a: if tokens.len() == 8 {
                        number(7, "forward-current")?
                    } else {
                        0.0
                    },
                };
                model.validate()?;
                Ok(model)
            })();
            match parsed {
                Ok(model) => {
                    if diode_models.contains_key(&model.name) {
                        unsupported.push(UnsupportedRecord {
                            line: line_no,
                            type_token: "34".to_string(),
                            reason: "duplicate custom diode model name".to_string(),
                        });
                    } else {
                        diode_models.insert(model.name.clone(), model);
                    }
                }
                Err(reason) => unsupported.push(UnsupportedRecord {
                    line: line_no,
                    type_token: "34".to_string(),
                    reason,
                }),
            }
            continue;
        }
        // CircuitJS type 32 carries the transistor-model card. Its supported
        // fields are mapped onto Electrow's editable IS/NF parameters; the
        // importer reports model-card effects the simplified solver omits.
        if tokens.first().is_some_and(|token| token == "32") {
            let parsed = (|| -> Result<ImportedBjtModel, String> {
                if tokens.len() != 15 {
                    return Err(
                        "expected 32 name flags Is IKF ISE NE IKR ISC NC NF NR VAF VAR BR"
                            .to_string(),
                    );
                }
                let name =
                    crate::import_common::unescape_reference_name(&tokens[1]).replace("%20", " ");
                let number = |index: usize, label: &str| {
                    tokens[index]
                        .parse::<f64>()
                        .map_err(|_| format!("invalid {label} token {:?}", tokens[index]))
                };
                let flags = tokens[2]
                    .parse::<u32>()
                    .map_err(|_| "invalid flags token".to_string())?;
                let unsupported_fields =
                    tokens[4..10]
                        .iter()
                        .chain(tokens[12..14].iter())
                        .any(|token| {
                            token
                                .parse::<f64>()
                                .map(|value| value != 0.0)
                                .unwrap_or(true)
                        });
                let model = ImportedBjtModel {
                    name,
                    flags,
                    saturation_current_a: number(3, "saturation-current")?,
                    emission_forward: number(10, "forward-emission")?,
                    emission_reverse: number(11, "reverse-emission")?,
                    beta_reverse: number(14, "reverse-beta")?,
                    unsupported_fields,
                };
                model.validate()?;
                Ok(model)
            })();
            match parsed {
                Ok(model) if bjt_models.contains_key(&model.name) => {
                    unsupported.push(UnsupportedRecord {
                        line: line_no,
                        type_token: "32".to_string(),
                        reason: "duplicate custom BJT model name".to_string(),
                    })
                }
                Ok(model) => {
                    bjt_models.insert(model.name.clone(), model);
                }
                Err(reason) => unsupported.push(UnsupportedRecord {
                    line: line_no,
                    type_token: "32".to_string(),
                    reason,
                }),
            }
            continue;
        }
        match parser::parse_element_line(line_no, line) {
            Ok(Some(raw)) => raw_elements.push(raw),
            Ok(None) => {}
            Err(diagnostic) => {
                if diagnostic.code == "unsupported_record" {
                    let token = split_tokens(line).first().cloned().unwrap_or_default();
                    unsupported.push(UnsupportedRecord {
                        line: line_no,
                        type_token: token,
                        reason: diagnostic.message,
                    });
                } else {
                    return Err(diagnostic);
                }
            }
        }
    }

    if raw_elements.len() > MAX_ELEMENTS {
        return Err(DocDiagnostic::err(
            "too_many_elements",
            format!(
                "text dump has {} elements, limit is {MAX_ELEMENTS}",
                raw_elements.len()
            ),
        ));
    }

    let mut pending = Vec::new();
    for raw in &raw_elements {
        match elements::parse_element(
            raw,
            &mut warnings,
            if options.flags & 2 != 0 { 8 } else { 16 },
            &diode_models,
            &bjt_models,
        ) {
            Ok(element) => pending.push(PendingRecord {
                line: raw.line,
                type_token: raw.type_token.clone(),
                element,
            }),
            Err(record) => unsupported.push(record),
        }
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
        circuit_id: String::new(), // filled in by caller
        title: None,
        options,
        elements,
    };

    Ok(FalstadImport {
        document,
        unsupported,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIVIDER: &str = "\
$ 1 5.0E-6 10 63 10.0 62
v 112 368 112 48 0 0 40.0 10.0 0.0
w 112 48 240 48 0
r 240 48 240 208 0 10000
r 240 208 240 368 0 10000
w 112 368 240 368 0
";

    #[test]
    fn parses_options_line() {
        let import = parse_falstad_text(DIVIDER).unwrap();
        assert_eq!(import.document.options.max_time_step_s, 5.0e-6);
        assert_eq!(import.document.options.voltage_range, 10.0);
        assert_eq!(import.document.options.flags, 1);
    }

    #[test]
    fn controlled_source_expression_records_are_explicitly_diagnostic() {
        let text =
            include_str!("../../../tests/fixtures/20-controlled-source-expression-records.txt");
        let import = parse_falstad_text(text).unwrap();
        assert!(import.document.elements.is_empty());
        assert_eq!(
            import
                .unsupported
                .iter()
                .map(|record| record.type_token.as_str())
                .collect::<Vec<_>>(),
            ["212", "213", "214", "215"]
        );
        assert!(
            import.unsupported[0].reason.contains("nonlinear"),
            "{:?}",
            import.unsupported
        );
        assert!(
            import.unsupported[1].reason.contains("nonlinear"),
            "{:?}",
            import.unsupported
        );
        assert!(
            import.unsupported[2]
                .reason
                .contains("internal zero-volt sensor"),
            "{:?}",
            import.unsupported
        );
        assert!(
            import.unsupported[3]
                .reason
                .contains("internal zero-volt sensor"),
            "{:?}",
            import.unsupported
        );
    }

    #[test]
    fn controlled_voltage_source_chips_map_linear_differential_expressions() {
        let text = include_str!("../../../tests/fixtures/20-controlled-voltage-source-records.txt");
        let import = parse_falstad_text(text).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let vcvs = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vcvs")
            .unwrap();
        let vccs = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vccs")
            .unwrap();
        assert_eq!(vcvs.params.get("gain"), Some(&0.1));
        assert_eq!(vcvs.params.get("offset_v"), Some(&2.0));
        assert_eq!(vccs.params.get("gain"), Some(&-0.1));
        assert_eq!(vccs.params.get("offset_a"), Some(&-0.02));
        assert_eq!(vcvs.nodes.len(), 4);
        assert_eq!(vccs.nodes.len(), 4);
    }

    #[test]
    fn controlled_voltage_source_chips_map_independent_affine_inputs() {
        let text = "$ 1 5e-6 10 63 10 62\n212 100 100 164 100 0 3 2*a+3*b+4*c+1\n213 200 100 264 100 0 2 -.004*a-.007*b+.002\n212 300 100 364 100 0 8 a+b+c+d+e+f+g+h\n";
        let import = parse_falstad_text(text).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let vcvs = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vcvs")
            .unwrap();
        assert_eq!(vcvs.params["gain"], 2.0);
        assert_eq!(vcvs.params["input_b_trim"], 5.0);
        assert_eq!(vcvs.params["input_count"], 3.0);
        assert_eq!(vcvs.params["input_c_gain"], 4.0);
        assert_eq!(vcvs.nodes.len(), 5);
        let eight_input = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vcvs" && element.params["input_count"] == 8.0)
            .unwrap();
        assert_eq!(eight_input.nodes.len(), 10);
        assert_eq!(eight_input.params["input_h_gain"], 1.0);
        assert_eq!(vcvs.params["offset_v"], 1.0);
        let vccs = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "vccs")
            .unwrap();
        assert_eq!(vccs.params["gain"], 0.004);
        assert_eq!(vccs.params["input_b_trim"], 0.011);
        assert_eq!(vccs.params["offset_a"], -0.002);
    }

    #[test]
    fn controlled_voltage_chips_preserve_circuitjs_flip_flags_and_pin_order() {
        let text = "$ 1 5e-6 10 63 10 62\n212 100 100 164 100 1024 2 .1*(a-b)\n212 300 100 364 100 2048 2 .1*(a-b)\n212 500 100 564 100 4096 2 .1*(a-b)\n";
        let imported = parse_falstad_text(text).unwrap();
        assert!(
            imported.unsupported.is_empty(),
            "{:?}",
            imported.unsupported
        );
        let expected = [
            (1024, [(100, 100), (100, 132), (196, 100), (196, 132)]),
            (2048, [(396, 132), (396, 100), (300, 132), (300, 100)]),
            (4096, [(532, 164), (564, 164), (532, 68), (564, 68)]),
        ];
        for (flags, nodes) in expected {
            let element = imported
                .document
                .elements
                .iter()
                .find(|element| element.geometry.as_ref().unwrap().flags == flags)
                .unwrap();
            assert_eq!(crate::import_common::post_points(element).unwrap(), nodes);
            let exported = export_falstad_text(&CircuitDocument {
                elements: vec![element.clone()],
                ..CircuitDocument::default()
            });
            assert!(
                exported.skipped.is_empty(),
                "{flags}: {:?}",
                exported.skipped
            );
            let reimported = parse_falstad_text(&exported.text).unwrap();
            assert_eq!(
                crate::import_common::post_points(&reimported.document.elements[0]).unwrap(),
                nodes
            );
            assert_eq!(
                reimported.document.elements[0]
                    .geometry
                    .as_ref()
                    .unwrap()
                    .flags,
                flags
            );
        }
    }

    #[test]
    fn spice_style_controlled_current_chips_link_their_sensed_voltage_source() {
        let text =
            include_str!("../../../tests/fixtures/20-controlled-current-source-circuits.txt");
        let import = parse_falstad_text(text).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        for kind in ["ccvs", "cccs"] {
            let element = import
                .document
                .elements
                .iter()
                .find(|element| element.kind == kind)
                .unwrap();
            let control_id = element
                .control_element_id
                .as_deref()
                .expect("source link should be imported");
            let source = import
                .document
                .elements
                .iter()
                .find(|candidate| candidate.id == control_id)
                .unwrap();
            assert_eq!(source.kind, "voltage_source");
            let expected_gain = if kind == "ccvs" { 2.0 } else { -2.0 };
            assert_eq!(element.params.get("gain"), Some(&expected_gain));
        }
    }

    #[test]
    fn custom_bjt_model_definition_maps_supported_parameters() {
        let text = "$ 1 5e-6 10 63 10 50\n32 custom\\sBJT 0 2e-14 0 0 1.5 0 0 2 1.2 1.4 0 0 1\nt 100 100 200 100 0 1 0 0 180 custom\\sBJT\n";
        let import = parse_falstad_text(text).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let bjt = import
            .document
            .elements
            .iter()
            .find(|element| element.kind == "bjt")
            .unwrap();
        assert_eq!(bjt.params.get("is_a"), Some(&2e-14));
        assert_eq!(bjt.params.get("emission"), Some(&1.2));
        assert_eq!(bjt.params.get("beta"), Some(&180.0));
        assert!(import
            .warnings
            .iter()
            .any(|warning| warning.contains("reverse gain")));
    }

    #[test]
    fn parses_elements_and_merges_nodes() {
        let import = parse_falstad_text(DIVIDER).unwrap();
        let doc = &import.document;
        assert_eq!(doc.elements.len(), 5); // v + w + r + r + w
        let source = doc
            .elements
            .iter()
            .find(|e| e.kind == "voltage_source")
            .unwrap();
        assert_eq!(source.params.get("voltage_v"), Some(&10.0));
        let resistors: Vec<_> = doc
            .elements
            .iter()
            .filter(|e| e.kind == "resistor")
            .collect();
        assert_eq!(resistors.len(), 2);
        assert_eq!(resistors[0].params.get("resistance_ohm"), Some(&10000.0));
        // The first resistor's first node must equal the first wire's second node (240,48).
        let first_wire = doc.elements.iter().find(|e| e.kind == "wire").unwrap();
        assert_eq!(resistors[0].nodes[0], first_wire.nodes[1]);
        // The first resistor's second node must equal the second resistor's first node.
        assert_eq!(resistors[0].nodes[1], resistors[1].nodes[0]);
    }

    #[test]
    fn imports_tapped_custom_transformers_and_transmission_lines() {
        let dump = concat!(
            "$ 0 5.0E-6 10 63 10.0 62\n",
            "169 0 0 100 0 0 0.01 2 0 0 0 0.999\n",
            "406 0 0 100 0 2 0.02 0.98 1\\p1:1 3 0 0 0\n",
            "171 0 0 100 0 0 0.001 75 32 0\n",
        );
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.document.elements.len(), 3);

        let tapped = &import.document.elements[0];
        assert_eq!(tapped.kind, "tapped_transformer");
        assert_eq!(tapped.nodes.len(), 5);
        assert_eq!(tapped.params.get("turns_ratio"), Some(&2.0));

        let custom = &import.document.elements[1];
        assert_eq!(custom.kind, "custom_transformer");
        assert_eq!(custom.nodes.len(), 5);
        assert_eq!(custom.winding_description.as_deref(), Some("1+1:1"));
        assert_eq!(custom.params.get("backward_euler"), Some(&1.0));

        let line = &import.document.elements[2];
        assert_eq!(line.kind, "transmission_line");
        assert_eq!(line.nodes.len(), 4);
        assert_eq!(line.params.get("delay_s"), Some(&1e-3));
        assert_eq!(line.params.get("width"), Some(&32.0));
    }

    #[test]
    fn delayed_buffer_text_import_export_preserves_timing_and_logic_levels() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n422 100 100 180 100 0 0.002 1.8 3.3\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let buffer = &import.document.elements[0];
        assert_eq!(buffer.kind, "delay_buffer");
        assert_eq!(buffer.nodes.len(), 2);
        assert_eq!(buffer.params.get("delay_s"), Some(&0.002));
        assert_eq!(buffer.params.get("threshold_v"), Some(&1.8));
        assert_eq!(buffer.params.get("high_voltage_v"), Some(&3.3));

        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("422 100 100 180 100 0 0.002 1.8 3.3"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].params, buffer.params);
    }

    #[test]
    fn circuitjs_optocoupler_composite_type_imports_with_default_transfer_ratio() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n407 100 100 180 100 0\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let opto = &import.document.elements[0];
        assert_eq!(opto.kind, "phototransistor_opto");
        assert_eq!(opto.nodes.len(), 4);
        assert_eq!(opto.params.get("current_transfer_ratio"), Some(&1.0));
    }

    #[test]
    fn circuitjs_ccii_text_round_trips_pin_order_and_signed_gain() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n179 100 100 196 132 0 -1\n";
        let import = parse_falstad_text(dump).unwrap();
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

        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("179 100 100 196 132 0 -1"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, ccii.nodes);
        assert_eq!(reparsed.document.elements[0].params["gain"], -1.0);
        assert_eq!(reparsed.document.elements[0].geometry, ccii.geometry);
    }

    #[test]
    fn circuitjs_analog_mux_text_round_trips_settings_and_chip_posts() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n432 100 100 196 100 0 2 20 1e10 2.5\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let mux = &import.document.elements[0];
        assert_eq!(mux.kind, "analog_mux_4to1");
        assert_eq!(mux.nodes.len(), 7);
        assert_eq!(mux.params["on_resistance_ohm"], 20.0);
        assert_eq!(mux.params["off_resistance_ohm"], 1e10);
        assert_eq!(mux.params["threshold_on_v"], 2.5);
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

        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("432 100 100 196 100 0 2 20 10000000000 2.5"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].params, mux.params);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn circuitjs_2to1_single_ended_mux_text_round_trips_select_count_and_posts() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n432 100 100 164 100 0 1 20 1e10 2.5\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let mux = &import.document.elements[0];
        assert_eq!(mux.kind, "analog_mux_2to1_single_ended");
        assert_eq!(mux.nodes.len(), 4);
        assert_eq!(
            crate::import_common::post_points(mux).unwrap(),
            vec![(100, 100), (100, 132), (164, 196), (196, 100)]
        );
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("432 100 100 164 100 0 1 20 10000000000 2.5"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, mux.kind);
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].params, mux.params);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn circuitjs_8to1_analog_mux_text_round_trips_select_count_and_posts() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n432 100 100 196 100 0 3 20 1e10 2.5\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let mux = &import.document.elements[0];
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
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("432 100 100 196 100 0 3 20 10000000000 2.5"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, "analog_mux_8to1");
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn circuitjs_16to1_analog_mux_text_round_trips_select_count_and_posts() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n432 100 100 196 100 0 4 20 1e10 2.5\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let mux = &import.document.elements[0];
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
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("432 100 100 196 100 0 4 20 10000000000 2.5"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, "analog_mux_16to1");
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn circuitjs_32to1_analog_mux_text_round_trips_select_count_and_posts() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n432 100 100 292 100 0 5 20 1e10 2.5\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let mux = &import.document.elements[0];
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
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("432 100 100 292 100 0 5 20 10000000000 2.5"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, mux.kind);
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].params, mux.params);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn circuitjs_64to1_analog_mux_text_round_trips_select_count_and_posts() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n432 100 100 324 100 0 6 20 1e10 2.5\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let mux = &import.document.elements[0];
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
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("432 100 100 324 100 0 6 20 10000000000 2.5"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].kind, mux.kind);
        assert_eq!(reparsed.document.elements[0].nodes, mux.nodes);
        assert_eq!(reparsed.document.elements[0].params, mux.params);
        assert_eq!(reparsed.document.elements[0].geometry, mux.geometry);
    }

    #[test]
    fn circuitjs_555_text_round_trips_and_ties_absent_pins() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n165 100 100 196 260 6\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let timer = &import.document.elements[0];
        assert_eq!(timer.kind, "timer_555");
        assert_eq!(timer.nodes.len(), 8);
        let geometry = timer.geometry.clone().unwrap();
        assert_eq!(geometry.flags, 6);
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("165 100 100 196 260 6"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, timer.nodes);

        let no_optional_pins =
            parse_falstad_text("$ 0 5.0E-6 10 63 10.0 62\n165 100 100 196 260 0\n").unwrap();
        let timer = &no_optional_pins.document.elements[0];
        assert_eq!(timer.nodes.len(), 8);
        assert_eq!(timer.nodes[6], timer.nodes[3]);
        assert_eq!(timer.nodes[7], "gnd");
    }

    #[test]
    fn circuitjs_monostable_text_round_trips_parameters_and_geometry() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n194 100 100 164 164 1024 true 0.025 0 5 0\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.warnings.len(), 1);
        let mono = &import.document.elements[0];
        assert_eq!(mono.kind, "monostable");
        assert_eq!(mono.nodes.len(), 3);
        assert_eq!(mono.params["retriggerable"], 1.0);
        assert_eq!(mono.params["delay_s"], 0.025);
        let posts = crate::import_common::post_points(mono).unwrap();
        assert_eq!(posts, vec![(196, 100), (100, 100), (100, 132)]);
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("194 100 100 164 164 1024 true 0.025"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, mono.nodes);
        assert_eq!(reparsed.document.elements[0].params, mono.params);
        assert_eq!(reparsed.document.elements[0].geometry, mono.geometry);
    }

    #[test]
    fn circuitjs_phase_comparator_text_round_trips_voltage_and_chip_posts() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n161 100 100 164 164 8192 12 0 0\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.warnings.len(), 2);
        assert!(import
            .warnings
            .iter()
            .any(|warning| warning.contains("finite driver")));
        let phase = &import.document.elements[0];
        assert_eq!(phase.kind, "phase_comparator");
        assert_eq!(phase.nodes.len(), 3);
        assert_eq!(phase.params["high_voltage_v"], 12.0);
        assert_eq!(
            crate::import_common::post_points(phase).unwrap(),
            vec![(100, 100), (100, 132), (196, 100)]
        );
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("161 100 100 164 164 8192 12"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, phase.nodes);
        assert_eq!(reparsed.document.elements[0].params, phase.params);
        assert_eq!(reparsed.document.elements[0].geometry, phase.geometry);
    }

    #[test]
    fn circuitjs_vco_text_round_trips_pin_order_and_geometry() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n158 100 100 132 228 0\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let vco = &import.document.elements[0];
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
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.contains("158 100 100 132 228 0"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, vco.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, vco.geometry);
    }

    #[test]
    fn circuitjs_ota_composite_text_imports_five_pins_and_hidden_rails() {
        let dump =
            "$ 0 5.0E-6 10 63 10.0 62\n402 512 528 624 528 0 0_0_40_-9_0_0_0.5 0_0_40_12_0_0_0.5\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert!(import
            .warnings
            .iter()
            .any(|warning| warning.contains("transistor-level behavior is approximated")));
        let ota = &import.document.elements[0];
        assert_eq!(ota.kind, "ota_circuitjs");
        assert_eq!(ota.nodes.len(), 5);
        assert_eq!(ota.params["positive_supply_v"], 12.0);
        assert_eq!(ota.params["negative_supply_v"], -9.0);
        assert_eq!(
            crate::import_common::post_points(ota).unwrap(),
            vec![(512, 496), (512, 560), (512, 528), (608, 496), (624, 528)]
        );
    }

    #[test]
    fn circuitjs_opamp_text_round_trips_polarity_gain_and_limits() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\na 100 100 300 100 8 12 -9 1000000 0 0 50000\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let opamp = &import.document.elements[0];
        assert_eq!(opamp.kind, "opamp");
        assert_eq!(opamp.nodes.len(), 3);
        assert_eq!(opamp.params["output_max_v"], 12.0);
        assert_eq!(opamp.params["output_min_v"], -9.0);
        assert_eq!(opamp.params["open_loop_gain"], 50_000.0);
        let geometry = opamp.geometry.clone().unwrap();
        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported
            .text
            .contains("a 100 100 300 100 8 12 -9 1000000 0 0 50000"));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
        assert_eq!(reparsed.document.elements[0].nodes, opamp.nodes);
        assert_eq!(reparsed.document.elements[0].geometry, Some(geometry));
        assert_eq!(
            reparsed.document.elements[0].params["open_loop_gain"],
            50_000.0
        );

        let swapped = parse_falstad_text(
            "$ 0 5.0E-6 10 63 10.0 62\na 100 100 300 100 9 15 -15 1000000 0 0 100000\n",
        )
        .unwrap();
        assert_ne!(
            crate::import_common::post_points(&swapped.document.elements[0]).unwrap(),
            crate::import_common::post_points(opamp).unwrap()
        );
    }

    #[test]
    fn circuitjs_real_opamp_text_imports_lm741_as_powered_model() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n409 304 368 432 368 0 0.6 -0.4699796291480016\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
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
            let import = parse_falstad_text(&format!(
                "$ 0 5.0E-6 10 63 10.0 62\n409 304 368 432 368 0 0.55 0 0.02 {model_type}\n"
            ))
            .unwrap();
            assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
            assert!(import
                .warnings
                .iter()
                .any(|warning| warning.contains(model_name)));
            assert_eq!(import.document.elements[0].kind, "opamp_powered");
            assert_eq!(import.document.elements[0].nodes.len(), 5);
            assert_eq!(
                import.document.elements[0].params["output_current_limit_a"],
                0.02
            );
        }

        let invalid_model =
            parse_falstad_text("$ 0 5.0E-6 10 63 10.0 62\n409 304 368 432 368 0 0.6 0 0.0231 3\n")
                .unwrap();
        assert_eq!(invalid_model.unsupported.len(), 1);
        assert!(invalid_model.unsupported[0]
            .reason
            .contains("model type must be"));
    }

    #[test]
    fn transmission_line_import_warns_when_loss_is_ignored() {
        let dump = "$ 0 5.0E-6 10 63 10.0 62\n171 0 0 100 0 0 0.001 75 32 5\n";
        let import = parse_falstad_text(dump).unwrap();
        assert!(import.unsupported.is_empty());
        assert!(import
            .warnings
            .iter()
            .any(|warning| warning.contains("transmission-line losses are not imported")));
    }

    #[test]
    fn ground_post_merges_with_component_endpoints() {
        for lines in [
            "g 112 368 112 368 0\nv 112 368 112 48 0 0 0 40.0 10.0 0.0\nw 112 368 240 368 0\n",
            "v 112 368 112 48 0 0 0 40.0 10.0 0.0\nw 112 368 240 368 0\ng 112 368 112 368 0\n",
        ] {
            let text = format!("$ 1 5.0E-6 10 63 10.0 62\n{lines}");
            let import = parse_falstad_text(&text).expect("ground dump must import");
            let source = import
                .document
                .elements
                .iter()
                .find(|e| e.kind == "voltage_source")
                .unwrap();
            let wire = import
                .document
                .elements
                .iter()
                .find(|e| e.kind == "wire")
                .unwrap();
            assert_eq!(source.nodes[0], "gnd");
            assert_eq!(wire.nodes[0], "gnd");
        }
    }

    #[test]
    fn imports_ac_voltage_source_records() {
        let text = "$ 1 5.0E-6 10 63 10.0 62\n".to_string() + &"\n".repeat(0);
        let text = format!("{text}v 112 368 112 48 0 1 100 5.0 1.0 1.5708 0.5\n");
        let import = parse_falstad_text(&text).unwrap();
        let source = &import.document.elements[0];
        assert_eq!(source.kind, "sine_source");
        assert_eq!(source.params.get("amplitude_v"), Some(&5.0));
        assert_eq!(source.params.get("frequency_hz"), Some(&100.0));
        assert_eq!(source.params.get("bias_v"), Some(&1.0));
        assert_eq!(source.params.get("phase_rad"), Some(&1.5708));

        let text = format!("{text}v 112 368 112 48 0 2 10 3.0 2.0 0.0 0.25\n");
        let import = parse_falstad_text(&text).unwrap();
        let source = &import.document.elements[1];
        assert_eq!(source.kind, "square_source");
        assert_eq!(source.params.get("duty_cycle"), Some(&0.25));
        assert_eq!(source.params.get("bias_v"), Some(&2.0));

        // Old pulse dump without dutyCycle: default duty is 1/(2*pi).
        let text = format!("{text}v 112 368 112 48 0 5 1000 2.0 0.0 0.0\n");
        let import = parse_falstad_text(&text).unwrap();
        let source = &import.document.elements[2];
        assert_eq!(source.kind, "pulse_source");
        let default_duty = 1.0 / (2.0 * std::f64::consts::PI);
        let width = source.params.get("pulse_width_s").copied().unwrap();
        assert!((width * 1000.0 - default_duty).abs() < 1e-12);

        // DC behavior stays back-compatible.
        let text = format!("{text}v 112 368 112 48 0 0 0 40.0 10.0 0.0\n");
        let import = parse_falstad_text(&text).unwrap();
        let source = &import.document.elements[3];
        assert_eq!(source.kind, "voltage_source");
        assert_eq!(source.params.get("voltage_v"), Some(&50.0));

        // Waveform 6 maps to the seeded noise source.
        let text = format!("{text}v 112 368 112 48 0 6 100 5.0 1.0 0.0\n");
        let import = parse_falstad_text(&text).unwrap();
        let noise = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "noise_source")
            .unwrap();
        assert_eq!(noise.params.get("amplitude_v"), Some(&5.0));
        assert_eq!(noise.params.get("bias_v"), Some(&1.0));
        assert_eq!(noise.params.get("noise_seed"), Some(&1.0));

        let text = format!("{text}v 112 368 112 48 0 7 100 5.0 1.0 0.0\n");
        let import = parse_falstad_text(&text).unwrap();
        assert!(import
            .unsupported
            .iter()
            .any(|record| record.reason.contains("waveform")));
    }

    #[test]
    fn imports_single_terminal_rails_and_clock_records() {
        let text = "\
$ 1 5.0E-6 10 63 10.0 62
R 0 0 0 100 0 0 1 5 0 0 0
R 100 0 100 100 1 2 100 2.5 2.5 0 0.5
172 200 0 200 100 0 7 2.5 5 0 0 0 Voltage
";
        let import = parse_falstad_text(text).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.document.elements.len(), 3);
        let rail = &import.document.elements[0];
        assert_eq!(rail.kind, "voltage_rail");
        assert_eq!(rail.nodes.len(), 1);
        assert_eq!(rail.params.get("voltage_v"), Some(&5.0));
        let clock = &import.document.elements[1];
        assert_eq!(clock.kind, "clock_source");
        assert_eq!(clock.nodes.len(), 1);
        assert_eq!(clock.params.get("frequency_hz"), Some(&100.0));
        assert_eq!(clock.params.get("bias_v"), Some(&2.5));
        let variable = &import.document.elements[2];
        assert_eq!(variable.kind, "variable_rail");
        assert_eq!(variable.nodes.len(), 1);
        assert_eq!(variable.params.get("voltage_v"), Some(&2.5));
        assert_eq!(variable.params.get("max_voltage_v"), Some(&5.0));
        assert_eq!(variable.params.get("min_voltage_v"), Some(&0.0));
    }

    #[test]
    fn imports_transformer_records_and_flags() {
        let text = "\
$ 1 5.0E-6 10 63 10.0 62
T 100 100 100 200 12 0.01 2 0.05 -0.02 0.998
";
        let import = parse_falstad_text(text).unwrap();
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

        let text = "\
$ 1 5.0E-6 10 63 10.0 62
T 100 100 100 200 0 0.01 2 0 0 1.5
";
        let import = parse_falstad_text(text).unwrap();
        assert!(import
            .unsupported
            .iter()
            .any(|record| record.reason.contains("coupling")));
    }

    #[test]
    fn reports_unsupported_scope_and_numeric_ids() {
        let text = "\
$ 1 5.0E-6 10 63 10.0
r 100 100 100 200 0 1000
403 300 300 340 300 1
";
        let import = parse_falstad_text(text).unwrap();
        assert_eq!(import.document.elements.len(), 1);
        assert_eq!(import.unsupported.len(), 1);
        assert_eq!(import.unsupported[0].type_token, "403");
    }

    #[test]
    fn relay_text_records_are_reported_as_unsupported_not_dropped() {
        let import = parse_falstad_text(include_str!(
            "../../../tests/fixtures/13-relay-text-unsupported.txt"
        ))
        .unwrap();
        assert_eq!(import.document.elements.len(), 0);
        assert_eq!(import.unsupported.len(), 3);
        assert_eq!(
            import
                .unsupported
                .iter()
                .map(|record| record.type_token.as_str())
                .collect::<Vec<_>>(),
            ["178", "425", "426"]
        );
    }

    #[test]
    fn inductor_text_record_reports_unimported_initial_and_saturation_state() {
        let import = parse_falstad_text(include_str!(
            "../../../tests/fixtures/18-inductor-state-text.txt"
        ))
        .unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.document.elements.len(), 1);
        assert_eq!(import.document.elements[0].kind, "inductor");
        assert_eq!(
            import.document.elements[0].params.get("initial_current_a"),
            Some(&0.3)
        );
        assert!(import
            .warnings
            .iter()
            .any(|warning| warning.contains("inductor saved transient state is not imported")));
    }

    #[test]
    fn polarized_capacitor_text_record_round_trips() {
        let import = parse_falstad_text(include_str!(
            "../../../tests/fixtures/15-polarized-capacitor-text.txt"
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
        assert!(import
            .warnings
            .iter()
            .any(|warning| warning.contains("saved transient voltage")));

        let exported = export_falstad_text(&import.document);
        assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
        assert!(exported.text.lines().any(|line| line.starts_with("209 ")));
        let reparsed = parse_falstad_text(&exported.text).unwrap();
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
    fn rejects_bad_options() {
        let err = parse_falstad_text("$ bogus 5.0E-6 10 63 10.0\nr 0 0 1 1 0 1000\n").unwrap_err();
        assert_eq!(err.code, "invalid_options_line");
    }

    #[test]
    fn rejects_invalid_timestep_and_range_options() {
        for header in [
            "$ 1 5.0E-6 10 63 10.0 62 NaN",
            "$ 1 5.0E-6 10 63 10.0 62 1e-3",
            "$ 1 5.0E-6 10 63 inf",
            "$ 1 NaN 10 63 10.0",
            "$ 1 0 10 63 10.0",
        ] {
            let text = format!("{header}\nr 0 0 1 1 0 1000\n");
            let err = parse_falstad_text(&text).expect_err("invalid options must be rejected");
            assert_eq!(err.code, "invalid_options_line");
        }
    }

    #[test]
    fn switch_position_mapping() {
        let text = "\
$ 0 5.0E-6 10 0 5.0
s 100 100 100 200 0 true true
";
        let import = parse_falstad_text(text).unwrap();
        let element = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "switch")
            .unwrap();
        assert_eq!(element.params.get("closed"), Some(&0.0));
    }

    #[test]
    fn bjt_imports_beta_pnp_and_computes_posts() {
        let text = "\
$ 0 5.0E-6 10 0 5.0
t 100 100 100 200 0 1 0.5 0.5 100 default
w 100 100 100 60 0
";
        let import = parse_falstad_text(text).unwrap();
        assert_eq!(import.document.elements.len(), 2);
        let bjt = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "bjt")
            .unwrap();
        assert_eq!(bjt.params.get("beta"), Some(&100.0));
        assert_eq!(bjt.params.get("pnp"), Some(&0.0));
        assert_eq!(bjt.nodes.len(), 3);
        // Wire's first endpoint equals the BJT base post; it must merge.
        let wire = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "wire")
            .unwrap();
        assert_eq!(wire.nodes[0], bjt.nodes[0]);
    }

    #[test]
    fn short_bjt_lines_are_reported_without_panicking() {
        for tail in ["", " -1"] {
            let text = format!("$ 0 5.0E-6 10 0 5.0\nt 100 100 100 200 0{tail}\n");
            let import = parse_falstad_text(&text).expect("short BJT line must not panic");
            assert!(import.document.elements.is_empty());
            assert_eq!(import.unsupported.len(), 1);
            assert_eq!(import.unsupported[0].type_token, "t");
            assert!(import.unsupported[0].reason.contains("beta"));
        }
    }

    #[test]
    fn bjt_wire_post_merges_with_collector_post() {
        // Wire whose endpoint exactly equals the collector post of the BJT.
        let text = "\
$ 0 5.0E-6 10 0 5.0
t 100 100 100 200 0 1 0.5 0.5 100 default
w 116 200 200 200 0
";
        let import = parse_falstad_text(text).unwrap();
        let bjt = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "bjt")
            .unwrap();
        let wire = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "wire")
            .unwrap();
        assert_eq!(wire.nodes[0], bjt.nodes[1]);
    }

    #[test]
    fn mosfet_imports_vt_beta_and_computes_posts() {
        let text = "\
$ 0 5.0E-6 10 0 5.0
f 100 100 100 200 0 1.5 0.02
";
        let import = parse_falstad_text(text).unwrap();
        assert_eq!(import.unsupported.len(), 0);
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.kind, "mosfet");
        assert_eq!(mosfet.params.get("vt"), Some(&1.5));
        assert_eq!(mosfet.params.get("beta"), Some(&0.02));
        assert_eq!(mosfet.params.get("pnp"), Some(&0.0));
        assert_eq!(mosfet.nodes.len(), 3);
    }

    #[test]
    fn mosfet_body_diode_and_terminal_are_imported() {
        let text = "\
$ 0 5.0E-6 10 0 5.0
f 100 100 100 200 32 1.5 0.02
";
        let import = parse_falstad_text(text).unwrap();
        assert_eq!(import.unsupported.len(), 0);
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.kind, "mosfet");
        assert_eq!(mosfet.params.get("body_diode"), Some(&1.0));

        let text = "\
$ 0 5.0E-6 10 0 5.0
g 100 200 100 200 0
f 100 100 100 200 96 1.5 0.02
";
        let import = parse_falstad_text(text).unwrap();
        let mosfet = import
            .document
            .elements
            .iter()
            .find(|e| e.kind == "mosfet_body")
            .unwrap();
        assert_eq!(mosfet.nodes.len(), 4);
        assert_eq!(mosfet.nodes[3], "gnd");
        assert_eq!(mosfet.params.get("body_diode"), Some(&1.0));
    }

    #[test]
    fn mosfet_pnp_uses_flags_and_flip_flag_affects_geometry() {
        let text = "\
$ 0 5.0E-6 10 0 5.0
f 100 100 100 200 9 1.5 0.02
";
        // Flag bit 1 = PNP, bit 8 = flip (total 9).
        let import = parse_falstad_text(text).unwrap();
        assert_eq!(import.unsupported.len(), 0);
        let mosfet = &import.document.elements[0];
        assert_eq!(mosfet.params.get("pnp"), Some(&1.0));
    }

    #[test]
    fn current_source_imports_voltage_limit() {
        let text = "\
$ 0 5.0E-6 10 0 5.0
i 100 100 100 200 0 0.001 5.0
";
        let import = parse_falstad_text(text).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        let source = &import.document.elements[0];
        assert_eq!(source.kind, "current_source");
        assert_eq!(source.params.get("current_a"), Some(&0.001));
        assert_eq!(source.params.get("max_voltage_v"), Some(&5.0));
    }

    #[test]
    fn imports_modulated_noise_and_rail_sources() {
        let text = "\
$ 1 5.0E-6 10 63 10.0 62
200 100 0 100 100 0 1000 40 5
201 200 0 200 100 0 800 40 5 200
R 300 0 300 100 0 6 1 5 1 0 0.5
n 400 0 400 100 0 6 1 5 1 13 0.5
";
        let import = parse_falstad_text(text).unwrap();
        assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
        assert_eq!(import.document.elements.len(), 4);
        let am = &import.document.elements[0];
        assert_eq!(am.kind, "am_source");
        assert_eq!(am.params.get("carrier_frequency_hz"), Some(&1000.0));
        assert_eq!(am.params.get("signal_frequency_hz"), Some(&40.0));
        assert_eq!(am.params.get("amplitude_v"), Some(&5.0));
        let fm = &import.document.elements[1];
        assert_eq!(fm.kind, "fm_source");
        assert_eq!(fm.params.get("deviation_hz"), Some(&200.0));
        let rail_noise = &import.document.elements[2];
        assert_eq!(rail_noise.kind, "noise_source");
        assert_eq!(rail_noise.params.get("amplitude_v"), Some(&5.0));
        assert_eq!(rail_noise.params.get("bias_v"), Some(&1.0));
        assert_eq!(rail_noise.params.get("noise_seed"), Some(&1.0));
        let old_noise = &import.document.elements[3];
        assert_eq!(old_noise.kind, "noise_source");
        assert_eq!(old_noise.params.get("noise_seed"), Some(&13.0));
    }

    #[test]
    fn inductor_imports_inductance_and_warns() {
        let text = "\
$ 0 5.0E-6 10 0 5.0
l 100 100 100 200 0 1.0e-3 0.0 0.0 0.0
";
        let import = parse_falstad_text(text).unwrap();
        assert_eq!(import.document.elements.len(), 1);
        assert_eq!(
            import.document.elements[0].params.get("inductance_h"),
            Some(&0.001)
        );
        assert!(!import.warnings.is_empty());
    }

    #[test]
    fn zero_length_two_terminal_elements_are_reported() {
        let text = "$ 0 5.0E-6 10 0 5.0\nr 100 100 100 100 0 1000\n";
        let import = parse_falstad_text(text).expect("zero-length element must not be imported");
        assert!(import.document.elements.is_empty());
        assert_eq!(import.unsupported.len(), 1);
        assert!(import.unsupported[0].reason.contains("zero-length"));
    }

    #[test]
    fn out_of_range_coordinates_are_reported() {
        let text = "$ 0 5.0E-6 10 0 5.0\nt 0 0 10000000000 0 0 1 0.5 0.5 100 default\n";
        let import = parse_falstad_text(text).expect("out-of-range geometry must not panic");
        assert!(import.document.elements.is_empty());
        assert_eq!(import.unsupported.len(), 1);
        assert!(import.unsupported[0].reason.contains("coordinate"));
    }

    #[test]
    fn rejects_oversized_text() {
        let text = format!("r 0 0 1 1 0 1000\n{}", "x".repeat(MAX_TEXT_BYTES));
        assert!(parse_falstad_text(&text).is_err());
    }

    #[test]
    fn rejects_structurally_broken_element_line() {
        let text = "r not_a_number 0 1 1 0 1000\n";
        let err = parse_falstad_text(text).unwrap_err();
        assert_eq!(err.code, "malformed_line");
    }
}
