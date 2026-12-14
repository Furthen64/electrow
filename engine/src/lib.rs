pub mod circuit_doc;
pub mod falstad;
pub mod import_common;
pub mod json;
pub mod models;
pub mod share_links;
pub mod solver;
pub mod xml_export;
pub mod xml_import;

use json::Value;
use solver::{Circuit, Operation};
use std::collections::VecDeque;

pub const PROTOCOL_VERSION: u32 = 1;
pub const ENGINE_VERSION: &str = "0.2.0";
pub const MAX_STEP_SECONDS: f64 = 1.0;
pub const MAX_STEPS: u64 = 10_000;
pub const MAX_SUBSCRIBED_SIGNALS: usize = 64;
pub const ACQUISITION_CAPACITY: usize = 4096;
pub const MAX_ACQUISITION_BATCH: usize = 128;
pub const MIN_DT_S: f64 = 1e-12;
pub const MAX_DT_S: f64 = 1.0;

struct AcquisitionSample {
    cursor: u64,
    time_s: f64,
    values: Vec<(String, Option<f64>)>,
}

#[derive(Clone, PartialEq)]
pub struct Signal {
    pub id: String,
    pub element_id: String,
    pub quantity: String,
    pub unit: String,
    pub node_id: Option<String>,
    pub reference_node_id: Option<String>,
}

#[derive(Clone)]
pub struct Subscription {
    pub stream_id: String,
    pub signals: Vec<Signal>,
}

pub struct Engine {
    circuit_id: String,
    revision: u64,
    sequence: u64,
    running: bool,
    status: String,
    last_step_failed: bool,
    circuit: Circuit,
    subscriptions: Vec<Subscription>,
    acquisition: VecDeque<AcquisitionSample>,
    acquisition_epoch: u64,
    acquisition_cursor: u64,
    loaded_dump: Option<String>,
    loaded_document: Option<circuit_doc::CircuitDocument>,
    auto_dc_on_reset: bool,
    layout: std::collections::HashMap<String, circuit_doc::Geometry>,
}

fn obj(entries: &[(&str, Value)]) -> Value {
    Value::Object(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), value.clone()))
            .collect(),
    )
}

fn num(value: f64) -> Value {
    Value::Number(value)
}

fn text(value: impl Into<String>) -> Value {
    Value::String(value.into())
}

fn ok(id: &str, result: Value) -> Value {
    obj(&[
        ("v", num(PROTOCOL_VERSION as f64)),
        ("id", text(id)),
        ("ok", Value::Bool(true)),
        ("result", result),
    ])
}

fn fail(id: &str, code: &str, message: impl Into<String>) -> Value {
    obj(&[
        ("v", num(PROTOCOL_VERSION as f64)),
        ("id", text(id)),
        ("ok", Value::Bool(false)),
        (
            "error",
            obj(&[
                ("code", text(code)),
                ("message", text(message)),
                ("retryable", Value::Bool(false)),
            ]),
        ),
    ])
}

impl Engine {
    fn invalidate_acquisition(&mut self) {
        self.acquisition.clear();
        self.acquisition_epoch = self.acquisition_epoch.wrapping_add(1);
    }

    fn push_acquisition_sample(&mut self, time_s: f64, values: Vec<(String, Option<f64>)>) {
        self.acquisition_cursor = self.acquisition_cursor.wrapping_add(1);
        self.acquisition.push_back(AcquisitionSample {
            cursor: self.acquisition_cursor,
            time_s,
            values,
        });
        if self.acquisition.len() > ACQUISITION_CAPACITY {
            self.acquisition.pop_front();
        }
    }

    fn sample_values(
        circuit: &Circuit,
        subscriptions: &[Subscription],
    ) -> Vec<(String, Option<f64>)> {
        subscriptions
            .iter()
            .flat_map(|subscription| subscription.signals.iter())
            .map(|signal| {
                let value = match signal.quantity.as_str() {
                    "node_voltage" => signal
                        .node_id
                        .as_deref()
                        .and_then(|node| circuit.node_voltage(node)),
                    "differential_voltage" => match (
                        signal.node_id.as_deref(),
                        signal.reference_node_id.as_deref(),
                    ) {
                        (Some(a), Some(b)) => circuit.differential_voltage(a, b),
                        _ => None,
                    },
                    "power" => circuit.element_power(&signal.element_id),
                    _ => circuit.measurement(&signal.element_id, &signal.quantity),
                };
                (signal.id.clone(), value)
            })
            .collect()
    }

    pub fn new() -> Self {
        Self {
            circuit_id: String::new(),
            revision: 0,
            sequence: 0,
            running: false,
            status: "ready".to_string(),
            last_step_failed: false,
            circuit: Circuit::new(),
            subscriptions: Vec::new(),
            acquisition: VecDeque::new(),
            acquisition_epoch: 0,
            acquisition_cursor: 0,
            loaded_dump: None,
            loaded_document: None,
            auto_dc_on_reset: false,
            layout: std::collections::HashMap::new(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn simulation_time_s(&self) -> f64 {
        self.circuit.time_s()
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn handle(&mut self, request: &Value) -> Value {
        let id = request
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("invalid")
            .to_string();

        if request.get("v").and_then(Value::as_f64) != Some(PROTOCOL_VERSION as f64) {
            return fail(
                &id,
                "unsupported_version",
                format!("expected protocol version {}", PROTOCOL_VERSION),
            );
        }

        let cmd = match request.get("cmd").and_then(Value::as_str) {
            Some(cmd) => cmd,
            None => return fail(&id, "bad_request", "cmd must be a string"),
        };

        let empty_args = Value::Object(Vec::new());
        let args = request.get("args").unwrap_or(&empty_args);
        if !matches!(args, Value::Object(_)) {
            return fail(&id, "bad_request", "args must be an object");
        }

        if cmd != "hello"
            && cmd != "create"
            && cmd != "shutdown"
            && cmd != "model_list"
            && cmd != "decode_link"
            && self.circuit_id.is_empty()
        {
            return fail(&id, "bad_request", "no active circuit; call create first");
        }

        match cmd {
            "hello" => ok(
                &id,
                obj(&[
                    ("engine_version", text(ENGINE_VERSION)),
                    ("protocol", num(PROTOCOL_VERSION as f64)),
                    (
                        "capabilities",
                        Value::Array(vec![
                            text("versioned-edits-v1"),
                            text("replaceable-snapshots-v1"),
                            text("bounded-subscriptions-v1"),
                            text("bounded-acquisition-v1"),
                            text("dense-mna-solver-v1"),
                        ]),
                    ),
                ]),
            ),
            "create" => self.create(&id, args),
            "load_circuit" => self.load_circuit(&id, args),
            "export_circuit" => self.export_circuit(&id, args),
            "export_text" => self.export_text(&id, args),
            "export_xml" => self.export_xml(&id, args),
            "encode_link" => self.encode_link(&id, args),
            "decode_link" => self.decode_link(&id, args),
            "topology_edit" => self.topology_edit(&id, args),
            "parameter_edit" => self.parameter_edit(&id, args),
            "winding_description_edit" => self.winding_description_edit(&id, args),
            "relay_id_edit" => self.relay_id_edit(&id, args),
            "control_element_edit" => self.control_element_edit(&id, args),
            "model_list" => ok(&id, models::metadata_json()),
            "reset" => self.reset(&id, args),
            "dc" => self.dc(&id, args),
            "set_settings" => self.set_settings(&id, args),
            "import_preview" => self.import_preview(&id, args),
            "run" => self.set_running(&id, args, true),
            "pause" => self.set_running(&id, args, false),
            "step" => self.step(&id, args),
            "acquire" => self.acquire(&id, args),
            "subscribe" => self.subscribe(&id, args),
            "unsubscribe" => self.unsubscribe(&id, args),
            "snapshot" => ok(&id, self.snapshot()),
            "shutdown" => ok(&id, self.ack(&id)),
            _ => fail(&id, "unknown_command", format!("unknown command: {cmd}")),
        }
    }

    fn ack(&self, _id: &str) -> Value {
        obj(&[
            ("type", text("ack")),
            ("circuit_id", text(self.circuit_id.clone())),
            ("revision", num(self.revision as f64)),
            ("sequence", num(self.sequence as f64)),
        ])
    }

    fn bump_sequence(&mut self) {
        self.sequence += 1;
    }

    fn refresh_status(&mut self) {
        self.status = if self.last_step_failed || !self.circuit.closed_loop() {
            "failed"
        } else if self.running {
            "running"
        } else {
            "ready"
        }
        .to_string();
    }

    fn open_loop_message(&self) -> String {
        let mut reasons = Vec::new();
        for diagnostic in &self.circuit.diagnostics {
            match diagnostic {
                solver::Diagnostic::NoGround { node_id } => {
                    reasons.push(format!("no ground reference at {node_id}"))
                }
                solver::Diagnostic::FloatingNode { node_id } => {
                    reasons.push(format!("floating node {node_id}"))
                }
                solver::Diagnostic::NoSource => {
                    reasons.push("no voltage or current source".to_string())
                }
                solver::Diagnostic::OpenPath { element_id } => {
                    reasons.push(format!("{element_id} is not in a closed path"))
                }
                _ => {}
            }
        }
        if reasons.is_empty() {
            "circuit is not connected".to_string()
        } else {
            format!("open loop: {}", reasons.join("; "))
        }
    }

    fn open_loop_error(&mut self, id: &str) -> Value {
        let message = self.open_loop_message();
        self.running = false;
        self.last_step_failed = false;
        self.refresh_status();
        self.bump_sequence();
        fail(id, "open_loop", message)
    }

    fn check_base(&self, args: &Value, required: bool) -> Result<(), (&'static str, String)> {
        match args.get("base_revision") {
            None if required => Err(("bad_request", "base_revision is required".to_string())),
            None => Ok(()),
            Some(value) => match value.as_u64() {
                Some(revision) if revision == self.revision => Ok(()),
                Some(revision) => Err((
                    "stale_revision",
                    format!("expected revision {}, got {}", self.revision, revision),
                )),
                None => Err((
                    "bad_request",
                    "base_revision must be an integer".to_string(),
                )),
            },
        }
    }

    fn create(&mut self, id: &str, args: &Value) -> Value {
        self.circuit_id = args
            .get("circuit_id")
            .and_then(Value::as_str)
            .unwrap_or("circ-1")
            .to_string();
        self.revision = 1;
        self.sequence = 0;
        self.circuit = Circuit::new();
        self.running = false;
        self.last_step_failed = false;
        self.refresh_status();
        self.subscriptions.clear();
        self.invalidate_acquisition();
        self.loaded_dump = None;
        self.loaded_document = None;
        self.auto_dc_on_reset = false;
        self.circuit.settings.min_dt_s = 5e-11;
        self.circuit.settings.max_dt_s = solver::DEFAULT_DT_S;
        self.circuit.settings.adaptive = true;
        self.layout.clear();
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn parse_import(
        &self,
        format: &str,
        dump: &str,
    ) -> Result<
        (
            circuit_doc::CircuitDocument,
            Vec<falstad::UnsupportedRecord>,
            Vec<String>,
        ),
        (&'static str, String),
    > {
        match format {
            "electrow-json" => match self.parse_document(dump) {
                Ok(document) => Ok((document, Vec::new(), Vec::new())),
                Err(diagnostics) => Err((
                    "invalid_document",
                    diagnostics
                        .iter()
                        .take(10)
                        .map(|d| d.message.clone())
                        .collect::<Vec<_>>()
                        .join("; "),
                )),
            },
            "xml" => match xml_import::parse_xml_import(dump) {
                Ok(import) => Ok((import.document, import.unsupported, import.warnings)),
                Err(diagnostic) => Err((diagnostic.code, diagnostic.message)),
            },
            "falstad-text" | "text" => match falstad::parse_falstad_text(dump) {
                Ok(import) => Ok((import.document, import.unsupported, import.warnings)),
                Err(diagnostic) => Err((diagnostic.code, diagnostic.message)),
            },
            _ => Err((
                "bad_request",
                "format must be 'electrow-json', 'falstad-text', 'text' or 'xml'".to_string(),
            )),
        }
    }

    fn load_circuit(&mut self, id: &str, args: &Value) -> Value {
        if let Err((code, message)) = self.check_base(args, false) {
            return fail(id, code, message);
        }
        let dump = match args.get("dump").and_then(Value::as_str) {
            Some(dump) => dump.to_string(),
            None => return fail(id, "bad_request", "dump must be a string"),
        };
        let format = args.get("format").and_then(Value::as_str).unwrap_or("");
        if format != "electrow-json"
            && format != "falstad-text"
            && format != "text"
            && format != "xml"
        {
            return fail(
                id,
                "bad_request",
                "format must be 'electrow-json', 'falstad-text', 'text' or 'xml'",
            );
        }

        let (mut document, unsupported, warnings) = match self.parse_import(format, &dump) {
            Ok(parsed) => parsed,
            Err((code, message)) => {
                if code == "invalid_document" {
                    if let Err(diagnostics) = self.parse_document(&dump) {
                        return self.document_error_response(id, diagnostics);
                    }
                }
                return fail(id, code, message);
            }
        };

        if document.circuit_id.is_empty() {
            document.circuit_id = self.circuit_id.clone();
        }
        if document.circuit_id.is_empty() {
            document.circuit_id = "circ-1".to_string();
        }

        self.circuit = Circuit::new();
        self.circuit.automatic_refs = document.options.automatic_refs;
        let (operations, param_edits) = circuit_doc::document_operations(&document);
        if let Err(diagnostic) = self.circuit.apply_operations(operations) {
            return fail(id, "bad_document", format!("{diagnostic:?}"));
        }
        for element in &document.elements {
            if let Some(relay_id) = &element.relay_id {
                if let Err(diagnostic) = self.circuit.set_relay_id(&element.id, relay_id.clone()) {
                    return fail(id, "bad_document", format!("{diagnostic:?}"));
                }
            }
            if let Some(control_id) = &element.control_element_id {
                if let Err(diagnostic) = self
                    .circuit
                    .set_control_element_id(&element.id, control_id.clone())
                {
                    return fail(id, "bad_document", format!("{diagnostic:?}"));
                }
            }
            if let Some(description) = &element.winding_description {
                if let Err(diagnostic) = self.circuit.set_winding_description(
                    &element.id,
                    description.clone(),
                    element.nodes.clone(),
                ) {
                    return fail(id, "bad_document", format!("{diagnostic:?}"));
                }
            }
        }
        for (element_id, params) in &param_edits {
            for (key, value) in params {
                if let Err(diagnostic) = self.circuit.set_parameter(element_id, key, *value) {
                    return fail(id, "bad_document", format!("{diagnostic:?}"));
                }
            }
        }
        // A held pointer is runtime interaction state, not a saved button press.
        for element in &mut self.circuit.elements {
            if element.kind == "switch" && element.params.get("momentary") == Some(&1.0) {
                element.params.insert("closed".to_string(), 0.0);
            }
        }
        self.circuit.apply_initial_conditions();

        let options = document.options.clone();
        self.apply_document_options(&options);
        self.auto_dc_on_reset = options.auto_dc_on_reset;
        self.loaded_dump = Some(dump);
        self.loaded_document = Some(document.clone());
        self.layout = document
            .elements
            .iter()
            .filter_map(|element| {
                element
                    .geometry
                    .clone()
                    .map(|geometry| (element.id.clone(), geometry))
            })
            .collect();
        self.circuit_id = document.circuit_id.clone();
        self.subscriptions.clear();
        self.running = false;
        self.last_step_failed = false;
        self.refresh_status();
        self.revision += 1;
        self.invalidate_acquisition();
        self.bump_sequence();
        ok(id, self.ack_with_document(id, unsupported, warnings))
    }

    fn parse_document(
        &self,
        dump: &str,
    ) -> Result<circuit_doc::CircuitDocument, Vec<circuit_doc::DocDiagnostic>> {
        circuit_doc::parse_document(dump)
    }

    fn document_error_response(
        &self,
        id: &str,
        diagnostics: Vec<circuit_doc::DocDiagnostic>,
    ) -> Value {
        let messages: Vec<String> = diagnostics
            .iter()
            .take(10)
            .map(|d| d.message.clone())
            .collect();
        let message = messages.join("; ");
        obj(&[
            ("v", num(PROTOCOL_VERSION as f64)),
            ("id", text(id)),
            ("ok", Value::Bool(false)),
            (
                "error",
                obj(&[
                    ("code", text("invalid_document")),
                    ("message", text(message)),
                    ("retryable", Value::Bool(false)),
                    (
                        "diagnostics",
                        Value::Array(diagnostics.iter().map(|d| d.to_json()).collect()),
                    ),
                ]),
            ),
        ])
    }

    fn ack_with_document(
        &self,
        id: &str,
        unsupported: Vec<falstad::UnsupportedRecord>,
        warnings: Vec<String>,
    ) -> Value {
        let mut ack_entries = match self.ack(id) {
            Value::Object(entries) => entries,
            other => return other,
        };
        if !unsupported.is_empty() {
            let records: Vec<Value> = unsupported
                .iter()
                .map(|record| {
                    obj(&[
                        ("line", num(record.line as f64)),
                        ("type_token", text(record.type_token.clone())),
                        ("reason", text(record.reason.clone())),
                    ])
                })
                .collect();
            ack_entries.push(("unsupported".to_string(), Value::Array(records)));
        }
        if !warnings.is_empty() {
            ack_entries.push((
                "warnings".to_string(),
                Value::Array(warnings.iter().map(|w| text(w.clone())).collect()),
            ));
        }
        Value::Object(ack_entries)
    }

    fn apply_document_options(&mut self, options: &circuit_doc::CircuitOptions) {
        let min = options.min_time_step_s;
        let max = options.max_time_step_s;
        if min.is_finite() && min >= MIN_DT_S {
            self.circuit.settings.min_dt_s = min;
        }
        if max.is_finite() && max >= self.circuit.settings.min_dt_s && max <= MAX_DT_S {
            self.circuit.settings.max_dt_s = max;
        }
        self.circuit.settings.adaptive = options.adjust_time_step;
    }

    fn set_settings(&mut self, id: &str, args: &Value) -> Value {
        let min = args.get("min_dt_s").and_then(Value::as_f64);
        let max = args.get("max_dt_s").and_then(Value::as_f64);
        let adaptive = args.get("adaptive").and_then(Value::as_bool);
        let refs = args.get("automatic_refs").and_then(Value::as_bool);
        if refs.is_none() && min.is_none() && max.is_none() && adaptive.is_none() {
            return fail(id, "bad_request", "at least one solver setting is required");
        }
        let new_min = min.unwrap_or(self.circuit.settings.min_dt_s);
        let new_max = max.unwrap_or(self.circuit.settings.max_dt_s);
        if !new_min.is_finite() || new_min < MIN_DT_S {
            return fail(
                id,
                "bad_request",
                "min_dt_s must be a finite number >= 1e-12",
            );
        }
        if !new_max.is_finite() || new_max > MAX_DT_S {
            return fail(id, "bad_request", "max_dt_s must be a finite number <= 1.0");
        }
        if new_max < new_min {
            return fail(id, "bad_request", "max_dt_s must be >= min_dt_s");
        }
        if let Some(enabled) = refs {
            self.circuit.automatic_refs = enabled;
            self.circuit.analyze();
            self.refresh_status();
        }
        self.circuit.settings.min_dt_s = new_min;
        self.circuit.settings.max_dt_s = new_max;
        if let Some(adaptive) = adaptive {
            self.circuit.settings.adaptive = adaptive;
        }
        if let Some(document) = self.loaded_document.as_mut() {
            document.options.min_time_step_s = new_min;
            document.options.max_time_step_s = new_max;
            document.options.automatic_refs = self.circuit.automatic_refs;
            document.options.adjust_time_step = self.circuit.settings.adaptive;
        }
        self.bump_sequence();
        ok(
            id,
            obj(&[
                ("type", text("settings")),
                ("automatic_refs", Value::Bool(self.circuit.automatic_refs)),
                ("min_dt_s", num(self.circuit.settings.min_dt_s)),
                ("max_dt_s", num(self.circuit.settings.max_dt_s)),
                ("adaptive", Value::Bool(self.circuit.settings.adaptive)),
            ]),
        )
    }

    fn dc(&mut self, id: &str, args: &Value) -> Value {
        let _ = args;
        if !self.circuit.closed_loop() {
            return self.open_loop_error(id);
        }
        self.running = false;
        let outcome = self.circuit.solve_dc();
        let (converged, iterations, max_change) = match outcome {
            Ok((iterations, max_change)) => (true, iterations, max_change),
            Err(diagnostic) => {
                self.last_step_failed = true;
                self.refresh_status();
                let code = match diagnostic {
                    solver::Diagnostic::NonConvergence { .. } => "dc_nonconvergent",
                    solver::Diagnostic::SingularMatrix => "dc_singular",
                    _ => "dc_failed",
                };
                self.bump_sequence();
                return fail(id, code, self.dc_error_message(&diagnostic));
            }
        };
        self.last_step_failed = false;
        self.refresh_status();
        self.bump_sequence();
        ok(
            id,
            obj(&[
                ("type", text("dc")),
                ("converged", Value::Bool(converged)),
                ("iterations", num(iterations as f64)),
                ("max_change_v", num(max_change)),
                ("time_s", num(self.circuit.time_s())),
            ]),
        )
    }

    fn dc_error_message(&self, diagnostic: &solver::Diagnostic) -> String {
        match diagnostic {
            solver::Diagnostic::NonConvergence { iterations, change_v } => format!(
                "DC solve did not converge after {iterations} iterations (max change {change_v:.3e} V)"
            ),
            solver::Diagnostic::SingularMatrix => "DC solve failed: singular matrix".to_string(),
            _ => format!("DC solve failed: {diagnostic:?}"),
        }
    }

    fn export_document(&self) -> circuit_doc::CircuitDocument {
        let mut document = self.loaded_document.clone().unwrap_or_default();
        document.circuit_id = self.circuit_id.clone();
        document.options.min_time_step_s = self.circuit.settings.min_dt_s;
        document.options.max_time_step_s = self.circuit.settings.max_dt_s;
        document.options.automatic_refs = self.circuit.automatic_refs;
        document.options.adjust_time_step = self.circuit.settings.adaptive;
        document.options.auto_dc_on_reset = self.auto_dc_on_reset;
        document.elements = self
            .circuit
            .elements
            .iter()
            .map(|element| circuit_doc::CircuitElement {
                id: element.id.clone(),
                kind: element.kind.clone(),
                nodes: element.nodes.clone(),
                params: {
                    let mut params = element.params.clone();
                    if element.kind == "switch" && params.get("momentary") == Some(&1.0) {
                        params.insert("closed".to_string(), 0.0);
                    }
                    params
                },
                winding_description: element.winding_description.clone(),
                relay_id: element.relay_id.clone(),
                control_element_id: element.control_element_id.clone(),
                geometry: self.layout.get(&element.id).cloned().or_else(|| {
                    self.loaded_document.as_ref().and_then(|doc| {
                        doc.elements
                            .iter()
                            .find(|candidate| candidate.id == element.id)
                            .and_then(|candidate| candidate.geometry.clone())
                    })
                }),
            })
            .collect();
        document
    }

    fn parse_geometry(value: &Value) -> Option<circuit_doc::Geometry> {
        let number = |key: &str| value.get(key).and_then(Value::as_f64);
        let (x1, y1, x2, y2) = match (number("x1"), number("y1"), number("x2"), number("y2")) {
            (Some(x1), Some(y1), Some(x2), Some(y2)) => (x1, y1, x2, y2),
            _ => return None,
        };
        Some(circuit_doc::Geometry {
            x1: x1.round() as i64,
            y1: y1.round() as i64,
            x2: x2.round() as i64,
            y2: y2.round() as i64,
            flags: 0,
        })
    }

    fn export_circuit(&self, id: &str, _args: &Value) -> Value {
        let value = circuit_doc::document_to_json(&self.export_document());
        if value.has_non_finite() {
            return fail(
                id,
                "invalid_document",
                "circuit document contains a non-finite value",
            );
        }
        ok(id, value)
    }

    fn export_text(&self, id: &str, _args: &Value) -> Value {
        let export = falstad::export_falstad_text(&self.export_document());
        let skipped: Vec<_> = export
            .skipped
            .iter()
            .map(|entry| {
                obj(&[
                    ("element_id", text(entry.id.clone())),
                    ("reason", text(entry.reason.clone())),
                ])
            })
            .collect();
        let warnings: Vec<_> = export.warnings.iter().map(|w| text(w.clone())).collect();
        ok(
            id,
            obj(&[
                ("type", text("text")),
                ("text", text(export.text)),
                ("skipped", Value::Array(skipped)),
                ("warnings", Value::Array(warnings)),
            ]),
        )
    }

    fn export_xml(&self, id: &str, _args: &Value) -> Value {
        let export = xml_export::export_xml(&self.export_document());
        let skipped = export
            .skipped
            .iter()
            .map(|entry| {
                obj(&[
                    ("element_id", text(entry.id.clone())),
                    ("reason", text(entry.reason.clone())),
                ])
            })
            .collect();
        let warnings = export
            .warnings
            .iter()
            .map(|warning| text(warning.clone()))
            .collect();
        ok(
            id,
            obj(&[
                ("type", text("xml")),
                ("text", text(export.text)),
                ("skipped", Value::Array(skipped)),
                ("warnings", Value::Array(warnings)),
            ]),
        )
    }

    fn skipped_json(skipped: &[falstad::SkippedElement]) -> Value {
        Value::Array(
            skipped
                .iter()
                .map(|entry| {
                    obj(&[
                        ("element_id", text(entry.id.clone())),
                        ("reason", text(entry.reason.clone())),
                    ])
                })
                .collect(),
        )
    }

    fn encode_link(&self, id: &str, args: &Value) -> Value {
        let kind = args
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("electrow");
        if kind != "electrow" {
            return fail(id, "bad_request", "kind must be 'electrow'");
        }
        let export = falstad::export_falstad_text(&self.export_document());
        let element_count = export.text.lines().count().saturating_sub(1);
        if element_count > share_links::MAX_LINK_ELEMENTS {
            return fail(
                id,
                "link_too_large",
                format!(
                    "circuit has {element_count} elements; link limit is {}",
                    share_links::MAX_LINK_ELEMENTS
                ),
            );
        }
        let payload = match share_links::encode_electrow_link(&export.text) {
            Ok(payload) => payload,
            Err(error) => return share_links::link_error(id, &error),
        };
        ok(
            id,
            obj(&[
                ("type", text("electrow_link")),
                ("kind", text(kind)),
                ("format", text("text")),
                ("payload", text(payload)),
                ("element_count", num(element_count as f64)),
                ("text_length", num(export.text.len() as f64)),
                ("skipped", Self::skipped_json(&export.skipped)),
                (
                    "warnings",
                    Value::Array(export.warnings.iter().map(|w| text(w.clone())).collect()),
                ),
            ]),
        )
    }

    fn decode_link(&self, id: &str, args: &Value) -> Value {
        let kind = args.get("kind").and_then(Value::as_str).unwrap_or("");
        if kind != "electrow" && kind != "ctz" {
            return fail(id, "bad_request", "kind must be 'electrow' or 'ctz'");
        }
        let payload = match args.get("payload").and_then(Value::as_str) {
            Some(payload) => payload,
            None => return fail(id, "bad_request", "payload must be a string"),
        };
        let decoded = if kind == "ctz" {
            share_links::decode_ctz_link(payload)
        } else {
            share_links::decode_electrow_link(payload)
        };
        let decoded = match decoded {
            Ok(decoded) => decoded,
            Err(error) => return share_links::link_error(id, &error),
        };
        let mut warnings = vec![format!(
            "Decoded {kind} shareable link ({} bytes).",
            decoded.len()
        )];
        if kind == "ctz" {
            warnings.push(
                "CircuitJS ?ctz= link decoded with the bounded LZ-string compatibility decoder; check the import report for unsupported records."
                    .to_string(),
            );
        }
        ok(
            id,
            obj(&[
                ("type", text("circuit_link")),
                ("kind", text(kind)),
                ("format", text("text")),
                ("text", text(decoded)),
                (
                    "warnings",
                    Value::Array(warnings.into_iter().map(text).collect()),
                ),
            ]),
        )
    }

    fn topology_edit(&mut self, id: &str, args: &Value) -> Value {
        if let Err((code, message)) = self.check_base(args, true) {
            return fail(id, code, message);
        }
        let ops = match args.get("ops").and_then(Value::as_array) {
            Some(ops) if !ops.is_empty() => ops.to_vec(),
            _ => return fail(id, "bad_request", "ops must be a non-empty array"),
        };
        let mut operations = Vec::new();
        let mut geometry_updates: Vec<(String, circuit_doc::Geometry)> = Vec::new();
        let mut geometry_removals: Vec<String> = Vec::new();
        for op in &ops {
            let name = op.get("op").and_then(Value::as_str).unwrap_or("");
            let element_id = op.get("element_id").and_then(Value::as_str).unwrap_or("");
            if !matches!(name, "add" | "remove" | "connect" | "disconnect") || element_id.is_empty()
            {
                return fail(id, "bad_request", "invalid topology operation");
            }
            if let Some(geometry) = op.get("geometry") {
                let geometry = match Self::parse_geometry(geometry) {
                    Some(geometry) => geometry,
                    None => {
                        return fail(
                            id,
                            "bad_request",
                            "geometry must be an object with x1, y1, x2, y2",
                        )
                    }
                };
                if matches!(name, "add" | "connect") {
                    geometry_updates.push((element_id.to_string(), geometry));
                } else {
                    return fail(
                        id,
                        "bad_request",
                        "geometry is only valid on add and connect ops",
                    );
                }
            }
            if name == "remove" {
                geometry_removals.push(element_id.to_string());
            }
            let node_ids: Vec<String> = op
                .get("node_ids")
                .and_then(Value::as_array)
                .map(|nodes| {
                    nodes
                        .iter()
                        .filter_map(|node| node.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let kind = op
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_string();
            operations.push(match name {
                "add" => Operation::Add {
                    id: element_id.to_string(),
                    kind,
                    nodes: node_ids,
                },
                "remove" => Operation::Remove {
                    id: element_id.to_string(),
                },
                "connect" => Operation::Connect {
                    id: element_id.to_string(),
                    nodes: node_ids,
                },
                _ => Operation::Disconnect {
                    id: element_id.to_string(),
                },
            });
        }
        if let Err(diagnostic) = self.circuit.apply_operations(operations) {
            return fail(id, "bad_request", format!("{diagnostic:?}"));
        }
        for (element_id, geometry) in geometry_updates {
            self.layout.insert(element_id, geometry);
        }
        for element_id in geometry_removals {
            self.layout.remove(&element_id);
        }
        if !self.circuit.closed_loop() {
            self.running = false;
        }
        self.last_step_failed = false;
        self.refresh_status();
        self.revision += 1;
        self.invalidate_acquisition();
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn parameter_edit(&mut self, id: &str, args: &Value) -> Value {
        if let Err((code, message)) = self.check_base(args, true) {
            return fail(id, code, message);
        }
        let element_id = args.get("element_id").and_then(Value::as_str).unwrap_or("");
        let params = match args.get("params") {
            Some(Value::Object(entries)) => entries.clone(),
            _ => return fail(id, "bad_request", "params must be an object"),
        };
        let element = self.circuit.elements.iter().find(|e| e.id == element_id);
        let element = match element {
            Some(element) => element,
            None => return fail(id, "unknown_element", "element not found"),
        };
        let mut validated: Vec<(String, f64)> = Vec::new();
        for (key, value) in &params {
            let number = match value.as_f64() {
                Some(number) if number.is_finite() => number,
                _ => return fail(id, "bad_request", "parameter values must be finite numbers"),
            };
            if let Some(spec) = models::param_spec(&element.kind, key) {
                if let Some(reason) = models::check_param_value(spec, number) {
                    return fail(id, "bad_request", format!("parameter {key}: {reason}"));
                }
            } else {
                return fail(
                    id,
                    "bad_request",
                    format!("unknown parameter {key} for kind {}", element.kind),
                );
            }
            validated.push((key.clone(), number));
        }
        for (key, number) in validated {
            if let Err(diagnostic) = self.circuit.set_parameter(element_id, &key, number) {
                return fail(id, "bad_request", format!("{diagnostic:?}"));
            }
        }
        self.refresh_status();
        self.revision += 1;
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn winding_description_edit(&mut self, id: &str, args: &Value) -> Value {
        if let Err((code, message)) = self.check_base(args, true) {
            return fail(id, code, message);
        }
        let element_id = args.get("element_id").and_then(Value::as_str).unwrap_or("");
        let description = match args.get("winding_description").and_then(Value::as_str) {
            Some(description) => description.to_string(),
            None => return fail(id, "bad_request", "winding_description must be a string"),
        };
        let nodes: Vec<String> = match args.get("nodes").and_then(Value::as_array) {
            Some(nodes) => match nodes.iter().map(Value::as_str).collect::<Option<Vec<_>>>() {
                Some(nodes) if nodes.iter().all(|node| !node.is_empty()) => {
                    nodes.into_iter().map(str::to_string).collect()
                }
                _ => return fail(id, "bad_request", "nodes must contain non-empty strings"),
            },
            None => return fail(id, "bad_request", "nodes must be an array"),
        };
        if let Err(diagnostic) =
            self.circuit
                .set_winding_description(element_id, description.clone(), nodes.clone())
        {
            return fail(id, "bad_request", format!("{diagnostic:?}"));
        }
        if let Some(document) = self.loaded_document.as_mut() {
            if let Some(element) = document.elements.iter_mut().find(|e| e.id == element_id) {
                element.winding_description = Some(description);
                element.nodes = nodes;
            }
        }
        if !self.circuit.closed_loop() {
            self.running = false;
        }
        self.refresh_status();
        self.revision += 1;
        self.invalidate_acquisition();
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn relay_id_edit(&mut self, id: &str, args: &Value) -> Value {
        if let Err((code, message)) = self.check_base(args, true) {
            return fail(id, code, message);
        }
        let element_id = args.get("element_id").and_then(Value::as_str).unwrap_or("");
        let relay_id = match args.get("relay_id").and_then(Value::as_str) {
            Some(value) if !value.is_empty() && value.len() <= circuit_doc::MAX_ID_LEN => {
                value.to_string()
            }
            _ => {
                return fail(
                    id,
                    "bad_request",
                    "relay_id must be a non-empty string of at most 128 chars",
                )
            }
        };
        if let Err(diagnostic) = self.circuit.set_relay_id(element_id, relay_id.clone()) {
            return fail(id, "invalid_value", format!("{diagnostic:?}"));
        }
        if let Some(document) = self.loaded_document.as_mut() {
            if let Some(element) = document
                .elements
                .iter_mut()
                .find(|element| element.id == element_id)
            {
                element.relay_id = Some(relay_id);
            }
        }
        self.refresh_status();
        self.revision += 1;
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn control_element_edit(&mut self, id: &str, args: &Value) -> Value {
        if let Err((code, message)) = self.check_base(args, true) {
            return fail(id, code, message);
        }
        let element_id = args.get("element_id").and_then(Value::as_str).unwrap_or("");
        let control_id = args
            .get("control_element_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        if let Err(diagnostic) = self
            .circuit
            .set_control_element_id(element_id, control_id.to_string())
        {
            return fail(id, "invalid_value", format!("{diagnostic:?}"));
        }
        if let Some(document) = self.loaded_document.as_mut() {
            if let Some(element) = document
                .elements
                .iter_mut()
                .find(|element| element.id == element_id)
            {
                element.control_element_id = Some(control_id.to_string());
            }
        }
        self.refresh_status();
        self.revision += 1;
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn import_preview(&self, id: &str, args: &Value) -> Value {
        let dump = match args.get("dump").and_then(Value::as_str) {
            Some(dump) => dump.to_string(),
            None => return fail(id, "bad_request", "dump must be a string"),
        };
        let format = args.get("format").and_then(Value::as_str).unwrap_or("");
        if format != "electrow-json"
            && format != "falstad-text"
            && format != "text"
            && format != "xml"
        {
            return fail(
                id,
                "bad_request",
                "format must be 'electrow-json', 'falstad-text', 'text' or 'xml'",
            );
        }
        let (document, unsupported, warnings) = match self.parse_import(format, &dump) {
            Ok(parsed) => parsed,
            Err((code, message)) => return fail(id, code, message),
        };
        let records: Vec<Value> = unsupported
            .iter()
            .map(|record| {
                obj(&[
                    ("line", num(record.line as f64)),
                    ("type_token", text(record.type_token.clone())),
                    ("reason", text(record.reason.clone())),
                ])
            })
            .collect();
        let warnings_json: Vec<Value> = warnings.iter().map(|w| text(w.clone())).collect();
        let mut result: Vec<(String, Value)> = vec![
            ("type".to_string(), text("import_preview")),
            ("format".to_string(), text(format)),
            (
                "element_count".to_string(),
                Value::Number(document.elements.len() as f64),
            ),
            (
                "element_count_with_geometry".to_string(),
                Value::Number(
                    document
                        .elements
                        .iter()
                        .filter(|e| e.geometry.is_some())
                        .count() as f64,
                ),
            ),
            (
                "unsupported_count".to_string(),
                Value::Number(unsupported.len() as f64),
            ),
            ("unsupported".to_string(), Value::Array(records)),
        ];
        if !warnings_json.is_empty() {
            result.push(("warnings".to_string(), Value::Array(warnings_json)));
        }
        ok(id, Value::Object(result))
    }

    fn reset(&mut self, id: &str, args: &Value) -> Value {
        if let Err((code, message)) = self.check_base(args, false) {
            return fail(id, code, message);
        }
        self.circuit.reset();
        self.invalidate_acquisition();
        self.running = false;
        self.last_step_failed = false;
        if self.auto_dc_on_reset {
            if let Err(diagnostic) = self.circuit.solve_dc() {
                let _ = diagnostic;
                self.last_step_failed = true;
            }
        }
        self.refresh_status();
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn set_running(&mut self, id: &str, args: &Value, running: bool) -> Value {
        if let Err((code, message)) = self.check_base(args, false) {
            return fail(id, code, message);
        }
        if running && !self.circuit.closed_loop() {
            return self.open_loop_error(id);
        }
        self.running = running;
        self.refresh_status();
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn step(&mut self, id: &str, args: &Value) -> Value {
        if !self.circuit.closed_loop() {
            return self.open_loop_error(id);
        }
        let dt = args.get("dt_s").and_then(Value::as_f64).unwrap_or(0.0);
        if !dt.is_finite() || dt <= 0.0 || dt > MAX_STEP_SECONDS {
            return fail(id, "bad_request", "dt_s must be in (0, 1]");
        }
        let steps = match args.get("steps") {
            None => 1,
            Some(value) => match value.as_u64() {
                Some(steps) => steps,
                None => return fail(id, "bad_request", "steps must be an integer"),
            },
        };
        if steps < 1 || steps > MAX_STEPS {
            return fail(id, "bad_request", "steps must be in [1, 10000]");
        }
        let subscriptions = self.subscriptions.clone();
        let mut captured = Vec::new();
        let outcome = self.circuit.step_with_samples(dt, steps, |circuit| {
            if !subscriptions.is_empty() {
                captured.push((
                    circuit.time_s(),
                    Self::sample_values(circuit, &subscriptions),
                ));
            }
        });
        for (time_s, values) in captured {
            self.push_acquisition_sample(time_s, values);
        }
        self.last_step_failed = outcome.failed;
        self.refresh_status();
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn subscribe(&mut self, id: &str, args: &Value) -> Value {
        let stream_id = args.get("stream_id").and_then(Value::as_str).unwrap_or("");
        let signals = match args.get("signals").and_then(Value::as_array) {
            Some(signals) if !signals.is_empty() && signals.len() <= MAX_SUBSCRIBED_SIGNALS => {
                signals
            }
            _ => return fail(id, "bad_request", "signals must contain 1 to 64 entries"),
        };
        let mut parsed = Vec::new();
        for signal in signals {
            let signal_id = signal.get("id").and_then(Value::as_str).unwrap_or("");
            let element_id = signal
                .get("element_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            let quantity = signal.get("quantity").and_then(Value::as_str).unwrap_or("");
            let unit = signal.get("unit").and_then(Value::as_str).unwrap_or("");
            let node_id = signal
                .get("node_id")
                .and_then(Value::as_str)
                .filter(|node| !node.is_empty())
                .map(str::to_string);
            let reference_node_id = signal
                .get("reference_node_id")
                .and_then(Value::as_str)
                .filter(|node| !node.is_empty())
                .map(str::to_string);
            let expected_unit = match quantity {
                "current" => "A",
                "power" => "W",
                "voltage" | "node_voltage" | "differential_voltage" => "V",
                _ => return fail(id, "bad_request", "invalid measurement signal"),
            };
            let node_quantity = matches!(quantity, "node_voltage" | "differential_voltage");
            if signal_id.is_empty()
                || unit != expected_unit
                || (node_quantity && node_id.is_none())
                || (quantity == "differential_voltage" && reference_node_id.is_none())
                || (!node_quantity && !self.circuit.elements.iter().any(|e| e.id == element_id))
            {
                return fail(id, "bad_request", "invalid measurement signal");
            }
            parsed.push(Signal {
                id: signal_id.to_string(),
                element_id: element_id.to_string(),
                quantity: quantity.to_string(),
                unit: unit.to_string(),
                node_id,
                reference_node_id,
            });
        }
        let retained_signal_count: usize = self
            .subscriptions
            .iter()
            .filter(|subscription| subscription.stream_id != stream_id)
            .map(|subscription| subscription.signals.len())
            .sum();
        if retained_signal_count + parsed.len() > MAX_SUBSCRIBED_SIGNALS {
            return fail(
                id,
                "bad_request",
                "subscriptions may contain at most 64 signals total",
            );
        }
        if self.subscriptions.iter().any(|subscription| {
            subscription.stream_id == stream_id && subscription.signals == parsed
        }) {
            return ok(id, self.ack(id));
        }
        self.subscriptions.retain(|s| s.stream_id != stream_id);
        self.subscriptions.push(Subscription {
            stream_id: stream_id.to_string(),
            signals: parsed,
        });
        self.invalidate_acquisition();
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn unsubscribe(&mut self, id: &str, args: &Value) -> Value {
        let stream_id = args.get("stream_id").and_then(Value::as_str).unwrap_or("");
        let before = self.subscriptions.len();
        self.subscriptions.retain(|s| s.stream_id != stream_id);
        if self.subscriptions.len() == before {
            return fail(id, "unknown_stream", "stream not found");
        }
        self.invalidate_acquisition();
        self.bump_sequence();
        ok(id, self.ack(id))
    }

    fn acquire(&self, id: &str, args: &Value) -> Value {
        let requested_cursor = match args.get("cursor") {
            None => 0,
            Some(value) => match value.as_u64() {
                Some(cursor) => cursor,
                None => return fail(id, "bad_request", "cursor must be a non-negative integer"),
            },
        };
        let requested_epoch = match args.get("epoch") {
            None => None,
            Some(value) => match value.as_u64() {
                Some(epoch) => Some(epoch),
                None => return fail(id, "bad_request", "epoch must be a non-negative integer"),
            },
        };
        let limit = match args.get("limit") {
            None => MAX_ACQUISITION_BATCH,
            Some(value) => match value.as_u64() {
                Some(limit) if (1..=MAX_ACQUISITION_BATCH as u64).contains(&limit) => {
                    limit as usize
                }
                _ => return fail(id, "bad_request", "limit must be in [1, 128]"),
            },
        };
        let reset = requested_epoch.is_some_and(|epoch| epoch != self.acquisition_epoch);
        let oldest_cursor = self
            .acquisition
            .front()
            .map(|sample| sample.cursor)
            .unwrap_or(self.acquisition_cursor.saturating_add(1));
        let mut cursor = requested_cursor.min(self.acquisition_cursor);
        let gap = !reset && cursor.saturating_add(1) < oldest_cursor;
        if reset || gap {
            cursor = oldest_cursor.saturating_sub(1);
        }
        let selected: Vec<&AcquisitionSample> = self
            .acquisition
            .iter()
            .filter(|sample| sample.cursor > cursor)
            .take(limit)
            .collect();
        let samples = Value::Array(
            selected
                .iter()
                .enumerate()
                .map(|(index, sample)| {
                    let values = Value::Object(
                        sample
                            .values
                            .iter()
                            .map(|(signal_id, value)| {
                                (
                                    signal_id.clone(),
                                    value.map(Value::Number).unwrap_or(Value::Null),
                                )
                            })
                            .collect(),
                    );
                    obj(&[
                        ("cursor", num(sample.cursor as f64)),
                        ("time_s", num(sample.time_s)),
                        ("gap_before", Value::Bool(gap && index == 0)),
                        ("values", values),
                    ])
                })
                .collect(),
        );
        let next_cursor = selected
            .last()
            .map(|sample| sample.cursor)
            .unwrap_or(cursor);
        ok(
            id,
            obj(&[
                ("type", text("acquisition")),
                ("epoch", num(self.acquisition_epoch as f64)),
                ("reset", Value::Bool(reset)),
                ("gap", Value::Bool(gap)),
                ("oldest_cursor", num(oldest_cursor as f64)),
                ("latest_cursor", num(self.acquisition_cursor as f64)),
                ("next_cursor", num(next_cursor as f64)),
                ("samples", samples),
            ]),
        )
    }

    fn snapshot(&self) -> Value {
        let closed_loop = self.circuit.closed_loop();
        let nodes = Value::Array(
            self.circuit
                .node_voltages()
                .iter()
                .map(|(node, voltage)| {
                    obj(&[("id", text(node.clone())), ("voltage_v", num(*voltage))])
                })
                .collect(),
        );
        let mut measurements = Vec::new();
        for subscription in &self.subscriptions {
            for signal in &subscription.signals {
                let (value, available) = match signal.quantity.as_str() {
                    "node_voltage" => match signal
                        .node_id
                        .as_deref()
                        .and_then(|node| self.circuit.node_voltage(node))
                    {
                        Some(value) => (value, true),
                        None => (0.0, false),
                    },
                    "differential_voltage" => match (
                        signal.node_id.as_deref(),
                        signal.reference_node_id.as_deref(),
                    ) {
                        (Some(a), Some(b)) => match self.circuit.differential_voltage(a, b) {
                            Some(value) => (value, true),
                            None => (0.0, false),
                        },
                        _ => (0.0, false),
                    },
                    "power" => match self.circuit.element_power(&signal.element_id) {
                        Some(value) => (value, true),
                        None => (0.0, false),
                    },
                    _ => match self
                        .circuit
                        .measurement(&signal.element_id, &signal.quantity)
                    {
                        Some(value) => (value, true),
                        None => (0.0, false),
                    },
                };
                let (value, available) = if closed_loop {
                    (value, available)
                } else {
                    (0.0, false)
                };
                let mut fields = vec![
                    ("id", text(signal.id.clone())),
                    ("element_id", text(signal.element_id.clone())),
                    ("quantity", text(signal.quantity.clone())),
                    ("value", num(value)),
                    ("unit", text(signal.unit.clone())),
                    ("available", Value::Bool(available)),
                ];
                if let Some(node) = &signal.node_id {
                    fields.push(("node_id", text(node.clone())));
                }
                if let Some(reference) = &signal.reference_node_id {
                    fields.push(("reference_node_id", text(reference.clone())));
                }
                measurements.push(obj(&fields));
            }
        }
        obj(&[
            ("type", text("snapshot")),
            ("circuit_id", text(self.circuit_id.clone())),
            ("revision", num(self.revision as f64)),
            ("sequence", num(self.sequence as f64)),
            ("simulation_time_s", num(self.circuit.time_s())),
            ("time_step_s", num(self.circuit.current_dt())),
            (
                "settings",
                obj(&[
                    ("min_dt_s", num(self.circuit.settings.min_dt_s)),
                    ("max_dt_s", num(self.circuit.settings.max_dt_s)),
                    ("adaptive", Value::Bool(self.circuit.settings.adaptive)),
                ]),
            ),
            ("running", Value::Bool(self.running)),
            ("status", text(self.status.clone())),
            ("automatic_refs", Value::Bool(self.circuit.automatic_refs)),
            (
                "reference_node",
                self.circuit
                    .node_ids
                    .first()
                    .filter(|_| !self.circuit.implicit_zero || self.circuit.automatic_refs)
                    .map(|node| text(node))
                    .unwrap_or(Value::Null),
            ),
            ("automatic_zero", Value::Bool(self.circuit.implicit_zero)),
            (
                "weak_refs",
                Value::Array(
                    self.circuit
                        .weak_refs
                        .iter()
                        .map(|&i| text(&self.circuit.node_ids[i]))
                        .collect(),
                ),
            ),
            ("closed_loop", Value::Bool(closed_loop)),
            ("nodes", nodes),
            ("measurements", Value::Array(measurements)),
            (
                "diagnostics",
                Value::Array(
                    self.circuit
                        .all_diagnostics()
                        .iter()
                        .map(|d| d.to_json())
                        .collect(),
                ),
            ),
        ])
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str, cmd: &str, args: &[(&str, Value)]) -> Value {
        obj(&[
            ("v", num(1.0)),
            ("id", text(id)),
            ("cmd", text(cmd)),
            ("args", obj(args)),
        ])
    }

    fn is_ok(response: &Value) -> bool {
        response.get("ok") == Some(&Value::Bool(true))
    }

    #[test]
    fn hello_needs_no_circuit() {
        let mut engine = Engine::new();
        let response = engine.handle(&request("c1", "hello", &[]));
        assert!(is_ok(&response));
        assert_eq!(
            response.get("result").and_then(|r| r.get("protocol")),
            Some(&num(1.0))
        );
    }

    #[test]
    fn rejects_wrong_protocol_version() {
        let mut request = request("c1", "hello", &[]);
        if let Value::Object(entries) = &mut request {
            entries[0].1 = num(2.0);
        }
        let response = Engine::new().handle(&request);
        assert_eq!(
            response.get("error").and_then(|e| e.get("code")),
            Some(&text("unsupported_version"))
        );
    }

    #[test]
    fn edits_require_current_revision() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        assert_eq!(engine.revision(), 1);
        let add = Value::Array(vec![obj(&[
            ("op", text("add")),
            ("element_id", text("r1")),
            ("kind", text("resistor")),
            ("node_ids", Value::Array(vec![text("n0"), text("n1")])),
        ])]);
        assert!(is_ok(&engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", add)]
        ))));
        assert_eq!(engine.revision(), 2);
        let stale = engine.handle(&request(
            "c3",
            "parameter_edit",
            &[
                ("base_revision", num(1.0)),
                ("element_id", text("r1")),
                ("params", obj(&[("resistance_ohm", num(1000.0))])),
            ],
        ));
        assert_eq!(
            stale.get("error").and_then(|e| e.get("code")),
            Some(&text("stale_revision"))
        );
        let fresh = engine.handle(&request(
            "c4",
            "parameter_edit",
            &[
                ("base_revision", num(2.0)),
                ("element_id", text("r1")),
                ("params", obj(&[("resistance_ohm", num(1000.0))])),
            ],
        ));
        assert!(is_ok(&fresh));
        assert_eq!(engine.revision(), 3);
    }

    #[test]
    fn step_advances_time_and_sequence() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let before = engine.sequence();
        let response = engine.handle(&request(
            "c2",
            "step",
            &[("dt_s", num(5e-6)), ("steps", num(100.0))],
        ));
        assert!(is_ok(&response));
        assert!((engine.simulation_time_s() - 5e-4).abs() < 1e-12);
        assert_eq!(engine.sequence(), before + 1);
    }

    #[test]
    fn status_recovers_after_successful_step() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", dc_circuit_ops())],
        ));
        parameter_edit(&mut engine, "c3", "v1", "voltage_v", 5.0);
        engine.handle(&request(
            "c4",
            "topology_edit",
            &[
                ("base_revision", num(3.0)),
                (
                    "ops",
                    Value::Array(vec![obj(&[
                        ("op", text("add")),
                        ("element_id", text("d1")),
                        ("kind", text("diode")),
                        ("node_ids", Value::Array(vec![text("n2"), text("gnd")])),
                    ])]),
                ),
            ],
        ));
        engine.circuit.settings.max_iterations = 1;
        engine.handle(&request(
            "c5",
            "step",
            &[("dt_s", num(5e-6)), ("steps", num(1.0))],
        ));
        let snapshot = engine
            .handle(&request("c6", "snapshot", &[]))
            .get("result")
            .unwrap()
            .clone();
        assert_eq!(snapshot.get("status"), Some(&text("failed")));

        engine.circuit.settings.max_iterations = 100;
        engine.handle(&request(
            "c7",
            "step",
            &[("dt_s", num(5e-6)), ("steps", num(1.0))],
        ));
        let snapshot = engine
            .handle(&request("c8", "snapshot", &[]))
            .get("result")
            .unwrap()
            .clone();
        assert_eq!(snapshot.get("status"), Some(&text("ready")));
        assert_eq!(snapshot.get("closed_loop"), Some(&Value::Bool(true)));
    }

    #[test]
    fn open_loop_blocks_run_and_step_until_the_circuit_is_repaired() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", dc_circuit_ops())],
        ));
        parameter_edit(&mut engine, "c3", "v1", "voltage_v", 10.0);
        parameter_edit(&mut engine, "c4", "r1", "resistance_ohm", 1000.0);
        parameter_edit(&mut engine, "c5", "r2", "resistance_ohm", 1000.0);
        assert!(is_ok(&engine.handle(&request("c6", "run", &[]))));

        let break_op = Value::Array(vec![obj(&[
            ("op", text("connect")),
            ("element_id", text("r2")),
            ("node_ids", Value::Array(vec![text("n2"), text("n3")])),
        ])]);
        engine.handle(&request(
            "c7",
            "topology_edit",
            &[
                ("base_revision", num(engine.revision() as f64)),
                ("ops", break_op),
            ],
        ));
        let snapshot = engine
            .handle(&request("c8", "snapshot", &[]))
            .get("result")
            .unwrap()
            .clone();
        assert_eq!(snapshot.get("status"), Some(&text("failed")));
        assert_eq!(snapshot.get("closed_loop"), Some(&Value::Bool(false)));
        assert_eq!(snapshot.get("running"), Some(&Value::Bool(false)));
        assert!(snapshot
            .get("diagnostics")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .any(|d| d.get("kind") == Some(&text("open_path"))));

        let run = engine.handle(&request("c9", "run", &[]));
        assert!(!is_ok(&run));
        assert_eq!(
            run.get("error").and_then(|e| e.get("code")),
            Some(&text("open_loop"))
        );
        let step = engine.handle(&request(
            "c10",
            "step",
            &[("dt_s", num(5e-6)), ("steps", num(1.0))],
        ));
        assert_eq!(
            step.get("error").and_then(|e| e.get("code")),
            Some(&text("open_loop"))
        );

        let repair_op = Value::Array(vec![obj(&[
            ("op", text("connect")),
            ("element_id", text("r2")),
            ("node_ids", Value::Array(vec![text("n2"), text("gnd")])),
        ])]);
        engine.handle(&request(
            "c11",
            "topology_edit",
            &[
                ("base_revision", num(engine.revision() as f64)),
                ("ops", repair_op),
            ],
        ));
        let snapshot = engine
            .handle(&request("c12", "snapshot", &[]))
            .get("result")
            .unwrap()
            .clone();
        assert_eq!(snapshot.get("status"), Some(&text("ready")));
        assert_eq!(snapshot.get("closed_loop"), Some(&Value::Bool(true)));
        assert!(is_ok(&engine.handle(&request("c13", "run", &[]))));
    }

    #[test]
    fn snapshot_contains_subscribed_measurements() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let add = Value::Array(vec![obj(&[
            ("op", text("add")),
            ("element_id", text("r1")),
            ("kind", text("resistor")),
            ("node_ids", Value::Array(vec![text("n0"), text("n1")])),
        ])]);
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", add)],
        ));
        let signal = obj(&[
            ("id", text("vout")),
            ("element_id", text("r1")),
            ("quantity", text("voltage")),
            ("unit", text("V")),
        ]);
        assert!(is_ok(&engine.handle(&request(
            "c3",
            "subscribe",
            &[
                ("stream_id", text("scope-1")),
                ("signals", Value::Array(vec![signal])),
            ],
        ))));
        let snapshot = engine
            .handle(&request("c4", "snapshot", &[]))
            .get("result")
            .unwrap()
            .clone();
        assert_eq!(snapshot.get("revision"), Some(&num(2.0)));
        let measurements = snapshot
            .get("measurements")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(measurements.len(), 1);
        assert_eq!(measurements[0].get("id"), Some(&text("vout")));
    }

    #[test]
    fn node_differential_and_power_signals_report_availability() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let initial = Value::Array(vec![
            obj(&[
                ("op", text("add")),
                ("element_id", text("g")),
                ("kind", text("ground")),
                ("node_ids", Value::Array(vec![text("gnd")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("v")),
                ("kind", text("voltage_source")),
                ("node_ids", Value::Array(vec![text("gnd"), text("n1")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("r")),
                ("kind", text("resistor")),
                ("node_ids", Value::Array(vec![text("n1"), text("gnd")])),
            ]),
        ]);
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", initial)],
        ));
        engine.handle(&request(
            "c3",
            "parameter_edit",
            &[
                ("base_revision", num(2.0)),
                ("element_id", text("v")),
                ("params", obj(&[("voltage_v", num(10.0))])),
            ],
        ));
        engine.handle(&request(
            "c4",
            "parameter_edit",
            &[
                ("base_revision", num(3.0)),
                ("element_id", text("r")),
                ("params", obj(&[("resistance_ohm", num(1000.0))])),
            ],
        ));
        engine.handle(&request(
            "c5",
            "step",
            &[("dt_s", num(5e-6)), ("steps", num(1.0))],
        ));

        let signals = Value::Array(vec![
            obj(&[
                ("id", text("node")),
                ("element_id", text("")),
                ("quantity", text("node_voltage")),
                ("unit", text("V")),
                ("node_id", text("n1")),
            ]),
            obj(&[
                ("id", text("diff")),
                ("element_id", text("")),
                ("quantity", text("differential_voltage")),
                ("unit", text("V")),
                ("node_id", text("n1")),
                ("reference_node_id", text("gnd")),
            ]),
            obj(&[
                ("id", text("power")),
                ("element_id", text("r")),
                ("quantity", text("power")),
                ("unit", text("W")),
            ]),
            obj(&[
                ("id", text("current")),
                ("element_id", text("r")),
                ("quantity", text("current")),
                ("unit", text("A")),
            ]),
            obj(&[
                ("id", text("missing")),
                ("element_id", text("")),
                ("quantity", text("node_voltage")),
                ("unit", text("V")),
                ("node_id", text("missing-node")),
            ]),
        ]);
        let subscribed = engine.handle(&request(
            "c6",
            "subscribe",
            &[("stream_id", text("scope-1")), ("signals", signals)],
        ));
        assert!(is_ok(&subscribed), "subscribe failed: {:?}", subscribed);
        let bad_node = obj(&[
            ("id", text("bad")),
            ("element_id", text("")),
            ("quantity", text("node_voltage")),
            ("unit", text("V")),
            ("node_id", text("")),
        ]);
        assert!(!is_ok(&engine.handle(&request(
            "c7",
            "subscribe",
            &[
                ("stream_id", text("scope-2")),
                ("signals", Value::Array(vec![bad_node])),
            ],
        ))));
        let bad_unit = obj(&[
            ("id", text("bad")),
            ("element_id", text("r")),
            ("quantity", text("power")),
            ("unit", text("V")),
        ]);
        assert!(!is_ok(&engine.handle(&request(
            "c8",
            "subscribe",
            &[
                ("stream_id", text("scope-2")),
                ("signals", Value::Array(vec![bad_unit])),
            ],
        ))));

        let snapshot = engine
            .handle(&request("c9", "snapshot", &[]))
            .get("result")
            .unwrap()
            .clone();
        let measurements = snapshot
            .get("measurements")
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(measurements.len(), 5);
        let find = |id: &str| {
            measurements
                .iter()
                .find(|measurement| measurement.get("id") == Some(&text(id)))
                .unwrap()
        };
        let node = find("node");
        assert!((node.get("value").and_then(Value::as_f64).unwrap() + 10.0).abs() < 1e-9);
        assert_eq!(node.get("available"), Some(&Value::Bool(true)));
        let diff = find("diff");
        assert!((diff.get("value").and_then(Value::as_f64).unwrap() + 10.0).abs() < 1e-9);
        assert_eq!(diff.get("available"), Some(&Value::Bool(true)));
        let power = find("power");
        assert!((power.get("value").and_then(Value::as_f64).unwrap() - 0.1).abs() < 1e-9);
        assert_eq!(power.get("unit"), Some(&text("W")));
        let current = find("current");
        assert!((current.get("value").and_then(Value::as_f64).unwrap() + 0.01).abs() < 1e-9);
        let missing = find("missing");
        assert_eq!(missing.get("available"), Some(&Value::Bool(false)));
        assert_eq!(missing.get("value"), Some(&num(0.0)));
    }

    #[test]
    fn acquisition_is_bounded_timestamped_and_epoch_scoped() {
        let mut engine = Engine::new();
        engine.handle(&request("a1", "create", &[]));
        let ops = Value::Array(vec![
            obj(&[
                ("op", text("add")),
                ("element_id", text("g")),
                ("kind", text("ground")),
                ("node_ids", Value::Array(vec![text("gnd")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("v")),
                ("kind", text("voltage_source")),
                ("node_ids", Value::Array(vec![text("gnd"), text("n1")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("r")),
                ("kind", text("resistor")),
                ("node_ids", Value::Array(vec![text("n1"), text("gnd")])),
            ]),
        ]);
        engine.handle(&request(
            "a2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", ops)],
        ));
        engine.handle(&request(
            "a3",
            "parameter_edit",
            &[
                ("base_revision", num(2.0)),
                ("element_id", text("v")),
                ("params", obj(&[("voltage_v", num(5.0))])),
            ],
        ));
        engine.handle(&request(
            "a4",
            "parameter_edit",
            &[
                ("base_revision", num(3.0)),
                ("element_id", text("r")),
                ("params", obj(&[("resistance_ohm", num(1000.0))])),
            ],
        ));
        engine.handle(&request(
            "a5",
            "subscribe",
            &[
                ("stream_id", text("scope")),
                (
                    "signals",
                    Value::Array(vec![
                        obj(&[
                            ("id", text("v:r")),
                            ("element_id", text("r")),
                            ("quantity", text("voltage")),
                            ("unit", text("V")),
                        ]),
                        obj(&[
                            ("id", text("missing")),
                            ("element_id", text("")),
                            ("quantity", text("node_voltage")),
                            ("unit", text("V")),
                            ("node_id", text("absent")),
                        ]),
                    ]),
                ),
            ],
        ));
        engine.handle(&request(
            "a6",
            "step",
            &[("dt_s", num(1e-6)), ("steps", num(3.0))],
        ));
        let epoch = engine.acquisition_epoch;
        let first = engine.handle(&request(
            "a7",
            "acquire",
            &[("cursor", num(0.0)), ("epoch", num(epoch as f64))],
        ));
        let result = first.get("result").unwrap();
        let samples = result.get("samples").and_then(Value::as_array).unwrap();
        assert_eq!(samples.len(), 3);
        assert_eq!(samples[0].get("gap_before"), Some(&Value::Bool(false)));
        assert!(
            samples[0].get("time_s").and_then(Value::as_f64).unwrap()
                < samples[1].get("time_s").and_then(Value::as_f64).unwrap()
        );
        assert_eq!(
            samples[0]
                .get("values")
                .and_then(|values| values.get("v:r")),
            Some(&num(-5.0))
        );
        assert_eq!(
            samples[0]
                .get("values")
                .and_then(|values| values.get("missing")),
            Some(&Value::Null)
        );
        let cursor = result.get("next_cursor").and_then(Value::as_f64).unwrap();
        engine.handle(&request(
            "a8",
            "step",
            &[
                ("dt_s", num(1e-6)),
                ("steps", num((ACQUISITION_CAPACITY + 1) as f64)),
            ],
        ));
        assert_eq!(engine.acquisition.len(), ACQUISITION_CAPACITY);
        let overrun = engine.handle(&request(
            "a9",
            "acquire",
            &[
                ("cursor", num(cursor)),
                ("epoch", num(epoch as f64)),
                ("limit", num(1.0)),
            ],
        ));
        let overrun = overrun.get("result").unwrap();
        assert_eq!(overrun.get("gap"), Some(&Value::Bool(true)));
        assert_eq!(
            overrun.get("samples").and_then(Value::as_array).unwrap()[0].get("gap_before"),
            Some(&Value::Bool(true))
        );
        engine.handle(&request("a10", "reset", &[]));
        let after_reset = engine.handle(&request(
            "a11",
            "acquire",
            &[
                (
                    "cursor",
                    num(overrun.get("next_cursor").and_then(Value::as_f64).unwrap()),
                ),
                ("epoch", num(epoch as f64)),
            ],
        ));
        let after_reset = after_reset.get("result").unwrap();
        assert_eq!(after_reset.get("reset"), Some(&Value::Bool(true)));
        assert_eq!(
            after_reset
                .get("samples")
                .and_then(Value::as_array)
                .unwrap()
                .len(),
            0
        );
    }

    #[test]
    fn subscriptions_bound_total_acquisition_channels() {
        let mut engine = Engine::new();
        engine.handle(&request("s1", "create", &[]));
        engine.handle(&request(
            "s2",
            "topology_edit",
            &[
                ("base_revision", num(1.0)),
                (
                    "ops",
                    Value::Array(vec![obj(&[
                        ("op", text("add")),
                        ("element_id", text("r")),
                        ("kind", text("resistor")),
                        ("node_ids", Value::Array(vec![text("n1"), text("n2")])),
                    ])]),
                ),
            ],
        ));
        let signals = Value::Array(
            (0..MAX_SUBSCRIBED_SIGNALS)
                .map(|index| {
                    obj(&[
                        ("id", text(format!("v{index}"))),
                        ("element_id", text("r")),
                        ("quantity", text("voltage")),
                        ("unit", text("V")),
                    ])
                })
                .collect(),
        );
        let first = engine.handle(&request(
            "s3",
            "subscribe",
            &[("stream_id", text("first")), ("signals", signals)],
        ));
        assert!(is_ok(&first));
        let overflow = engine.handle(&request(
            "s4",
            "subscribe",
            &[
                ("stream_id", text("second")),
                (
                    "signals",
                    Value::Array(vec![obj(&[
                        ("id", text("extra")),
                        ("element_id", text("r")),
                        ("quantity", text("voltage")),
                        ("unit", text("V")),
                    ])]),
                ),
            ],
        ));
        assert!(!is_ok(&overflow));
        assert_eq!(
            overflow.get("error").and_then(|error| error.get("code")),
            Some(&text("bad_request"))
        );
    }

    #[test]
    fn shutdown_returns_ack() {
        let mut engine = Engine::new();
        let response = engine.handle(&request("c1", "shutdown", &[]));
        assert!(is_ok(&response));
        assert_eq!(
            response.get("result").and_then(|r| r.get("type")),
            Some(&text("ack"))
        );
    }
    fn dc_circuit_ops() -> Value {
        Value::Array(vec![
            obj(&[
                ("op", text("add")),
                ("element_id", text("ground")),
                ("kind", text("ground")),
                ("node_ids", Value::Array(vec![text("gnd")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("v1")),
                ("kind", text("voltage_source")),
                ("node_ids", Value::Array(vec![text("n1"), text("gnd")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("r1")),
                ("kind", text("resistor")),
                ("node_ids", Value::Array(vec![text("n1"), text("n2")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("r2")),
                ("kind", text("resistor")),
                ("node_ids", Value::Array(vec![text("n2"), text("gnd")])),
            ]),
        ])
    }

    fn parameter_edit(engine: &mut Engine, id: &str, element: &str, key: &str, value: f64) {
        let response = engine.handle(&request(
            id,
            "parameter_edit",
            &[
                ("base_revision", num(engine.revision() as f64)),
                ("element_id", text(element)),
                ("params", obj(&[(key, num(value))])),
            ],
        ));
        assert!(is_ok(&response), "parameter_edit failed: {response:?}");
    }

    #[test]
    fn import_preview_reports_counts_without_mutating() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let before_revision = engine.revision();
        let dump = "$ 0 5.0E-6 10 63 10.0\nr 0 0 1 1 0 1000\n403 300 300 340 300 1\n";
        let response = engine.handle(&request(
            "c2",
            "import_preview",
            &[("format", text("falstad-text")), ("dump", text(dump))],
        ));
        assert!(is_ok(&response));
        let result = response.get("result").unwrap();
        assert_eq!(result.get("type"), Some(&text("import_preview")));
        assert_eq!(
            result.get("unsupported_count").and_then(|v| v.as_f64()),
            Some(1.0)
        );
        assert!(result.get("element_count").is_some());
        assert_eq!(engine.revision(), before_revision);
        let snapshot = engine.handle(&request("c3", "snapshot", &[]));
        let nodes = snapshot
            .get("result")
            .and_then(|r| r.get("nodes"))
            .and_then(|n| n.as_array())
            .unwrap();
        assert!(nodes.is_empty());
    }

    #[test]
    fn set_settings_validates_and_persists() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let response = engine.handle(&request(
            "c2",
            "set_settings",
            &[
                ("min_dt_s", num(1e-8)),
                ("max_dt_s", num(1e-4)),
                ("adaptive", Value::Bool(true)),
            ],
        ));
        assert!(is_ok(&response));
        assert_eq!(
            response.get("result").and_then(|r| r.get("min_dt_s")),
            Some(&num(1e-8))
        );
        let bad = engine.handle(&request(
            "c3",
            "set_settings",
            &[("min_dt_s", num(1e-3)), ("max_dt_s", num(1e-4))],
        ));
        assert_eq!(
            bad.get("error").and_then(|e| e.get("code")),
            Some(&text("bad_request"))
        );
        let none = engine.handle(&request("c4", "set_settings", &[]));
        assert_eq!(
            none.get("error").and_then(|e| e.get("code")),
            Some(&text("bad_request"))
        );
        let snapshot = engine.handle(&request("c5", "snapshot", &[]));
        assert_eq!(
            snapshot
                .get("result")
                .and_then(|r| r.get("settings"))
                .and_then(|s| s.get("adaptive")),
            Some(&Value::Bool(true))
        );
    }

    #[test]
    fn dc_command_solves_divider_and_reports_convergence() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let ops = dc_circuit_ops();
        let response = engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", ops)],
        ));
        assert!(is_ok(&response));
        parameter_edit(&mut engine, "c3", "v1", "voltage_v", 10.0);
        parameter_edit(&mut engine, "c4", "r1", "resistance_ohm", 1000.0);
        parameter_edit(&mut engine, "c5", "r2", "resistance_ohm", 1000.0);
        let response = engine.handle(&request("c6", "dc", &[]));
        assert!(is_ok(&response));
        let result = response.get("result").unwrap();
        assert_eq!(result.get("converged"), Some(&Value::Bool(true)));
        let snapshot = engine.handle(&request("c7", "snapshot", &[]));
        let nodes = snapshot
            .get("result")
            .and_then(|r| r.get("nodes"))
            .and_then(|n| n.as_array())
            .unwrap();
        let n2 = nodes
            .iter()
            .find(|n| n.get("id").and_then(|i| i.as_str()) == Some("n2"))
            .unwrap();
        let voltage = n2.get("voltage_v").and_then(|v| v.as_f64()).unwrap();
        assert!((voltage - 5.0).abs() < 1e-3);
    }

    #[test]
    fn dc_command_reports_singular_circuit() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let ops = Value::Array(vec![
            obj(&[
                ("op", text("add")),
                ("element_id", text("ground")),
                ("kind", text("ground")),
                ("node_ids", Value::Array(vec![text("gnd")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("v1")),
                ("kind", text("voltage_source")),
                ("node_ids", Value::Array(vec![text("n1"), text("gnd")])),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("v2")),
                ("kind", text("voltage_source")),
                ("node_ids", Value::Array(vec![text("n1"), text("gnd")])),
            ]),
        ]);
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", ops)],
        ));
        parameter_edit(&mut engine, "c3", "v1", "voltage_v", 10.0);
        parameter_edit(&mut engine, "c4", "v2", "voltage_v", 5.0);
        let response = engine.handle(&request("c5", "dc", &[]));
        assert!(!is_ok(&response));
        let code = response
            .get("error")
            .and_then(|e| e.get("code"))
            .and_then(|c| c.as_str());
        assert!(
            code == Some("dc_singular")
                || code == Some("dc_failed")
                || code == Some("dc_nonconvergent")
        );
    }

    #[test]
    fn export_text_emits_text_and_skips_unsupported() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let ops = Value::Array(vec![
            obj(&[
                ("op", text("add")),
                ("element_id", text("ground")),
                ("kind", text("ground")),
                ("node_ids", Value::Array(vec![text("gnd")])),
                (
                    "geometry",
                    obj(&[
                        ("x1", num(0.0)),
                        ("y1", num(0.0)),
                        ("x2", num(0.0)),
                        ("y2", num(0.0)),
                    ]),
                ),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("v1")),
                ("kind", text("voltage_source")),
                ("node_ids", Value::Array(vec![text("n1"), text("gnd")])),
                (
                    "geometry",
                    obj(&[
                        ("x1", num(0.0)),
                        ("y1", num(0.0)),
                        ("x2", num(0.0)),
                        ("y2", num(100.0)),
                    ]),
                ),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("r1")),
                ("kind", text("resistor")),
                ("node_ids", Value::Array(vec![text("n1"), text("gnd")])),
                (
                    "geometry",
                    obj(&[
                        ("x1", num(0.0)),
                        ("y1", num(100.0)),
                        ("x2", num(0.0)),
                        ("y2", num(200.0)),
                    ]),
                ),
            ]),
            obj(&[
                ("op", text("add")),
                ("element_id", text("v2")),
                ("kind", text("voltage_source")),
                ("node_ids", Value::Array(vec![text("n1"), text("gnd")])),
            ]),
        ]);
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", ops)],
        ));
        parameter_edit(&mut engine, "c3", "v1", "voltage_v", 10.0);
        parameter_edit(&mut engine, "c4", "r1", "resistance_ohm", 1000.0);
        let response = engine.handle(&request("c5", "export_text", &[]));
        assert!(is_ok(&response));
        let result = response.get("result").unwrap();
        assert_eq!(result.get("type").and_then(|t| t.as_str()), Some("text"));
        let text = result.get("text").and_then(|t| t.as_str()).unwrap();
        assert!(text.starts_with("$ "));
        assert!(text.contains("v 0 0 0 100 0 0 1 10 0"));
        assert!(text.contains("r 0 100 0 200 0 1000"));
        assert!(text.contains("g 0 0 0 0 0"));
        // v2 has no geometry: it is reported, not silently dropped.
        let skipped = result.get("skipped").and_then(|s| s.as_array()).unwrap();
        assert_eq!(skipped.len(), 1);
        assert_eq!(
            skipped[0].get("element_id").and_then(|id| id.as_str()),
            Some("v2")
        );
        assert_eq!(
            skipped[0].get("reason").and_then(|r| r.as_str()),
            Some("missing geometry")
        );
    }

    #[test]
    fn export_xml_command_emits_xml_result() {
        let mut engine = Engine::new();
        engine.handle(&request("x1", "create", &[]));
        let response = engine.handle(&request("x2", "export_xml", &[]));
        assert!(is_ok(&response));
        let result = response.get("result").unwrap();
        assert_eq!(result.get("type").and_then(Value::as_str), Some("xml"));
        assert!(result
            .get("text")
            .and_then(Value::as_str)
            .unwrap()
            .starts_with("<circuit "));
        assert!(result.get("warnings").and_then(Value::as_array).is_some());
    }

    #[test]
    fn settings_changes_export_document_round_trip() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        engine.handle(&request(
            "c2",
            "set_settings",
            &[
                ("min_dt_s", num(1e-9)),
                ("max_dt_s", num(1e-3)),
                ("adaptive", Value::Bool(false)),
            ],
        ));
        let response = engine.handle(&request("c3", "export_circuit", &[]));
        assert!(is_ok(&response));
        let options = response
            .get("result")
            .and_then(|r| r.get("options"))
            .unwrap();
        assert_eq!(options.get("min_time_step_s"), Some(&num(1e-9)));
        assert_eq!(options.get("max_time_step_s"), Some(&num(1e-3)));
        assert_eq!(options.get("adjust_time_step"), Some(&Value::Bool(false)));
    }
}

#[cfg(test)]
mod document_tests {
    use super::*;

    fn request(id: &str, cmd: &str, args: &[(&str, Value)]) -> Value {
        obj(&[
            ("v", num(1.0)),
            ("id", text(id)),
            ("cmd", text(cmd)),
            ("args", obj(args)),
        ])
    }

    const DIVIDER: &str = "\
$ 1 5.0E-6 10 63 10.0 62
v 112 368 112 48 0 0 40.0 10.0 0.0
w 112 48 240 48 0
r 240 48 240 208 0 10000
r 240 208 240 368 0 10000
w 112 368 240 368 0
";

    const MAGNETICS_XML: &str = r#"<circuit f="0" ts="5.0E-6" vr="10">
  <tt x="0 0 100 0" f="0" in="0.5" ra="2" co="0.98"/>
  <CustomTransformer x="200 0 300 100" f="0" in="2" cc="0.97" ds="1+1:-2" nc="3"/>
  <tl x="400 0 600 0" f="0" de="0.002" im="50" wi="40"/>
</circuit>"#;

    const DOCUMENT: &str = r#"{
        "format": "electrow-circuit",
        "version": 1,
        "circuit_id": "doc-1",
        "title": "test divider",
        "options": {"max_time_step_s": 5e-6, "min_time_step_s": 5e-11, "voltage_range": 10.0},
        "elements": [
            {"id": "gnd1", "kind": "ground", "nodes": ["gnd"]},
            {"id": "v1", "kind": "voltage_source", "nodes": ["n1", "gnd"], "params": {"voltage_v": 10.0}},
            {"id": "r1", "kind": "resistor", "nodes": ["n1", "n2"], "params": {"resistance_ohm": 10000.0}},
            {"id": "r2", "kind": "resistor", "nodes": ["n2", "gnd"], "params": {"resistance_ohm": 10000.0}}
        ]
    }"#;

    #[test]
    fn electrow_json_round_trip_and_loads() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[("circuit_id", text("doc-1"))]));
        let response = engine.handle(&request(
            "c2",
            "load_circuit",
            &[("format", text("electrow-json")), ("dump", text(DOCUMENT))],
        ));
        assert_eq!(response.get("ok"), Some(&Value::Bool(true)));
        assert_eq!(engine.circuit.elements.len(), 4);
        let export = engine.handle(&request("c3", "export_circuit", &[]));
        assert_eq!(export.get("ok"), Some(&Value::Bool(true)));
        let result = export.get("result").unwrap();
        assert_eq!(result.get("format"), Some(&text("electrow-circuit")));
        assert_eq!(result.get("version"), Some(&num(1.0)));
        assert_eq!(result.get("circuit_id"), Some(&text("doc-1")));
        let elements = result.get("elements").and_then(Value::as_array).unwrap();
        assert_eq!(elements.len(), 4);
        assert_eq!(result.get("title"), Some(&text("test divider")));
    }

    #[test]
    fn electrow_json_load_applies_params() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[("circuit_id", text("doc-1"))]));
        engine.handle(&request(
            "c2",
            "load_circuit",
            &[("format", text("electrow-json")), ("dump", text(DOCUMENT))],
        ));
        let r1 = engine
            .circuit
            .elements
            .iter()
            .find(|e| e.id == "r1")
            .unwrap();
        assert_eq!(r1.params.get("resistance_ohm"), Some(&10000.0));
    }

    #[test]
    fn potentiometer_reference_formats_preserve_wiper_connection_and_divider_voltage() {
        for (format, dump) in [
            (
                "text",
                include_str!("../../tests/fixtures/18-potentiometer-divider-text.txt"),
            ),
            (
                "xml",
                include_str!("../../tests/fixtures/18-potentiometer-divider-xml.xml"),
            ),
        ] {
            let mut engine = Engine::new();
            engine.handle(&request("create", "create", &[]));
            let loaded = engine.handle(&request(
                "load",
                "load_circuit",
                &[("format", text(format)), ("dump", text(dump))],
            ));
            assert_eq!(
                loaded.get("ok"),
                Some(&Value::Bool(true)),
                "{}",
                loaded.to_json()
            );
            let pot = engine
                .circuit
                .elements
                .iter()
                .find(|e| e.kind == "potentiometer")
                .unwrap();
            let wiper = pot.nodes[2].clone();
            assert_eq!(pot.params["wiper_pin_offset"], 32.0);
            assert!((pot.params["wiper_ratio"] - 0.797).abs() < 1e-12);
            let load = engine
                .circuit
                .elements
                .iter()
                .find(|e| e.kind == "resistor")
                .unwrap();
            assert_eq!(wiper, load.nodes[0]);
            let result = engine.circuit.step(5e-6, 2);
            assert!(!result.failed, "{:?}", result.diagnostics);
            let voltage = engine.circuit.node_voltage(&wiper).unwrap();
            assert!((voltage - 7.97).abs() < 1e-4, "{format}: {voltage}");
            let saved = circuit_doc::document_to_json(&engine.export_document()).to_json();
            let loaded = engine.handle(&request(
                "reopen",
                "load_circuit",
                &[("format", text("electrow-json")), ("dump", text(&saved))],
            ));
            assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
            let pot = engine
                .circuit
                .elements
                .iter()
                .find(|e| e.kind == "potentiometer")
                .unwrap();
            let id = pot.id.clone();
            assert_eq!(pot.nodes[2], wiper);
            engine
                .circuit
                .set_parameter(&id, "wiper_ratio", 0.2)
                .unwrap();
            engine.circuit.reset();
            let result = engine.circuit.step(5e-6, 2);
            assert!(!result.failed, "{:?}", result.diagnostics);
            let voltage = engine.circuit.node_voltage(&wiper).unwrap();
            assert!(
                (voltage - 2.0).abs() < 1e-4,
                "{format} reopened edited voltage: {voltage}"
            );
        }
    }

    #[test]
    fn unimplemented_potentiometer_formats_report_records_without_substitution() {
        let text_import = falstad::parse_falstad_text(include_str!(
            "../../tests/fixtures/18-potentiometer-unsupported-text.txt"
        ))
        .unwrap();
        assert!(text_import.document.elements.is_empty());
        assert_eq!(text_import.unsupported.len(), 1);
        assert_eq!(text_import.unsupported[0].type_token, "174");
        let xml_import = xml_import::parse_xml_import(include_str!(
            "../../tests/fixtures/18-potentiometer-unsupported-xml.xml"
        ))
        .unwrap();
        assert!(xml_import.document.elements.is_empty());
        assert_eq!(xml_import.unsupported.len(), 1);
        assert_eq!(xml_import.unsupported[0].type_token, "pt");
    }

    #[test]
    fn imported_inductor_decay_matches_integration_and_saturation_settings() {
        for (format, source) in [
            (
                "text",
                include_str!("../../tests/fixtures/18-inductor-initial-decay-text.txt"),
            ),
            (
                "xml",
                include_str!("../../tests/fixtures/18-inductor-initial-decay-xml.xml"),
            ),
        ] {
            for mode in [0.0, 1.0] {
                for saturation in [0.0, 0.5] {
                    let mut dump = source.to_string();
                    if mode == 0.0 {
                        dump = if format == "text" {
                            dump.replace("l 100 0 0 100 2", "l 100 0 0 100 0")
                        } else {
                            dump.replace("f=\"2\" l=", "f=\"0\" l=")
                        };
                    }
                    if saturation > 0.0 {
                        dump = if format == "text" {
                            dump.replace("9 0.5 0", "9 0.5 0.5")
                        } else {
                            dump.replace("ic=\"0.5\"", "ic=\"0.5\" isat=\"0.5\"")
                        };
                    }
                    let mut engine = Engine::new();
                    engine.handle(&request("create", "create", &[]));
                    let loaded = engine.handle(&request(
                        "load",
                        "load_circuit",
                        &[("format", text(format)), ("dump", text(&dump))],
                    ));
                    assert_eq!(
                        loaded.get("ok"),
                        Some(&Value::Bool(true)),
                        "{}",
                        loaded.to_json()
                    );
                    let id = engine
                        .circuit
                        .elements
                        .iter()
                        .find(|e| e.kind == "inductor")
                        .unwrap()
                        .id
                        .clone();
                    engine.circuit.settings.adaptive = false;
                    for _ in 0..2 {
                        engine.circuit.reset();
                        let outcome = engine.circuit.step(5e-6, 1);
                        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
                        let current = engine.circuit.measurement(&id, "current").unwrap();
                        // The reference evaluates L from the previous accepted current.
                        let inductance = if saturation > 0.0 { 0.1 / 2.0 } else { 0.1 };
                        let scale = if mode == 1.0 { 1.0 } else { 0.5 };
                        let expected = 0.5 / (1.0 + 100.0 * 5e-6 * scale / inductance);
                        assert!(
                            (current - expected).abs() < 1e-10,
                            "{format}, mode {mode}, Isat {saturation}: {current} vs {expected}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn imported_inductor_configured_current_survives_save_reopen_and_reset() {
        for (format, dump, expected) in [
            (
                "text",
                include_str!("../../tests/fixtures/18-inductor-state-text.txt"),
                0.3,
            ),
            (
                "xml",
                include_str!("../../tests/fixtures/17-inductor-unsupported-state-xml.xml"),
                0.2,
            ),
        ] {
            let mut engine = Engine::new();
            engine.handle(&request("create", "create", &[]));
            let loaded = engine.handle(&request(
                "load",
                "load_circuit",
                &[("format", text(format)), ("dump", text(dump))],
            ));
            assert_eq!(
                loaded.get("ok"),
                Some(&Value::Bool(true)),
                "{}",
                loaded.to_json()
            );
            let saved = engine
                .handle(&request("save", "export_circuit", &[]))
                .get("result")
                .unwrap()
                .to_json();
            let loaded = engine.handle(&request(
                "reopen",
                "load_circuit",
                &[("format", text("electrow-json")), ("dump", text(&saved))],
            ));
            assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
            engine.circuit.reset();
            let inductor = engine
                .circuit
                .elements
                .iter()
                .find(|e| e.kind == "inductor")
                .unwrap();
            assert_eq!(inductor.params.get("initial_current_a"), Some(&expected));
            assert_eq!(inductor.params.get("integration_mode"), Some(&1.0));
        }
    }

    #[test]
    fn inductor_initial_current_survives_document_save_and_reopen() {
        let doc = r#"{"format":"electrow-circuit","version":1,"circuit_id":"inductor",
          "elements":[{"id":"l1","kind":"inductor","nodes":["n1","gnd"],
            "params":{"inductance_h":0.1,"initial_current_a":0.5,
              "saturation_current_a":0.8,"integration_mode":1}}]}"#;
        let mut engine = Engine::new();
        engine.handle(&request("create", "create", &[]));
        let loaded = engine.handle(&request(
            "load",
            "load_circuit",
            &[("format", text("electrow-json")), ("dump", text(doc))],
        ));
        assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
        let exported = engine.handle(&request("save", "export_circuit", &[]));
        assert_eq!(exported.get("ok"), Some(&Value::Bool(true)));
        let saved = exported.get("result").unwrap().to_json();
        let mut reopened = Engine::new();
        reopened.handle(&request("create", "create", &[]));
        let loaded = reopened.handle(&request(
            "reopen",
            "load_circuit",
            &[("format", text("electrow-json")), ("dump", text(&saved))],
        ));
        assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
        let inductor = reopened
            .circuit
            .elements
            .iter()
            .find(|e| e.id == "l1")
            .unwrap();
        assert_eq!(inductor.params.get("initial_current_a"), Some(&0.5));
        assert_eq!(inductor.params.get("saturation_current_a"), Some(&0.8));
        assert_eq!(inductor.params.get("integration_mode"), Some(&1.0));
    }

    #[test]
    fn imported_transmission_lines_preserve_delay_matched_level_and_reset() {
        for (format, source) in [
            (
                "text",
                include_str!("../../tests/fixtures/18-transmission-line-driven-text.txt"),
            ),
            (
                "xml",
                include_str!("../../tests/fixtures/18-transmission-line-driven-xml.xml"),
            ),
        ] {
            let mut engine = Engine::new();
            engine.handle(&request("create", "create", &[]));
            let loaded = engine.handle(&request(
                "load",
                "load_circuit",
                &[("format", text(format)), ("dump", text(source))],
            ));
            assert_eq!(
                loaded.get("ok"),
                Some(&Value::Bool(true)),
                "{}",
                loaded.to_json()
            );
            let saved = circuit_doc::document_to_json(&engine.export_document()).to_json();
            for round in 0..2 {
                if round == 1 {
                    let loaded = engine.handle(&request(
                        "reopen",
                        "load_circuit",
                        &[("format", text("electrow-json")), ("dump", text(&saved))],
                    ));
                    assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
                }
                engine.circuit.settings.adaptive = false;
                engine.circuit.reset();
                let line = engine
                    .circuit
                    .elements
                    .iter()
                    .find(|e| e.kind == "transmission_line")
                    .unwrap();
                let nodes = line.nodes.clone();
                assert!(!engine.circuit.step(5e-6, 10).failed);
                let early = engine
                    .circuit
                    .differential_voltage(&nodes[1], &nodes[3])
                    .unwrap();
                assert!(early.abs() < 1e-9, "{format}: output before delay {early}");
                assert!(!engine.circuit.step(5e-6, 40).failed);
                let late = engine
                    .circuit
                    .differential_voltage(&nodes[1], &nodes[3])
                    .unwrap();
                assert!((late - 0.5).abs() < 1e-6, "{format}: matched output {late}");
                engine.circuit.reset();
                assert!(!engine.circuit.step(5e-6, 10).failed);
                let reset = engine
                    .circuit
                    .differential_voltage(&nodes[1], &nodes[3])
                    .unwrap();
                assert!(
                    reset.abs() < 1e-9,
                    "{format}: reset retained propagation history {reset}"
                );
            }
        }
    }

    #[test]
    fn tapped_and_custom_transformer_imports_preserve_loaded_winding_ratios() {
        for (format, kind, source) in [
            (
                "text",
                "tapped_transformer",
                include_str!("../../tests/fixtures/18-tapped-transformer-driven-text.txt"),
            ),
            (
                "xml",
                "tapped_transformer",
                include_str!("../../tests/fixtures/18-tapped-transformer-driven-xml.xml"),
            ),
            (
                "text",
                "custom_transformer",
                include_str!("../../tests/fixtures/18-custom-transformer-driven-text.txt"),
            ),
            (
                "xml",
                "custom_transformer",
                include_str!("../../tests/fixtures/18-custom-transformer-driven-xml.xml"),
            ),
        ] {
            let mut engine = Engine::new();
            engine.handle(&request("create", "create", &[]));
            let loaded = engine.handle(&request(
                "load",
                "load_circuit",
                &[("format", text(format)), ("dump", text(source))],
            ));
            assert_eq!(
                loaded.get("ok"),
                Some(&Value::Bool(true)),
                "{}",
                loaded.to_json()
            );
            let saved = circuit_doc::document_to_json(&engine.export_document()).to_json();
            for round in 0..2 {
                if round == 1 {
                    let loaded = engine.handle(&request(
                        "reopen",
                        "load_circuit",
                        &[("format", text("electrow-json")), ("dump", text(&saved))],
                    ));
                    assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
                }
                engine.circuit.settings.adaptive = false;
                engine.circuit.reset();
                let result = engine.circuit.step(5e-6, 50);
                assert!(!result.failed, "{:?}", result.diagnostics);
                let element = engine
                    .circuit
                    .elements
                    .iter()
                    .find(|e| e.kind == kind)
                    .unwrap();
                let n = &element.nodes;
                let primary = engine.circuit.differential_voltage(&n[0], &n[1]).unwrap();
                let last = if kind == "tapped_transformer" { 4 } else { 3 };
                let secondary = engine
                    .circuit
                    .differential_voltage(&n[2], &n[last])
                    .unwrap();
                assert!(primary.abs() > 0.9, "{format} {kind}: primary={primary}, nodes={n:?}, t={}, elements={:?}, voltages={:?}", engine.circuit.time_s(), engine.circuit.elements, engine.circuit.node_voltages());
                assert!(
                    (secondary / primary - 2.0).abs() < 0.02,
                    "{format} {kind}: {secondary}/{primary}"
                );
                if kind == "tapped_transformer" {
                    let half = engine.circuit.differential_voltage(&n[3], &n[4]).unwrap();
                    assert!((half / primary - 1.0).abs() < 0.01);
                }
            }
        }
    }

    #[test]
    fn reversed_transformer_reference_records_invert_physical_load_voltage() {
        for (format, source) in [
            (
                "text",
                include_str!("../../tests/fixtures/18-transformer-driven-text.txt"),
            ),
            (
                "xml",
                include_str!("../../tests/fixtures/18-transformer-driven-xml.xml"),
            ),
        ] {
            let dump = if format == "text" {
                source.replace("T 0 0 128 32 0", "T 0 0 128 32 4")
            } else {
                source.replace("<T x=\"0 0 128 32\" f=\"0\"", "<T x=\"0 0 128 32\" f=\"4\"")
            };
            let mut engine = Engine::new();
            engine.handle(&request("create", "create", &[]));
            let loaded = engine.handle(&request(
                "load",
                "load_circuit",
                &[("format", text(format)), ("dump", text(&dump))],
            ));
            assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
            engine.circuit.settings.adaptive = false;
            let result = engine.circuit.step(5e-6, 50);
            assert!(!result.failed, "{:?}", result.diagnostics);
            let source = engine
                .circuit
                .elements
                .iter()
                .find(|e| e.kind == "sine_source")
                .unwrap();
            let load = engine
                .circuit
                .elements
                .iter()
                .find(|e| e.kind == "resistor")
                .unwrap();
            let input = engine
                .circuit
                .differential_voltage(&source.nodes[0], &source.nodes[1])
                .unwrap();
            let output = engine
                .circuit
                .differential_voltage(&load.nodes[0], &load.nodes[1])
                .unwrap();
            assert!(
                (output / input + 2.0).abs() < 0.02,
                "{format}: physical load ratio {}",
                output / input
            );
        }
    }

    #[test]
    fn driven_transformer_text_and_xml_preserve_loaded_turns_ratio_after_reopen() {
        for (format, source) in [
            (
                "text",
                include_str!("../../tests/fixtures/18-transformer-driven-text.txt"),
            ),
            (
                "xml",
                include_str!("../../tests/fixtures/18-transformer-driven-xml.xml"),
            ),
        ] {
            let mut engine = Engine::new();
            engine.handle(&request("create", "create", &[]));
            let loaded = engine.handle(&request(
                "load",
                "load_circuit",
                &[("format", text(format)), ("dump", text(source))],
            ));
            assert_eq!(
                loaded.get("ok"),
                Some(&Value::Bool(true)),
                "{}",
                loaded.to_json()
            );
            for round in 0..2 {
                if round == 1 {
                    let saved = circuit_doc::document_to_json(&engine.export_document()).to_json();
                    let loaded = engine.handle(&request(
                        "reopen",
                        "load_circuit",
                        &[("format", text("electrow-json")), ("dump", text(&saved))],
                    ));
                    assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
                }
                engine.circuit.settings.adaptive = false;
                engine.circuit.reset();
                let result = engine.circuit.step(5e-6, 50);
                assert!(!result.failed, "{:?}", result.diagnostics);
                let transformer = engine
                    .circuit
                    .elements
                    .iter()
                    .find(|e| e.kind == "transformer")
                    .unwrap();
                let n = &transformer.nodes;
                let primary = engine.circuit.differential_voltage(&n[0], &n[2]).unwrap();
                let secondary = engine.circuit.differential_voltage(&n[1], &n[3]).unwrap();
                assert!(primary.abs() > 0.9, "{format}: primary {primary}");
                assert!(
                    (secondary / primary - 2.0).abs() < 0.02,
                    "{format}: {secondary}/{primary}"
                );
            }
        }
    }

    #[test]
    fn imported_spst_latching_and_momentary_switches_match_load_current_and_reset() {
        for (format, source) in [
            (
                "text",
                include_str!("../../tests/fixtures/18-switch-powered-text.txt"),
            ),
            (
                "xml",
                include_str!("../../tests/fixtures/18-switch-powered-xml.xml"),
            ),
        ] {
            for momentary in [false, true] {
                let dump = if momentary {
                    source.to_string()
                } else {
                    source.replace("true", "false")
                };
                let mut engine = Engine::new();
                engine.handle(&request("create", "create", &[]));
                let loaded = engine.handle(&request(
                    "load",
                    "load_circuit",
                    &[("format", text(format)), ("dump", text(&dump))],
                ));
                assert_eq!(
                    loaded.get("ok"),
                    Some(&Value::Bool(true)),
                    "{}",
                    loaded.to_json()
                );
                let switch = engine
                    .circuit
                    .elements
                    .iter()
                    .find(|e| e.kind == "switch")
                    .unwrap()
                    .id
                    .clone();
                let load = engine
                    .circuit
                    .elements
                    .iter()
                    .find(|e| {
                        e.kind == "resistor" && e.params.get("resistance_ohm") == Some(&1000.0)
                    })
                    .unwrap()
                    .id
                    .clone();
                assert!(!engine.circuit.step(5e-6, 2).failed);
                let released = engine.circuit.measurement(&load, "current").unwrap();
                assert!((released - 5.0 / 1_001_000.0).abs() < 1e-10);
                engine
                    .circuit
                    .set_parameter(&switch, "closed", 1.0)
                    .unwrap();
                assert!(!engine.circuit.step(5e-6, 2).failed);
                let pressed = engine.circuit.measurement(&load, "current").unwrap();
                assert!((pressed - 0.005).abs() < 1e-8);
                let saved = engine.export_document();
                let saved_switch = saved.elements.iter().find(|e| e.id == switch).unwrap();
                assert_eq!(
                    saved_switch.params["closed"],
                    if momentary { 0.0 } else { 1.0 }
                );
                engine.circuit.reset();
                assert!(!engine.circuit.step(5e-6, 2).failed);
                let reset = engine.circuit.measurement(&load, "current").unwrap();
                assert!((reset - if momentary { released } else { pressed }).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn unsupported_spst_positions_report_records_without_becoming_open_switches() {
        let imported =
            falstad::parse_falstad_text("$ 0 5e-6 10 63 10\ns 0 0 100 0 0 2 false\n").unwrap();
        assert!(imported.document.elements.is_empty());
        assert_eq!(imported.unsupported.len(), 1);
        assert!(imported.unsupported[0].reason.contains("position"));
        let imported = xml_import::parse_xml_import(
            "<circuit f=\"0\" ts=\"5e-6\" vr=\"10\"><s x=\"0 0 100 0\" f=\"0\" p=\"2\"/></circuit>",
        )
        .unwrap();
        assert!(imported.document.elements.is_empty());
        assert_eq!(imported.unsupported.len(), 1);
        assert!(imported.unsupported[0].reason.contains("position"));
    }

    #[test]
    fn unsupported_linked_center_off_and_multi_throw_switch_records_are_explicit() {
        let imported = falstad::parse_falstad_text(include_str!(
            "../../tests/fixtures/18-switch-unsupported-text.txt"
        ))
        .unwrap();
        assert!(imported.document.elements.is_empty());
        assert_eq!(imported.unsupported.len(), 3);
        assert!(imported
            .unsupported
            .iter()
            .all(|record| record.type_token == "S"));
        let imported = xml_import::parse_xml_import(include_str!(
            "../../tests/fixtures/18-switch-unsupported-xml.xml"
        ))
        .unwrap();
        assert!(imported.document.elements.is_empty());
        assert_eq!(imported.unsupported.len(), 3);
        assert!(imported
            .unsupported
            .iter()
            .all(|record| record.type_token == "S"));
    }

    #[test]
    fn momentary_switch_reference_formats_load_released_and_round_trip_flag() {
        for (format, dump) in [
            (
                "text",
                include_str!("../../tests/fixtures/18-momentary-text.txt"),
            ),
            (
                "xml",
                include_str!("../../tests/fixtures/18-momentary-xml.xml"),
            ),
        ] {
            let mut engine = Engine::new();
            engine.handle(&request("create", "create", &[]));
            let loaded = engine.handle(&request(
                "load",
                "load_circuit",
                &[("format", text(format)), ("dump", text(dump))],
            ));
            assert_eq!(
                loaded.get("ok"),
                Some(&Value::Bool(true)),
                "{}",
                loaded.to_json()
            );
            let doc = engine.export_document();
            assert_eq!(doc.elements[0].params["closed"], 0.0);
            assert_eq!(doc.elements[0].params["momentary"], 1.0);
            let text_export = falstad::export_falstad_text(&doc);
            assert!(text_export.skipped.is_empty());
            let parsed = falstad::parse_falstad_text(&text_export.text).unwrap();
            assert_eq!(parsed.document.elements[0].params["momentary"], 1.0);
            let xml_export = xml_export::export_xml(&doc);
            assert!(xml_export.skipped.is_empty());
            let parsed = xml_import::parse_xml_import(&xml_export.text).unwrap();
            assert_eq!(parsed.document.elements[0].params["momentary"], 1.0);
        }
    }

    #[test]
    fn momentary_switch_document_reopens_released_and_export_does_not_release_live_press() {
        let doc = r#"{"format":"electrow-circuit","version":1,"circuit_id":"button","elements":[
          {"id":"button","kind":"switch","nodes":["a","b"],"params":{"momentary":1,"closed":1}}]}"#;
        let mut engine = Engine::new();
        engine.handle(&request("create", "create", &[]));
        let loaded = engine.handle(&request(
            "load",
            "load_circuit",
            &[("format", text("electrow-json")), ("dump", text(doc))],
        ));
        assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
        assert_eq!(engine.circuit.elements[0].params["closed"], 0.0);
        engine
            .circuit
            .set_parameter("button", "closed", 1.0)
            .unwrap();
        let saved = engine.export_document();
        assert_eq!(saved.elements[0].params["closed"], 0.0);
        assert_eq!(engine.circuit.elements[0].params["closed"], 1.0);
    }

    #[test]
    fn delayed_relay_configuration_survives_document_round_trip_and_reset() {
        let doc = r#"{"format":"electrow-circuit","version":1,"circuit_id":"delayed",
          "elements":[{"id":"k1","kind":"relay_spdt",
            "nodes":["coil","gnd","common","no","nc"],
            "params":{"pickup_delay_s":0.02,"dropout_delay_s":0.03,"current_filter_s":0.001}}]}"#;
        let mut engine = Engine::new();
        engine.handle(&request("create", "create", &[]));
        let loaded = engine.handle(&request(
            "load",
            "load_circuit",
            &[("format", text("electrow-json")), ("dump", text(doc))],
        ));
        assert_eq!(
            loaded.get("ok"),
            Some(&Value::Bool(true)),
            "{}",
            loaded.to_json()
        );
        let saved = engine
            .handle(&request("save", "export_circuit", &[]))
            .get("result")
            .unwrap()
            .to_json();
        let mut reopened = Engine::new();
        reopened.handle(&request("create", "create", &[]));
        let loaded = reopened.handle(&request(
            "reopen",
            "load_circuit",
            &[("format", text("electrow-json")), ("dump", text(&saved))],
        ));
        assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
        reopened.circuit.reset();
        let relay = &reopened.circuit.elements[0];
        assert_eq!(relay.params.get("pickup_delay_s"), Some(&0.02));
        assert_eq!(relay.params.get("dropout_delay_s"), Some(&0.03));
        assert_eq!(relay.params.get("current_filter_s"), Some(&0.001));
    }

    #[test]
    fn relay_pair_identity_loads_and_exports_without_document_version_change() {
        let relay_doc = r#"{
          "format":"electrow-circuit","version":1,"circuit_id":"paired",
          "elements":[
            {"id":"ground","kind":"ground","nodes":["gnd"]},
            {"id":"coil","kind":"relay_coil","relay_id":"k1","nodes":["drive","gnd"]},
            {"id":"contacts","kind":"relay_contact","relay_id":"k1","nodes":["com","no","nc"]}
          ]
        }"#;
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let loaded = engine.handle(&request(
            "c2",
            "load_circuit",
            &[("format", text("electrow-json")), ("dump", text(relay_doc))],
        ));
        assert_eq!(loaded.get("ok"), Some(&Value::Bool(true)));
        assert!(!engine.circuit.diagnostics.iter().any(
            |diagnostic| matches!(diagnostic, solver::Diagnostic::InvalidValue { parameter, .. } if parameter == "relay_pair")
        ));
        assert_eq!(
            engine
                .circuit
                .elements
                .iter()
                .find(|element| element.id == "coil")
                .unwrap()
                .relay_id
                .as_deref(),
            Some("k1")
        );
        let exported = engine.handle(&request("c3", "export_circuit", &[]));
        let result = exported.get("result").unwrap();
        assert_eq!(result.get("version"), Some(&num(1.0)));
        let elements = result.get("elements").and_then(Value::as_array).unwrap();
        assert!(elements
            .iter()
            .filter(|element| matches!(
                element.get("kind").and_then(Value::as_str),
                Some("relay_coil" | "relay_contact")
            ))
            .all(|element| element.get("relay_id") == Some(&text("k1"))));
    }

    #[test]
    fn falstad_text_load_builds_topology() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[("circuit_id", text("half"))]));
        let response = engine.handle(&request(
            "c2",
            "load_circuit",
            &[("format", text("falstad-text")), ("dump", text(DIVIDER))],
        ));
        assert_eq!(response.get("ok"), Some(&Value::Bool(true)));
        // v source + 2 resistors + 2 wires
        assert_eq!(engine.circuit.elements.len(), 5);
        let r1 = engine
            .circuit
            .elements
            .iter()
            .find(|e| e.kind == "resistor")
            .unwrap();
        assert_eq!(r1.params.get("resistance_ohm"), Some(&10000.0));
        // One node in common between r1 and r2
        let resistors: Vec<_> = engine
            .circuit
            .elements
            .iter()
            .filter(|e| e.kind == "resistor")
            .collect();
        assert_eq!(resistors[0].nodes[1], resistors[1].nodes[0]);
    }

    #[test]
    fn xml_magnetics_load_builds_dynamic_topology() {
        let mut engine = Engine::new();
        engine.handle(&request(
            "c1",
            "create",
            &[("circuit_id", text("xml-magnetics"))],
        ));
        let response = engine.handle(&request(
            "c2",
            "load_circuit",
            &[("format", text("xml")), ("dump", text(MAGNETICS_XML))],
        ));
        assert_eq!(response.get("ok"), Some(&Value::Bool(true)));
        assert_eq!(engine.circuit.elements.len(), 3);

        let tapped = engine
            .circuit
            .elements
            .iter()
            .find(|element| element.kind == "tapped_transformer")
            .unwrap();
        assert_eq!(tapped.nodes.len(), 5);
        assert_eq!(tapped.params.get("turns_ratio"), Some(&2.0));

        let custom = engine
            .circuit
            .elements
            .iter()
            .find(|element| element.kind == "custom_transformer")
            .unwrap();
        assert_eq!(custom.nodes.len(), 5);
        let document = engine.loaded_document.as_ref().unwrap();
        assert_eq!(
            document
                .elements
                .iter()
                .find(|element| element.kind == "custom_transformer")
                .unwrap()
                .winding_description
                .as_deref(),
            Some("1+1:-2")
        );

        let line = engine
            .circuit
            .elements
            .iter()
            .find(|element| element.kind == "transmission_line")
            .unwrap();
        assert_eq!(line.nodes.len(), 4);
        assert_eq!(line.params.get("characteristic_impedance_ohm"), Some(&50.0));
    }

    #[test]
    fn share_link_commands_encode_decode_the_export_subset() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[("circuit_id", text("link"))]));
        engine.handle(&request(
            "c2",
            "load_circuit",
            &[("format", text("falstad-text")), ("dump", text(DIVIDER))],
        ));
        let encoded = engine.handle(&request("c3", "encode_link", &[]));
        assert_eq!(encoded.get("ok"), Some(&Value::Bool(true)));
        let result = encoded.get("result").unwrap();
        assert_eq!(result.get("format"), Some(&text("text")));
        assert_eq!(result.get("element_count"), Some(&num(5.0)));
        let payload = result.get("payload").and_then(Value::as_str).unwrap();

        let decoded = engine.handle(&request(
            "c4",
            "decode_link",
            &[("kind", text("electrow")), ("payload", text(payload))],
        ));
        assert_eq!(decoded.get("ok"), Some(&Value::Bool(true)));
        let text_dump = decoded
            .get("result")
            .and_then(|r| r.get("text"))
            .and_then(Value::as_str)
            .unwrap();
        assert!(
            text_dump.starts_with("$ "),
            "unexpected dump: {text_dump:?}"
        );
        assert_eq!(text_dump.lines().count(), 6);

        let preview = engine.handle(&request(
            "c5",
            "import_preview",
            &[("format", text("text")), ("dump", text(text_dump))],
        ));
        assert_eq!(preview.get("ok"), Some(&Value::Bool(true)));
        assert_eq!(
            preview.get("result").and_then(|r| r.get("element_count")),
            Some(&num(5.0))
        );
    }

    #[test]
    fn decode_link_is_available_before_a_circuit_and_enforces_limits() {
        let mut engine = Engine::new();
        let ctz = engine.handle(&request(
            "c1",
            "decode_link",
            &[("kind", text("ctz")), ("payload", text("CQAgjCAMB0l3BWcMBMcUHYMGZIA4UA2ATmIxAUgpABZsKBTAWjDACgAncDQkPKlDSr8oySGzTkwPPlTAo8s2iADCAGQDSALgCSAOQBqWle0khBwgUJDYUy9dv1GVKCZHIXwNGubyKw3vaauobG2G5SMgE+0rxgxHY+DiHONJzcvCKxXj5y8OnZ0ebWRXlw6Z5FniJl4kA"))],
        ));
        assert_eq!(ctz.get("ok"), Some(&Value::Bool(true)));
        let decoded = ctz
            .get("result")
            .and_then(|r| r.get("text"))
            .and_then(Value::as_str)
            .unwrap();
        assert!(decoded.starts_with("$ "));

        let oversized = engine.handle(&request(
            "c2",
            "decode_link",
            &[
                ("kind", text("electrow")),
                ("payload", text("A".repeat(40_000))),
            ],
        ));
        assert_eq!(oversized.get("ok"), Some(&Value::Bool(false)));
        assert_eq!(
            oversized.get("error").and_then(|e| e.get("code")),
            Some(&text("link_too_large"))
        );
    }

    #[test]
    fn invalid_document_is_rejected_with_diagnostics() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let response = engine.handle(&request(
            "c2",
            "load_circuit",
            &[
                ("format", text("electrow-json")),
                ("dump", text("{\"version\": 99}")),
            ],
        ));
        assert_eq!(response.get("ok"), Some(&Value::Bool(false)));
        let error = response.get("error").unwrap();
        assert_eq!(error.get("code"), Some(&text("invalid_document")));
        assert!(
            error
                .get("diagnostics")
                .and_then(Value::as_array)
                .unwrap()
                .len()
                >= 3
        );
    }

    #[test]
    fn export_reflects_current_circuit_state() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[("circuit_id", text("built"))]));
        let add = Value::Array(vec![obj(&[
            ("op", text("add")),
            ("element_id", text("r1")),
            ("kind", text("resistor")),
            ("node_ids", Value::Array(vec![text("n0"), text("n1")])),
        ])]);
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", add)],
        ));
        let response = engine.handle(&request("c3", "export_circuit", &[]));
        assert_eq!(response.get("ok"), Some(&Value::Bool(true)));
        let result = response.get("result").unwrap();
        assert_eq!(result.get("circuit_id"), Some(&text("built")));
        assert_eq!(
            result
                .get("elements")
                .and_then(Value::as_array)
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn falstad_text_reports_unsupported_records() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let dump = "$ 0 5.0E-6 10 63 10.0\nr 0 0 1 1 0 1000\n403 300 300 340 300 1\n";
        let response = engine.handle(&request(
            "c2",
            "load_circuit",
            &[("format", text("falstad-text")), ("dump", text(dump))],
        ));
        assert_eq!(response.get("ok"), Some(&Value::Bool(true)));
        let unsupported = response
            .get("result")
            .and_then(|r| r.get("unsupported"))
            .and_then(Value::as_array)
            .unwrap();
        assert_eq!(unsupported.len(), 1);
        assert_eq!(unsupported[0].get("type_token"), Some(&text("403")));
    }
}

#[cfg(test)]
mod atomic_tests {
    use super::*;

    fn is_ok(response: &Value) -> bool {
        response.get("ok") == Some(&Value::Bool(true))
    }

    fn request(id: &str, cmd: &str, args: &[(&str, Value)]) -> Value {
        obj(&[
            ("v", num(1.0)),
            ("id", text(id)),
            ("cmd", text(cmd)),
            ("args", obj(args)),
        ])
    }

    #[test]
    fn multi_key_parameter_edit_is_atomic() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let add = Value::Array(vec![obj(&[
            ("op", text("add")),
            ("element_id", text("d1")),
            ("kind", text("diode")),
            ("node_ids", Value::Array(vec![text("n0"), text("n1")])),
        ])]);
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", add)],
        ));
        let bad = engine.handle(&request(
            "c3",
            "parameter_edit",
            &[
                ("base_revision", num(2.0)),
                ("element_id", text("d1")),
                (
                    "params",
                    obj(&[("emission", num(2.5)), ("is_a", num(-1.0))]),
                ),
            ],
        ));
        assert_eq!(bad.get("ok"), Some(&Value::Bool(false)));
        let element = engine
            .circuit
            .elements
            .iter()
            .find(|e| e.id == "d1")
            .unwrap();
        assert_eq!(element.params.get("emission"), Some(&1.0));
        let good = engine.handle(&request(
            "c4",
            "parameter_edit",
            &[
                ("base_revision", num(2.0)),
                ("element_id", text("d1")),
                (
                    "params",
                    obj(&[("emission", num(2.5)), ("is_a", num(1e-9))]),
                ),
            ],
        ));
        assert_eq!(good.get("ok"), Some(&Value::Bool(true)));
        let element = engine
            .circuit
            .elements
            .iter()
            .find(|e| e.id == "d1")
            .unwrap();
        assert_eq!(element.params.get("emission"), Some(&2.5));
        assert_eq!(element.params.get("is_a"), Some(&1e-9));
    }

    #[test]
    fn custom_winding_description_edit_is_atomic_and_exported() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let add = Value::Array(vec![obj(&[
            ("op", text("add")),
            ("element_id", text("tx")),
            ("kind", text("custom_transformer")),
            (
                "node_ids",
                Value::Array(vec![text("p"), text("p2"), text("s"), text("s2")]),
            ),
        ])]);
        let added = engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", add)],
        ));
        assert!(is_ok(&added));

        let invalid = engine.handle(&request(
            "c3",
            "winding_description_edit",
            &[
                ("base_revision", num(2.0)),
                ("element_id", text("tx")),
                ("winding_description", text("1:1:1")),
                (
                    "nodes",
                    Value::Array(vec![
                        text("a"),
                        text("b"),
                        text("c"),
                        text("d"),
                        text("e"),
                        text("f"),
                    ]),
                ),
            ],
        ));
        assert!(!is_ok(&invalid));
        assert_eq!(engine.revision(), 2);
        assert_eq!(engine.circuit.elements[0].nodes.len(), 4);

        let updated = engine.handle(&request(
            "c4",
            "winding_description_edit",
            &[
                ("base_revision", num(2.0)),
                ("element_id", text("tx")),
                ("winding_description", text("1+1:1")),
                (
                    "nodes",
                    Value::Array(vec![text("a"), text("b"), text("c"), text("d"), text("e")]),
                ),
            ],
        ));
        assert!(is_ok(&updated), "{updated:?}");
        let exported = engine.handle(&request("c5", "export_circuit", &[]));
        let elements = exported
            .get("result")
            .and_then(|result| result.get("elements"))
            .and_then(Value::as_array)
            .unwrap();
        let transformer = elements
            .iter()
            .find(|element| element.get("id") == Some(&text("tx")))
            .unwrap();
        assert_eq!(transformer.get("winding_description"), Some(&text("1+1:1")));
        assert_eq!(
            transformer
                .get("nodes")
                .and_then(Value::as_array)
                .unwrap()
                .len(),
            5
        );
    }

    #[test]
    fn geometry_survives_topology_edit_and_export() {
        let mut engine = Engine::new();
        engine.handle(&request("c1", "create", &[]));
        let add = Value::Array(vec![obj(&[
            ("op", text("add")),
            ("element_id", text("r1")),
            ("kind", text("resistor")),
            ("node_ids", Value::Array(vec![text("n0"), text("n1")])),
            (
                "geometry",
                obj(&[
                    ("x1", num(100.0)),
                    ("y1", num(50.0)),
                    ("x2", num(180.0)),
                    ("y2", num(50.0)),
                ]),
            ),
        ])]);
        engine.handle(&request(
            "c2",
            "topology_edit",
            &[("base_revision", num(1.0)), ("ops", add)],
        ));
        let export = engine.handle(&request("c3", "export_circuit", &[]));
        let elements = export
            .get("result")
            .and_then(|r| r.get("elements"))
            .and_then(Value::as_array)
            .unwrap();
        let resistor = elements
            .iter()
            .find(|e| e.get("id") == Some(&text("r1")))
            .unwrap();
        let geometry = resistor.get("geometry").unwrap();
        assert_eq!(geometry.get("x1"), Some(&num(100.0)));
        assert_eq!(geometry.get("x2"), Some(&num(180.0)));

        let remove = Value::Array(vec![obj(&[
            ("op", text("remove")),
            ("element_id", text("r1")),
        ])]);
        engine.handle(&request(
            "c4",
            "topology_edit",
            &[("base_revision", num(2.0)), ("ops", remove)],
        ));
        let export = engine.handle(&request("c5", "export_circuit", &[]));
        let elements = export
            .get("result")
            .and_then(|r| r.get("elements"))
            .and_then(Value::as_array)
            .unwrap();
        assert!(elements.is_empty());
    }

    #[test]
    fn model_list_returns_registry_metadata() {
        let mut engine = Engine::new();
        let response = engine.handle(&request("c1", "model_list", &[]));
        assert_eq!(response.get("ok"), Some(&Value::Bool(true)));
        let models = response
            .get("result")
            .and_then(|r| r.get("models"))
            .and_then(Value::as_array)
            .unwrap();
        let vactrol = models
            .iter()
            .find(|m| m.get("kind") == Some(&text("vactrol")))
            .unwrap();
        assert_eq!(
            vactrol
                .get("terminals")
                .and_then(Value::as_array)
                .unwrap()
                .len(),
            4
        );
        let params = vactrol.get("params").and_then(Value::as_array).unwrap();
        assert!(params
            .iter()
            .any(|p| p.get("key") == Some(&text("turn_on_s"))));
    }
}
