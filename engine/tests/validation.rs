use std::fs;
use std::path::Path;

use electrow_engine::circuit_doc;
use electrow_engine::falstad;
use electrow_engine::json::{self, Value};
use electrow_engine::solver::{Circuit, Diagnostic, Operation};

fn fixture(name: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("tests/fixtures")
        .join(name);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    json::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn number(value: &Value) -> f64 {
    value
        .as_f64()
        .unwrap_or_else(|| panic!("expected a number, got {value:?}"))
}

fn text(value: &Value) -> &str {
    value
        .as_str()
        .unwrap_or_else(|| panic!("expected a string, got {value:?}"))
}

fn build_circuit(document: &Value) -> Circuit {
    let parsed = circuit_doc::parse_document(&document.to_json())
        .unwrap_or_else(|diagnostics| panic!("invalid fixture document: {diagnostics:?}"));
    let (operations, params) = circuit_doc::document_operations(&parsed);
    let mut circuit = Circuit::new();
    circuit.apply_operations(operations).unwrap();
    for (element_id, values) in params {
        for (key, value) in values {
            circuit.set_parameter(&element_id, &key, value).unwrap();
        }
    }
    circuit
}

fn build_circuit_from_doc(document: &electrow_engine::circuit_doc::CircuitDocument) -> Circuit {
    let (operations, params) = circuit_doc::document_operations(document);
    let mut circuit = Circuit::new();
    circuit.apply_operations(operations).unwrap();
    for (element_id, values) in params {
        for (key, value) in values {
            circuit.set_parameter(&element_id, &key, value).unwrap();
        }
    }
    for element in &document.elements {
        if let Some(control_id) = &element.control_element_id {
            circuit
                .set_control_element_id(&element.id, control_id.clone())
                .unwrap();
        }
    }
    circuit
}

fn node_voltage(circuit: &Circuit, id: &str) -> f64 {
    circuit
        .node_voltages()
        .into_iter()
        .find(|(node, _)| node == id)
        .map(|(_, voltage)| voltage)
        .unwrap_or_else(|| panic!("missing node {id}"))
}

fn actual_for(circuit: &Circuit, check: &Value) -> f64 {
    let id = text(check.get("id").expect("check needs an id"));
    if circuit.node_voltages().iter().any(|(node, _)| node == id) {
        return node_voltage(circuit, id);
    }
    if let Some(quantity) = check.get("quantity").and_then(Value::as_str) {
        return circuit
            .measurement(id, quantity)
            .expect("missing measurement");
    }
    circuit
        .measurement(id, "current")
        .or_else(|| circuit.measurement(id, "voltage"))
        .expect("missing measurement")
}

fn assert_close(actual: f64, expected: f64, atol: f64, rtol: f64, context: &str) {
    let limit = atol + rtol * expected.abs();
    assert!(
        (actual - expected).abs() <= limit,
        "{context}: actual {actual}, expected {expected}, tolerance {limit}"
    );
}

fn kcl_residual(circuit: &Circuit, node: &str) -> f64 {
    let voltages: std::collections::HashMap<String, f64> =
        circuit.node_voltages().into_iter().collect();
    let at = *voltages.get(node).unwrap_or(&0.0);
    let mut sum = 0.0;
    for element in &circuit.elements {
        if element.kind != "resistor" || element.nodes.len() != 2 {
            continue;
        }
        let resistance = element.params["resistance_ohm"];
        if element.nodes[0] == node {
            sum += (at - voltages.get(&element.nodes[1]).copied().unwrap_or(0.0)) / resistance;
        }
        if element.nodes[1] == node {
            sum += (at - voltages.get(&element.nodes[0]).copied().unwrap_or(0.0)) / resistance;
        }
    }
    sum
}

fn run_fixture(name: &str) {
    let fixture = fixture(name);
    let circuit_value = fixture.get("circuit").unwrap_or(&fixture);
    let mut circuit = build_circuit(circuit_value);
    let settings = fixture.get("settings").unwrap();
    let dt = number(settings.get("dt_s").unwrap());
    let steps = number(settings.get("steps").unwrap()) as u64;
    let checks = fixture.get("checks").and_then(Value::as_array).unwrap();

    let mut peaks: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let track_peaks = checks
        .iter()
        .any(|check| check.get("type").and_then(Value::as_str) == Some("peak"));
    if track_peaks {
        for _ in 0..steps {
            let outcome = circuit.step(dt, 1);
            assert!(
                !outcome.failed,
                "{name}: step failed: {:?}",
                outcome.diagnostics
            );
            for check in checks
                .iter()
                .filter(|check| check.get("type").and_then(Value::as_str) == Some("peak"))
            {
                let id = text(check.get("id").unwrap());
                let value = node_voltage(&circuit, id);
                peaks
                    .entry(id.to_string())
                    .and_modify(|peak| *peak = peak.max(value))
                    .or_insert(value);
            }
        }
    } else {
        let outcome = circuit.step(dt, steps);
        assert!(
            !outcome.failed,
            "{name}: step failed: {:?}",
            outcome.diagnostics
        );
    }

    for check in checks {
        match text(check.get("type").unwrap()) {
            "node" | "current" => {
                let actual = actual_for(&circuit, check);
                let expected = number(check.get("expected").unwrap());
                let atol = check.get("atol").map(number).unwrap_or(1e-9);
                let rtol = check.get("rtol").map(number).unwrap_or(0.0);
                assert_close(
                    actual,
                    expected,
                    atol,
                    rtol,
                    &format!("{name}/{}", text(check.get("id").unwrap())),
                );
            }
            "range" => {
                let actual = actual_for(&circuit, check);
                let low = number(check.get("min").unwrap());
                let high = number(check.get("max").unwrap());
                assert!(
                    (low..=high).contains(&actual),
                    "{name}: {actual} outside [{low}, {high}]"
                );
            }
            "min" => {
                let actual = actual_for(&circuit, check);
                assert!(
                    actual >= number(check.get("value").unwrap()),
                    "{name}: {actual} below minimum"
                );
            }
            "peak" => {
                let id = text(check.get("id").unwrap());
                let low = number(check.get("min").unwrap());
                let high = number(check.get("max").unwrap());
                let peak = peaks
                    .get(id)
                    .copied()
                    .unwrap_or_else(|| node_voltage(&circuit, id));
                assert!(
                    (low..=high).contains(&peak),
                    "{name}: peak {peak} outside [{low}, {high}]"
                );
            }
            "element_count" => {
                let actual = circuit.elements.len() as f64;
                assert_eq!(
                    actual,
                    number(check.get("expected").unwrap()),
                    "{name}: element count"
                );
            }
            other => panic!("{name}: unknown check type {other}"),
        }
    }

    if let Some(kcls) = fixture.get("kcl").and_then(Value::as_array) {
        for entry in kcls {
            let node = text(entry.get("node").unwrap());
            let atol = number(entry.get("atol").unwrap());
            let residual = kcl_residual(&circuit, node);
            assert!(
                residual.abs() <= atol,
                "{name}: KCL residual {residual} at {node}"
            );
        }
    }
}

#[test]
fn divider_dc_fixture() {
    run_fixture("01-divider-dc.json");
}

#[test]
fn rc_step_fixture() {
    run_fixture("02-rc-step.json");
}

#[test]
fn rl_step_fixture() {
    run_fixture("03-rl-step.json");
}

#[test]
fn rlc_settling_fixture() {
    run_fixture("04-rlc-settling.json");
}

#[test]
fn diode_forward_fixture() {
    run_fixture("05-diode-forward.json");
}

#[test]
fn bjt_switching_fixture() {
    run_fixture("06-bjt-switching.json");
}

#[test]
fn mosfet_linear_fixture() {
    run_fixture("07-mosfet-linear.json");
}

#[test]
fn vactrol_fixture() {
    run_fixture("10-vactrol.json");
}

#[test]
fn zener_breakdown_fixture() {
    run_fixture("11-zener-breakdown.json");
}

#[test]
fn led_forward_fixture() {
    run_fixture("12-led-forward.json");
}

#[test]
fn diac_breakover_fixtures() {
    for name in [
        "19-diac-positive-breakover.json",
        "19-diac-negative-breakover.json",
    ] {
        run_fixture(name);
    }
}

#[test]
fn triac_trigger_fixtures() {
    for name in [
        "19-triac-positive-trigger.json",
        "19-triac-negative-trigger.json",
    ] {
        run_fixture(name);
    }
}

#[test]
fn varactor_reverse_bias_fixtures() {
    for name in ["19-varactor-reverse-1v.json", "19-varactor-reverse-5v.json"] {
        run_fixture(name);
    }
}

#[test]
fn unijunction_operating_region_fixtures() {
    for name in ["19-unijunction-blocking.json", "19-unijunction-valley.json"] {
        run_fixture(name);
    }
}

#[test]
fn triode_operating_region_fixtures() {
    for name in ["19-triode-cutoff.json", "19-triode-conduction.json"] {
        run_fixture(name);
    }
}

#[test]
fn falstad_import_fixtures() {
    for name in ["08-falstad-divider.json", "09-unsupported-import.json"] {
        let fixture = fixture(name);
        let dump = text(fixture.get("dump").unwrap());
        let import = falstad::parse_falstad_text(dump).unwrap();
        for check in fixture.get("checks").and_then(Value::as_array).unwrap() {
            match text(check.get("type").unwrap()) {
                "element_count" => assert_eq!(
                    import.document.elements.len() as f64,
                    number(check.get("expected").unwrap()),
                    "{name}: element count"
                ),
                "unsupported_count" => assert_eq!(
                    import.unsupported.len() as f64,
                    number(check.get("expected").unwrap()),
                    "{name}: unsupported count"
                ),
                "unsupported_token" => assert!(import
                    .unsupported
                    .iter()
                    .any(|record| record.type_token == text(check.get("expected").unwrap()))),
                "node_shared" => {
                    let a = import
                        .document
                        .elements
                        .iter()
                        .find(|element| element.id == text(check.get("a").unwrap()))
                        .unwrap();
                    let b = import
                        .document
                        .elements
                        .iter()
                        .find(|element| element.id == text(check.get("b").unwrap()))
                        .unwrap();
                    let a_index = number(check.get("a_index").unwrap()) as usize;
                    let b_index = number(check.get("b_index").unwrap()) as usize;
                    assert_eq!(a.nodes[a_index], b.nodes[b_index], "{name}: shared node");
                }
                other => panic!("{name}: unknown check {other}"),
            }
        }
    }
}

#[test]
fn falstad_controlled_voltage_chips_preserve_differential_gain_and_polarity() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("tests/fixtures/20-controlled-voltage-source-circuits.txt");
    let dump = fs::read_to_string(path).unwrap();
    let import = falstad::parse_falstad_text(&dump).unwrap();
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
    let vcvs_out = (vcvs.nodes[0].clone(), vcvs.nodes[1].clone());
    let vccs_out = (vccs.nodes[0].clone(), vccs.nodes[1].clone());
    let mut circuit = build_circuit_from_doc(&import.document);
    let outcome = circuit.step(1e-6, 1);
    assert!(!outcome.failed, "{:?}", outcome.diagnostics);
    assert_close(
        node_voltage(&circuit, &vcvs_out.0) - node_voltage(&circuit, &vcvs_out.1),
        0.2,
        1e-8,
        1e-8,
        "imported VCVS output",
    );
    assert_close(
        node_voltage(&circuit, &vccs_out.0) - node_voltage(&circuit, &vccs_out.1),
        2.0,
        1e-8,
        1e-8,
        "imported VCCS output polarity",
    );
}

#[test]
fn falstad_controlled_current_chips_preserve_source_links_and_signed_gain() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("tests/fixtures/20-controlled-current-source-circuits.txt");
    let dump = fs::read_to_string(path).unwrap();
    let import = falstad::parse_falstad_text(&dump).unwrap();
    assert!(import.unsupported.is_empty(), "{:?}", import.unsupported);
    let ccvs = import
        .document
        .elements
        .iter()
        .find(|element| element.kind == "ccvs")
        .unwrap();
    let cccs = import
        .document
        .elements
        .iter()
        .find(|element| element.kind == "cccs")
        .unwrap();
    let ccvs_nodes = (ccvs.nodes[0].clone(), ccvs.nodes[1].clone());
    let cccs_nodes = (cccs.nodes[0].clone(), cccs.nodes[1].clone());
    let mut circuit = build_circuit_from_doc(&import.document);
    let outcome = circuit.step(1e-6, 1);
    assert!(!outcome.failed, "{:?}", outcome.diagnostics);
    // Both controlling sources deliver 2 mA from their negative terminal
    // toward their positive terminal through the selected input orientation.
    assert_close(
        node_voltage(&circuit, &ccvs_nodes.0) - node_voltage(&circuit, &ccvs_nodes.1),
        -0.004,
        1e-8,
        1e-8,
        "imported CCVS output",
    );
    assert_close(
        node_voltage(&circuit, &cccs_nodes.0) - node_voltage(&circuit, &cccs_nodes.1),
        -4.0,
        1e-8,
        1e-8,
        "imported CCCS output polarity",
    );
}

#[test]
fn diode_family_imports_named_models_and_legacy_forward_drop() {
    let dump = concat!(
        "$ 1 5.0E-6 10 63 10.0 62\n",
        "d 100 100 200 100 2 1N5711\n",
        "d 100 200 200 200 1 0.7\n",
        "162 100 300 200 300 2 default-led 1 0 0 0.01\n",
        "z 100 400 200 400 1 0.805904783 5.6\n",
    );
    let import = falstad::parse_falstad_text(dump).unwrap();
    assert!(
        import.unsupported.is_empty(),
        "unexpected unsupported: {:?}",
        import.unsupported
    );
    let kinds: Vec<&str> = import
        .document
        .elements
        .iter()
        .map(|element| element.kind.as_str())
        .collect();
    assert_eq!(kinds, ["diode", "diode", "led", "zener"]);

    let named = &import.document.elements[0];
    assert!((named.params["is_a"] - 315e-9).abs() < 1e-15);
    assert!((named.params["emission"] - 2.03).abs() < 1e-9);

    let legacy = &import.document.elements[1];
    assert!(
        legacy.params["is_a"] > 1e-12,
        "forward drop should map to a saturation current"
    );

    let led = &import.document.elements[2];
    assert!((led.params["is_a"] - 93.2e-12).abs() < 1e-16);
    assert!((led.params["emission"] - 3.73).abs() < 1e-9);
    assert_eq!(led.params["color_r"], 1.0);
    assert_eq!(led.params["color_g"], 0.0);
    assert_eq!(led.params["color_b"], 0.0);
    assert_eq!(led.params["max_brightness_current_a"], 0.01);

    let zener = &import.document.elements[3];
    assert!((zener.params["breakdown_v"] - 5.6).abs() < 1e-9);
    assert!(zener.params["is_a"] > 1e-12);
    assert!(import
        .warnings
        .iter()
        .any(|warning| warning.contains("forward drop")));
    assert!(!import
        .warnings
        .iter()
        .any(|warning| warning.contains("LED color")));
}

#[test]
fn named_diode_presets_import_reference_series_resistance() {
    let dump = concat!(
        "$ 0 5.0E-6 10 63 10.0 62\n",
        "d 0 0 32 0 2 1N5712\n",
        "d 0 32 32 32 2 BAT85\n",
        "d 0 64 32 64 2 1N4004\n",
        "d 0 96 32 96 2 1N4148\n",
    );
    let imported = falstad::parse_falstad_text(dump).unwrap();
    assert!(
        imported.unsupported.is_empty(),
        "{:?}",
        imported.unsupported
    );
    for (element, expected) in imported
        .document
        .elements
        .iter()
        .zip([12.0, 2.326, 0.0286, 0.6458])
    {
        assert_eq!(element.kind, "diode");
        assert!((element.params["series_resistance_ohm"] - expected).abs() < 1e-12);
    }
}

#[test]
fn custom_diode_models_import_and_round_trip_as_editable_parameters() {
    let text = include_str!("../../tests/fixtures/19-custom-diode-text.txt");
    let xml = include_str!("../../tests/fixtures/19-custom-diode-xml.xml");
    let imported_text = falstad::parse_falstad_text(text).unwrap();
    let imported_xml = electrow_engine::xml_import::parse_xml_import(xml).unwrap();

    let cases = [
        (
            "text",
            imported_text.document,
            imported_text.unsupported,
            imported_text.warnings,
        ),
        (
            "xml",
            imported_xml.document,
            imported_xml.unsupported,
            imported_xml.warnings,
        ),
    ];
    for (format, mut document, unsupported, warnings) in cases {
        assert!(unsupported.is_empty(), "{format}: {unsupported:?}");
        assert!(warnings.iter().any(|warning| warning.contains("UI flags")));
        assert!(warnings
            .iter()
            .any(|warning| warning.contains("forward-current hint")));
        document.circuit_id = "custom-diode-models".to_string();
        assert_eq!(document.elements.len(), 3);
        for element in &document.elements {
            assert!((element.params["is_a"] - 1e-12).abs() < 1e-24);
            assert_eq!(element.params["series_resistance_ohm"], 5.0);
            assert_eq!(element.params["emission"], 1.5);
            assert_eq!(element.params["breakdown_v"], 6.2);
        }
        let led = document
            .elements
            .iter()
            .find(|element| element.kind == "led")
            .unwrap();
        assert_eq!(led.params["color_g"], 1.0);
        assert_eq!(led.params["max_brightness_current_a"], 0.02);

        let native = circuit_doc::document_to_json(&document).to_json();
        let reopened = circuit_doc::parse_document(&native).unwrap();
        assert_eq!(
            reopened, document,
            "{format}: native model parameters persist"
        );

        let exported = if format == "text" {
            let result = falstad::export_falstad_text(&reopened);
            assert!(result.skipped.is_empty(), "{format}: {:?}", result.skipped);
            let round_trip = falstad::parse_falstad_text(&result.text).unwrap();
            assert!(
                round_trip.unsupported.is_empty(),
                "{format}: {:?}",
                round_trip.unsupported
            );
            round_trip.document
        } else {
            let result = electrow_engine::xml_export::export_xml(&reopened);
            assert!(result.skipped.is_empty(), "{format}: {:?}", result.skipped);
            let round_trip = electrow_engine::xml_import::parse_xml_import(&result.text).unwrap();
            assert!(
                round_trip.unsupported.is_empty(),
                "{format}: {:?}",
                round_trip.unsupported
            );
            round_trip.document
        };
        for element in exported
            .elements
            .iter()
            .filter(|element| element.kind != "ground")
        {
            assert_eq!(element.params["series_resistance_ohm"], 5.0);
            assert_eq!(element.params["breakdown_v"], 6.2);
        }
    }
}

#[test]
fn custom_bjt_model_imports_supported_parameters_and_reports_reduced_physics() {
    let text = include_str!("../../tests/fixtures/19-custom-bjt-text.txt");
    let xml = r#"<circuit f="0" ts="0.000005" vr="10">
      <tm nm="custom BJT" f="0" is="2e-14" ikf="0" ise="0" ne="1.5" ikr="0" isc="0" nc="2" nf="1.2" nr="1.4" vaf="0" var="0" br="1"/>
      <t x="100 100 200 100" f="0" pn="1" be="180" mo="custom BJT"/>
    </circuit>"#;
    let imported_text = falstad::parse_falstad_text(text).unwrap();
    let imported_xml = electrow_engine::xml_import::parse_xml_import(xml).unwrap();
    for (format, mut document, unsupported, warnings) in [
        (
            "text",
            imported_text.document,
            imported_text.unsupported,
            imported_text.warnings,
        ),
        (
            "xml",
            imported_xml.document,
            imported_xml.unsupported,
            imported_xml.warnings,
        ),
    ] {
        assert!(unsupported.is_empty(), "{format}: {unsupported:?}");
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("reverse gain")),
            "{format}: {warnings:?}"
        );
        let bjt = document
            .elements
            .iter()
            .find(|element| element.kind == "bjt")
            .unwrap();
        assert_eq!(bjt.params["is_a"], 2e-14, "{format}");
        assert_eq!(bjt.params["emission"], 1.2, "{format}");
        assert_eq!(bjt.params["beta"], 180.0, "{format}");

        document
            .elements
            .iter_mut()
            .find(|element| element.kind == "bjt")
            .unwrap()
            .params
            .insert("emission".to_string(), 1.25);
        document.circuit_id = format!("custom-bjt-{format}");
        let native = circuit_doc::document_to_json(&document).to_json();
        let reopened = circuit_doc::parse_document(&native).unwrap();
        let export_text = falstad::export_falstad_text(&reopened);
        assert!(
            export_text.skipped.is_empty(),
            "{format}: {:?}",
            export_text.skipped
        );
        let text_round_trip = falstad::parse_falstad_text(&export_text.text).unwrap();
        assert!(
            text_round_trip.unsupported.is_empty(),
            "{}",
            text_round_trip.unsupported.len()
        );
        let text_bjt = text_round_trip
            .document
            .elements
            .iter()
            .find(|element| element.kind == "bjt")
            .unwrap();
        assert_eq!(text_bjt.params["is_a"], 2e-14);
        assert_eq!(text_bjt.params["emission"], 1.25);

        let export_xml = electrow_engine::xml_export::export_xml(&reopened);
        assert!(
            export_xml.skipped.is_empty(),
            "{format}: {:?}",
            export_xml.skipped
        );
        let xml_round_trip =
            electrow_engine::xml_import::parse_xml_import(&export_xml.text).unwrap();
        assert!(
            xml_round_trip.unsupported.is_empty(),
            "{}",
            xml_round_trip.unsupported.len()
        );
        let xml_bjt = xml_round_trip
            .document
            .elements
            .iter()
            .find(|element| element.kind == "bjt")
            .unwrap();
        assert_eq!(xml_bjt.params["is_a"], 2e-14);
        assert_eq!(xml_bjt.params["emission"], 1.25);
    }
}

#[test]
fn custom_mosfet_xml_model_maps_editable_channel_and_body_parameters() {
    let xml = include_str!("../../tests/fixtures/19-custom-mosfet-xml.xml");
    let imported = electrow_engine::xml_import::parse_xml_import(xml).unwrap();
    assert!(
        imported.unsupported.is_empty(),
        "{:?}",
        imported.unsupported
    );
    assert!(imported
        .warnings
        .iter()
        .any(|warning| warning.contains("channel-length modulation")));
    let mut document = imported.document;
    let mosfet = document
        .elements
        .iter_mut()
        .find(|element| element.kind == "mosfet_body")
        .unwrap();
    assert_eq!(mosfet.params["vt"], 2.4);
    assert_eq!(mosfet.params["beta"], 0.08);
    assert_eq!(mosfet.params["body_diode"], 1.0);
    assert_eq!(mosfet.nodes.len(), 4);
    mosfet.params.insert("vt".to_string(), 2.7);

    document.circuit_id = "custom-mosfet-model".to_string();
    let native = circuit_doc::document_to_json(&document).to_json();
    let reopened = circuit_doc::parse_document(&native).unwrap();
    assert_eq!(reopened.elements[0].params["vt"], 2.7);
    let exported = electrow_engine::xml_export::export_xml(&reopened);
    assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
    let round_trip = electrow_engine::xml_import::parse_xml_import(&exported.text).unwrap();
    assert!(
        round_trip.unsupported.is_empty(),
        "{:?}",
        round_trip.unsupported
    );
    let reopened_mosfet = round_trip
        .document
        .elements
        .iter()
        .find(|element| element.kind == "mosfet_body")
        .unwrap();
    assert_eq!(reopened_mosfet.params["vt"], 2.7);
    assert_eq!(reopened_mosfet.params["beta"], 0.08);
    assert_eq!(reopened_mosfet.params["body_diode"], 1.0);
}

#[test]
fn tunnel_diode_imports_from_both_formats_and_round_trips() {
    let text_import = falstad::parse_falstad_text(include_str!(
        "../../tests/fixtures/19-tunnel-diode-text.txt"
    ))
    .unwrap();
    let xml_import = electrow_engine::xml_import::parse_xml_import(include_str!(
        "../../tests/fixtures/19-tunnel-diode-xml.xml"
    ))
    .unwrap();
    for (format, document, unsupported) in [
        ("text", text_import.document, text_import.unsupported),
        ("xml", xml_import.document, xml_import.unsupported),
    ] {
        assert!(unsupported.is_empty(), "{format}: {unsupported:?}");
        assert_eq!(document.elements[0].kind, "tunnel_diode");
        let text_export = falstad::export_falstad_text(&document);
        assert!(
            text_export.skipped.is_empty(),
            "{format}: {:?}",
            text_export.skipped
        );
        let text_round_trip = falstad::parse_falstad_text(&text_export.text).unwrap();
        assert!(
            text_round_trip.unsupported.is_empty(),
            "{format}: {:?}",
            text_round_trip.unsupported
        );
        assert_eq!(text_round_trip.document.elements[0].kind, "tunnel_diode");
        let xml_export = electrow_engine::xml_export::export_xml(&document);
        assert!(
            xml_export.skipped.is_empty(),
            "{format}: {:?}",
            xml_export.skipped
        );
        let xml_round_trip =
            electrow_engine::xml_import::parse_xml_import(&xml_export.text).unwrap();
        assert!(
            xml_round_trip.unsupported.is_empty(),
            "{format}: {:?}",
            xml_round_trip.unsupported
        );
        assert_eq!(xml_round_trip.document.elements[0].kind, "tunnel_diode");
    }
}

#[test]
fn named_diode_imports_match_equivalent_electrow_circuit() {
    let cases = [
        (
            "text",
            include_str!("../../tests/fixtures/19-named-diode-driven-text.txt"),
        ),
        (
            "xml",
            include_str!("../../tests/fixtures/19-named-diode-driven-xml.xml"),
        ),
    ];
    for (format, source) in cases {
        let imported = if format == "text" {
            let result = falstad::parse_falstad_text(source).unwrap();
            assert!(
                result.unsupported.is_empty(),
                "{format}: {:?}",
                result.unsupported
            );
            result.document
        } else {
            let result = electrow_engine::xml_import::parse_xml_import(source).unwrap();
            assert!(
                result.unsupported.is_empty(),
                "{format}: {:?}",
                result.unsupported
            );
            result.document
        };
        let diode_index = imported
            .elements
            .iter()
            .position(|element| element.kind == "diode")
            .unwrap_or_else(|| panic!("{format}: imported diode is missing"));
        let diode = &imported.elements[diode_index];
        let preset = electrow_engine::models::preset_by_name("diode", "1N5711").unwrap();
        for (key, expected) in preset.params {
            assert_close(
                diode.params[*key],
                *expected,
                1e-20,
                1e-12,
                &format!("{format} named diode parameter {key}"),
            );
        }

        // Build the equivalent circuit through Electrow's native document path,
        // assigning the named preset directly instead of using imported params.
        let mut equivalent = imported.clone();
        equivalent.circuit_id = "named-diode-equivalent".to_string();
        equivalent.elements[diode_index].params = preset
            .params
            .iter()
            .map(|(key, value)| ((*key).to_string(), *value))
            .collect();
        let native_json = circuit_doc::document_to_json(&equivalent).to_json();
        let reopened = circuit_doc::parse_document(&native_json).unwrap();
        assert_eq!(equivalent, reopened, "{format}: native document round trip");

        let mut imported_circuit = build_circuit_from_doc(&imported);
        let mut equivalent_circuit = build_circuit_from_doc(&reopened);
        for _ in 0..100 {
            assert!(
                !imported_circuit.step(5e-6, 1).failed,
                "{format}: imported step failed"
            );
            assert!(
                !equivalent_circuit.step(5e-6, 1).failed,
                "{format}: native step failed"
            );
        }
        assert_eq!(
            imported_circuit.node_voltages(),
            equivalent_circuit.node_voltages()
        );
        let imported_current = imported_circuit.measurement(&diode.id, "current").unwrap();
        let equivalent_current = equivalent_circuit
            .measurement(&diode.id, "current")
            .unwrap();
        assert_close(
            imported_current,
            equivalent_current,
            1e-15,
            1e-12,
            &format!("{format} imported vs native diode current"),
        );
    }
}

#[test]
fn reference_scr_dump_imports_thresholds_and_warns_on_saved_state() {
    let imported =
        falstad::parse_falstad_text(include_str!("../../tests/fixtures/19-scr-dump-text.txt"))
            .expect("SCR fixture should parse");
    assert!(
        imported.unsupported.is_empty(),
        "{:?}",
        imported.unsupported
    );
    assert_eq!(imported.document.elements.len(), 2);
    let scr = imported
        .document
        .elements
        .iter()
        .find(|element| element.kind == "scr")
        .unwrap();
    assert_eq!(scr.kind, "scr");
    assert_eq!(scr.nodes.len(), 3);
    assert_eq!(
        scr.nodes[2], "gnd",
        "the gate post should match the reference snapped location"
    );
    assert_eq!(scr.params["gate_trigger_current_a"], 0.01);
    assert_eq!(scr.params["holding_current_a"], 0.0082);
    assert_eq!(scr.params["gate_resistance_ohm"], 50.0);
    assert!(imported
        .warnings
        .iter()
        .any(|warning| warning.contains("saved transient voltages")));

    let exported = falstad::export_falstad_text(&imported.document);
    assert!(exported.skipped.is_empty(), "{:?}", exported.skipped);
    let reopened = falstad::parse_falstad_text(&exported.text).unwrap();
    assert!(
        reopened.unsupported.is_empty(),
        "{:?}",
        reopened.unsupported
    );
    let reopened_scr = reopened
        .document
        .elements
        .iter()
        .find(|element| element.kind == "scr")
        .unwrap();
    assert_eq!(reopened_scr.params["gate_trigger_current_a"], 0.01);
    assert_eq!(reopened_scr.params["holding_current_a"], 0.0082);
    assert_eq!(reopened_scr.params["gate_resistance_ohm"], 50.0);
    assert_eq!(reopened_scr.nodes[2], "gnd");
}

#[test]
fn legacy_jfet_imports_map_threshold_beta_orientation_and_posts() {
    let text = include_str!("../../tests/fixtures/19-jfet-legacy-text.txt");
    let text_import = falstad::parse_falstad_text(text).unwrap();
    assert!(
        text_import.unsupported.is_empty(),
        "{:?}",
        text_import.unsupported
    );

    let xml = include_str!("../../tests/fixtures/19-jfet-legacy-xml.xml");
    let xml_import = electrow_engine::xml_import::parse_xml_import(xml).unwrap();
    assert!(
        xml_import.unsupported.is_empty(),
        "{:?}",
        xml_import.unsupported
    );

    for (format, mut document) in [("text", text_import.document), ("xml", xml_import.document)] {
        document.circuit_id = "legacy-jfet-import".to_string();
        let jfet = document
            .elements
            .iter()
            .find(|element| element.kind == "jfet")
            .unwrap_or_else(|| panic!("{format}: JFET was not imported"));
        assert_eq!(jfet.nodes.len(), 3, "{format}: JFET post count");
        assert_close(
            jfet.params["pinch_off_v"],
            2.5,
            1e-12,
            1e-12,
            &format!("{format}: JFET pinch-off magnitude"),
        );
        // The reference MOSFET/JFET saturation law is IDS = beta * Vov² / 2.
        assert_close(
            jfet.params["idss_a"],
            0.5 * 0.003 * 2.5_f64.powi(2),
            1e-12,
            1e-12,
            &format!("{format}: JFET IDSS conversion"),
        );
        assert_eq!(jfet.params["p_channel"], 0.0);
        let json = circuit_doc::document_to_json(&document).to_json();
        assert_eq!(
            circuit_doc::parse_document(&json).unwrap(),
            document,
            "{format}: JFET native document round trip"
        );
    }

    let p_channel_text = "$ 0 5e-6 10 63 10\nj 64 0 96 0 1 -2.5 0.003\n";
    let p_channel = falstad::parse_falstad_text(p_channel_text).unwrap();
    assert!(p_channel.unsupported.is_empty());
    assert_eq!(p_channel.document.elements[0].params["p_channel"], 1.0);

    let bad_model_xml = "<circuit><j x=\"0 0 32 0\" f=\"0\" vt=\"-2.5\" be=\"1e308\"/></circuit>";
    let rejected = electrow_engine::xml_import::parse_xml_import(bad_model_xml).unwrap();
    assert_eq!(rejected.document.elements.len(), 0);
    assert!(rejected
        .unsupported
        .iter()
        .any(|record| record.reason.contains("model limits")));
}

#[test]
fn led_display_configuration_round_trips_across_reference_formats() {
    let text = include_str!("../../tests/fixtures/19-led-display-text.txt");
    let xml = include_str!("../../tests/fixtures/19-led-display-xml.xml");
    let text_import = falstad::parse_falstad_text(text).unwrap();
    let xml_import = electrow_engine::xml_import::parse_xml_import(xml).unwrap();
    assert!(
        text_import.unsupported.is_empty(),
        "{:?}",
        text_import.unsupported
    );
    assert!(
        xml_import.unsupported.is_empty(),
        "{:?}",
        xml_import.unsupported
    );

    let expected = [
        ("color_r", 0.1),
        ("color_g", 0.2),
        ("color_b", 0.3),
        ("max_brightness_current_a", 0.025),
    ];
    for (format, imported) in [("text", text_import.document), ("xml", xml_import.document)] {
        let mut led = imported.elements[0].clone();
        led.id = "led".to_string();
        let document = electrow_engine::circuit_doc::CircuitDocument {
            circuit_id: "led-display-round-trip".to_string(),
            title: None,
            options: electrow_engine::circuit_doc::CircuitOptions::default(),
            elements: vec![led],
        };
        for (key, value) in expected {
            assert_close(
                document.elements[0].params[key],
                value,
                1e-12,
                1e-12,
                &format!("{format} imported LED {key}"),
            );
        }

        let text_export = falstad::export_falstad_text(&document);
        assert!(
            text_export.skipped.is_empty(),
            "{format}: {:?}",
            text_export.skipped
        );
        let text_reimport = falstad::parse_falstad_text(&text_export.text).unwrap();
        let xml_export = electrow_engine::xml_export::export_xml(&document);
        assert!(
            xml_export.skipped.is_empty(),
            "{format}: {:?}",
            xml_export.skipped
        );
        let xml_reimport = electrow_engine::xml_import::parse_xml_import(&xml_export.text).unwrap();

        for (roundtrip_format, roundtrip) in [
            ("text", text_reimport.document),
            ("xml", xml_reimport.document),
        ] {
            let reimported_led = roundtrip
                .elements
                .iter()
                .find(|element| element.kind == "led")
                .unwrap_or_else(|| panic!("{format}->{roundtrip_format}: LED missing"));
            for (key, value) in expected {
                assert_close(
                    reimported_led.params[key],
                    value,
                    1e-12,
                    1e-12,
                    &format!("{format}->{roundtrip_format} LED {key}"),
                );
            }
        }
    }
}

#[test]
fn document_round_trip_fixtures() {
    for name in [
        "01-divider-dc.json",
        "02-rc-step.json",
        "04-rlc-settling.json",
        "07-mosfet-linear.json",
        "10-vactrol.json",
        "11-zener-breakdown.json",
        "12-led-forward.json",
    ] {
        let fixture = fixture(name);
        let document =
            circuit_doc::parse_document(&fixture.get("circuit").unwrap().to_json()).unwrap();
        let serialized = circuit_doc::document_to_json(&document).to_json();
        let reparsed = circuit_doc::parse_document(&serialized).unwrap();
        assert_eq!(document, reparsed, "{name}: document round trip");
    }
}

#[test]
fn determinism_reset_and_failed_steps() {
    let first = fixture("01-divider-dc.json");
    let mut a = build_circuit(first.get("circuit").unwrap());
    let mut b = build_circuit(first.get("circuit").unwrap());
    a.step(5e-6, 20);
    b.step(5e-6, 20);
    assert_eq!(a.node_voltages(), b.node_voltages());
    assert_eq!(a.time_s(), b.time_s());

    a.reset();
    assert_eq!(a.time_s(), 0.0);
    assert_eq!(a.current_dt(), electrow_engine::solver::DEFAULT_DT_S);
    assert!(a.node_voltages().iter().all(|(_, voltage)| *voltage == 0.0));

    let diode = fixture("05-diode-forward.json");
    let mut refused = build_circuit(diode.get("circuit").unwrap());
    refused.settings.max_iterations = 1;
    let snapshot = refused.node_voltages();
    let outcome = refused.step(5e-6, 1);
    assert!(outcome.failed);
    assert!(outcome
        .diagnostics
        .iter()
        .any(|diagnostic| matches!(diagnostic, Diagnostic::NonConvergence { .. })));
    assert_eq!(refused.node_voltages(), snapshot);
    assert_eq!(refused.time_s(), 0.0);
}

#[test]
fn topology_edits_and_invalid_parameters_are_reported() {
    let fixture = fixture("01-divider-dc.json");
    let mut circuit = build_circuit(fixture.get("circuit").unwrap());
    assert!(circuit.diagnostics.is_empty());
    circuit.automatic_refs = false;
    circuit
        .apply_operations(vec![
            Operation::Remove {
                id: "v1".to_string(),
            },
            Operation::Remove {
                id: "r2".to_string(),
            },
        ])
        .unwrap();
    assert!(circuit
        .diagnostics
        .iter()
        .any(|diagnostic| matches!(diagnostic, Diagnostic::FloatingNode { .. })));
    assert!(circuit.step(5e-6, 1).failed);
    assert!(matches!(
        circuit.set_parameter("r1", "resistance_ohm", 0.0),
        Err(Diagnostic::InvalidValue { .. })
    ));
}

#[test]
fn ac_rc_filter_attenuates_as_expected() {
    let mut circuit = Circuit::new();
    circuit
        .apply_operations(vec![
            Operation::Add {
                id: "ground".into(),
                kind: "ground".into(),
                nodes: vec!["gnd".into()],
            },
            Operation::Add {
                id: "s1".into(),
                kind: "sine_source".into(),
                nodes: vec!["n1".into(), "gnd".into()],
            },
            Operation::Add {
                id: "r1".into(),
                kind: "resistor".into(),
                nodes: vec!["n1".into(), "n2".into()],
            },
            Operation::Add {
                id: "c1".into(),
                kind: "capacitor".into(),
                nodes: vec!["n2".into(), "gnd".into()],
            },
        ])
        .unwrap();
    circuit.set_parameter("s1", "amplitude_v", 1.0).unwrap();
    circuit.set_parameter("s1", "frequency_hz", 1000.0).unwrap();
    circuit
        .set_parameter("r1", "resistance_ohm", 1000.0)
        .unwrap();
    circuit.set_parameter("c1", "capacitance_f", 1e-6).unwrap();
    let mut max_abs: f64 = 0.0;
    let outcome = circuit.step(1e-5, 1000);
    assert!(
        !outcome.failed,
        "RC filter step failed: {:?}",
        outcome.diagnostics
    );
    for _ in 0..500 {
        let outcome = circuit.step(1e-5, 1);
        assert!(!outcome.failed);
        let v = node_voltage(&circuit, "n2");
        max_abs = max_abs.max(v.abs());
    }
    let expected = 1.0 / (1.0 + (2.0 * std::f64::consts::PI * 1000.0 * 1.0e-3).powi(2)).sqrt();
    assert!(
        (max_abs - expected).abs() < 0.05,
        "max |n2| {max_abs}, expected amplitude {expected}"
    );
}

#[test]
fn ac_rc_filter_phase_matches_analytical_shift() {
    let mut circuit = Circuit::new();
    circuit
        .apply_operations(vec![
            Operation::Add {
                id: "ground".into(),
                kind: "ground".into(),
                nodes: vec!["gnd".into()],
            },
            Operation::Add {
                id: "s1".into(),
                kind: "sine_source".into(),
                nodes: vec!["n1".into(), "gnd".into()],
            },
            Operation::Add {
                id: "r1".into(),
                kind: "resistor".into(),
                nodes: vec!["n1".into(), "n2".into()],
            },
            Operation::Add {
                id: "c1".into(),
                kind: "capacitor".into(),
                nodes: vec!["n2".into(), "gnd".into()],
            },
        ])
        .unwrap();
    circuit.set_parameter("s1", "amplitude_v", 1.0).unwrap();
    circuit.set_parameter("s1", "frequency_hz", 1000.0).unwrap();
    circuit
        .set_parameter("r1", "resistance_ohm", 1000.0)
        .unwrap();
    circuit.set_parameter("c1", "capacitance_f", 1e-6).unwrap();
    circuit.settings.adaptive = false;
    circuit.settings.min_dt_s = 1e-5;
    circuit.settings.max_dt_s = 1e-5;
    // Warm up to steady state, then take one late-window peak.
    for _ in 0..2000 {
        let outcome = circuit.step(1e-5, 1);
        assert!(!outcome.failed);
    }
    let mut peak_time = f64::NAN;
    let mut peak_value = f64::NEG_INFINITY;
    for _ in 0..500 {
        let outcome = circuit.step(1e-5, 1);
        assert!(!outcome.failed);
        let value = node_voltage(&circuit, "n2");
        if value > peak_value {
            peak_value = value;
            peak_time = circuit.time_s();
        }
    }
    let w = 2.0 * std::f64::consts::PI * 1000.0;
    let omega_rc = w * 1000.0 * 1e-6;
    let expected_peak = 1.0 / (1.0 + omega_rc.powi(2)).sqrt();
    let expected_phase = omega_rc.atan();
    // Source peak (sin(w*t) = 1) at t = 0.25 ms in each period; the RC output
    // lags by phase/w after that peak.
    let expected_peak_time = 0.00025 + expected_phase / w;
    let period = 1.0 / 1000.0;
    let cycles = ((peak_time - expected_peak_time) / period).round();
    let residual = peak_time - (expected_peak_time + cycles * period);
    assert!(
        (peak_value - expected_peak).abs() < 0.01,
        "peak {peak_value}, expected {expected_peak}"
    );
    assert!(
        residual.abs() < 1.5e-5,
        "late-window peak at t={peak_time:.6}, expected t={expected_peak_time:.6} after cycle {cycles} (residual {residual:.9})"
    );
}

#[test]
fn square_source_drives_circuit_waveform() {
    let mut circuit = Circuit::new();
    circuit
        .apply_operations(vec![
            Operation::Add {
                id: "ground".into(),
                kind: "ground".into(),
                nodes: vec!["gnd".into()],
            },
            Operation::Add {
                id: "s1".into(),
                kind: "square_source".into(),
                nodes: vec!["n1".into(), "gnd".into()],
            },
        ])
        .unwrap();
    circuit.set_parameter("s1", "amplitude_v", 5.0).unwrap();
    circuit.set_parameter("s1", "frequency_hz", 100.0).unwrap();
    circuit.set_parameter("s1", "duty_cycle", 0.25).unwrap();
    circuit.settings.adaptive = false;
    circuit.settings.min_dt_s = 1e-4;
    circuit.settings.max_dt_s = 1e-4;
    let outcome = circuit.step(1e-4, 15);
    assert!(!outcome.failed, "step failed: {:?}", outcome.diagnostics);
    assert!((circuit.time_s() - 0.0015).abs() < 1e-12);
    assert!((node_voltage(&circuit, "n1") - 5.0).abs() < 1e-6);
    let outcome = circuit.step(1e-4, 16);
    assert!(!outcome.failed, "step failed: {:?}", outcome.diagnostics);
    assert!((circuit.time_s() - 0.0031).abs() < 1e-12);
    let v = node_voltage(&circuit, "n1");
    assert!(
        (v - (-5.0)).abs() < 1e-6,
        "voltage was {v} at time {}",
        circuit.time_s()
    );
}
