use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

use crate::json::Value;
use crate::models;

pub const DEFAULT_DT_S: f64 = 5e-6;
const MAX_STEP_DIAGNOSTICS: usize = 16;
const MAX_TRANSMISSION_HISTORY_SAMPLES: usize = 1_000_000;
const PIVOT_EPSILON: f64 = 1e-12;

#[derive(Clone, Debug, PartialEq)]
pub enum Diagnostic {
    NoGround {
        node_id: String,
    },
    FloatingNode {
        node_id: String,
    },
    NoSource,
    OpenPath {
        element_id: String,
    },
    OpenLoop,
    SingularMatrix,
    InvalidValue {
        element_id: String,
        parameter: String,
    },
    RatingExceeded {
        element_id: String,
        parameter: String,
        value: f64,
        limit: f64,
    },
    NonConvergence {
        iterations: u32,
        change_v: f64,
    },
}

fn obj(entries: &[(&str, Value)]) -> Value {
    Value::Object(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), value.clone()))
            .collect(),
    )
}

impl Diagnostic {
    pub fn to_json(&self) -> Value {
        match self {
            Diagnostic::NoGround { node_id } => obj(&[
                ("kind", Value::String("no_ground".to_string())),
                ("node_id", Value::String(node_id.clone())),
            ]),
            Diagnostic::FloatingNode { node_id } => obj(&[
                ("kind", Value::String("floating_node".to_string())),
                ("node_id", Value::String(node_id.clone())),
            ]),
            Diagnostic::NoSource => obj(&[("kind", Value::String("no_source".to_string()))]),
            Diagnostic::OpenPath { element_id } => obj(&[
                ("kind", Value::String("open_path".to_string())),
                ("element_id", Value::String(element_id.clone())),
            ]),
            Diagnostic::OpenLoop => obj(&[("kind", Value::String("open_loop".to_string()))]),
            Diagnostic::SingularMatrix => {
                obj(&[("kind", Value::String("singular_matrix".to_string()))])
            }
            Diagnostic::InvalidValue {
                element_id,
                parameter,
            } => obj(&[
                ("kind", Value::String("invalid_value".to_string())),
                ("element_id", Value::String(element_id.clone())),
                ("parameter", Value::String(parameter.clone())),
            ]),
            Diagnostic::RatingExceeded {
                element_id,
                parameter,
                value,
                limit,
            } => obj(&[
                ("kind", Value::String("rating_exceeded".to_string())),
                ("element_id", Value::String(element_id.clone())),
                ("parameter", Value::String(parameter.clone())),
                ("value", Value::Number(*value)),
                ("limit", Value::Number(*limit)),
            ]),
            Diagnostic::NonConvergence {
                iterations,
                change_v,
            } => obj(&[
                ("kind", Value::String("non_convergence".to_string())),
                ("iterations", Value::Number(*iterations as f64)),
                ("change_v", Value::Number(*change_v)),
            ]),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Element {
    pub id: String,
    pub kind: String,
    pub nodes: Vec<String>,
    pub params: HashMap<String, f64>,
    pub winding_description: Option<String>,
    pub relay_id: Option<String>,
    pub control_element_id: Option<String>,
}

impl Element {
    pub fn new(id: String, kind: String, nodes: Vec<String>) -> Self {
        let mut params = models::model_spec(&kind)
            .map(|spec| spec.default_params())
            .unwrap_or_default();
        if matches!(kind.as_str(), "vcvs" | "vccs") && (3..=10).contains(&nodes.len()) {
            params.insert("input_count".to_string(), (nodes.len() - 2) as f64);
        }
        let winding_description = (kind == "custom_transformer")
            .then(|| models::default_custom_transformer_description(nodes.len()))
            .flatten();
        Self {
            id,
            kind,
            nodes,
            params,
            winding_description,
            relay_id: None,
            control_element_id: None,
        }
    }

    pub fn validate(&self) -> Result<(), Diagnostic> {
        let spec = models::model_spec(&self.kind).ok_or_else(|| Diagnostic::InvalidValue {
            element_id: self.id.clone(),
            parameter: "kind".to_string(),
        })?;
        let expected_terminals = if matches!(self.kind.as_str(), "vcvs" | "vccs") {
            let count = self.params.get("input_count").copied().unwrap_or(2.0);
            if !(1.0..=8.0).contains(&count) || count.fract() != 0.0 {
                return Err(Diagnostic::InvalidValue {
                    element_id: self.id.clone(),
                    parameter: "input_count".to_string(),
                });
            }
            2 + count as usize
        } else if self.kind == "custom_transformer" {
            let description =
                self.winding_description
                    .as_deref()
                    .ok_or_else(|| Diagnostic::InvalidValue {
                        element_id: self.id.clone(),
                        parameter: "winding_description".to_string(),
                    })?;
            models::parse_custom_transformer_description(description)
                .map_err(|_| Diagnostic::InvalidValue {
                    element_id: self.id.clone(),
                    parameter: "winding_description".to_string(),
                })?
                .node_count
        } else {
            spec.terminals.len()
        };
        if self.nodes.len() != expected_terminals {
            return Err(Diagnostic::InvalidValue {
                element_id: self.id.clone(),
                parameter: "nodes".to_string(),
            });
        }
        for param in spec.params {
            let value = self.params.get(param.key).copied().unwrap_or(param.default);
            if models::check_model_param_value(&self.kind, param, value).is_some() {
                return Err(Diagnostic::InvalidValue {
                    element_id: self.id.clone(),
                    parameter: param.key.to_string(),
                });
            }
        }
        if matches!(self.kind.as_str(), "relay_coil" | "relay_spdt") {
            let pickup = self.params.get("pickup_current_a").copied().unwrap_or(0.02);
            let dropout = self
                .params
                .get("dropout_current_a")
                .copied()
                .unwrap_or(0.01);
            if dropout >= pickup {
                return Err(Diagnostic::InvalidValue {
                    element_id: self.id.clone(),
                    parameter: "dropout_current_a".to_string(),
                });
            }
        }
        if matches!(self.kind.as_str(), "opamp" | "opamp_powered")
            && self.params.get("output_min_v").copied().unwrap_or(-15.0)
                >= self.params.get("output_max_v").copied().unwrap_or(15.0)
        {
            return Err(Diagnostic::InvalidValue {
                element_id: self.id.clone(),
                parameter: "output_min_v/output_max_v".to_string(),
            });
        }
        if self.kind == "opamp_powered"
            && self
                .params
                .get("output_current_limit_a")
                .is_some_and(|limit| !limit.is_finite() || *limit < 0.0)
        {
            return Err(Diagnostic::InvalidValue {
                element_id: self.id.clone(),
                parameter: "output_current_limit_a".to_string(),
            });
        }
        if matches!(self.kind.as_str(), "comparator" | "schmitt_trigger")
            && self.params.get("low_output_v").copied().unwrap_or(0.0)
                >= self.params.get("high_output_v").copied().unwrap_or(5.0)
        {
            return Err(Diagnostic::InvalidValue {
                element_id: self.id.clone(),
                parameter: "low_output_v/high_output_v".to_string(),
            });
        }
        if matches!(
            self.kind.as_str(),
            "analog_switch_spst"
                | "analog_switch_spdt"
                | "analog_mux_2to1"
                | "analog_mux_2to1_single_ended"
                | "analog_mux_4to1"
                | "analog_mux_8to1"
                | "analog_mux_16to1"
                | "analog_mux_32to1"
                | "analog_mux_64to1"
        ) && self.params.get("threshold_off_v").copied().unwrap_or(0.8)
            > self.params.get("threshold_on_v").copied().unwrap_or(2.0)
        {
            return Err(Diagnostic::InvalidValue {
                element_id: self.id.clone(),
                parameter: "threshold_off_v/threshold_on_v".to_string(),
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum Operation {
    Add {
        id: String,
        kind: String,
        nodes: Vec<String>,
    },
    Remove {
        id: String,
    },
    Connect {
        id: String,
        nodes: Vec<String>,
    },
    Disconnect {
        id: String,
    },
}

#[derive(Clone, Debug, Default)]
pub struct ElementState {
    pub v: f64,
    pub i: f64,
    pub v2: f64,
    pub v3: f64,
    pub g: f64,
    pub v4: f64,
    pub v5: f64,
    opamp_current_limit_direction: f64,
    pub coil_i: Vec<f64>,
    pub coil_v: Vec<f64>,
    pub scr_latched: bool,
    pub diac_latched: bool,
    pub diac_polarity: f64,
    pub triac_latched: bool,
    pub triac_polarity: f64,
    pub unijunction_latched: bool,
    pub bjt_avalanche_latched: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ScrStepState {
    VerifyPickup,
    Settled,
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub elements: HashMap<String, ElementState>,
    pub node_voltages: HashMap<String, f64>,
}

#[derive(Clone, Debug)]
pub struct SolverSettings {
    pub max_iterations: u32,
    pub convergence_tolerance_v: f64,
    pub max_diode_step_v: f64,
    pub min_dt_s: f64,
    pub max_dt_s: f64,
    pub max_halvings: u32,
    pub good_steps_before_growth: u32,
    pub adaptive: bool,
}

impl Default for SolverSettings {
    fn default() -> Self {
        Self {
            max_iterations: 100,
            convergence_tolerance_v: 0.01,
            max_diode_step_v: 0.1,
            min_dt_s: 5e-11,
            max_dt_s: DEFAULT_DT_S,
            max_halvings: 8,
            good_steps_before_growth: 3,
            adaptive: true,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct StepOutcome {
    pub steps_done: u64,
    pub advanced_s: f64,
    pub failed: bool,
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Default)]
struct Matrix {
    a: Vec<Vec<f64>>,
    b: Vec<f64>,
    node_count: usize,
}

impl Matrix {
    fn reset(&mut self, size: usize, node_count: usize) {
        if self.a.len() != size {
            self.a = vec![vec![0.0; size]; size];
        } else {
            for row in &mut self.a {
                row.fill(0.0);
            }
        }
        if self.b.len() != size {
            self.b = vec![0.0; size];
        } else {
            self.b.fill(0.0);
        }
        self.node_count = node_count;
    }

    fn node_row(&self, node: usize) -> Option<usize> {
        if node == 0 {
            None
        } else {
            Some(node - 1)
        }
    }

    fn stamp_diag(&mut self, a: usize, g: f64) {
        if let Some(i) = self.node_row(a) {
            self.a[i][i] += g;
        }
    }

    fn stamp_offdiag(&mut self, a: usize, b: usize, g: f64) {
        if let (Some(i), Some(j)) = (self.node_row(a), self.node_row(b)) {
            self.a[i][j] += g;
            self.a[j][i] += g;
        }
    }

    fn stamp_rhs(&mut self, a: usize, r: f64) {
        if let Some(i) = self.node_row(a) {
            self.b[i] += r;
        }
    }

    fn stamp_conductance(&mut self, a: usize, b: usize, g: f64) {
        if let Some(i) = self.node_row(a) {
            self.a[i][i] += g;
        }
        if let Some(j) = self.node_row(b) {
            self.a[j][j] += g;
        }
        if let (Some(i), Some(j)) = (self.node_row(a), self.node_row(b)) {
            self.a[i][j] -= g;
            self.a[j][i] -= g;
        }
    }

    fn stamp_current(&mut self, a: usize, b: usize, current: f64) {
        if let Some(i) = self.node_row(a) {
            self.b[i] -= current;
        }
        if let Some(j) = self.node_row(b) {
            self.b[j] += current;
        }
    }

    fn stamp_voltage_source(&mut self, a: usize, b: usize, voltage: f64, index: usize) {
        let row = self.node_count - 1 + index;
        if let Some(i) = self.node_row(a) {
            self.a[i][row] += 1.0;
            self.a[row][i] += 1.0;
        }
        if let Some(j) = self.node_row(b) {
            self.a[j][row] -= 1.0;
            self.a[row][j] -= 1.0;
        }
        self.b[row] = voltage;
    }

    fn stamp_vcvs(
        &mut self,
        a: usize,
        b: usize,
        control_a: usize,
        control_b: usize,
        gain: f64,
        index: usize,
        offset: f64,
    ) {
        let row = self.node_count - 1 + index;
        if let Some(i) = self.node_row(a) {
            self.a[i][row] += 1.0;
            self.a[row][i] += 1.0;
        }
        if let Some(i) = self.node_row(b) {
            self.a[i][row] -= 1.0;
            self.a[row][i] -= 1.0;
        }
        if let Some(i) = self.node_row(control_a) {
            self.a[row][i] -= gain;
        }
        if let Some(i) = self.node_row(control_b) {
            self.a[row][i] += gain;
        }
        self.b[row] = offset;
    }

    fn stamp_vcvs_affine(
        &mut self,
        a: usize,
        b: usize,
        controls: &[(usize, f64)],
        index: usize,
        offset: f64,
    ) {
        let row = self.node_count - 1 + index;
        if let Some(i) = self.node_row(a) {
            self.a[i][row] += 1.0;
            self.a[row][i] += 1.0;
        }
        if let Some(i) = self.node_row(b) {
            self.a[i][row] -= 1.0;
            self.a[row][i] -= 1.0;
        }
        for (control, gain) in controls {
            if let Some(i) = self.node_row(*control) {
                self.a[row][i] -= gain;
            }
        }
        self.b[row] = offset;
    }

    fn stamp_cccs(&mut self, a: usize, b: usize, gain: f64, control_index: usize) {
        let column = self.node_count - 1 + control_index;
        if let Some(i) = self.node_row(a) {
            self.a[i][column] += gain;
        }
        if let Some(i) = self.node_row(b) {
            self.a[i][column] -= gain;
        }
    }

    fn stamp_ccvs(
        &mut self,
        a: usize,
        b: usize,
        gain: f64,
        index: usize,
        control_index: usize,
        offset: f64,
    ) {
        let row = self.node_count - 1 + index;
        let column = self.node_count - 1 + control_index;
        if let Some(i) = self.node_row(a) {
            self.a[i][row] += 1.0;
            self.a[row][i] += 1.0;
        }
        if let Some(i) = self.node_row(b) {
            self.a[i][row] -= 1.0;
            self.a[row][i] -= 1.0;
        }
        self.a[row][column] -= gain;
        self.b[row] = offset;
    }

    fn stamp_vccs(&mut self, a: usize, b: usize, control_a: usize, control_b: usize, g: f64) {
        if let Some(i) = self.node_row(a) {
            if let Some(j) = self.node_row(control_a) {
                self.a[i][j] += g;
            }
            if let Some(j) = self.node_row(control_b) {
                self.a[i][j] -= g;
            }
        }
        if let Some(i) = self.node_row(b) {
            if let Some(j) = self.node_row(control_a) {
                self.a[i][j] -= g;
            }
            if let Some(j) = self.node_row(control_b) {
                self.a[i][j] += g;
            }
        }
    }

    fn stamp_vccs_affine(&mut self, a: usize, b: usize, controls: &[(usize, f64)]) {
        if let Some(i) = self.node_row(a) {
            for (control, gain) in controls {
                if let Some(j) = self.node_row(*control) {
                    self.a[i][j] += gain;
                }
            }
        }
        if let Some(i) = self.node_row(b) {
            for (control, gain) in controls {
                if let Some(j) = self.node_row(*control) {
                    self.a[i][j] -= gain;
                }
            }
        }
    }
}

#[derive(Clone)]
enum ElementMeta {
    Passive {
        g: f64,
        ieq: f64,
    },
    Capacitor {
        g: f64,
        ieq: f64,
        series_resistance: f64,
    },
    Varactor {
        g: f64,
        ieq: f64,
    },
    VoltageSource {
        index: usize,
    },
    NortonAmp {
        sense_index: usize,
        output_index: usize,
    },
    OtaCircuitJs {
        bias_index: usize,
    },
    Vco {
        r1_index: usize,
        r2_index: usize,
        cap_a: usize,
        cap_b: usize,
        output: usize,
    },
    Timer555 {
        high: bool,
        discharge: usize,
        control: usize,
        output: usize,
        vcc: usize,
        ground: usize,
    },
    Vactrol {
        g_led: f64,
        ieq_led: f64,
        g_cell: f64,
    },
    PhototransistorOpto {
        g_led: f64,
        ieq_led: f64,
        g_photo: f64,
        ieq_photo: f64,
    },
    CoupledInductor {
        a1: f64,
        a2: f64,
        a3: f64,
        a4: f64,
        source1: f64,
        source2: f64,
    },
    MultiCoupledInductor {
        pairs: Vec<(usize, usize)>,
        coefficients: Vec<Vec<f64>>,
        sources: Vec<f64>,
    },
    TransmissionLine {
        left: (usize, usize),
        right: (usize, usize),
        impedance: f64,
        delay_s: f64,
        delayed_left: f64,
        delayed_right: f64,
    },
    None,
}

#[derive(Clone, Copy, Debug)]
struct WaveSample {
    time_s: f64,
    left: f64,
    right: f64,
}

struct Assembly {
    meta: HashMap<String, ElementMeta>,
}

#[derive(Clone, Debug, Default)]
pub struct CircuitProfile {
    pub enabled: bool,
    pub stamp_ns: u64,
    pub solve_ns: u64,
    pub analyze_ns: u64,
    pub clone_ns: u64,
    pub steps: u64,
}

pub struct Circuit {
    pub elements: Vec<Element>,
    raw_nodes: HashMap<String, Vec<String>>,
    dpdt_indices: Vec<usize>,
    pub automatic_refs: bool,
    pub weak_refs: Vec<usize>,
    pub implicit_zero: bool,
    pub node_ids: Vec<String>,
    node_index: HashMap<String, usize>,
    voltage_sources: Vec<String>,
    state: State,
    transmission_history: HashMap<String, VecDeque<WaveSample>>,
    pub time_s: f64,
    pub current_dt: f64,
    pub settings: SolverSettings,
    pub diagnostics: Vec<Diagnostic>,
    step_diagnostics: Vec<Diagnostic>,
    good_steps: u32,
    started: bool,
    pub total_iterations: u64,
    pub last_step_iterations: u32,
    pub perf: CircuitProfile,
    scratch: Matrix,
}

pub(crate) fn is_source_kind(kind: &str) -> bool {
    matches!(
        kind,
        "voltage_source"
            | "vcvs"
            | "ccvs"
            | "voltage_rail"
            | "variable_rail"
            | "clock_source"
            | "sine_source"
            | "square_source"
            | "triangle_source"
            | "sawtooth_source"
            | "pulse_source"
            | "sweep_source"
            | "am_source"
            | "fm_source"
            | "noise_source"
            | "delay_buffer"
            | "current_conveyor"
            | "norton_amp"
            | "vco"
    )
}

fn analog_mux_selected_input(
    select_voltages: &[f64],
    previous: usize,
    threshold_on_v: f64,
    threshold_off_v: f64,
) -> usize {
    select_voltages
        .iter()
        .enumerate()
        .fold(0, |selected, (bit, &control)| {
            let was_high = previous & (1 << bit) != 0;
            let is_high = if was_high {
                control > threshold_off_v
            } else {
                control >= threshold_on_v
            };
            if is_high {
                selected | (1 << bit)
            } else {
                selected
            }
        })
}

fn is_single_terminal_source(kind: &str) -> bool {
    matches!(
        kind,
        "voltage_rail"
            | "variable_rail"
            | "clock_source"
            | "sweep_source"
            | "am_source"
            | "fm_source"
            | "noise_source"
    )
}

fn is_driving_source(kind: &str) -> bool {
    is_source_kind(kind) || kind == "current_source"
}

fn is_voltage_limited_current(element: &Element) -> bool {
    element.kind == "current_source"
        && element.params.get("max_voltage_v").copied().unwrap_or(0.0) > 0.0
}

pub fn waveform_voltage(kind: &str, params: &HashMap<String, f64>, time_s: f64) -> f64 {
    const TWO_PI: f64 = std::f64::consts::TAU;
    let amplitude = params.get("amplitude_v").copied().unwrap_or(0.0);
    let bias = params.get("bias_v").copied().unwrap_or(0.0);
    let frequency = params
        .get("frequency_hz")
        .copied()
        .unwrap_or(1.0)
        .max(1e-12);
    let phase = params.get("phase_rad").copied().unwrap_or(0.0);
    let frac = (time_s * frequency + phase / TWO_PI).rem_euclid(1.0);
    match kind {
        "sine_source" => bias + amplitude * (TWO_PI * frac).sin(),
        "square_source" | "clock_source" => {
            let duty = params
                .get("duty_cycle")
                .copied()
                .unwrap_or(0.5)
                .clamp(0.0, 1.0);
            bias + amplitude * if frac < duty { 1.0 } else { -1.0 }
        }
        "triangle_source" => {
            bias + amplitude
                * if frac < 0.5 {
                    4.0 * frac - 1.0
                } else {
                    3.0 - 4.0 * frac
                }
        }
        "sawtooth_source" => bias + amplitude * (2.0 * frac - 1.0),
        "pulse_source" => {
            let width = params
                .get("pulse_width_s")
                .copied()
                .unwrap_or(0.5 / frequency);
            let duty = (width * frequency).clamp(0.0, 1.0);
            bias + amplitude * if frac < duty { 1.0 } else { 0.0 }
        }
        "sweep_source" => {
            let min_frequency = params.get("min_frequency_hz").copied().unwrap_or(20.0);
            let max_frequency = params.get("max_frequency_hz").copied().unwrap_or(4000.0);
            let sweep_time = params.get("sweep_time_s").copied().unwrap_or(0.1);
            if !min_frequency.is_finite()
                || !max_frequency.is_finite()
                || !sweep_time.is_finite()
                || min_frequency <= 0.0
                || max_frequency <= min_frequency
                || sweep_time <= 0.0
            {
                return 0.0;
            }
            let logarithmic = params.get("logarithmic").copied().unwrap_or(0.0) == 1.0;
            let bidirectional = params.get("bidirectional").copied().unwrap_or(1.0) == 1.0;
            let phase = sweep_phase(
                time_s.max(0.0),
                min_frequency,
                max_frequency,
                sweep_time,
                logarithmic,
                bidirectional,
            );
            if phase.is_finite() {
                amplitude * phase.sin()
            } else {
                0.0
            }
        }
        "am_source" => {
            let carrier = params
                .get("carrier_frequency_hz")
                .copied()
                .unwrap_or(1000.0)
                .max(1e-12);
            let signal = params.get("signal_frequency_hz").copied().unwrap_or(40.0);
            if !amplitude.is_finite() || !carrier.is_finite() || !signal.is_finite() {
                return 0.0;
            }
            let t = time_s.max(0.0);
            let envelope = 0.5 * (1.0 + (TWO_PI * signal * t).sin());
            amplitude * envelope * (TWO_PI * carrier * t).sin()
        }
        "fm_source" => {
            let carrier = params
                .get("carrier_frequency_hz")
                .copied()
                .unwrap_or(800.0)
                .max(1e-12);
            let signal = params.get("signal_frequency_hz").copied().unwrap_or(40.0);
            let deviation = params.get("deviation_hz").copied().unwrap_or(200.0);
            if !amplitude.is_finite()
                || !carrier.is_finite()
                || !signal.is_finite()
                || !deviation.is_finite()
            {
                return 0.0;
            }
            let t = time_s.max(0.0);
            let cycles = if signal.abs() < 1e-12 {
                carrier * t
            } else {
                carrier * t + deviation / (TWO_PI * signal) * (1.0 - (TWO_PI * signal * t).cos())
            };
            amplitude * (TWO_PI * cycles).sin()
        }
        _ => bias,
    }
}

pub fn noise_voltage(params: &HashMap<String, f64>, index: u64) -> f64 {
    let amplitude = params.get("amplitude_v").copied().unwrap_or(5.0);
    let bias = params.get("bias_v").copied().unwrap_or(0.0);
    let seed = params.get("noise_seed").copied().unwrap_or(1.0);
    if !amplitude.is_finite() || !bias.is_finite() || !seed.is_finite() {
        return bias.is_finite().then_some(bias).unwrap_or(0.0);
    }
    let seed_bits = seed as i64 as u64;
    let mut z = seed_bits ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    let uniform = (z >> 11) as f64 / ((1u64 << 53) as f64);
    bias + amplitude * (2.0 * uniform - 1.0)
}

fn voltage_limited_current(current_a: f64, max_voltage_v: f64, vd: f64) -> (f64, f64) {
    let v_start = 0.95 * max_voltage_v;
    let v_width = max_voltage_v - v_start;
    let v_mid = (v_start + max_voltage_v) * 0.5;
    let vt = (v_width / 5.0).max(1e-3);
    let arg = (vd - v_mid) / vt;
    let tanh_arg = arg.tanh();
    let current = current_a * 0.5 * (1.0 - tanh_arg);
    let slope = -current_a * 0.5 * (1.0 - tanh_arg * tanh_arg) / vt;
    (current, slope)
}

fn transformer_coefficients(
    element: &Element,
    dt: f64,
) -> Result<(f64, f64, f64, f64), Diagnostic> {
    let invalid = |parameter: &'static str| Diagnostic::InvalidValue {
        element_id: element.id.clone(),
        parameter: parameter.to_string(),
    };
    let l1 = element.params.get("inductance_h").copied().unwrap_or(1e-3);
    let ratio = element.params.get("turns_ratio").copied().unwrap_or(1.0);
    let coupling = element
        .params
        .get("coupling_coefficient")
        .copied()
        .unwrap_or(0.999);
    if !l1.is_finite() || l1 <= 0.0 {
        return Err(invalid("inductance_h"));
    }
    if !ratio.is_finite() || ratio <= 0.0 {
        return Err(invalid("turns_ratio"));
    }
    if !coupling.is_finite() || coupling <= 0.0 || coupling >= 1.0 {
        return Err(invalid("coupling_coefficient"));
    }
    let l2 = l1 * ratio * ratio;
    let polarity = if element
        .params
        .get("reverse_polarity")
        .copied()
        .unwrap_or(0.0)
        == 1.0
    {
        -1.0
    } else {
        1.0
    };
    let m = polarity * coupling * (l1 * l2).sqrt();
    let determinant = l1 * l2 - m * m;
    if !determinant.is_finite() || determinant <= 0.0 {
        return Err(invalid("coupling_coefficient"));
    }
    let ts = if element.params.get("backward_euler").copied().unwrap_or(0.0) == 1.0 {
        dt
    } else {
        dt * 0.5
    };
    let deti = 1.0 / determinant;
    Ok((
        l2 * deti * ts,
        -m * deti * ts,
        -m * deti * ts,
        l1 * deti * ts,
    ))
}

fn multi_transformer_windings(
    element: &Element,
) -> Result<(Vec<(usize, usize)>, Vec<f64>), Diagnostic> {
    let invalid = |parameter: &'static str| Diagnostic::InvalidValue {
        element_id: element.id.clone(),
        parameter: parameter.to_string(),
    };
    match element.kind.as_str() {
        "tapped_transformer" => {
            let ratio = element.params.get("turns_ratio").copied().unwrap_or(1.0);
            if !ratio.is_finite() || ratio <= 0.0 {
                return Err(invalid("turns_ratio"));
            }
            Ok((
                vec![(0, 1), (2, 3), (3, 4)],
                vec![1.0, ratio * 0.5, ratio * 0.5],
            ))
        }
        "custom_transformer" => {
            let description = element
                .winding_description
                .as_deref()
                .ok_or_else(|| invalid("winding_description"))?;
            let parsed = models::parse_custom_transformer_description(description)
                .map_err(|_| invalid("winding_description"))?;
            Ok((
                parsed
                    .windings
                    .iter()
                    .map(|winding| (winding.node_a, winding.node_b))
                    .collect(),
                parsed
                    .windings
                    .iter()
                    .map(|winding| winding.ratio)
                    .collect(),
            ))
        }
        _ => Err(invalid("kind")),
    }
}

fn multi_transformer_coefficients(
    element: &Element,
    dt: f64,
) -> Result<(Vec<(usize, usize)>, Vec<Vec<f64>>), Diagnostic> {
    let invalid = |parameter: &'static str| Diagnostic::InvalidValue {
        element_id: element.id.clone(),
        parameter: parameter.to_string(),
    };
    let base_inductance = element.params.get("inductance_h").copied().unwrap_or(1e-3);
    let coupling = element
        .params
        .get("coupling_coefficient")
        .copied()
        .unwrap_or(0.999);
    if !base_inductance.is_finite() || base_inductance <= 0.0 {
        return Err(invalid("inductance_h"));
    }
    if !coupling.is_finite() || coupling <= 0.0 || coupling >= 1.0 {
        return Err(invalid("coupling_coefficient"));
    }
    let (pairs, ratios) = multi_transformer_windings(element)?;
    let mut inductance = vec![vec![0.0; ratios.len()]; ratios.len()];
    for (index, ratio) in ratios.iter().enumerate() {
        inductance[index][index] = base_inductance * ratio * ratio;
    }
    for row in 0..ratios.len() {
        for column in 0..row {
            let polarity = ratios[row].signum() * ratios[column].signum();
            let mutual =
                coupling * (inductance[row][row] * inductance[column][column]).sqrt() * polarity;
            inductance[row][column] = mutual;
            inductance[column][row] = mutual;
        }
    }
    if inductance.iter().flatten().any(|value| !value.is_finite()) {
        return Err(invalid("inductance_h"));
    }

    let scale = if element.params.get("backward_euler").copied().unwrap_or(0.0) == 1.0 {
        dt
    } else {
        dt * 0.5
    };
    let size = inductance.len();
    let mut coefficients = vec![vec![0.0; size]; size];
    for column in 0..size {
        let mut matrix = inductance.clone();
        let mut rhs = vec![0.0; size];
        rhs[column] = 1.0;
        let inverse_column = lu_solve_in_place(&mut matrix, &mut rhs)?;
        for row in 0..size {
            coefficients[row][column] = inverse_column[row] * scale;
        }
    }
    Ok((pairs, coefficients))
}

fn clamp_compliance_vd(previous_vd: f64, vd: f64, max_voltage_v: f64) -> f64 {
    let v_start = 0.95 * max_voltage_v;
    let v_width = max_voltage_v - v_start;
    let clamped = if previous_vd < v_start && vd > v_start {
        v_start
    } else if previous_vd > max_voltage_v && vd < max_voltage_v {
        max_voltage_v
    } else if (v_start..=max_voltage_v).contains(&previous_vd) {
        let max_step = (v_width / 4.0).max(0.01);
        vd.clamp(previous_vd - max_step, previous_vd + max_step)
    } else {
        vd
    };
    if clamped.is_finite() {
        clamped
    } else {
        previous_vd
    }
}

fn opamp_pole_fraction(gain_bandwidth_hz: f64, open_loop_gain: f64, dt: f64, dc: bool) -> f64 {
    if dc || dt <= 0.0 {
        return 1.0;
    }
    let pole_hz = gain_bandwidth_hz / open_loop_gain;
    1.0 - (-std::f64::consts::TAU * pole_hz * dt).exp()
}

fn stamp_bjt_junction(
    matrix: &mut Matrix,
    terminals: [usize; 3],
    junction_nodes: [usize; 2],
    polarity: f64,
    terminal_coefficients: [f64; 3],
    voltage: f64,
    current: f64,
    conductance: f64,
) {
    let [base, junction] = junction_nodes;
    for (terminal, coefficient) in terminals.into_iter().zip(terminal_coefficients) {
        if let Some(row) = matrix.node_row(terminal) {
            if let Some(column) = matrix.node_row(base) {
                matrix.a[row][column] += coefficient * conductance;
            }
            if let Some(column) = matrix.node_row(junction) {
                matrix.a[row][column] -= coefficient * conductance;
            }
            matrix.b[row] += coefficient * polarity * (conductance * voltage - current);
        }
    }
}

fn bjt_avalanche(reverse_voltage: f64, breakdown: f64, test_current: f64, knee: f64) -> (f64, f64) {
    if breakdown <= 0.0 || test_current <= 0.0 || knee <= 0.0 {
        return (0.0, 0.0);
    }
    let x = ((reverse_voltage - breakdown) / knee).clamp(-100.0, 100.0);
    let softplus = if x > 40.0 { x } else { (1.0 + x.exp()).ln() };
    let sigmoid = if x >= 0.0 {
        1.0 / (1.0 + (-x).exp())
    } else {
        x.exp() / (1.0 + x.exp())
    };
    let scale = test_current / std::f64::consts::LN_2;
    (scale * softplus, scale * sigmoid / knee)
}

fn jfet_calc(
    terminal_voltages: [f64; 3],
    idss: f64,
    pinch_off: f64,
    p_channel: f64,
) -> (usize, usize, f64, f64, f64, f64) {
    let bounded = terminal_voltages.map(|voltage| voltage.clamp(-1e6, 1e6));
    let polarity = if p_channel == 0.0 { 1.0 } else { -1.0 };
    let source = if polarity * bounded[1] <= polarity * bounded[2] {
        1
    } else {
        2
    };
    let drain = if source == 1 { 2 } else { 1 };
    let vgs_raw = polarity * (bounded[0] - bounded[source]);
    let vds = (polarity * (bounded[drain] - bounded[source])).clamp(0.0, 1e6);
    let vgs = vgs_raw.clamp(-pinch_off, 0.0);
    let overdrive = (1.0 + vgs / pinch_off).clamp(0.0, 1.0);
    let cutoff = vgs_raw <= -pinch_off;
    let (channel_current, gm, gds) = if cutoff {
        (1e-8 * vds, 0.0, 1e-8)
    } else {
        let saturation_vds = (pinch_off + vgs).max(0.0);
        if vds >= saturation_vds {
            (
                idss * overdrive * overdrive + 1e-8 * (vds - saturation_vds),
                (2.0 * idss * overdrive / pinch_off).min(1e12),
                1e-8,
            )
        } else {
            let normalized_vds = vds / pinch_off;
            (
                idss * (2.0 * overdrive * normalized_vds - normalized_vds * normalized_vds),
                (2.0 * idss * normalized_vds / pinch_off).min(1e12),
                (2.0 * idss / pinch_off * (overdrive - normalized_vds)).max(1e-8),
            )
        }
    };
    let signed_current = polarity * channel_current;
    let physical_vgs = bounded[0] - bounded[source];
    let physical_vds = bounded[drain] - bounded[source];
    let equivalent_source = signed_current - gm * physical_vgs - gds * physical_vds;
    (
        source,
        drain,
        channel_current,
        gm,
        gds,
        equivalent_source.clamp(-1e12, 1e12),
    )
}

fn sweep_phase(
    time_s: f64,
    min_frequency_hz: f64,
    max_frequency_hz: f64,
    sweep_time_s: f64,
    logarithmic: bool,
    bidirectional: bool,
) -> f64 {
    let log_ratio = max_frequency_hz.ln() - min_frequency_hz.ln();
    let ramp_integral = |duration: f64, reverse: bool| {
        let duration = duration.clamp(0.0, sweep_time_s);
        if logarithmic {
            if log_ratio.abs() < 1e-14 {
                min_frequency_hz * duration
            } else if reverse {
                max_frequency_hz * (-log_ratio * duration / sweep_time_s).exp_m1()
                    / (-log_ratio / sweep_time_s)
            } else {
                min_frequency_hz * (log_ratio * duration / sweep_time_s).exp_m1()
                    / (log_ratio / sweep_time_s)
            }
        } else if reverse {
            max_frequency_hz * duration
                - (max_frequency_hz - min_frequency_hz) * duration * duration / (2.0 * sweep_time_s)
        } else {
            min_frequency_hz * duration
                + (max_frequency_hz - min_frequency_hz) * duration * duration / (2.0 * sweep_time_s)
        }
    };

    let period = if bidirectional {
        2.0 * sweep_time_s
    } else {
        sweep_time_s
    };
    let complete_cycles = (time_s / period).floor();
    let within_cycle = time_s - complete_cycles * period;
    let one_ramp = ramp_integral(sweep_time_s, false);
    let cycle_integral = if bidirectional {
        one_ramp + ramp_integral(sweep_time_s, true)
    } else {
        one_ramp
    };
    let partial = if within_cycle <= sweep_time_s {
        ramp_integral(within_cycle, false)
    } else {
        one_ramp + ramp_integral(within_cycle - sweep_time_s, true)
    };
    std::f64::consts::TAU * (complete_cycles * cycle_integral + partial)
}

fn find_root(parent: &HashMap<String, String>, node: &str) -> String {
    let mut current = node.to_string();
    while let Some(next) = parent.get(&current) {
        if next == &current {
            break;
        }
        current = next.clone();
    }
    current
}

fn lu_solve_in_place(a: &mut [Vec<f64>], b: &mut [f64]) -> Result<Vec<f64>, Diagnostic> {
    let size = a.len();
    if size == 0 {
        return Ok(Vec::new());
    }
    if a.iter().flatten().any(|v| !v.is_finite()) || b.iter().any(|v| !v.is_finite()) {
        return Err(Diagnostic::InvalidValue {
            element_id: "matrix".to_string(),
            parameter: "value".to_string(),
        });
    }
    let column_scale: Vec<f64> = (0..size)
        .map(|col| a.iter().map(|row| row[col].abs()).fold(0.0_f64, f64::max))
        .collect();
    for k in 0..size {
        let mut pivot = k;
        for row in k + 1..size {
            if a[row][k].abs() > a[pivot][k].abs() {
                pivot = row;
            }
        }
        if a[pivot][k].abs() <= PIVOT_EPSILON * column_scale[k] {
            return Err(Diagnostic::SingularMatrix);
        }
        if pivot != k {
            a.swap(k, pivot);
            b.swap(k, pivot);
        }
        for row in k + 1..size {
            let factor = a[row][k] / a[k][k];
            a[row][k] = factor;
            for col in k + 1..size {
                a[row][col] -= factor * a[k][col];
            }
            b[row] -= factor * b[k];
        }
    }
    let mut x = vec![0.0; size];
    for row in (0..size).rev() {
        let mut sum = b[row];
        for col in row + 1..size {
            sum -= a[row][col] * x[col];
        }
        x[row] = sum / a[row][row];
    }
    if x.iter().any(|v| !v.is_finite()) {
        return Err(Diagnostic::InvalidValue {
            element_id: "matrix".to_string(),
            parameter: "solution".to_string(),
        });
    }
    Ok(x)
}

impl Circuit {
    pub fn new() -> Self {
        let mut circuit = Self {
            elements: Vec::new(),
            raw_nodes: HashMap::new(),
            dpdt_indices: Vec::new(),
            automatic_refs: true,
            weak_refs: Vec::new(),
            implicit_zero: false,
            node_ids: Vec::new(),
            node_index: HashMap::new(),
            voltage_sources: Vec::new(),
            state: State::default(),
            transmission_history: HashMap::new(),
            time_s: 0.0,
            current_dt: DEFAULT_DT_S,
            settings: SolverSettings::default(),
            diagnostics: Vec::new(),
            step_diagnostics: Vec::new(),
            good_steps: 0,
            started: false,
            total_iterations: 0,
            last_step_iterations: 0,
            perf: CircuitProfile::default(),
            scratch: Matrix::default(),
        };
        circuit.apply_initial_conditions();
        circuit
    }

    /// Arms the stored initial conditions from element parameters.
    ///
    /// Initial conditions are applied on create, reset and load — not retroactively
    /// when parameters are edited. Saved documents persist only configured
    /// parameters, never transient solver state.
    pub fn apply_initial_conditions(&mut self) {
        self.state.elements.clear();
        for element in &self.elements {
            match element.kind.as_str() {
                "capacitor" | "varactor" => {
                    let initial = element
                        .params
                        .get("initial_voltage_v")
                        .copied()
                        .unwrap_or(0.0);
                    if initial.is_finite() && initial != 0.0 {
                        self.state.elements.insert(
                            element.id.clone(),
                            ElementState {
                                v: initial,
                                i: 0.0,
                                v2: initial,
                                v3: 0.0,
                                g: 0.0,
                                v4: 0.0,
                                v5: 0.0,
                                opamp_current_limit_direction: 0.0,
                                coil_i: Vec::new(),
                                coil_v: Vec::new(),
                                scr_latched: false,
                                diac_latched: false,
                                diac_polarity: 0.0,
                                triac_latched: false,
                                triac_polarity: 0.0,
                                unijunction_latched: false,
                                bjt_avalanche_latched: false,
                            },
                        );
                    }
                }
                "inductor" => {
                    let initial = element
                        .params
                        .get("initial_current_a")
                        .copied()
                        .unwrap_or(0.0);
                    if initial.is_finite() && initial != 0.0 {
                        self.state.elements.insert(
                            element.id.clone(),
                            ElementState {
                                v: 0.0,
                                i: initial,
                                v2: 0.0,
                                v3: 0.0,
                                g: 0.0,
                                v4: 0.0,
                                v5: 0.0,
                                opamp_current_limit_direction: 0.0,
                                coil_i: Vec::new(),
                                coil_v: Vec::new(),
                                scr_latched: false,
                                diac_latched: false,
                                diac_polarity: 0.0,
                                triac_latched: false,
                                triac_polarity: 0.0,
                                unijunction_latched: false,
                                bjt_avalanche_latched: false,
                            },
                        );
                    }
                }
                "transformer" => {
                    let primary = element
                        .params
                        .get("initial_primary_current_a")
                        .copied()
                        .unwrap_or(0.0);
                    let secondary = element
                        .params
                        .get("initial_secondary_current_a")
                        .copied()
                        .unwrap_or(0.0);
                    if (primary.is_finite() && primary != 0.0)
                        || (secondary.is_finite() && secondary != 0.0)
                    {
                        self.state.elements.insert(
                            element.id.clone(),
                            ElementState {
                                v: 0.0,
                                i: if primary.is_finite() { primary } else { 0.0 },
                                v2: 0.0,
                                v3: if secondary.is_finite() {
                                    secondary
                                } else {
                                    0.0
                                },
                                g: 0.0,
                                v4: 0.0,
                                v5: 0.0,
                                opamp_current_limit_direction: 0.0,
                                coil_i: Vec::new(),
                                coil_v: Vec::new(),
                                scr_latched: false,
                                diac_latched: false,
                                diac_polarity: 0.0,
                                triac_latched: false,
                                triac_polarity: 0.0,
                                unijunction_latched: false,
                                bjt_avalanche_latched: false,
                            },
                        );
                    }
                }
                _ => {}
            }
        }
    }

    pub fn time_s(&self) -> f64 {
        self.time_s
    }

    pub fn current_dt(&self) -> f64 {
        self.current_dt
    }

    pub fn all_diagnostics(&self) -> Vec<Diagnostic> {
        let mut all = self.diagnostics.clone();
        for diagnostic in &self.step_diagnostics {
            if !all.contains(diagnostic) {
                all.push(diagnostic.clone());
            }
        }
        all
    }

    fn record_step_diagnostic(&mut self, diagnostic: Diagnostic) {
        if self.step_diagnostics.len() < MAX_STEP_DIAGNOSTICS
            && !self.step_diagnostics.contains(&diagnostic)
        {
            self.step_diagnostics.push(diagnostic);
        }
    }

    fn record_rating_exceeded(
        &mut self,
        element_id: String,
        parameter: &'static str,
        value: f64,
        limit: f64,
    ) {
        if self.step_diagnostics.iter().any(|diagnostic| {
            matches!(
                diagnostic,
                Diagnostic::RatingExceeded {
                    element_id: existing_id,
                    parameter: existing_parameter,
                    ..
                } if existing_id == &element_id && existing_parameter == parameter
            )
        }) {
            return;
        }
        self.record_step_diagnostic(Diagnostic::RatingExceeded {
            element_id,
            parameter: parameter.to_string(),
            value,
            limit,
        });
    }

    fn mosfet_drain_current(element: &Element, channel_current: f64, state: &ElementState) -> f64 {
        if !Self::body_diode_enabled(element) {
            return channel_current;
        }
        let pn = Self::mosfet_polarity(element);
        let diode_voltage = if element.kind == "mosfet_body" || pn > 0.0 {
            state.v5
        } else {
            state.v4
        };
        let diode_current = Self::body_diode_current(diode_voltage).0;
        let diode_sign = if element.kind == "mosfet_body" {
            -pn
        } else {
            -1.0
        };
        channel_current + diode_sign * diode_current
    }

    fn record_mosfet_rating_warnings(&mut self) {
        let violations = self
            .elements
            .iter()
            .filter(|element| matches!(element.kind.as_str(), "mosfet" | "mosfet_body"))
            .filter_map(|element| {
                let max_vds = element.params.get("max_vds_v").copied().unwrap_or(0.0);
                let max_id = element.params.get("max_id_a").copied().unwrap_or(0.0);
                let source = self
                    .state
                    .node_voltages
                    .get(&element.nodes[1])
                    .copied()
                    .unwrap_or(0.0);
                let drain = self
                    .state
                    .node_voltages
                    .get(&element.nodes[2])
                    .copied()
                    .unwrap_or(0.0);
                let state = self
                    .state
                    .elements
                    .get(&element.id)
                    .cloned()
                    .unwrap_or_default();
                let drain_current = Self::mosfet_drain_current(element, state.i, &state);
                Some((
                    element.id.clone(),
                    (drain - source).abs(),
                    max_vds,
                    drain_current.abs(),
                    max_id,
                ))
            })
            .collect::<Vec<_>>();

        for (element_id, vds, max_vds, drain_current, max_id) in violations {
            if max_vds > 0.0 && vds > max_vds {
                self.record_rating_exceeded(element_id.clone(), "max_vds_v", vds, max_vds);
            }
            if max_id > 0.0 && drain_current > max_id {
                self.record_rating_exceeded(element_id, "max_id_a", drain_current, max_id);
            }
        }
    }

    fn record_polarized_capacitor_rating_warnings(&mut self) {
        let violations = self
            .elements
            .iter()
            .filter(|element| {
                element.kind == "capacitor"
                    && element.params.get("polarized").copied().unwrap_or(0.0) == 1.0
            })
            .filter_map(|element| {
                let limit = element
                    .params
                    .get("max_reverse_voltage_v")
                    .copied()
                    .unwrap_or(1.0);
                let source = self
                    .state
                    .node_voltages
                    .get(&element.nodes[0])
                    .copied()
                    .unwrap_or(0.0);
                let sink = self
                    .state
                    .node_voltages
                    .get(&element.nodes[1])
                    .copied()
                    .unwrap_or(0.0);
                let reverse_voltage = sink - source;
                (reverse_voltage > limit).then(|| (element.id.clone(), reverse_voltage, limit))
            })
            .collect::<Vec<_>>();
        for (element_id, reverse_voltage, limit) in violations {
            self.record_rating_exceeded(
                element_id,
                "max_reverse_voltage_v",
                reverse_voltage,
                limit,
            );
        }
    }

    pub fn node_voltages(&self) -> Vec<(String, f64)> {
        self.node_ids
            .iter()
            .map(|id| {
                (
                    id.clone(),
                    *self.state.node_voltages.get(id).unwrap_or(&0.0),
                )
            })
            .collect()
    }

    pub fn measurement(&self, element_id: &str, quantity: &str) -> Option<f64> {
        let element = self.elements.iter().find(|e| e.id == element_id)?;
        if element.kind == "triode" {
            let state = self.state.elements.get(element_id);
            return match quantity {
                "current" | "plate_current" => Some(state.map(|entry| entry.i).unwrap_or(0.0)),
                "voltage" | "plate_voltage" => {
                    let plate = self
                        .state
                        .node_voltages
                        .get(&element.nodes[1])
                        .copied()
                        .unwrap_or(0.0);
                    let cathode = self
                        .state
                        .node_voltages
                        .get(&element.nodes[2])
                        .copied()
                        .unwrap_or(0.0);
                    Some(plate - cathode)
                }
                "grid_voltage" => {
                    let grid = self
                        .state
                        .node_voltages
                        .get(&element.nodes[0])
                        .copied()
                        .unwrap_or(0.0);
                    let cathode = self
                        .state
                        .node_voltages
                        .get(&element.nodes[2])
                        .copied()
                        .unwrap_or(0.0);
                    Some(grid - cathode)
                }
                _ => None,
            };
        }
        if element.kind == "transformer" {
            let state = self.state.elements.get(element_id);
            return match quantity {
                "voltage" | "primary_voltage" => Some(state.map(|entry| entry.v).unwrap_or(0.0)),
                "secondary_voltage" => Some(state.map(|entry| entry.v2).unwrap_or(0.0)),
                "current" | "primary_current" => Some(state.map(|entry| entry.i).unwrap_or(0.0)),
                "secondary_current" => Some(state.map(|entry| entry.v3).unwrap_or(0.0)),
                _ => None,
            };
        }
        if element.kind == "tapped_transformer" {
            let state = self.state.elements.get(element_id);
            return match quantity {
                "voltage" | "primary_voltage" => Some(state.map(|entry| entry.v).unwrap_or(0.0)),
                "secondary_voltage" => Some(state.map(|entry| entry.v2 + entry.v4).unwrap_or(0.0)),
                "secondary_half_a_voltage" => Some(state.map(|entry| entry.v2).unwrap_or(0.0)),
                "secondary_half_b_voltage" => Some(state.map(|entry| entry.v4).unwrap_or(0.0)),
                "current" | "primary_current" => Some(state.map(|entry| entry.i).unwrap_or(0.0)),
                "secondary_current" | "secondary_half_a_current" => {
                    Some(state.map(|entry| entry.v3).unwrap_or(0.0))
                }
                "secondary_half_b_current" => Some(state.map(|entry| entry.v5).unwrap_or(0.0)),
                _ => None,
            };
        }
        if element.kind == "custom_transformer" {
            let state = self.state.elements.get(element_id);
            let values = |voltage: bool| {
                let entry = state?;
                let values = if voltage {
                    &entry.coil_v
                } else {
                    &entry.coil_i
                };
                values.first().copied()
            };
            if matches!(quantity, "voltage" | "primary_voltage") {
                return Some(values(true).unwrap_or(0.0));
            }
            if matches!(quantity, "current" | "primary_current") {
                return Some(values(false).unwrap_or(0.0));
            }
            for (prefix, voltage) in [("winding_", true), ("winding_", false)] {
                let suffix = if voltage { "_voltage" } else { "_current" };
                if let Some(index) = quantity
                    .strip_prefix(prefix)
                    .and_then(|value| value.strip_suffix(suffix))
                    .and_then(|value| value.parse::<usize>().ok())
                    .filter(|index| *index > 0)
                {
                    let entry = state?;
                    let values = if voltage {
                        &entry.coil_v
                    } else {
                        &entry.coil_i
                    };
                    return values.get(index - 1).copied();
                }
            }
            return None;
        }
        if element.kind == "transmission_line" {
            let state = self.state.elements.get(element_id);
            return match quantity {
                "voltage" | "port1_voltage" => Some(state.map(|entry| entry.v).unwrap_or(0.0)),
                "port2_voltage" => Some(state.map(|entry| entry.v2).unwrap_or(0.0)),
                "current" | "port1_current" => Some(state.map(|entry| entry.i).unwrap_or(0.0)),
                "port2_current" => Some(state.map(|entry| entry.v3).unwrap_or(0.0)),
                _ => None,
            };
        }
        if element.kind == "phototransistor_opto" {
            let state = self.state.elements.get(element_id);
            return match quantity {
                "voltage" | "led_voltage" => Some(state.map(|entry| entry.v).unwrap_or(0.0)),
                "current" | "led_current" => Some(state.map(|entry| entry.i).unwrap_or(0.0)),
                "collector_voltage" => Some(state.map(|entry| entry.v2).unwrap_or(0.0)),
                "collector_current" => Some(state.map(|entry| entry.v3).unwrap_or(0.0)),
                _ => None,
            };
        }
        if element.nodes.len() < 2 && !is_single_terminal_source(&element.kind) {
            return None;
        }
        let a = self
            .state
            .node_voltages
            .get(&element.nodes[0])
            .copied()
            .unwrap_or(0.0);
        let b_node = element.nodes.get(1).or_else(|| self.node_ids.first())?;
        let b = self.state.node_voltages.get(b_node).copied().unwrap_or(0.0);
        let voltage = a - b;
        if quantity == "voltage" {
            return match element.kind.as_str() {
                "bjt" | "darlington" => {
                    let collector = self
                        .state
                        .node_voltages
                        .get(&element.nodes[1])
                        .copied()
                        .unwrap_or(0.0);
                    let emitter = self
                        .state
                        .node_voltages
                        .get(&element.nodes[2])
                        .copied()
                        .unwrap_or(0.0);
                    Some(collector - emitter)
                }
                "mosfet" | "mosfet_body" | "jfet" => {
                    let source = self
                        .state
                        .node_voltages
                        .get(&element.nodes[1])
                        .copied()
                        .unwrap_or(0.0);
                    let drain = self
                        .state
                        .node_voltages
                        .get(&element.nodes[2])
                        .copied()
                        .unwrap_or(0.0);
                    Some(drain - source)
                }
                "switch_spdt" => {
                    let position = element.params.get("position").copied().unwrap_or(0.0);
                    let target_node = if position == 0.0 {
                        &element.nodes[1]
                    } else {
                        &element.nodes[2]
                    };
                    let common = self
                        .state
                        .node_voltages
                        .get(&element.nodes[0])
                        .copied()
                        .unwrap_or(0.0);
                    let target = self
                        .state
                        .node_voltages
                        .get(target_node)
                        .copied()
                        .unwrap_or(0.0);
                    Some(common - target)
                }
                _ => Some(voltage),
            };
        }
        if quantity != "current" {
            return None;
        }
        match element.kind.as_str() {
            "resistor" => Some(voltage / element.params.get("resistance_ohm").copied()?),
            "current_source" => {
                if is_voltage_limited_current(element) {
                    Some(
                        self.state
                            .elements
                            .get(element_id)
                            .map(|state| state.i)
                            .unwrap_or_else(|| {
                                element.params.get("current_a").copied().unwrap_or(0.0)
                            }),
                    )
                } else {
                    Some(element.params.get("current_a").copied()?)
                }
            }
            "wire" => Some(0.0),
            "switch" => {
                let closed = element.params.get("closed").copied().unwrap_or(1.0);
                let resistance = element
                    .params
                    .get("resistance_ohm")
                    .copied()
                    .unwrap_or(1e-3);
                if closed == 1.0 {
                    Some(voltage / resistance)
                } else {
                    Some(0.0)
                }
            }
            "switch_spdt" => {
                let position = element.params.get("position").copied().unwrap_or(0.0);
                let resistance = element
                    .params
                    .get("resistance_ohm")
                    .copied()
                    .unwrap_or(1e-3);
                let target_node = if position == 0.0 {
                    &element.nodes[1]
                } else {
                    &element.nodes[2]
                };
                let target = self
                    .state
                    .node_voltages
                    .get(target_node)
                    .copied()
                    .unwrap_or(0.0);
                let common = self
                    .state
                    .node_voltages
                    .get(&element.nodes[0])
                    .copied()
                    .unwrap_or(0.0);
                Some((common - target) / resistance)
            }
            _ => Some(
                self.state
                    .elements
                    .get(element_id)
                    .map(|s| s.i)
                    .unwrap_or(0.0),
            ),
        }
    }

    pub fn node_voltage(&self, node_id: &str) -> Option<f64> {
        if !self.node_index.contains_key(node_id) {
            return None;
        }
        Some(*self.state.node_voltages.get(node_id).unwrap_or(&0.0))
    }

    pub fn differential_voltage(&self, node_a: &str, node_b: &str) -> Option<f64> {
        Some(self.node_voltage(node_a)? - self.node_voltage(node_b)?)
    }

    pub fn element_power(&self, element_id: &str) -> Option<f64> {
        Some(self.measurement(element_id, "voltage")? * self.measurement(element_id, "current")?)
    }

    pub fn apply_operations(&mut self, ops: Vec<Operation>) -> Result<(), Diagnostic> {
        // `analyze` folds wire-connected node ids into a canonical id in
        // `element.nodes`. Restore the node ids supplied by the client before
        // applying a new edit, otherwise an incremental edit can refer to a
        // pre-fold id and leave the circuit open after the post is restored.
        for element in &mut self.elements {
            if let Some(nodes) = self.raw_nodes.get(&element.id) {
                element.nodes = nodes.clone();
            }
        }
        let result = self.apply_operation_batch(ops);
        self.analyze();
        result
    }

    fn apply_operation_batch(&mut self, ops: Vec<Operation>) -> Result<(), Diagnostic> {
        for op in ops {
            match op {
                Operation::Add { id, kind, nodes } => {
                    if id.is_empty() || nodes.is_empty() {
                        return Err(Diagnostic::InvalidValue {
                            element_id: id,
                            parameter: "nodes".to_string(),
                        });
                    }
                    if self.elements.iter().any(|e| e.id == id) {
                        return Err(Diagnostic::InvalidValue {
                            element_id: id,
                            parameter: "id".to_string(),
                        });
                    }
                    let element = Element::new(id.clone(), kind, nodes.clone());
                    element.validate()?;
                    self.raw_nodes.insert(id, nodes);
                    self.elements.push(element);
                }
                Operation::Remove { id } => {
                    if !self.elements.iter().any(|e| e.id == id) {
                        return Err(Diagnostic::InvalidValue {
                            element_id: id,
                            parameter: "id".to_string(),
                        });
                    }
                    self.elements.retain(|e| e.id != id);
                    self.state.elements.remove(&id);
                    self.transmission_history.remove(&id);
                    self.raw_nodes.remove(&id);
                }
                Operation::Connect { id, nodes } => {
                    let element = self.elements.iter_mut().find(|e| e.id == id);
                    match element {
                        Some(element) => {
                            if nodes.is_empty() {
                                return Err(Diagnostic::InvalidValue {
                                    element_id: id,
                                    parameter: "nodes".to_string(),
                                });
                            }
                            element.nodes = nodes.clone();
                            if matches!(element.kind.as_str(), "vcvs" | "vccs")
                                && (3..=10).contains(&nodes.len())
                            {
                                element
                                    .params
                                    .insert("input_count".to_string(), (nodes.len() - 2) as f64);
                            }
                            element.validate()?;
                            self.raw_nodes.insert(id, nodes);
                        }
                        None => {
                            return Err(Diagnostic::InvalidValue {
                                element_id: id,
                                parameter: "id".to_string(),
                            })
                        }
                    }
                }
                Operation::Disconnect { id } => {
                    let element = self.elements.iter_mut().find(|e| e.id == id);
                    match element {
                        Some(element) => {
                            element.nodes.clear();
                            self.raw_nodes.insert(id, Vec::new());
                        }
                        None => {
                            return Err(Diagnostic::InvalidValue {
                                element_id: id,
                                parameter: "id".to_string(),
                            })
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn set_parameter(
        &mut self,
        element_id: &str,
        key: &str,
        value: f64,
    ) -> Result<(), Diagnostic> {
        let Some(index) = self
            .elements
            .iter()
            .position(|element| element.id == element_id)
        else {
            return Err(Diagnostic::InvalidValue {
                element_id: element_id.to_string(),
                parameter: "id".to_string(),
            });
        };
        let mut candidate = self.elements[index].clone();
        candidate.params.insert(key.to_string(), value);
        candidate.validate()?;
        self.elements[index] = candidate;
        self.refresh_diagnostics();
        Ok(())
    }

    pub fn set_winding_description(
        &mut self,
        element_id: &str,
        description: String,
        nodes: Vec<String>,
    ) -> Result<(), Diagnostic> {
        let Some(index) = self
            .elements
            .iter()
            .position(|element| element.id == element_id)
        else {
            return Err(Diagnostic::InvalidValue {
                element_id: element_id.to_string(),
                parameter: "id".to_string(),
            });
        };
        let mut candidate = self.elements[index].clone();
        if candidate.kind != "custom_transformer" {
            return Err(Diagnostic::InvalidValue {
                element_id: element_id.to_string(),
                parameter: "winding_description".to_string(),
            });
        }
        candidate.winding_description = Some(description);
        candidate.nodes = nodes.clone();
        candidate.validate()?;
        self.elements[index] = candidate;
        self.raw_nodes.insert(element_id.to_string(), nodes);
        self.state.elements.remove(element_id);
        // Rebuild every wire alias from client node IDs. The new winding nodes
        // must not be mixed with other elements' previously merged node IDs.
        for element in &mut self.elements {
            if let Some(nodes) = self.raw_nodes.get(&element.id) {
                element.nodes = nodes.clone();
            }
        }
        self.analyze();
        Ok(())
    }

    pub fn set_relay_id(&mut self, element_id: &str, relay_id: String) -> Result<(), Diagnostic> {
        let Some(element) = self
            .elements
            .iter_mut()
            .find(|element| element.id == element_id)
        else {
            return Err(Diagnostic::InvalidValue {
                element_id: element_id.to_string(),
                parameter: "id".to_string(),
            });
        };
        if !matches!(element.kind.as_str(), "relay_coil" | "relay_contact")
            || relay_id.is_empty()
            || relay_id.len() > 128
        {
            return Err(Diagnostic::InvalidValue {
                element_id: element_id.to_string(),
                parameter: "relay_id".to_string(),
            });
        }
        element.relay_id = Some(relay_id);
        self.state.elements.remove(element_id);
        self.analyze();
        Ok(())
    }

    pub fn set_control_element_id(
        &mut self,
        element_id: &str,
        control_id: String,
    ) -> Result<(), Diagnostic> {
        let target = self
            .elements
            .iter()
            .find(|element| element.id == control_id);
        let source_kind = target
            .is_some_and(|element| matches!(element.kind.as_str(), "voltage_source" | "vcvs"));
        let element = self
            .elements
            .iter_mut()
            .find(|element| element.id == element_id)
            .ok_or_else(|| Diagnostic::InvalidValue {
                element_id: element_id.to_string(),
                parameter: "control_element_id".to_string(),
            })?;
        if !matches!(element.kind.as_str(), "cccs" | "ccvs")
            || !source_kind
            || control_id == element_id
            || control_id.is_empty()
            || control_id.len() > 128
        {
            return Err(Diagnostic::InvalidValue {
                element_id: element_id.to_string(),
                parameter: "control_element_id".to_string(),
            });
        }
        element.control_element_id = Some(control_id);
        self.refresh_diagnostics();
        Ok(())
    }

    pub fn analyze(&mut self) {
        self.dpdt_indices = self
            .elements
            .iter()
            .enumerate()
            .filter_map(|(index, element)| (element.kind == "switch_dpdt").then_some(index))
            .collect();
        let profile_start = if self.perf.enabled {
            Some(Instant::now())
        } else {
            None
        };
        let mut parent: HashMap<String, String> = HashMap::new();
        for element in &self.elements {
            for node in &element.nodes {
                parent.entry(node.clone()).or_insert_with(|| node.clone());
            }
        }
        for element in &self.elements {
            if element.kind == "wire" && element.nodes.len() == 2 {
                let a = find_root(&parent, &element.nodes[0]);
                let b = find_root(&parent, &element.nodes[1]);
                if a != b {
                    parent.insert(b, a);
                }
            }
        }
        for element in &mut self.elements {
            for node in &mut element.nodes {
                *node = find_root(&parent, node);
            }
        }

        let mut nodes = Vec::new();
        for element in &self.elements {
            for node in &element.nodes {
                if !nodes.contains(node) {
                    nodes.push(node.clone());
                }
            }
        }
        let explicit_ground = self
            .elements
            .iter()
            .find(|e| e.kind == "ground")
            .and_then(|e| e.nodes.first().cloned());
        if explicit_ground.is_none()
            && self
                .elements
                .iter()
                .any(|e| is_single_terminal_source(&e.kind) && e.nodes.len() == 1)
            && !nodes.iter().any(|node| node == "gnd")
        {
            nodes.push("gnd".to_string());
        }
        let ground =
            explicit_ground.or_else(|| nodes.iter().find(|node| node.as_str() == "gnd").cloned());
        self.implicit_zero = ground.is_none();
        let ground = ground
            .or_else(|| {
                self.elements
                    .iter()
                    .find(|e| e.nodes.len() == 2 && is_source_kind(&e.kind))
                    .and_then(|e| e.nodes.get(1))
                    .cloned()
            })
            .or_else(|| nodes.first().cloned());

        let mut ordered = Vec::new();
        if let Some(node) = &ground {
            ordered.push(node.clone());
        }
        for node in &nodes {
            if Some(node) != ground.as_ref() {
                ordered.push(node.clone());
            }
        }
        self.node_ids = ordered;
        self.node_index = self
            .node_ids
            .iter()
            .enumerate()
            .map(|(index, node)| (node.clone(), index))
            .collect();
        self.voltage_sources = self
            .elements
            .iter()
            .flat_map(|element| {
                if element.kind == "vco" && element.nodes.len() == 6 {
                    vec![
                        format!("{}::output", element.id),
                        format!("{}::r1", element.id),
                        format!("{}::r2", element.id),
                    ]
                } else if element.kind == "norton_amp" && element.nodes.len() == 3 {
                    vec![
                        format!("{}::sense", element.id),
                        format!("{}::output", element.id),
                    ]
                } else if element.kind == "ota_circuitjs" && element.nodes.len() == 5 {
                    vec![format!("{}::ibias", element.id)]
                } else if is_source_kind(&element.kind)
                    && (element.nodes.len() == 2
                        || (element.kind == "vcvs" && (3..=10).contains(&element.nodes.len()))
                        || (element.kind == "current_conveyor" && element.nodes.len() == 3)
                        || (is_single_terminal_source(&element.kind) && element.nodes.len() == 1))
                {
                    vec![element.id.clone()]
                } else {
                    Vec::new()
                }
            })
            .collect();

        self.refresh_diagnostics();
        if let Some(start) = profile_start {
            self.perf.analyze_ns += start.elapsed().as_nanos() as u64;
        }
    }

    fn refresh_diagnostics(&mut self) {
        self.diagnostics.clear();
        let mut relay_members: HashMap<String, (usize, usize)> = HashMap::new();
        for element in &self.elements {
            if let Err(diagnostic) = element.validate() {
                self.diagnostics.push(diagnostic);
            }
            if matches!(element.kind.as_str(), "cccs" | "ccvs") {
                let referenced_source_exists =
                    element
                        .control_element_id
                        .as_deref()
                        .is_some_and(|control_id| {
                            self.elements.iter().any(|candidate| {
                                candidate.id == control_id
                                    && matches!(candidate.kind.as_str(), "voltage_source" | "vcvs")
                            })
                        });
                if !referenced_source_exists {
                    self.diagnostics.push(Diagnostic::InvalidValue {
                        element_id: element.id.clone(),
                        parameter: "control_element_id".to_string(),
                    });
                }
            }
            if matches!(element.kind.as_str(), "relay_coil" | "relay_contact")
                && element.relay_id.as_deref().map_or(true, str::is_empty)
            {
                self.diagnostics.push(Diagnostic::InvalidValue {
                    element_id: element.id.clone(),
                    parameter: "relay_id".to_string(),
                });
            }
            if let Some(relay_id) = &element.relay_id {
                let pair = relay_members.entry(relay_id.clone()).or_default();
                match element.kind.as_str() {
                    "relay_coil" => pair.0 += 1,
                    "relay_contact" => pair.1 += 1,
                    _ => {}
                }
            }
        }
        for (relay_id, (coils, contacts)) in relay_members {
            if coils != 1 || contacts != 1 {
                self.diagnostics.push(Diagnostic::InvalidValue {
                    element_id: relay_id,
                    parameter: "relay_pair".to_string(),
                });
            }
        }
        if !self.automatic_refs
            && !self.node_ids.is_empty()
            && !self.elements.iter().any(|e| e.kind == "ground")
            && !self.node_ids.iter().any(|node| node == "gnd")
            && !self
                .elements
                .iter()
                .any(|e| is_single_terminal_source(&e.kind) && e.nodes.len() == 1)
        {
            self.diagnostics.push(Diagnostic::NoGround {
                node_id: self.node_ids[0].clone(),
            });
        }

        let mut adjacency: HashMap<String, Vec<String>> = HashMap::new();
        for element in &self.elements {
            let mut connect = |a: &String, b: &String| {
                adjacency.entry(a.clone()).or_default().push(b.clone());
                adjacency.entry(b.clone()).or_default().push(a.clone());
            };
            // Magnetic coupling transfers energy without fixing the voltage
            // of one winding relative to another.
            let winding_pairs = match element.kind.as_str() {
                "transformer" => Some(vec![(0, 2), (1, 3)]),
                "tapped_transformer" | "custom_transformer" => multi_transformer_windings(element)
                    .ok()
                    .map(|(pairs, _)| pairs),
                _ => None,
            };
            if let Some(pairs) = winding_pairs {
                for (a, b) in pairs {
                    if let (Some(a), Some(b)) = (element.nodes.get(a), element.nodes.get(b)) {
                        connect(a, b);
                    }
                }
            } else if let Some(first) = element.nodes.first() {
                for other in element.nodes.iter().skip(1) {
                    connect(first, other);
                }
            }
            if is_single_terminal_source(&element.kind) && element.nodes.len() == 1 {
                if let Some(reference) = self.node_ids.first() {
                    let output = &element.nodes[0];
                    adjacency
                        .entry(output.clone())
                        .or_default()
                        .push(reference.clone());
                    adjacency
                        .entry(reference.clone())
                        .or_default()
                        .push(output.clone());
                }
            }
        }
        self.weak_refs.clear();
        let mut visited = HashSet::new();
        for (index, node) in self.node_ids.iter().enumerate() {
            if visited.contains(node) {
                continue;
            }
            if index != 0 {
                if !self.automatic_refs {
                    self.diagnostics.push(Diagnostic::FloatingNode {
                        node_id: node.clone(),
                    });
                    continue;
                }
                self.weak_refs.push(index);
            }
            let mut stack = vec![node.clone()];
            while let Some(node) = stack.pop() {
                if visited.insert(node.clone()) {
                    if let Some(neighbors) = adjacency.get(&node) {
                        stack.extend(neighbors.iter().cloned());
                    }
                }
            }
        }

        let conductors: Vec<(String, String, Vec<String>)> = self
            .elements
            .iter()
            .filter(|element| element.kind != "wire" && element.kind != "ground")
            .map(|element| {
                let mut nodes = element.nodes.clone();
                if is_single_terminal_source(&element.kind) && nodes.len() == 1 {
                    if let Some(reference) = self.node_ids.first() {
                        nodes.push(reference.clone());
                    }
                }
                (element.id.clone(), element.kind.clone(), nodes)
            })
            .collect();
        if !conductors.is_empty()
            && !conductors
                .iter()
                .any(|(_, kind, _)| is_driving_source(kind))
        {
            self.diagnostics.push(Diagnostic::NoSource);
        }
        for (id, _, nodes) in &conductors {
            let mut terminals: Vec<&str> = Vec::new();
            for node in nodes {
                if !terminals.contains(&node.as_str()) {
                    terminals.push(node.as_str());
                }
            }
            if terminals.is_empty() {
                self.diagnostics.push(Diagnostic::OpenPath {
                    element_id: id.clone(),
                });
                continue;
            }
            if terminals.len() == 1 {
                continue;
            }
            let mut adjacency: HashMap<&str, Vec<&str>> = HashMap::new();
            for (other_id, _, other_nodes) in &conductors {
                if other_id == id {
                    continue;
                }
                let mut other_terminals: Vec<&str> = Vec::new();
                for node in other_nodes {
                    if !other_terminals.contains(&node.as_str()) {
                        other_terminals.push(node.as_str());
                    }
                }
                for (index, a) in other_terminals.iter().enumerate() {
                    for b in other_terminals.iter().skip(index + 1) {
                        adjacency.entry(a).or_default().push(b);
                        adjacency.entry(b).or_default().push(a);
                    }
                }
            }
            let mut on_path = false;
            for (index, start) in terminals.iter().enumerate() {
                let mut visited: HashSet<&str> = HashSet::new();
                let mut stack = vec![*start];
                while let Some(node) = stack.pop() {
                    if visited.insert(node) {
                        if let Some(neighbors) = adjacency.get(node) {
                            stack.extend(neighbors.iter().copied());
                        }
                    }
                }
                if terminals
                    .iter()
                    .skip(index + 1)
                    .any(|node| visited.contains(node))
                {
                    on_path = true;
                    break;
                }
            }
            if !on_path {
                self.diagnostics.push(Diagnostic::OpenPath {
                    element_id: id.clone(),
                });
            }
        }
        if self.diagnostics.iter().any(|diagnostic| {
            matches!(
                diagnostic,
                Diagnostic::NoGround { .. }
                    | Diagnostic::FloatingNode { .. }
                    | Diagnostic::NoSource
                    | Diagnostic::OpenPath { .. }
            )
        }) {
            self.diagnostics.push(Diagnostic::OpenLoop);
        }
    }

    pub fn closed_loop(&self) -> bool {
        !self.diagnostics.iter().any(|diagnostic| {
            matches!(
                diagnostic,
                Diagnostic::NoGround { .. }
                    | Diagnostic::FloatingNode { .. }
                    | Diagnostic::NoSource
                    | Diagnostic::OpenPath { .. }
                    | Diagnostic::OpenLoop
            )
        })
    }

    pub fn reset(&mut self) {
        for element in &mut self.elements {
            if element.kind == "switch" && element.params.get("momentary") == Some(&1.0) {
                element.params.insert("closed".to_string(), 0.0);
            }
        }
        self.state = State::default();
        self.transmission_history.clear();
        self.time_s = 0.0;
        self.current_dt = DEFAULT_DT_S;
        self.good_steps = 0;
        self.started = false;
        self.last_step_iterations = 0;
        self.step_diagnostics.clear();
        self.analyze();
        self.apply_initial_conditions();
    }

    fn mosfet_calc(
        vs: [f64; 3],
        pnp: f64,
        vt: f64,
        beta: f64,
    ) -> (usize, usize, f64, f64, f64, f64) {
        let pn = if pnp == 0.0 { 1.0 } else { -1.0 };
        let mut source = 1usize;
        let mut drain = 2usize;
        if pn * vs[1] > pn * vs[2] {
            source = 2;
            drain = 1;
        }
        let realvgs = vs[0] - vs[source];
        let realvds = vs[drain] - vs[source];
        let vgs = realvgs * pn;
        let vds = realvds * pn;
        let (mut ids, gm, gds) = if vgs < vt {
            let gds = 1e-8;
            (vds * gds, 0.0, gds)
        } else if vds < vgs - vt {
            let gm = beta * vds;
            let gds = beta * (vgs - vds - vt);
            (beta * ((vgs - vt) * vds - vds * vds * 0.5), gm, gds)
        } else {
            let gm = beta * (vgs - vt);
            let gds = 1e-8;
            (
                0.5 * beta * (vgs - vt) * (vgs - vt) + (vds - (vgs - vt)) * gds,
                gm,
                gds,
            )
        };
        let ids0 = ids;
        if (source == 2 && pn == 1.0) || (source == 1 && pn == -1.0) {
            ids = -ids;
        }
        let rs = -pn * ids0 + gds * realvds + gm * realvgs;
        (source, drain, ids, gm, gds, rs)
    }

    fn diode_parameters(element: &Element) -> (f64, f64) {
        let is = element.params.get("is_a").copied().unwrap_or(1e-12);
        let emission = element.params.get("emission").copied().unwrap_or(1.0);
        (is, emission * 0.025865)
    }

    fn current_through_series_resistance(
        element: &Element,
        voltage: f64,
        ideal: fn(&Element, f64) -> (f64, f64),
    ) -> (f64, f64) {
        let resistance = element
            .params
            .get("series_resistance_ohm")
            .copied()
            .unwrap_or(0.0);
        if resistance == 0.0 {
            return ideal(element, voltage);
        }
        // Solve Vterminal = Vjunction + I(Vjunction) * Rs. The monotone
        // Shockley/Zener branch has a root between 0 V and the terminal
        // voltage, so bisection avoids slow Newton progress at high current.
        let mut low = voltage.min(0.0);
        let mut high = voltage.max(0.0);
        for _ in 0..64 {
            let junction_voltage = 0.5 * (low + high);
            let (junction_current, _) = ideal(element, junction_voltage);
            let residual = junction_voltage + junction_current * resistance - voltage;
            if residual < 0.0 {
                low = junction_voltage;
            } else {
                high = junction_voltage;
            }
        }
        let junction_voltage = 0.5 * (low + high);
        let (current, junction_conductance) = ideal(element, junction_voltage);
        let terminal_conductance = junction_conductance / (1.0 + resistance * junction_conductance);
        (current, terminal_conductance)
    }

    fn body_diode_current(voltage: f64) -> (f64, f64) {
        const IS: f64 = 1.7143528192808883e-7;
        const EMISSION: f64 = 2.0;
        let thermal = EMISSION * 0.025865;
        let exponent = (voltage / thermal).clamp(-100.0, 50.0);
        let exp = exponent.exp();
        (IS * (exp - 1.0), IS * exp / thermal)
    }

    fn mosfet_polarity(element: &Element) -> f64 {
        if element.params.get("pnp").copied().unwrap_or(0.0) == 0.0 {
            1.0
        } else {
            -1.0
        }
    }

    fn body_diode_enabled(element: &Element) -> bool {
        let default = if element.kind == "mosfet_body" {
            1.0
        } else {
            0.0
        };
        element.params.get("body_diode").copied().unwrap_or(default) != 0.0
    }

    fn body_diode_node_index(element: &Element, idxs: &[usize], pn: f64) -> usize {
        if element.kind == "mosfet_body" && element.nodes.len() > 3 {
            idxs[3]
        } else if pn > 0.0 {
            idxs[1]
        } else {
            idxs[2]
        }
    }

    fn mosfet_body_diode_voltages(&self, element: &Element, voltages: &[f64]) -> [f64; 2] {
        let pn = Self::mosfet_polarity(element);
        let body_node = if element.kind == "mosfet_body" && element.nodes.len() > 3 {
            &element.nodes[3]
        } else if pn > 0.0 {
            &element.nodes[1]
        } else {
            &element.nodes[2]
        };
        let body_index = self.node_index.get(body_node).copied().unwrap_or(0);
        let body_voltage = voltages.get(body_index).copied().unwrap_or(0.0);
        [1usize, 2].map(|index| {
            if &element.nodes[index] == body_node {
                0.0
            } else {
                let post_index = self
                    .node_index
                    .get(&element.nodes[index])
                    .copied()
                    .unwrap_or(0);
                pn * (body_voltage - voltages.get(post_index).copied().unwrap_or(0.0))
            }
        })
    }

    fn zener_current(element: &Element, voltage: f64) -> (f64, f64) {
        Self::current_through_series_resistance(element, voltage, Self::ideal_zener_current)
    }

    /// CircuitJS-inspired fixed tunnel-diode curve with a finite negative-
    /// resistance region. Exponentials and returned values are bounded for
    /// stable Newton iterations outside the normal operating range.
    fn tunnel_diode_current(voltage: f64) -> (f64, f64) {
        const PEAK_V: f64 = 0.1;
        const PEAK_I: f64 = 4.7e-3;
        const VALLEY_V: f64 = 0.37;
        const VT: f64 = 0.026;
        const PEAK_V2: f64 = 0.525;
        const VALLEY_I: f64 = 370e-6;
        let exp_limited = |argument: f64| {
            let clamped = argument.clamp(-100.0, 50.0);
            (clamped.exp(), clamped == argument)
        };
        let (forward_exp, forward_derivative) = exp_limited(voltage / VT);
        let (peak_exp, peak_derivative) = exp_limited(1.0 - voltage / PEAK_V);
        let (valley_exp, valley_derivative) = exp_limited(voltage - VALLEY_V);
        let forward_scale = PEAK_I * (-PEAK_V2 / VT).exp();
        let offset = VALLEY_I * (-VALLEY_V).exp();
        let current = forward_scale * (forward_exp - 1.0)
            + PEAK_I * (voltage / PEAK_V) * peak_exp
            + VALLEY_I * valley_exp
            - offset;
        let conductance = (if forward_derivative {
            forward_scale * forward_exp / VT
        } else {
            0.0
        }) + (if peak_derivative {
            PEAK_I * peak_exp / PEAK_V * (1.0 - voltage / PEAK_V)
        } else {
            0.0
        }) + (if valley_derivative {
            VALLEY_I * valley_exp
        } else {
            0.0
        });
        (current.clamp(-1e9, 1e9), conductance.clamp(-1e9, 1e9))
    }

    fn ideal_zener_current(element: &Element, voltage: f64) -> (f64, f64) {
        const VT: f64 = 0.025865;
        let (is, thermal) = Self::diode_parameters(element);
        let default_breakdown = if element.kind == "zener" { 5.6 } else { 0.0 };
        let breakdown = element
            .params
            .get("breakdown_v")
            .copied()
            .unwrap_or(default_breakdown);
        let forward_exp = (voltage / thermal).clamp(-100.0, 50.0);
        let forward = forward_exp.exp();
        if voltage >= 0.0 || breakdown <= 0.0 {
            return (is * (forward - 1.0), is * forward / thermal);
        }
        let ratio = (0.005 / is - 1.0).max(f64::MIN_POSITIVE);
        let zoffset = breakdown - VT * ratio.ln();
        let reverse_exp = ((-voltage - zoffset) / VT).clamp(-100.0, 50.0);
        let reverse = reverse_exp.exp();
        let current = is * (forward - reverse - 1.0);
        let conductance = is * (forward / thermal + reverse / VT);
        (current, conductance)
    }

    fn varactor_capacitance(
        voltage: f64,
        zero_bias_capacitance: f64,
        junction_voltage: f64,
        grading: f64,
    ) -> f64 {
        if voltage >= 0.0 {
            zero_bias_capacitance
        } else {
            let normalized_reverse_bias = 1.0 + (-voltage).clamp(0.0, 1e6) / junction_voltage;
            zero_bias_capacitance * normalized_reverse_bias.powf(-grading)
        }
    }

    fn varactor_charge(
        voltage: f64,
        zero_bias_capacitance: f64,
        junction_voltage: f64,
        grading: f64,
    ) -> f64 {
        if voltage >= 0.0 {
            return zero_bias_capacitance * voltage;
        }
        let u = 1.0 + (-voltage).clamp(0.0, 1e6) / junction_voltage;
        if (1.0 - grading).abs() < 1e-8 {
            -zero_bias_capacitance * junction_voltage * u.ln()
        } else {
            zero_bias_capacitance * junction_voltage / (1.0 - grading)
                * (1.0 - u.powf(1.0 - grading))
        }
    }

    fn triode_current(
        vpk: f64,
        vgk: f64,
        amplification_factor: f64,
        perveance: f64,
    ) -> (f64, f64, f64) {
        let effective_voltage = vpk + amplification_factor * vgk;
        if effective_voltage <= 0.0 {
            return (0.0, 0.0, 0.0);
        }
        if effective_voltage >= 1e4 {
            return (perveance * 1e6, 0.0, 0.0);
        }
        let slope = 1.5 * perveance * effective_voltage.sqrt();
        (
            perveance * effective_voltage.powf(1.5),
            slope,
            slope * amplification_factor,
        )
    }

    fn vactrol_led_current(voltage: f64) -> (f64, f64) {
        const IS: f64 = 3.203535273232067e-9;
        const EMISSION: f64 = 4.077;
        let thermal = EMISSION * 0.025865;
        let exponent = (voltage / thermal).clamp(-100.0, 50.0);
        let exp = exponent.exp();
        (IS * (exp - 1.0), IS * exp / thermal)
    }

    fn phototransistor_opto_led_current(voltage: f64) -> (f64, f64) {
        const IS: f64 = 1.714e-7;
        const THERMAL: f64 = 4.077 * 0.025865;
        let exponent = (voltage / THERMAL).clamp(-100.0, 50.0);
        let exp = exponent.exp();
        (IS * (exp - 1.0), IS * exp / THERMAL)
    }

    fn phototransistor_opto_output(element: &Element, led_current: f64, vce: f64) -> (f64, f64) {
        let ctr = element
            .params
            .get("current_transfer_ratio")
            .copied()
            .unwrap_or(1.0);
        let max_current = element
            .params
            .get("max_collector_current_a")
            .copied()
            .unwrap_or(1e-4);
        let saturation_voltage = element
            .params
            .get("saturation_voltage_v")
            .copied()
            .unwrap_or(0.2);
        let dark_current = element.params.get("dark_current_a").copied().unwrap_or(0.0);
        let led_current = led_current.max(0.0);
        let reference_transfer = if led_current <= 0.003 {
            (-80_000_000_000.0 * led_current.powi(5) + 800_000_000.0 * led_current.powi(4)
                - 3_000_000.0 * led_current.powi(3)
                + 5177.2 * led_current.powi(2)
                + 0.2453 * led_current
                - 0.00005)
                * 1.04
                / 700.0
        } else {
            (9_000_000.0 * led_current.powi(5) - 998_113.0 * led_current.powi(4)
                + 42_174.0 * led_current.powi(3)
                - 861.32 * led_current.powi(2)
                + 9.0836 * led_current
                - 0.0078)
                * 0.945
                / 700.0
        };
        let target = dark_current + (ctr * reference_transfer.max(0.0)).min(max_current);
        if vce <= 0.0 {
            (0.0, 0.0)
        } else if vce < saturation_voltage {
            let conductance = target / saturation_voltage;
            (conductance * vce, conductance)
        } else {
            (target, 0.0)
        }
    }

    fn vactrol_target_conductance(element: &Element, led_current: f64) -> f64 {
        let dark = element
            .params
            .get("dark_resistance_ohm")
            .copied()
            .unwrap_or(10e6);
        let at_one_ma = element
            .params
            .get("resistance_at_1ma_ohm")
            .copied()
            .unwrap_or(30e3);
        let exponent = element
            .params
            .get("response_exponent")
            .copied()
            .unwrap_or(0.8);
        let minimum = element
            .params
            .get("minimum_resistance_ohm")
            .copied()
            .unwrap_or(1.5e3);
        if !(led_current > 0.0) {
            return 1.0 / dark;
        }
        let resistance = at_one_ma * (led_current * 1000.0).powf(-exponent);
        let resistance = if !resistance.is_finite() || resistance > dark {
            dark
        } else if resistance < minimum {
            minimum
        } else {
            resistance
        };
        1.0 / resistance
    }

    fn vactrol_advance_conductance(
        element: &Element,
        conductance: f64,
        target: f64,
        dt: f64,
    ) -> f64 {
        let turn_on = element.params.get("turn_on_s").copied().unwrap_or(2.5e-3);
        let turn_off = element
            .params
            .get("turn_off_s")
            .copied()
            .unwrap_or(8.403422185645153e-3);
        let time_constant = if target > conductance {
            turn_on
        } else {
            turn_off
        };
        if !(time_constant > 0.0) || !(dt > 0.0) {
            return target;
        }
        conductance + (target - conductance) * (1.0 - (-dt / time_constant).exp())
    }

    fn delayed_wave(&self, element_id: &str, time_s: f64, left: bool) -> f64 {
        if time_s < 0.0 {
            return 0.0;
        }
        let Some(samples) = self.transmission_history.get(element_id) else {
            return 0.0;
        };
        if samples.is_empty() || time_s < samples[0].time_s {
            return 0.0;
        }
        let mut low = 0usize;
        let mut high = samples.len();
        while low < high {
            let middle = low + (high - low) / 2;
            if samples[middle].time_s <= time_s {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        let before = samples[low.saturating_sub(1)];
        let value = |sample: WaveSample| if left { sample.left } else { sample.right };
        if low >= samples.len() {
            return value(before);
        }
        let after = samples[low];
        let span = after.time_s - before.time_s;
        if span <= 0.0 {
            return value(before);
        }
        let fraction = (time_s - before.time_s) / span;
        value(before) + (value(after) - value(before)) * fraction
    }

    fn assemble(
        &self,
        matrix: &mut Matrix,
        state: &State,
        dt: f64,
        dc: bool,
    ) -> Result<Assembly, Diagnostic> {
        let node_count = self.node_ids.len();
        let size = node_count.saturating_sub(1) + self.voltage_sources.len();
        matrix.reset(size, node_count);
        for &index in &self.weak_refs {
            matrix.stamp_conductance(index, 0, 1e-8);
        }
        let mut meta = HashMap::new();

        for element in &self.elements {
            if element.nodes.len() < 2
                && !(is_single_terminal_source(&element.kind) && element.nodes.len() == 1)
            {
                meta.insert(element.id.clone(), ElementMeta::None);
                continue;
            }
            let idxs: Vec<usize> = element
                .nodes
                .iter()
                .map(|node| {
                    self.node_index
                        .get(node)
                        .copied()
                        .ok_or_else(|| Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "nodes".to_string(),
                        })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let a = idxs[0];
            let b = idxs.get(1).copied().unwrap_or(0);
            match element.kind.as_str() {
                "resistor" => {
                    let resistance = element.params.get("resistance_ohm").copied().unwrap_or(0.0);
                    if resistance <= 0.0 || !resistance.is_finite() {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "resistance_ohm".to_string(),
                        });
                    }
                    matrix.stamp_conductance(a, b, 1.0 / resistance);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "switch_dpdt" => {
                    let position = element.params.get("position").copied().unwrap_or(0.0);
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let duration = element
                        .params
                        .get("overlap_time_s")
                        .copied()
                        .unwrap_or(0.001);
                    let overlap = element
                        .params
                        .get("make_before_break")
                        .copied()
                        .unwrap_or(0.0)
                        == 1.0
                        && dt > 0.0
                        && duration > 0.0
                        && previous.v5 == 1.0
                        && (previous.g != position || previous.v4 > 0.0);
                    let resistance = element
                        .params
                        .get("resistance_ohm")
                        .copied()
                        .unwrap_or(1e-3);
                    if resistance <= 0.0
                        || !resistance.is_finite()
                        || !matches!(position, 0.0 | 1.0)
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "position/resistance_ohm".to_string(),
                        });
                    }
                    let conductance = 1.0 / resistance;
                    for (common, pole_a, pole_b) in
                        [(idxs[0], idxs[1], idxs[2]), (idxs[3], idxs[4], idxs[5])]
                    {
                        if overlap {
                            matrix.stamp_conductance(common, pole_a, conductance);
                            matrix.stamp_conductance(common, pole_b, conductance);
                        } else {
                            matrix.stamp_conductance(
                                common,
                                if position == 0.0 { pole_a } else { pole_b },
                                conductance,
                            );
                        }
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "potentiometer" => {
                    let resistance = element.params.get("resistance_ohm").copied().unwrap_or(0.0);
                    if resistance <= 0.0 || !resistance.is_finite() {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "resistance_ohm".to_string(),
                        });
                    }
                    let ratio = element
                        .params
                        .get("wiper_ratio")
                        .copied()
                        .unwrap_or(0.5)
                        .clamp(0.0, 1.0);
                    let top = (resistance * (1.0 - ratio)).max(1e-6);
                    let bottom = (resistance * ratio).max(1e-6);
                    let wiper = idxs[2];
                    matrix.stamp_conductance(a, wiper, 1.0 / top);
                    matrix.stamp_conductance(wiper, b, 1.0 / bottom);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "voltage_source" | "voltage_rail" | "variable_rail" => {
                    let voltage = element.params.get("voltage_v").copied().unwrap_or(0.0);
                    let index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &element.id)
                        .unwrap_or(0);
                    matrix.stamp_voltage_source(a, b, voltage, index);
                    meta.insert(element.id.clone(), ElementMeta::VoltageSource { index });
                }
                "delay_buffer" => {
                    let index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &element.id)
                        .unwrap_or(0);
                    let output = state
                        .elements
                        .get(&element.id)
                        .map(|state| state.v5)
                        .unwrap_or(0.0);
                    matrix.stamp_voltage_source(b, 0, output, index);
                    meta.insert(element.id.clone(), ElementMeta::VoltageSource { index });
                }
                "vcvs" => {
                    let gain = element.params.get("gain").copied().unwrap_or(1.0);
                    let input_b_trim = element.params.get("input_b_trim").copied().unwrap_or(0.0);
                    let input_count =
                        element.params.get("input_count").copied().unwrap_or(2.0) as usize;
                    let offset = element.params.get("offset_v").copied().unwrap_or(0.0);
                    if !gain.is_finite()
                        || !input_b_trim.is_finite()
                        || !offset.is_finite()
                        || idxs.len() != 2 + input_count
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "gain/nodes".to_string(),
                        });
                    }
                    let index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &element.id)
                        .unwrap_or(0);
                    let mut controls = vec![(idxs[2], gain)];
                    if input_count >= 2 {
                        controls.push((idxs[3], -gain + input_b_trim));
                    }
                    for control in 2..input_count {
                        let key = format!("input_{}_gain", (b'a' + control as u8) as char);
                        controls.push((
                            idxs[2 + control],
                            element.params.get(&key).copied().unwrap_or(0.0),
                        ));
                    }
                    matrix.stamp_vcvs_affine(a, b, &controls, index, offset);
                    meta.insert(element.id.clone(), ElementMeta::VoltageSource { index });
                }
                "current_conveyor" => {
                    let gain = element.params.get("gain").copied().unwrap_or(1.0);
                    if !gain.is_finite() || idxs.len() != 3 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "gain/nodes".to_string(),
                        });
                    }
                    let index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &element.id)
                        .unwrap_or(0);
                    // The single branch current is Ix. Its voltage-source
                    // row simultaneously constrains Vx = Vy; the CCCS then
                    // carries gain × Ix from ground into Z.
                    matrix.stamp_vcvs(0, idxs[0], 0, idxs[1], 1.0, index, 0.0);
                    matrix.stamp_cccs(0, idxs[2], gain, index);
                    meta.insert(element.id.clone(), ElementMeta::VoltageSource { index });
                }
                "ota" => {
                    let bias_current = element
                        .params
                        .get("bias_current_a")
                        .copied()
                        .unwrap_or(0.001);
                    let thermal_voltage = element
                        .params
                        .get("thermal_voltage_v")
                        .copied()
                        .unwrap_or(0.026);
                    let output_resistance = element
                        .params
                        .get("output_resistance_ohm")
                        .copied()
                        .unwrap_or(1e9);
                    if idxs.len() != 3
                        || bias_current <= 0.0
                        || thermal_voltage <= 0.0
                        || output_resistance <= 0.0
                        || !bias_current.is_finite()
                        || !thermal_voltage.is_finite()
                        || !output_resistance.is_finite()
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "bias current/thermal voltage/output resistance".to_string(),
                        });
                    }
                    let input_voltage = state
                        .elements
                        .get(&element.id)
                        .map(|state| state.v)
                        .unwrap_or(0.0);
                    let normalized = (input_voltage / (2.0 * thermal_voltage)).clamp(-40.0, 40.0);
                    let transfer = normalized.tanh();
                    let output_current = bias_current * transfer;
                    let gm = bias_current * (1.0 - transfer * transfer) / (2.0 * thermal_voltage);
                    matrix.stamp_conductance(idxs[2], 0, 1.0 / output_resistance);
                    matrix.stamp_vccs(idxs[2], 0, idxs[0], idxs[1], gm);
                    matrix.stamp_current(idxs[2], 0, output_current - gm * input_voltage);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "ota_circuitjs" => {
                    let positive_supply = element
                        .params
                        .get("positive_supply_v")
                        .copied()
                        .unwrap_or(9.0);
                    let negative_supply = element
                        .params
                        .get("negative_supply_v")
                        .copied()
                        .unwrap_or(-9.0);
                    let thermal_voltage = element
                        .params
                        .get("thermal_voltage_v")
                        .copied()
                        .unwrap_or(0.026);
                    let output_resistance = element
                        .params
                        .get("output_resistance_ohm")
                        .copied()
                        .unwrap_or(1e9);
                    if idxs.len() != 5
                        || !(5.0..=20.0).contains(&positive_supply)
                        || !(-20.0..=-5.0).contains(&negative_supply)
                        || thermal_voltage <= 0.0
                        || output_resistance <= 0.0
                        || !thermal_voltage.is_finite()
                        || !output_resistance.is_finite()
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "OTA supply/thermal voltage/output resistance".to_string(),
                        });
                    }
                    let bias_name = format!("{}::ibias", element.id);
                    let bias_index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &bias_name)
                        .unwrap_or(0);
                    let input_voltage = state
                        .elements
                        .get(&element.id)
                        .map(|state| state.v)
                        .unwrap_or(0.0);
                    let bias_current = state
                        .elements
                        .get(&element.id)
                        .map(|state| state.i)
                        .unwrap_or(0.0);
                    let normalized = (input_voltage / (2.0 * thermal_voltage)).clamp(-40.0, 40.0);
                    let transfer = normalized.tanh();
                    let gm = bias_current * (1.0 - transfer * transfer) / (2.0 * thermal_voltage);
                    matrix.stamp_voltage_source(idxs[3], 0, negative_supply + 0.7, bias_index);
                    matrix.stamp_conductance(idxs[2], idxs[4], 1.0 / output_resistance);
                    matrix.stamp_cccs(idxs[2], idxs[4], transfer, bias_index);
                    matrix.stamp_vccs(idxs[2], idxs[4], idxs[0], idxs[1], gm);
                    matrix.stamp_current(idxs[2], idxs[4], -gm * input_voltage);
                    meta.insert(element.id.clone(), ElementMeta::OtaCircuitJs { bias_index });
                }
                "norton_amp" => {
                    let transimpedance = element
                        .params
                        .get("transimpedance_ohm")
                        .copied()
                        .unwrap_or(1_000_000.0);
                    if idxs.len() != 3 || transimpedance <= 0.0 || !transimpedance.is_finite() {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "transimpedance_ohm/nodes".to_string(),
                        });
                    }
                    let sense_name = format!("{}::sense", element.id);
                    let output_name = format!("{}::output", element.id);
                    let sense_index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &sense_name)
                        .unwrap_or(0);
                    let output_index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &output_name)
                        .unwrap_or(0);
                    matrix.stamp_voltage_source(idxs[0], idxs[1], 0.0, sense_index);
                    matrix.stamp_ccvs(idxs[2], 0, transimpedance, output_index, sense_index, 0.0);
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::NortonAmp {
                            sense_index,
                            output_index,
                        },
                    );
                }
                "timer_555" => {
                    if idxs.len() != 8 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "terminal_count".to_string(),
                        });
                    }
                    let discharge = idxs[0];
                    let vcc = idxs[3];
                    let control = idxs[4];
                    let output = idxs[5];
                    let ground = idxs[7];
                    matrix.stamp_conductance(vcc, control, 1.0 / 5000.0);
                    matrix.stamp_conductance(control, ground, 1.0 / 10000.0);
                    let high = state
                        .elements
                        .get(&element.id)
                        .is_some_and(|state| state.v5 == 1.0);
                    if !high {
                        matrix.stamp_conductance(discharge, ground, 1.0 / 10.0);
                    }
                    matrix.stamp_conductance(if high { vcc } else { ground }, output, 1.0);
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::Timer555 {
                            high,
                            discharge,
                            control,
                            output,
                            vcc,
                            ground,
                        },
                    );
                }
                "monostable" => {
                    if idxs.len() != 3 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "terminal_count".to_string(),
                        });
                    }
                    let threshold = element.params.get("threshold_v").copied().unwrap_or(2.5);
                    let high_voltage = element.params.get("high_voltage_v").copied().unwrap_or(5.0);
                    let output_resistance = element
                        .params
                        .get("output_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    if !threshold.is_finite()
                        || high_voltage < 0.0
                        || !high_voltage.is_finite()
                        || output_resistance <= 0.0
                        || !output_resistance.is_finite()
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "threshold/high_voltage/output_resistance".to_string(),
                        });
                    }
                    let high = state
                        .elements
                        .get(&element.id)
                        .is_some_and(|state| state.v2 == 1.0);
                    let conductance = 1.0 / output_resistance;
                    for (pin, voltage) in [
                        (idxs[1], if high { high_voltage } else { 0.0 }),
                        (idxs[2], if high { 0.0 } else { high_voltage }),
                    ] {
                        matrix.stamp_conductance(pin, 0, conductance);
                        matrix.stamp_current(0, pin, voltage * conductance);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "vco" => {
                    if idxs.len() != 6 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "terminal_count".to_string(),
                        });
                    }
                    let output_index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &format!("{}::output", element.id))
                        .unwrap_or(0);
                    let r1_index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &format!("{}::r1", element.id))
                        .unwrap_or(0);
                    let r2_index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &format!("{}::r2", element.id))
                        .unwrap_or(0);
                    let high = state
                        .elements
                        .get(&element.id)
                        .is_some_and(|state| state.v5 == 1.0);
                    let direction = state
                        .elements
                        .get(&element.id)
                        .map(|state| state.v4)
                        .filter(|direction| direction.abs() == 1.0)
                        .unwrap_or(1.0);
                    // Reference VCOElm ties Vi to R1, holds R2 at 5 V,
                    // drives Vo between 0 and 5 V, and couples the two
                    // resistor branch currents into the external timing cap.
                    matrix.stamp_voltage_source(
                        idxs[1],
                        0,
                        if high { 5.0 } else { 0.0 },
                        output_index,
                    );
                    matrix.stamp_voltage_source(idxs[0], idxs[4], 0.0, r1_index);
                    matrix.stamp_voltage_source(idxs[5], 0, 5.0, r2_index);
                    matrix.stamp_conductance(idxs[2], idxs[3], 1.0 / 1e6);
                    // The two timing-capacitor pins have no ground reference
                    // in the reference circuit. Give their common mode a very
                    // weak path to ground so the dense MNA system is solvable;
                    // it leaves the differential charge path effectively unchanged.
                    matrix.stamp_conductance(idxs[2], 0, 1e-9);
                    matrix.stamp_conductance(idxs[3], 0, 1e-9);
                    matrix.stamp_cccs(idxs[2], idxs[3], direction, r1_index);
                    matrix.stamp_cccs(idxs[2], idxs[3], direction, r2_index);
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::Vco {
                            r1_index,
                            r2_index,
                            cap_a: idxs[2],
                            cap_b: idxs[3],
                            output: idxs[1],
                        },
                    );
                }
                "opamp" | "opamp_powered" => {
                    let gain = element
                        .params
                        .get("open_loop_gain")
                        .copied()
                        .unwrap_or(100000.0);
                    let gain_bandwidth = element
                        .params
                        .get("gain_bandwidth_hz")
                        .copied()
                        .unwrap_or(10_000_000.0);
                    let min_v = element.params.get("output_min_v").copied().unwrap_or(-15.0);
                    let max_v = element.params.get("output_max_v").copied().unwrap_or(15.0);
                    let resistance = element
                        .params
                        .get("output_resistance_ohm")
                        .copied()
                        .unwrap_or(0.01);
                    let slew_rate = element
                        .params
                        .get("slew_rate_v_per_s")
                        .copied()
                        .unwrap_or(500_000.0);
                    if min_v >= max_v
                        || resistance <= 0.0
                        || !gain.is_finite()
                        || gain_bandwidth <= 0.0
                        || !gain_bandwidth.is_finite()
                        || slew_rate <= 0.0
                        || !slew_rate.is_finite()
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "output limits/gain/bandwidth/slew rate/resistance"
                                .to_string(),
                        });
                    }
                    let (plus, minus) =
                        if element.params.get("invert_inputs").copied().unwrap_or(0.0) == 1.0 {
                            (idxs[1], idxs[0])
                        } else {
                            (idxs[0], idxs[1])
                        };
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let alpha = opamp_pole_fraction(gain_bandwidth, gain, dt, dc);
                    let gout = 1.0 / resistance;
                    let current_limit = element
                        .params
                        .get("output_current_limit_a")
                        .copied()
                        .unwrap_or(0.0);
                    if element.kind == "opamp_powered"
                        && current_limit > 0.0
                        && previous.opamp_current_limit_direction.abs() == 1.0
                    {
                        matrix.stamp_current(
                            0,
                            idxs[2],
                            previous.opamp_current_limit_direction * current_limit,
                        );
                    } else {
                        matrix.stamp_conductance(idxs[2], 0, gout);
                        if previous.v3 == 1.0 {
                            matrix.stamp_rhs(idxs[2], gout * previous.v2);
                        } else {
                            matrix.stamp_vccs(idxs[2], 0, plus, minus, -gain * alpha * gout);
                            matrix.stamp_rhs(idxs[2], gout * (1.0 - alpha) * previous.v5);
                        }
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "phase_comparator" => {
                    if idxs.len() != 3 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "terminal_count".to_string(),
                        });
                    }
                    let high_voltage = element.params.get("high_voltage_v").copied().unwrap_or(5.0);
                    let output_resistance = element
                        .params
                        .get("output_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    if high_voltage <= 0.0
                        || !high_voltage.is_finite()
                        || output_resistance <= 0.0
                        || !output_resistance.is_finite()
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "high_voltage/output_resistance".to_string(),
                        });
                    }
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let output = if previous.v3 == 1.0 {
                        Some(high_voltage)
                    } else if previous.v4 == 1.0 {
                        Some(0.0)
                    } else {
                        None
                    };
                    if let Some(output) = output {
                        let conductance = 1.0 / output_resistance;
                        matrix.stamp_conductance(idxs[2], 0, conductance);
                        matrix.stamp_rhs(idxs[2], conductance * output);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "comparator" | "schmitt_trigger" => {
                    let resistance = element
                        .params
                        .get("output_resistance_ohm")
                        .copied()
                        .unwrap_or(10.0);
                    let low = element.params.get("low_output_v").copied().unwrap_or(0.0);
                    let high = element.params.get("high_output_v").copied().unwrap_or(5.0);
                    if resistance <= 0.0 || low >= high {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "output resistance/levels".to_string(),
                        });
                    }
                    let is_high = state
                        .elements
                        .get(&element.id)
                        .is_some_and(|state| state.v5 == 1.0);
                    let open_high =
                        element.params.get("open_output").copied().unwrap_or(0.0) == 1.0 && is_high;
                    if !open_high {
                        let output = if is_high { high } else { low };
                        let gout = 1.0 / resistance;
                        matrix.stamp_conductance(idxs[2], 0, gout);
                        matrix.stamp_rhs(idxs[2], gout * output);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "analog_switch_spst" => {
                    let state = state.elements.get(&element.id).map(|s| s.v5).unwrap_or(0.0);
                    let ron = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    let roff = element
                        .params
                        .get("off_resistance_ohm")
                        .copied()
                        .unwrap_or(1e9);
                    if element.params.get("pulldown").copied().unwrap_or(0.0) == 1.0 {
                        matrix.stamp_conductance(idxs[2], 0, 1.0 / roff);
                        matrix.stamp_conductance(idxs[3], 0, 1.0 / roff);
                        if state == 1.0 {
                            matrix.stamp_conductance(idxs[2], idxs[3], 1.0 / ron);
                        }
                    } else {
                        let resistance = if state == 1.0 { ron } else { roff };
                        matrix.stamp_conductance(idxs[2], idxs[3], 1.0 / resistance);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "analog_switch_spdt" => {
                    let state = state.elements.get(&element.id).map(|s| s.v5).unwrap_or(0.0);
                    let ron = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    let roff = element
                        .params
                        .get("off_resistance_ohm")
                        .copied()
                        .unwrap_or(1e9);
                    let swap = element.params.get("swap_poles").copied().unwrap_or(0.0) == 1.0;
                    let selected_a = (state == 1.0) == swap;
                    if element.params.get("pulldown").copied().unwrap_or(0.0) == 1.0 {
                        matrix.stamp_conductance(idxs[3], 0, 1.0 / roff);
                        matrix.stamp_conductance(idxs[4], 0, 1.0 / roff);
                        let selected = if selected_a { idxs[3] } else { idxs[4] };
                        matrix.stamp_conductance(idxs[2], selected, 1.0 / ron);
                    } else {
                        let (ra, rb) = if selected_a { (ron, roff) } else { (roff, ron) };
                        matrix.stamp_conductance(idxs[2], idxs[3], 1.0 / ra);
                        matrix.stamp_conductance(idxs[2], idxs[4], 1.0 / rb);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "analog_mux_2to1" => {
                    let state = state.elements.get(&element.id).map(|s| s.v5).unwrap_or(0.0);
                    let ron = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    let roff = element
                        .params
                        .get("off_resistance_ohm")
                        .copied()
                        .unwrap_or(1e9);
                    let (ra, rb) = if state == 1.0 {
                        (roff, ron)
                    } else {
                        (ron, roff)
                    };
                    matrix.stamp_conductance(idxs[2], idxs[4], 1.0 / ra);
                    matrix.stamp_conductance(idxs[3], idxs[4], 1.0 / rb);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "analog_mux_2to1_single_ended"
                | "analog_mux_4to1"
                | "analog_mux_8to1"
                | "analog_mux_16to1"
                | "analog_mux_32to1"
                | "analog_mux_64to1" => {
                    let input_count = match element.kind.as_str() {
                        "analog_mux_32to1" => 32,
                        "analog_mux_64to1" => 64,
                        "analog_mux_16to1" => 16,
                        "analog_mux_8to1" => 8,
                        "analog_mux_2to1_single_ended" => 2,
                        _ => 4,
                    };
                    let output_index = idxs.len() - 1;
                    let selected = state
                        .elements
                        .get(&element.id)
                        .map(|s| s.v5 as usize)
                        .unwrap_or(0)
                        .min(input_count - 1);
                    let ron = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    let roff = element
                        .params
                        .get("off_resistance_ohm")
                        .copied()
                        .unwrap_or(1e9);
                    for input in 0..input_count {
                        let resistance = if input == selected { ron } else { roff };
                        matrix.stamp_conductance(idxs[input], idxs[output_index], 1.0 / resistance);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "cccs" | "ccvs" => {
                    let gain = element.params.get("gain").copied().unwrap_or(1.0);
                    let offset = if element.kind == "ccvs" {
                        element.params.get("offset_v").copied().unwrap_or(0.0)
                    } else {
                        element.params.get("offset_a").copied().unwrap_or(0.0)
                    };
                    let control_id = element.control_element_id.as_deref().ok_or_else(|| {
                        Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "control_element_id".to_string(),
                        }
                    })?;
                    let control_index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == control_id)
                        .ok_or_else(|| Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "control_element_id".to_string(),
                        })?;
                    if !gain.is_finite() || !offset.is_finite() {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "gain".to_string(),
                        });
                    }
                    if element.kind == "cccs" {
                        matrix.stamp_cccs(a, b, gain, control_index);
                        matrix.stamp_current(b, a, offset);
                        meta.insert(element.id.clone(), ElementMeta::None);
                    } else {
                        let index = self
                            .voltage_sources
                            .iter()
                            .position(|id| id == &element.id)
                            .unwrap_or(0);
                        matrix.stamp_ccvs(a, b, gain, index, control_index, offset);
                        meta.insert(element.id.clone(), ElementMeta::VoltageSource { index });
                    }
                }
                "vccs" => {
                    let gain = element.params.get("gain").copied().unwrap_or(1.0);
                    let input_b_trim = element.params.get("input_b_trim").copied().unwrap_or(0.0);
                    let input_count =
                        element.params.get("input_count").copied().unwrap_or(2.0) as usize;
                    let offset = element.params.get("offset_a").copied().unwrap_or(0.0);
                    if !gain.is_finite()
                        || !input_b_trim.is_finite()
                        || !offset.is_finite()
                        || idxs.len() != 2 + input_count
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "gain/nodes".to_string(),
                        });
                    }
                    let mut controls = vec![(idxs[2], gain)];
                    if input_count >= 2 {
                        controls.push((idxs[3], -gain + input_b_trim));
                    }
                    for control in 2..input_count {
                        let key = format!("input_{}_gain", (b'a' + control as u8) as char);
                        controls.push((
                            idxs[2 + control],
                            element.params.get(&key).copied().unwrap_or(0.0),
                        ));
                    }
                    matrix.stamp_vccs_affine(a, b, &controls);
                    matrix.stamp_current(b, a, offset);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "sine_source" | "square_source" | "triangle_source" | "sawtooth_source"
                | "pulse_source" | "clock_source" | "sweep_source" | "am_source" | "fm_source" => {
                    // DC analysis models a periodic source by its DC bias offset only.
                    let voltage = if dc {
                        element.params.get("bias_v").copied().unwrap_or(0.0)
                    } else {
                        waveform_voltage(element.kind.as_str(), &element.params, self.time_s)
                    };
                    let index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &element.id)
                        .unwrap_or(0);
                    matrix.stamp_voltage_source(a, b, voltage, index);
                    meta.insert(element.id.clone(), ElementMeta::VoltageSource { index });
                }
                "noise_source" => {
                    let bias = element.params.get("bias_v").copied().unwrap_or(0.0);
                    let voltage = if dc {
                        bias
                    } else {
                        state
                            .elements
                            .get(&element.id)
                            .map(|entry| entry.v3)
                            .filter(|value| value.is_finite())
                            .unwrap_or(bias)
                    };
                    let index = self
                        .voltage_sources
                        .iter()
                        .position(|id| id == &element.id)
                        .unwrap_or(0);
                    matrix.stamp_voltage_source(a, b, voltage, index);
                    meta.insert(element.id.clone(), ElementMeta::VoltageSource { index });
                }
                "current_source" => {
                    let current = element.params.get("current_a").copied().unwrap_or(0.0);
                    let max_voltage = element.params.get("max_voltage_v").copied().unwrap_or(0.0);
                    if max_voltage > 0.0 {
                        let previous_vd = state
                            .elements
                            .get(&element.id)
                            .map(|entry| entry.v4)
                            .unwrap_or(0.0);
                        let (value, slope) =
                            voltage_limited_current(current, max_voltage, previous_vd);
                        let conductance = slope.abs() + 1e-9;
                        matrix.stamp_conductance(a, b, conductance);
                        matrix.stamp_current(a, b, value - slope * previous_vd);
                    } else {
                        matrix.stamp_current(a, b, current);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "capacitor" => {
                    let capacitance = element.params.get("capacitance_f").copied().unwrap_or(0.0);
                    if capacitance <= 0.0 || !capacitance.is_finite() {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "capacitance_f".to_string(),
                        });
                    }
                    let series_resistance = element
                        .params
                        .get("series_resistance_ohm")
                        .copied()
                        .unwrap_or(0.0);
                    if series_resistance < 0.0 || !series_resistance.is_finite() {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "series_resistance_ohm".to_string(),
                        });
                    }
                    if dc {
                        meta.insert(element.id.clone(), ElementMeta::None);
                        continue;
                    }
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let companion_g = 2.0 * capacitance / dt;
                    let denominator = 1.0 + companion_g * series_resistance;
                    let g = companion_g / denominator;
                    let ieq = -g * previous.v2 - previous.i / denominator;
                    matrix.stamp_conductance(a, b, g);
                    matrix.stamp_current(a, b, ieq);
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::Capacitor {
                            g,
                            ieq,
                            series_resistance,
                        },
                    );
                }
                "varactor" => {
                    let c0 = element
                        .params
                        .get("capacitance_f")
                        .copied()
                        .unwrap_or(1e-10);
                    let junction_voltage = element
                        .params
                        .get("junction_voltage_v")
                        .copied()
                        .unwrap_or(0.7);
                    let grading = element
                        .params
                        .get("grading_coefficient")
                        .copied()
                        .unwrap_or(0.5);
                    if !(1e-18..=1.0).contains(&c0)
                        || !(1e-6..=1e6).contains(&junction_voltage)
                        || !(1e-3..=1.0).contains(&grading)
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "capacitance_f/junction_voltage_v/grading_coefficient"
                                .to_string(),
                        });
                    }
                    if dc {
                        meta.insert(element.id.clone(), ElementMeta::None);
                        continue;
                    }
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let guess_voltage = previous.v.clamp(-1e6, 1e6);
                    let old_voltage = previous.v2.clamp(-1e6, 1e6);
                    let capacitance =
                        Self::varactor_capacitance(guess_voltage, c0, junction_voltage, grading);
                    let charge =
                        Self::varactor_charge(guess_voltage, c0, junction_voltage, grading);
                    let old_charge =
                        Self::varactor_charge(old_voltage, c0, junction_voltage, grading);
                    let g = 2.0 * capacitance / dt;
                    let ieq =
                        2.0 / dt * (charge - capacitance * guess_voltage - old_charge) - previous.i;
                    matrix.stamp_conductance(a, b, g);
                    matrix.stamp_current(a, b, ieq);
                    meta.insert(element.id.clone(), ElementMeta::Varactor { g, ieq });
                }
                "inductor" => {
                    let nominal_inductance =
                        element.params.get("inductance_h").copied().unwrap_or(0.0);
                    let saturation_current = element
                        .params
                        .get("saturation_current_a")
                        .copied()
                        .unwrap_or(0.0);
                    let integration_mode = element
                        .params
                        .get("integration_mode")
                        .copied()
                        .unwrap_or(0.0);
                    if nominal_inductance <= 0.0
                        || !nominal_inductance.is_finite()
                        || saturation_current < 0.0
                        || !saturation_current.is_finite()
                        || !matches!(integration_mode, 0.0 | 1.0)
                    {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "inductance_h/saturation_current_a/integration_mode"
                                .to_string(),
                        });
                    }
                    if dc {
                        matrix.stamp_conductance(a, b, 1e9);
                        meta.insert(element.id.clone(), ElementMeta::None);
                        continue;
                    }
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    // The Vactrol reference Inductor uses the same L0/(1+(I/Isat)^2)
                    // curve. Electrow evaluates it from the previous accepted current;
                    // nonlinear iteration and import compatibility remain separate work.
                    let ratio = if saturation_current > 0.0 {
                        previous.i / saturation_current
                    } else {
                        0.0
                    };
                    let inductance = nominal_inductance / (1.0 + ratio * ratio);
                    let (g, ieq) = if integration_mode == 1.0 {
                        (dt / inductance, previous.i)
                    } else {
                        let g = dt / (2.0 * inductance);
                        (g, previous.i + g * previous.v)
                    };
                    matrix.stamp_conductance(a, b, g);
                    matrix.stamp_current(a, b, ieq);
                    meta.insert(element.id.clone(), ElementMeta::Passive { g, ieq });
                }
                "relay_coil" | "relay_spdt" => {
                    let coil_a = if element.kind == "relay_spdt" {
                        idxs[0]
                    } else {
                        a
                    };
                    let coil_b = if element.kind == "relay_spdt" {
                        idxs[1]
                    } else {
                        b
                    };
                    let resistance = element
                        .params
                        .get("resistance_ohm")
                        .copied()
                        .unwrap_or(1000.0);
                    let inductance = element.params.get("inductance_h").copied().unwrap_or(0.1);
                    if !resistance.is_finite() || resistance <= 0.0 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "resistance_ohm".to_string(),
                        });
                    }
                    if !inductance.is_finite() || inductance <= 0.0 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "inductance_h".to_string(),
                        });
                    }
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let (g, ieq) = if dc {
                        (1.0 / resistance, 0.0)
                    } else {
                        let conductance = 1.0 / (resistance + 2.0 * inductance / dt);
                        (
                            conductance,
                            conductance
                                * (previous.v + (2.0 * inductance / dt - resistance) * previous.i),
                        )
                    };
                    matrix.stamp_conductance(coil_a, coil_b, g);
                    matrix.stamp_current(coil_a, coil_b, ieq);
                    if element.kind == "relay_spdt" {
                        let contact_resistance = element
                            .params
                            .get("contact_resistance_ohm")
                            .copied()
                            .unwrap_or(1e-3);
                        let picked = previous.g == 1.0;
                        let contact = if picked { idxs[3] } else { idxs[4] };
                        if !contact_resistance.is_finite() || contact_resistance <= 0.0 {
                            return Err(Diagnostic::InvalidValue {
                                element_id: element.id.clone(),
                                parameter: "contact_resistance_ohm".to_string(),
                            });
                        }
                        matrix.stamp_conductance(idxs[2], contact, 1.0 / contact_resistance);
                    }
                    meta.insert(element.id.clone(), ElementMeta::Passive { g, ieq });
                }
                "relay_contact" => {
                    let relay_id = element.relay_id.as_deref().unwrap_or("");
                    let picked = self
                        .elements
                        .iter()
                        .find(|candidate| {
                            candidate.kind == "relay_coil"
                                && candidate.relay_id.as_deref() == Some(relay_id)
                        })
                        .and_then(|coil| state.elements.get(&coil.id))
                        .map(|coil| coil.g == 1.0)
                        .unwrap_or(false);
                    let resistance = element
                        .params
                        .get("resistance_ohm")
                        .copied()
                        .unwrap_or(1e-3);
                    if !resistance.is_finite() || resistance <= 0.0 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "resistance_ohm".to_string(),
                        });
                    }
                    matrix.stamp_conductance(
                        idxs[0],
                        if picked { idxs[1] } else { idxs[2] },
                        1.0 / resistance,
                    );
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "transformer" => {
                    let primary_a = a;
                    let primary_b = idxs[2];
                    let secondary_a = idxs[1];
                    let secondary_b = idxs[3];
                    if dc {
                        matrix.stamp_conductance(primary_a, primary_b, 1e9);
                        matrix.stamp_conductance(secondary_a, secondary_b, 1e9);
                        meta.insert(
                            element.id.clone(),
                            ElementMeta::CoupledInductor {
                                a1: 1e9,
                                a2: 0.0,
                                a3: 0.0,
                                a4: 1e9,
                                source1: 0.0,
                                source2: 0.0,
                            },
                        );
                        continue;
                    }
                    let (a1, a2, a3, a4) = transformer_coefficients(element, dt)?;
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let backward =
                        element.params.get("backward_euler").copied().unwrap_or(0.0) == 1.0;
                    let (source1, source2) = if backward {
                        (previous.i, previous.v3)
                    } else {
                        (
                            previous.i + a1 * previous.v + a2 * previous.v2,
                            previous.v3 + a3 * previous.v + a4 * previous.v2,
                        )
                    };
                    matrix.stamp_conductance(primary_a, primary_b, a1);
                    matrix.stamp_vccs(primary_a, primary_b, secondary_a, secondary_b, a2);
                    matrix.stamp_vccs(secondary_a, secondary_b, primary_a, primary_b, a3);
                    matrix.stamp_conductance(secondary_a, secondary_b, a4);
                    matrix.stamp_current(primary_a, primary_b, source1);
                    matrix.stamp_current(secondary_a, secondary_b, source2);
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::CoupledInductor {
                            a1,
                            a2,
                            a3,
                            a4,
                            source1,
                            source2,
                        },
                    );
                }
                "tapped_transformer" | "custom_transformer" => {
                    let (pairs, coefficients) = if dc {
                        let (pairs, _) = multi_transformer_windings(element)?;
                        let mut conductances = vec![vec![0.0; pairs.len()]; pairs.len()];
                        for (index, row) in conductances.iter_mut().enumerate() {
                            row[index] = 1e9;
                        }
                        (pairs, conductances)
                    } else {
                        multi_transformer_coefficients(element, dt)?
                    };
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let mut sources = vec![0.0; pairs.len()];
                    if !dc {
                        let backward =
                            element.params.get("backward_euler").copied().unwrap_or(0.0) == 1.0;
                        for row in 0..pairs.len() {
                            sources[row] = previous.coil_i.get(row).copied().unwrap_or(0.0);
                            if !backward {
                                for column in 0..pairs.len() {
                                    sources[row] += coefficients[row][column]
                                        * previous.coil_v.get(column).copied().unwrap_or(0.0);
                                }
                            }
                        }
                    }
                    for row in 0..pairs.len() {
                        let (from_a, from_b) = pairs[row];
                        for column in 0..pairs.len() {
                            let conductance = coefficients[row][column];
                            if row == column {
                                matrix.stamp_conductance(idxs[from_a], idxs[from_b], conductance);
                            } else {
                                let (to_a, to_b) = pairs[column];
                                matrix.stamp_vccs(
                                    idxs[from_a],
                                    idxs[from_b],
                                    idxs[to_a],
                                    idxs[to_b],
                                    conductance,
                                );
                            }
                        }
                        matrix.stamp_current(idxs[from_a], idxs[from_b], sources[row]);
                    }
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::MultiCoupledInductor {
                            pairs: pairs
                                .iter()
                                .map(|(from, to)| (idxs[*from], idxs[*to]))
                                .collect(),
                            coefficients,
                            sources,
                        },
                    );
                }
                "transmission_line" => {
                    let impedance = element
                        .params
                        .get("characteristic_impedance_ohm")
                        .copied()
                        .unwrap_or(75.0);
                    let delay_s = element.params.get("delay_s").copied().unwrap_or(1e-3);
                    if !impedance.is_finite() || impedance <= 0.0 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "characteristic_impedance_ohm".to_string(),
                        });
                    }
                    if !delay_s.is_finite() || delay_s <= 0.0 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "delay_s".to_string(),
                        });
                    }
                    if dc {
                        matrix.stamp_conductance(idxs[0], idxs[1], 1e9);
                        matrix.stamp_conductance(idxs[2], idxs[3], 1e9);
                        meta.insert(element.id.clone(), ElementMeta::None);
                        continue;
                    }
                    let delayed_left = self.delayed_wave(&element.id, self.time_s - delay_s, false);
                    let delayed_right = self.delayed_wave(&element.id, self.time_s - delay_s, true);
                    let conductance = 1.0 / impedance;
                    matrix.stamp_conductance(idxs[0], idxs[2], conductance);
                    matrix.stamp_current(idxs[0], idxs[2], -delayed_left * conductance);
                    matrix.stamp_conductance(idxs[1], idxs[3], conductance);
                    matrix.stamp_current(idxs[1], idxs[3], -delayed_right * conductance);
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::TransmissionLine {
                            left: (idxs[0], idxs[2]),
                            right: (idxs[1], idxs[3]),
                            impedance,
                            delay_s,
                            delayed_left,
                            delayed_right,
                        },
                    );
                }
                "diode" | "led" | "zener" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let (current, g) = Self::zener_current(element, previous.v);
                    let ieq = current - g * previous.v;
                    matrix.stamp_conductance(a, b, g);
                    matrix.stamp_current(a, b, ieq);
                    meta.insert(element.id.clone(), ElementMeta::Passive { g, ieq });
                }
                "tunnel_diode" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let (current, g) = Self::tunnel_diode_current(previous.v);
                    let ieq = current - g * previous.v;
                    matrix.stamp_conductance(a, b, g);
                    matrix.stamp_current(a, b, ieq);
                    meta.insert(element.id.clone(), ElementMeta::Passive { g, ieq });
                }
                "diac" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                    let on_resistance = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(10.0);
                    let off_conductance = element
                        .params
                        .get("off_conductance_s")
                        .copied()
                        .unwrap_or(1e-9);
                    let voltage = (previous.v - previous.v2).clamp(-1e6, 1e6);
                    if previous.diac_latched && previous.diac_polarity * voltage > on_voltage {
                        let conductance = 1.0 / on_resistance;
                        matrix.stamp_conductance(a, b, conductance);
                        matrix.stamp_current(
                            a,
                            b,
                            -conductance * previous.diac_polarity * on_voltage,
                        );
                    } else {
                        matrix.stamp_conductance(a, b, off_conductance);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "triac" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                    let on_resistance = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    let off_conductance = element
                        .params
                        .get("off_conductance_s")
                        .copied()
                        .unwrap_or(1e-9);
                    let voltage = (previous.v2 - previous.v).clamp(-1e6, 1e6);
                    if previous.triac_latched && previous.triac_polarity * voltage > on_voltage {
                        let conductance = 1.0 / on_resistance;
                        matrix.stamp_conductance(a, b, conductance);
                        matrix.stamp_current(
                            a,
                            b,
                            conductance * previous.triac_polarity * on_voltage,
                        );
                    } else {
                        matrix.stamp_conductance(a, b, off_conductance);
                    }
                    let gate_drop = element
                        .params
                        .get("gate_forward_voltage_v")
                        .copied()
                        .unwrap_or(0.6);
                    let gate_resistance = element
                        .params
                        .get("gate_resistance_ohm")
                        .copied()
                        .unwrap_or(100.0);
                    let gate_voltage = (previous.v3 - previous.v).clamp(-1e6, 1e6);
                    if gate_voltage.abs() > gate_drop {
                        let conductance = 1.0 / gate_resistance;
                        matrix.stamp_conductance(idxs[2], a, conductance);
                        matrix.stamp_current(
                            idxs[2],
                            a,
                            -conductance * gate_voltage.signum() * gate_drop,
                        );
                    } else {
                        matrix.stamp_conductance(idxs[2], a, off_conductance);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "unijunction" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let on_resistance = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(100.0);
                    let off_conductance = element
                        .params
                        .get("off_conductance_s")
                        .copied()
                        .unwrap_or(1e-9);
                    let valley_voltage = element
                        .params
                        .get("valley_voltage_v")
                        .copied()
                        .unwrap_or(1.5);
                    let emitter_voltage = (previous.v - previous.v2).clamp(-1e6, 1e6);
                    if previous.unijunction_latched && emitter_voltage > valley_voltage {
                        let conductance = 1.0 / on_resistance;
                        matrix.stamp_conductance(a, b, conductance);
                        matrix.stamp_current(a, b, -conductance * valley_voltage);
                    } else {
                        matrix.stamp_conductance(a, b, off_conductance);
                    }
                    let interbase_resistance = element
                        .params
                        .get("interbase_resistance_ohm")
                        .copied()
                        .unwrap_or(10000.0);
                    matrix.stamp_conductance(b, idxs[2], 1.0 / interbase_resistance);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "triode" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let mu = element
                        .params
                        .get("amplification_factor")
                        .copied()
                        .unwrap_or(20.0);
                    let perveance = element
                        .params
                        .get("perveance_a_per_v_3_2")
                        .copied()
                        .unwrap_or(2e-5);
                    if !(1e-3..=1e3).contains(&mu) || !(1e-12..=1.0).contains(&perveance) {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "amplification_factor/perveance_a_per_v_3_2".to_string(),
                        });
                    }
                    let grid = idxs[0];
                    let plate = idxs[1];
                    let cathode = idxs[2];
                    let vpk = (previous.v2 - previous.v3).clamp(-1e6, 1e6);
                    let vgk = (previous.v - previous.v3).clamp(-1e6, 1e6);
                    let (current, gp, gg) = Self::triode_current(vpk, vgk, mu, perveance);
                    matrix.stamp_vccs(plate, cathode, plate, cathode, gp);
                    matrix.stamp_vccs(plate, cathode, grid, cathode, gg);
                    matrix.stamp_current(plate, cathode, current - gp * vpk - gg * vgk);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "scr" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                    let on_resistance = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    let off_conductance = element
                        .params
                        .get("off_conductance_s")
                        .copied()
                        .unwrap_or(1e-9);
                    let anode_cathode = (previous.v - previous.v2).clamp(-1e6, 1e6);
                    if previous.scr_latched && anode_cathode > on_voltage {
                        let conductance = 1.0 / on_resistance;
                        matrix.stamp_conductance(a, b, conductance);
                        matrix.stamp_current(a, b, -conductance * on_voltage);
                    } else {
                        matrix.stamp_conductance(a, b, off_conductance);
                    }

                    let gate_forward_voltage = element
                        .params
                        .get("gate_forward_voltage_v")
                        .copied()
                        .unwrap_or(0.6);
                    let gate_resistance = element
                        .params
                        .get("gate_resistance_ohm")
                        .copied()
                        .unwrap_or(100.0);
                    let gate = idxs[2];
                    let gate_cathode = (previous.v3 - previous.v2).clamp(-1e6, 1e6);
                    if gate_cathode > gate_forward_voltage {
                        let conductance = 1.0 / gate_resistance;
                        matrix.stamp_conductance(gate, b, conductance);
                        matrix.stamp_current(gate, b, -conductance * gate_forward_voltage);
                    } else {
                        matrix.stamp_conductance(gate, b, off_conductance);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "vactrol" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let (led_current, g_led) = Self::vactrol_led_current(previous.v);
                    let ieq_led = led_current - g_led * previous.v;
                    matrix.stamp_conductance(a, b, g_led);
                    matrix.stamp_current(a, b, ieq_led);
                    let dark = element
                        .params
                        .get("dark_resistance_ohm")
                        .copied()
                        .unwrap_or(10e6);
                    let g_cell = if previous.g.is_finite() && previous.g > 0.0 {
                        previous.g
                    } else {
                        1.0 / dark
                    };
                    matrix.stamp_conductance(idxs[2], idxs[3], g_cell);
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::Vactrol {
                            g_led,
                            ieq_led,
                            g_cell,
                        },
                    );
                }
                "phototransistor_opto" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let (led_current, g_led) = Self::phototransistor_opto_led_current(previous.v);
                    let ieq_led = led_current - g_led * previous.v;
                    let (collector_current, g_photo) =
                        Self::phototransistor_opto_output(element, led_current, previous.v2);
                    let ieq_photo = collector_current - g_photo * previous.v2;
                    matrix.stamp_conductance(idxs[0], idxs[1], g_led);
                    matrix.stamp_current(idxs[0], idxs[1], ieq_led);
                    matrix.stamp_conductance(idxs[2], idxs[3], g_photo);
                    matrix.stamp_current(idxs[2], idxs[3], ieq_photo);
                    meta.insert(
                        element.id.clone(),
                        ElementMeta::PhototransistorOpto {
                            g_led,
                            ieq_led,
                            g_photo,
                            ieq_photo,
                        },
                    );
                }
                "switch" => {
                    let closed = element.params.get("closed").copied().unwrap_or(1.0);
                    let resistance = element
                        .params
                        .get("resistance_ohm")
                        .copied()
                        .unwrap_or(1e-3);
                    if closed == 1.0 {
                        if resistance <= 0.0 || !resistance.is_finite() {
                            return Err(Diagnostic::InvalidValue {
                                element_id: element.id.clone(),
                                parameter: "resistance_ohm".to_string(),
                            });
                        }
                        matrix.stamp_conductance(a, b, 1.0 / resistance);
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "switch_spdt" => {
                    let position = element.params.get("position").copied().unwrap_or(0.0);
                    let resistance = element
                        .params
                        .get("resistance_ohm")
                        .copied()
                        .unwrap_or(1e-3);
                    if resistance <= 0.0 || !resistance.is_finite() {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: "resistance_ohm".to_string(),
                        });
                    }
                    let target = if position == 0.0 { idxs[1] } else { idxs[2] };
                    matrix.stamp_conductance(idxs[0], target, 1.0 / resistance);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "bjt" | "darlington" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let beta = element.params.get("beta").copied().unwrap_or(100.0);
                    let pnp = element.params.get("pnp").copied().unwrap_or(0.0);
                    let is = element.params.get("is_a").copied().unwrap_or(1e-12);
                    let emission = element.params.get("emission").copied().unwrap_or(1.0);
                    let thermal_be = emission
                        * 0.025865
                        * if element.kind == "darlington" {
                            2.0
                        } else {
                            1.0
                        };
                    let thermal_bc = emission * 0.025865;
                    let alpha = beta / (beta + 1.0);
                    let exp_be = (previous.v / thermal_be).clamp(-100.0, 50.0).exp();
                    let exp_bc = (previous.v2 / thermal_bc).clamp(-100.0, 50.0).exp();
                    let current_be = is * (exp_be - 1.0);
                    let current_bc = is * (exp_bc - 1.0);
                    let conductance_be = is * exp_be / thermal_be;
                    let conductance_bc = is * exp_bc / thermal_bc;
                    let avalanche_test = element
                        .params
                        .get("avalanche_current_a")
                        .copied()
                        .unwrap_or(1e-5);
                    let avalanche_knee = element
                        .params
                        .get("avalanche_knee_v")
                        .copied()
                        .unwrap_or(0.05);
                    let (be_avalanche, be_avalanche_g) = bjt_avalanche(
                        -previous.v,
                        element.params.get("avalanche_be_v").copied().unwrap_or(0.0),
                        avalanche_test,
                        avalanche_knee,
                    );
                    let (bc_avalanche, bc_avalanche_g) = bjt_avalanche(
                        -previous.v2,
                        element.params.get("avalanche_bc_v").copied().unwrap_or(0.0),
                        avalanche_test,
                        avalanche_knee,
                    );
                    let snapback_enabled =
                        element.params.get("avalanche_be_v").copied().unwrap_or(0.0) > 0.0
                            && element.kind == "bjt";
                    let (be_avalanche, be_avalanche_g) =
                        if snapback_enabled && previous.bjt_avalanche_latched {
                            let sustain =
                                element.params.get("avalanche_be_v").copied().unwrap_or(0.0) + 0.4;
                            let x = ((-previous.v - sustain) / avalanche_knee).clamp(-100.0, 100.0);
                            let softplus = if x > 40.0 { x } else { (1.0 + x.exp()).ln() };
                            let sigmoid = if x >= 0.0 {
                                1.0 / (1.0 + (-x).exp())
                            } else {
                                x.exp() / (1.0 + x.exp())
                            };
                            (-avalanche_knee * softplus / 50.0, sigmoid / 50.0)
                        } else {
                            (-be_avalanche, be_avalanche_g)
                        };
                    let noise_peak = element
                        .params
                        .get("avalanche_noise_v")
                        .copied()
                        .unwrap_or(0.0)
                        .max(0.0);
                    let noise_current = if -previous.v
                        >= element.params.get("avalanche_be_v").copied().unwrap_or(0.0)
                    {
                        previous.v5 * be_avalanche_g
                    } else {
                        0.0
                    };
                    let current_be = current_be + be_avalanche
                        - if noise_peak > 0.0 { noise_current } else { 0.0 };
                    let current_bc = current_bc - bc_avalanche;
                    let conductance_be = conductance_be + be_avalanche_g;
                    let conductance_bc = conductance_bc + bc_avalanche_g;
                    let collector = idxs[1];
                    let emitter = idxs[2];
                    let polarity = if pnp == 0.0 { 1.0 } else { -1.0 };
                    let terminals = [a, collector, emitter];
                    stamp_bjt_junction(
                        matrix,
                        terminals,
                        [a, emitter],
                        polarity,
                        [1.0 - alpha, alpha, -1.0],
                        previous.v,
                        current_be,
                        conductance_be,
                    );
                    stamp_bjt_junction(
                        matrix,
                        terminals,
                        [a, collector],
                        polarity,
                        [1.0 - alpha, -1.0, alpha],
                        previous.v2,
                        current_bc,
                        conductance_bc,
                    );
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "jfet" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let idss = element.params.get("idss_a").copied().unwrap_or(0.01);
                    let pinch_off = element.params.get("pinch_off_v").copied().unwrap_or(4.0);
                    let p_channel = element.params.get("p_channel").copied().unwrap_or(0.0);
                    let (source, drain, _ids, gm, gds, equivalent) = jfet_calc(
                        [previous.v, previous.v2, previous.v3],
                        idss,
                        pinch_off,
                        p_channel,
                    );
                    let gate = idxs[0];
                    let source_node = idxs[source];
                    let drain_node = idxs[drain];
                    matrix.stamp_diag(drain_node, gds);
                    matrix.stamp_offdiag(drain_node, source_node, -gds - gm);
                    matrix.stamp_offdiag(drain_node, gate, gm);
                    matrix.stamp_diag(source_node, gds + gm);
                    matrix.stamp_offdiag(source_node, drain_node, -gds);
                    matrix.stamp_offdiag(source_node, gate, -gm);
                    matrix.stamp_rhs(drain_node, equivalent);
                    matrix.stamp_rhs(source_node, -equivalent);
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                "mosfet" | "mosfet_body" => {
                    let previous = state.elements.get(&element.id).cloned().unwrap_or_default();
                    let pnp = element.params.get("pnp").copied().unwrap_or(0.0);
                    let vt = element.params.get("vt").copied().unwrap_or(1.5);
                    let beta = element.params.get("beta").copied().unwrap_or(0.02);
                    let vs = [previous.v, previous.v2, previous.v3];
                    let (source, drain, _ids, gm, gds, rs) = Self::mosfet_calc(vs, pnp, vt, beta);
                    let gate = idxs[0];
                    let source_node = idxs[source];
                    let drain_node = idxs[drain];
                    matrix.stamp_diag(drain_node, gds);
                    matrix.stamp_offdiag(drain_node, source_node, -gds - gm);
                    matrix.stamp_offdiag(drain_node, gate, gm);
                    matrix.stamp_diag(source_node, gds + gm);
                    matrix.stamp_offdiag(source_node, drain_node, -gds);
                    matrix.stamp_offdiag(source_node, gate, -gm);
                    matrix.stamp_rhs(drain_node, rs);
                    matrix.stamp_rhs(source_node, -rs);
                    if Self::body_diode_enabled(element) {
                        let pn = Self::mosfet_polarity(element);
                        let body = Self::body_diode_node_index(element, &idxs, pn);
                        for (post, previous_voltage) in [idxs[1], idxs[2]]
                            .into_iter()
                            .zip([previous.v4, previous.v5])
                        {
                            if post == body {
                                continue;
                            }
                            let (current, g) = Self::body_diode_current(previous_voltage);
                            let ieq = current - g * previous_voltage;
                            let (anode, cathode) =
                                if pn > 0.0 { (body, post) } else { (post, body) };
                            matrix.stamp_conductance(anode, cathode, g);
                            matrix.stamp_current(anode, cathode, ieq);
                        }
                    }
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
                _ => {
                    meta.insert(element.id.clone(), ElementMeta::None);
                }
            }
        }
        if matrix.a.iter().flatten().any(|v| !v.is_finite())
            || matrix.b.iter().any(|v| !v.is_finite())
        {
            return Err(Diagnostic::InvalidValue {
                element_id: "matrix".to_string(),
                parameter: "value".to_string(),
            });
        }
        Ok(Assembly { meta })
    }

    fn extract_voltages(&self, solution: &[f64]) -> Vec<f64> {
        let mut voltages = vec![0.0; self.node_ids.len()];
        for index in 1..self.node_ids.len() {
            voltages[index] = solution[index - 1];
        }
        voltages
    }

    fn update_ota_bias_currents(&self, solution: &[f64], state: &mut State) -> f64 {
        let unknown_offset = self.node_ids.len().saturating_sub(1);
        let mut change: f64 = 0.0;
        for element in self
            .elements
            .iter()
            .filter(|element| element.kind == "ota_circuitjs" && element.nodes.len() == 5)
        {
            let source_name = format!("{}::ibias", element.id);
            let Some(index) = self
                .voltage_sources
                .iter()
                .position(|id| id == &source_name)
            else {
                continue;
            };
            let current = solution.get(unknown_offset + index).copied().unwrap_or(0.0);
            let entry = state.elements.entry(element.id.clone()).or_default();
            if (current - entry.i).abs() > 1e-12 {
                change = self.settings.convergence_tolerance_v * 2.0;
            }
            entry.i = current;
        }
        change
    }

    fn commit(
        &mut self,
        mut state: State,
        solution: &[f64],
        voltages: &[f64],
        assembly: &Assembly,
        dt: f64,
    ) -> Result<(), Diagnostic> {
        for (index, node) in self.node_ids.iter().enumerate() {
            state
                .node_voltages
                .insert(node.clone(), voltages.get(index).copied().unwrap_or(0.0));
        }
        let unknown_offset = self.node_ids.len().saturating_sub(1);
        let mut pending_wave_samples = Vec::new();
        for element in &self.elements {
            if element.nodes.len() < 2
                && !(is_single_terminal_source(&element.kind) && element.nodes.len() == 1)
            {
                continue;
            }
            let a = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
            let b = element
                .nodes
                .get(1)
                .and_then(|node| self.node_index.get(node))
                .copied()
                .unwrap_or(0);
            let voltage =
                voltages.get(a).copied().unwrap_or(0.0) - voltages.get(b).copied().unwrap_or(0.0);
            let updated_g = state
                .elements
                .get(&element.id)
                .map(|state| state.g)
                .unwrap_or(0.0);
            let updated_vco_direction = state
                .elements
                .get(&element.id)
                .map(|state| state.v4)
                .filter(|direction| direction.abs() == 1.0)
                .unwrap_or(1.0);
            let entry = state.elements.entry(element.id.clone()).or_default();
            match assembly.meta.get(&element.id) {
                Some(ElementMeta::VoltageSource { index }) => {
                    entry.i = solution.get(unknown_offset + index).copied().unwrap_or(0.0);
                    entry.v = if element.kind == "delay_buffer" {
                        voltages.get(a).copied().unwrap_or(0.0)
                    } else {
                        voltage
                    };
                }
                Some(ElementMeta::NortonAmp {
                    sense_index,
                    output_index,
                }) => {
                    entry.i = solution
                        .get(unknown_offset + output_index)
                        .copied()
                        .unwrap_or(0.0);
                    entry.v = self
                        .node_index
                        .get(&element.nodes[2])
                        .and_then(|index| voltages.get(*index))
                        .copied()
                        .unwrap_or(0.0);
                    entry.v2 = solution
                        .get(unknown_offset + sense_index)
                        .copied()
                        .unwrap_or(0.0);
                }
                Some(ElementMeta::OtaCircuitJs { bias_index }) => {
                    entry.i = solution
                        .get(unknown_offset + bias_index)
                        .copied()
                        .unwrap_or(0.0);
                    let plus = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                    let minus = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                    entry.v = voltages.get(plus).copied().unwrap_or(0.0)
                        - voltages.get(minus).copied().unwrap_or(0.0);
                }
                Some(ElementMeta::Vco {
                    r1_index,
                    r2_index,
                    cap_a,
                    cap_b,
                    output,
                }) => {
                    let r1_current = solution
                        .get(unknown_offset + r1_index)
                        .copied()
                        .unwrap_or(0.0);
                    let r2_current = solution
                        .get(unknown_offset + r2_index)
                        .copied()
                        .unwrap_or(0.0);
                    let cap_voltage = voltages.get(*cap_b).copied().unwrap_or(0.0)
                        - voltages.get(*cap_a).copied().unwrap_or(0.0);
                    entry.v = voltages.get(*output).copied().unwrap_or(0.0);
                    entry.i = -r1_current;
                    entry.v2 =
                        updated_vco_direction * (r1_current + r2_current) + cap_voltage / 1e6;
                    entry.v3 = cap_voltage;
                }
                Some(ElementMeta::Timer555 {
                    high,
                    discharge,
                    control,
                    output,
                    vcc,
                    ground,
                }) => {
                    let vout = voltages.get(*output).copied().unwrap_or(0.0);
                    let vgnd = voltages.get(*ground).copied().unwrap_or(0.0);
                    let vvcc = voltages.get(*vcc).copied().unwrap_or(0.0);
                    let vdis = voltages.get(*discharge).copied().unwrap_or(0.0);
                    let vctl = voltages.get(*control).copied().unwrap_or(0.0);
                    entry.v = vout - vgnd;
                    entry.i = if *high { vvcc - vout } else { vgnd - vout };
                    entry.v2 = vdis - vgnd;
                    entry.v3 = vctl - vgnd;
                }
                Some(ElementMeta::Passive { g, ieq }) => {
                    entry.i = g * voltage + ieq;
                    entry.v = voltage;
                }
                Some(ElementMeta::Capacitor {
                    g,
                    ieq,
                    series_resistance,
                }) => {
                    entry.i = g * voltage + ieq;
                    entry.v = voltage;
                    entry.v2 = voltage - series_resistance * entry.i;
                }
                Some(ElementMeta::Varactor { g, ieq }) => {
                    entry.i = g * voltage + ieq;
                    entry.v = voltage;
                    entry.v2 = voltage;
                }
                Some(ElementMeta::Vactrol {
                    g_led,
                    ieq_led,
                    g_cell,
                }) => {
                    let cell_a = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                    let cell_b = self.node_index.get(&element.nodes[3]).copied().unwrap_or(0);
                    let cell_voltage = voltages.get(cell_a).copied().unwrap_or(0.0)
                        - voltages.get(cell_b).copied().unwrap_or(0.0);
                    let conductance = if updated_g.is_finite() && updated_g > 0.0 {
                        updated_g
                    } else {
                        *g_cell
                    };
                    entry.i = conductance * cell_voltage;
                    entry.v2 = g_led * voltage + ieq_led;
                    entry.v = voltage;
                    entry.g = conductance;
                }
                Some(ElementMeta::PhototransistorOpto {
                    g_led,
                    ieq_led,
                    g_photo,
                    ieq_photo,
                }) => {
                    let collector = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                    let emitter = self.node_index.get(&element.nodes[3]).copied().unwrap_or(0);
                    let vce = voltages.get(collector).copied().unwrap_or(0.0)
                        - voltages.get(emitter).copied().unwrap_or(0.0);
                    entry.i = g_led * voltage + ieq_led;
                    entry.v = voltage;
                    entry.v2 = vce;
                    entry.v3 = g_photo * vce + ieq_photo;
                }
                Some(ElementMeta::CoupledInductor {
                    a1,
                    a2,
                    a3,
                    a4,
                    source1,
                    source2,
                }) => {
                    let primary_b = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                    let secondary_a = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                    let secondary_b = self.node_index.get(&element.nodes[3]).copied().unwrap_or(0);
                    let primary_voltage = voltages.get(a).copied().unwrap_or(0.0)
                        - voltages.get(primary_b).copied().unwrap_or(0.0);
                    let secondary_voltage = voltages.get(secondary_a).copied().unwrap_or(0.0)
                        - voltages.get(secondary_b).copied().unwrap_or(0.0);
                    entry.v = primary_voltage;
                    entry.v2 = secondary_voltage;
                    entry.i = a1 * primary_voltage + a2 * secondary_voltage + source1;
                    entry.v3 = a3 * primary_voltage + a4 * secondary_voltage + source2;
                }
                Some(ElementMeta::MultiCoupledInductor {
                    pairs,
                    coefficients,
                    sources,
                }) => {
                    let coil_voltages: Vec<f64> = pairs
                        .iter()
                        .map(|(from, to)| {
                            voltages.get(*from).copied().unwrap_or(0.0)
                                - voltages.get(*to).copied().unwrap_or(0.0)
                        })
                        .collect();
                    let coil_currents: Vec<f64> = pairs
                        .iter()
                        .enumerate()
                        .map(|(row, _)| {
                            sources.get(row).copied().unwrap_or(0.0)
                                + coefficients[row]
                                    .iter()
                                    .zip(&coil_voltages)
                                    .map(|(coefficient, voltage)| coefficient * voltage)
                                    .sum::<f64>()
                        })
                        .collect();
                    entry.v = coil_voltages.first().copied().unwrap_or(0.0);
                    entry.i = coil_currents.first().copied().unwrap_or(0.0);
                    entry.v2 = coil_voltages.get(1).copied().unwrap_or(0.0);
                    entry.v3 = coil_currents.get(1).copied().unwrap_or(0.0);
                    entry.v4 = coil_voltages.get(2).copied().unwrap_or(0.0);
                    entry.v5 = coil_currents.get(2).copied().unwrap_or(0.0);
                    entry.coil_v = coil_voltages;
                    entry.coil_i = coil_currents;
                }
                Some(ElementMeta::TransmissionLine {
                    left,
                    right,
                    impedance,
                    delay_s,
                    delayed_left,
                    delayed_right,
                }) => {
                    let left_voltage = voltages.get(left.0).copied().unwrap_or(0.0)
                        - voltages.get(left.1).copied().unwrap_or(0.0);
                    let right_voltage = voltages.get(right.0).copied().unwrap_or(0.0)
                        - voltages.get(right.1).copied().unwrap_or(0.0);
                    let left_current = (left_voltage - delayed_left) / impedance;
                    let right_current = (right_voltage - delayed_right) / impedance;
                    entry.v = left_voltage;
                    entry.i = left_current;
                    entry.v2 = right_voltage;
                    entry.v3 = right_current;
                    if dt > 0.0 {
                        pending_wave_samples.push((
                            element.id.clone(),
                            *delay_s,
                            WaveSample {
                                time_s: self.time_s + dt,
                                left: 2.0 * left_voltage - delayed_left,
                                right: 2.0 * right_voltage - delayed_right,
                            },
                        ));
                    }
                }
                _ => match element.kind.as_str() {
                    "scr" => {
                        let cathode = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                        let gate = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                        let cathode_voltage = voltages.get(cathode).copied().unwrap_or(0.0);
                        let gate_voltage = voltages.get(gate).copied().unwrap_or(0.0);
                        let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                        let on_resistance = element
                            .params
                            .get("on_resistance_ohm")
                            .copied()
                            .unwrap_or(1.0);
                        let off_conductance = element
                            .params
                            .get("off_conductance_s")
                            .copied()
                            .unwrap_or(1e-9);
                        let anode_cathode = voltage.clamp(-1e6, 1e6);
                        entry.i = if entry.scr_latched && anode_cathode > on_voltage {
                            (anode_cathode - on_voltage) / on_resistance
                        } else {
                            off_conductance * anode_cathode
                        };
                        entry.v = voltages.get(a).copied().unwrap_or(0.0);
                        entry.v2 = cathode_voltage;
                        entry.v3 = gate_voltage;
                    }
                    "diac" => {
                        let voltage = (entry.v - entry.v2).clamp(-1e6, 1e6);
                        let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                        let on_resistance = element
                            .params
                            .get("on_resistance_ohm")
                            .copied()
                            .unwrap_or(10.0);
                        let off_conductance = element
                            .params
                            .get("off_conductance_s")
                            .copied()
                            .unwrap_or(1e-9);
                        let on = entry.diac_latched && entry.diac_polarity * voltage > on_voltage;
                        entry.i = if on {
                            entry.diac_polarity * (entry.diac_polarity * voltage - on_voltage)
                                / on_resistance
                        } else {
                            off_conductance * voltage
                        };
                        entry.v = voltages.get(a).copied().unwrap_or(0.0);
                        entry.v2 = voltages.get(b).copied().unwrap_or(0.0);
                    }
                    "triac" => {
                        let mt1 = voltages.get(a).copied().unwrap_or(0.0);
                        let mt2_idx = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                        let gate_idx = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                        let mt2 = voltages.get(mt2_idx).copied().unwrap_or(0.0);
                        let gate = voltages.get(gate_idx).copied().unwrap_or(0.0);
                        let voltage = (mt2 - mt1).clamp(-1e6, 1e6);
                        let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                        let on_resistance = element
                            .params
                            .get("on_resistance_ohm")
                            .copied()
                            .unwrap_or(1.0);
                        let off_conductance = element
                            .params
                            .get("off_conductance_s")
                            .copied()
                            .unwrap_or(1e-9);
                        entry.i = if entry.triac_latched
                            && entry.triac_polarity * voltage > on_voltage
                        {
                            -entry.triac_polarity * (entry.triac_polarity * voltage - on_voltage)
                                / on_resistance
                        } else {
                            -off_conductance * voltage
                        };
                        entry.v = mt1;
                        entry.v2 = mt2;
                        entry.v3 = gate;
                    }
                    "unijunction" => {
                        let b2_idx = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                        let b2 = voltages.get(b2_idx).copied().unwrap_or(0.0);
                        let emitter_voltage = (entry.v - entry.v2).clamp(-1e6, 1e6);
                        let valley_voltage = element
                            .params
                            .get("valley_voltage_v")
                            .copied()
                            .unwrap_or(1.5);
                        let on_resistance = element
                            .params
                            .get("on_resistance_ohm")
                            .copied()
                            .unwrap_or(100.0);
                        let off_conductance = element
                            .params
                            .get("off_conductance_s")
                            .copied()
                            .unwrap_or(1e-9);
                        entry.i = if entry.unijunction_latched && emitter_voltage > valley_voltage {
                            (emitter_voltage - valley_voltage) / on_resistance
                        } else {
                            off_conductance * emitter_voltage
                        };
                        entry.v = voltages.get(a).copied().unwrap_or(0.0);
                        entry.v2 = voltages.get(b).copied().unwrap_or(0.0);
                        entry.v3 = b2;
                    }
                    "triode" => {
                        let grid_idx = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                        let plate_idx =
                            self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                        let cathode_idx =
                            self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                        let grid = voltages.get(grid_idx).copied().unwrap_or(0.0);
                        let plate = voltages.get(plate_idx).copied().unwrap_or(0.0);
                        let cathode = voltages.get(cathode_idx).copied().unwrap_or(0.0);
                        let mu = element
                            .params
                            .get("amplification_factor")
                            .copied()
                            .unwrap_or(20.0);
                        let perveance = element
                            .params
                            .get("perveance_a_per_v_3_2")
                            .copied()
                            .unwrap_or(2e-5);
                        entry.i =
                            Self::triode_current(plate - cathode, grid - cathode, mu, perveance).0;
                        entry.v = grid;
                        entry.v2 = plate;
                        entry.v3 = cathode;
                    }
                    "bjt" | "darlington" => {
                        let pnp = element.params.get("pnp").copied().unwrap_or(0.0);
                        let beta = element.params.get("beta").copied().unwrap_or(100.0);
                        let is = element.params.get("is_a").copied().unwrap_or(1e-12);
                        let emission = element.params.get("emission").copied().unwrap_or(1.0);
                        let base = voltages
                            .get(self.node_index.get(&element.nodes[0]).copied().unwrap_or(0))
                            .copied()
                            .unwrap_or(0.0);
                        let emitter = voltages
                            .get(self.node_index.get(&element.nodes[2]).copied().unwrap_or(0))
                            .copied()
                            .unwrap_or(0.0);
                        let collector = voltages
                            .get(self.node_index.get(&element.nodes[1]).copied().unwrap_or(0))
                            .copied()
                            .unwrap_or(0.0);
                        let pn = if pnp == 0.0 { 1.0 } else { -1.0 };
                        let thermal_be = emission
                            * 0.025865
                            * if element.kind == "darlington" {
                                2.0
                            } else {
                                1.0
                            };
                        let thermal_bc = emission * 0.025865;
                        let vbe = pn * (base - emitter);
                        let vbc = pn * (base - collector);
                        let mut current_be =
                            is * ((vbe / thermal_be).clamp(-100.0, 50.0).exp() - 1.0);
                        let mut current_bc =
                            is * ((vbc / thermal_bc).clamp(-100.0, 50.0).exp() - 1.0);
                        let avalanche_current = element
                            .params
                            .get("avalanche_current_a")
                            .copied()
                            .unwrap_or(1e-5);
                        let avalanche_knee = element
                            .params
                            .get("avalanche_knee_v")
                            .copied()
                            .unwrap_or(0.05);
                        let (be_avalanche, _) = bjt_avalanche(
                            -vbe,
                            element.params.get("avalanche_be_v").copied().unwrap_or(0.0),
                            avalanche_current,
                            avalanche_knee,
                        );
                        let (bc_avalanche, _) = bjt_avalanche(
                            -vbc,
                            element.params.get("avalanche_bc_v").copied().unwrap_or(0.0),
                            avalanche_current,
                            avalanche_knee,
                        );
                        current_be -= be_avalanche;
                        current_bc -= bc_avalanche;
                        if element.kind == "bjt"
                            && self
                                .state
                                .elements
                                .get(&element.id)
                                .is_some_and(|s| s.bjt_avalanche_latched)
                        {
                            let sustain =
                                element.params.get("avalanche_be_v").copied().unwrap_or(0.0) + 0.4;
                            let x = ((-vbe - sustain) / avalanche_knee).clamp(-100.0, 100.0);
                            let softplus = if x > 40.0 { x } else { (1.0 + x.exp()).ln() };
                            current_be = is * ((vbe / thermal_be).clamp(-100.0, 50.0).exp() - 1.0)
                                - avalanche_knee * softplus / 50.0;
                        }
                        current_be -= self
                            .state
                            .elements
                            .get(&element.id)
                            .map(|s| s.v5)
                            .unwrap_or(0.0)
                            * bjt_avalanche(
                                -vbe,
                                element.params.get("avalanche_be_v").copied().unwrap_or(0.0),
                                avalanche_current,
                                avalanche_knee,
                            )
                            .1;
                        let alpha = beta / (beta + 1.0);
                        entry.i = alpha * current_be - current_bc;
                        entry.v = vbe;
                        entry.v2 = vbc;
                    }
                    "mosfet" | "mosfet_body" => {
                        let pnp = element.params.get("pnp").copied().unwrap_or(0.0);
                        let vt = element.params.get("vt").copied().unwrap_or(1.5);
                        let beta = element.params.get("beta").copied().unwrap_or(0.02);
                        let vs: [f64; 3] = [
                            voltages
                                .get(self.node_index.get(&element.nodes[0]).copied().unwrap_or(0))
                                .copied()
                                .unwrap_or(0.0),
                            voltages
                                .get(self.node_index.get(&element.nodes[1]).copied().unwrap_or(0))
                                .copied()
                                .unwrap_or(0.0),
                            voltages
                                .get(self.node_index.get(&element.nodes[2]).copied().unwrap_or(0))
                                .copied()
                                .unwrap_or(0.0),
                        ];
                        let (_source, _drain, ids, _gm, _gds, _rs) =
                            Self::mosfet_calc(vs, pnp, vt, beta);
                        entry.i = ids;
                        entry.v = vs[0];
                    }
                    "jfet" => {
                        let voltages = [
                            voltages
                                .get(self.node_index.get(&element.nodes[0]).copied().unwrap_or(0))
                                .copied()
                                .unwrap_or(0.0),
                            voltages
                                .get(self.node_index.get(&element.nodes[1]).copied().unwrap_or(0))
                                .copied()
                                .unwrap_or(0.0),
                            voltages
                                .get(self.node_index.get(&element.nodes[2]).copied().unwrap_or(0))
                                .copied()
                                .unwrap_or(0.0),
                        ];
                        let p_channel = element.params.get("p_channel").copied().unwrap_or(0.0);
                        let (source, _drain, ids, _gm, _gds, _rs) = jfet_calc(
                            voltages,
                            element.params.get("idss_a").copied().unwrap_or(0.01),
                            element.params.get("pinch_off_v").copied().unwrap_or(4.0),
                            p_channel,
                        );
                        entry.i = ids;
                        entry.v = voltages[0] - voltages[source];
                    }
                    "switch_spdt" => {
                        let position = element.params.get("position").copied().unwrap_or(0.0);
                        let resistance = element
                            .params
                            .get("resistance_ohm")
                            .copied()
                            .unwrap_or(1e-3);
                        let target_node = if position == 0.0 {
                            &element.nodes[1]
                        } else {
                            &element.nodes[2]
                        };
                        let target = voltages
                            .get(self.node_index.get(target_node).copied().unwrap_or(0))
                            .copied()
                            .unwrap_or(0.0);
                        let common = voltages
                            .get(self.node_index.get(&element.nodes[0]).copied().unwrap_or(0))
                            .copied()
                            .unwrap_or(0.0);
                        entry.i = (common - target) / resistance;
                        entry.v = common - target;
                    }
                    "current_source" => {
                        entry.v = voltage;
                        if is_voltage_limited_current(element) {
                            let max_voltage =
                                element.params.get("max_voltage_v").copied().unwrap_or(0.0);
                            let vd = -voltage;
                            entry.v4 = vd;
                            entry.i = voltage_limited_current(
                                element.params.get("current_a").copied().unwrap_or(0.0),
                                max_voltage,
                                vd,
                            )
                            .0;
                        }
                    }
                    _ => {
                        entry.v = voltage;
                        if element.kind == "potentiometer" {
                            let resistance = element
                                .params
                                .get("resistance_ohm")
                                .copied()
                                .unwrap_or(1000.0);
                            entry.i = voltage / resistance;
                        }
                    }
                },
            }
            if element.kind == "noise_source" && dt > 0.0 {
                let sample = entry.v2 + 1.0;
                entry.v2 = sample;
                entry.v3 = noise_voltage(&element.params, sample as u64);
            }
            if element.kind == "delay_buffer" && dt > 0.0 {
                let input_node = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let input_v = voltages.get(input_node).copied().unwrap_or(0.0);
                let threshold = element.params.get("threshold_v").copied().unwrap_or(2.5);
                let high_voltage = element.params.get("high_voltage_v").copied().unwrap_or(5.0);
                let delay = element.params.get("delay_s").copied().unwrap_or(1e-3);
                let desired = if input_v > threshold { 1.0 } else { 0.0 };
                let output = entry.v2;
                let next_time = self.time_s + dt;
                if desired == output {
                    entry.g = 0.0;
                } else if entry.g != 1.0 || entry.v4 != desired {
                    entry.g = 1.0;
                    entry.v4 = desired;
                    entry.v3 = next_time;
                    if delay == 0.0 {
                        entry.v5 = desired * high_voltage;
                        entry.v2 = desired;
                        entry.g = 0.0;
                    }
                } else if next_time + 1e-15 >= entry.v3 + delay {
                    entry.v5 = desired * high_voltage;
                    entry.v2 = desired;
                    entry.g = 0.0;
                }
            }
            if element.kind == "bjt" && dt > 0.0 {
                let breakdown = element.params.get("avalanche_be_v").copied().unwrap_or(0.0);
                let amplitude = element
                    .params
                    .get("avalanche_noise_v")
                    .copied()
                    .unwrap_or(0.0)
                    .max(0.0);
                if amplitude > 0.0 && breakdown > 0.0 && -entry.v >= breakdown {
                    entry.v4 += 1.0;
                    let mut noise_params = HashMap::new();
                    noise_params.insert("amplitude_v".to_string(), amplitude);
                    noise_params.insert(
                        "noise_seed".to_string(),
                        element
                            .params
                            .get("avalanche_noise_seed")
                            .copied()
                            .unwrap_or(1.0),
                    );
                    entry.v5 = noise_voltage(&noise_params, entry.v4 as u64);
                } else {
                    entry.v5 = 0.0;
                }
            }
        }
        for (element_id, delay_s, sample) in &pending_wave_samples {
            let cutoff = sample.time_s - delay_s;
            let history = self.transmission_history.get(element_id);
            let mut drop_count = 0usize;
            if let Some(history) = history {
                while history.len().saturating_sub(drop_count) > 1
                    && history[drop_count + 1].time_s < cutoff
                {
                    drop_count += 1;
                }
            }
            if history.map_or(0, VecDeque::len) - drop_count >= MAX_TRANSMISSION_HISTORY_SAMPLES {
                return Err(Diagnostic::InvalidValue {
                    element_id: element_id.clone(),
                    parameter: "delay_s".to_string(),
                });
            }
        }
        for element in &self.elements {
            if element.kind == "switch_dpdt" {
                let entry = state.elements.entry(element.id.clone()).or_default();
                let target = element.params.get("position").copied().unwrap_or(0.0);
                let enabled = element
                    .params
                    .get("make_before_break")
                    .copied()
                    .unwrap_or(0.0)
                    == 1.0;
                let duration = element
                    .params
                    .get("overlap_time_s")
                    .copied()
                    .unwrap_or(0.001);
                entry.v4 = if !enabled || entry.v5 != 1.0 || dt <= 0.0 || duration <= 0.0 {
                    0.0
                } else if entry.g != target {
                    (duration - dt).max(0.0)
                } else {
                    (entry.v4 - dt).max(0.0)
                };
                entry.g = target;
                entry.v5 = 1.0;
                continue;
            }
            if !matches!(element.kind.as_str(), "relay_coil" | "relay_spdt") {
                continue;
            }
            let state_entry = state.elements.entry(element.id.clone()).or_default();
            let raw_current = state_entry.i.abs();
            let filter = element
                .params
                .get("current_filter_s")
                .copied()
                .unwrap_or(0.0);
            let current = if filter > 0.0 && dt > 0.0 {
                let alpha = (-dt / filter).exp();
                alpha * state_entry.v3 + (1.0 - alpha) * raw_current
            } else {
                raw_current
            };
            state_entry.v3 = current;
            let pickup = element
                .params
                .get("pickup_current_a")
                .copied()
                .unwrap_or(0.02);
            let dropout = element
                .params
                .get("dropout_current_a")
                .copied()
                .unwrap_or(0.01);
            let target = if current >= pickup {
                Some(1.0)
            } else if current < dropout {
                Some(0.0)
            } else if state_entry.v5 > 0.0 {
                Some(1.0)
            } else if state_entry.v5 < 0.0 {
                Some(0.0)
            } else {
                None
            };
            if let Some(target) = target {
                if target == state_entry.g {
                    state_entry.v4 = 0.0;
                    state_entry.v5 = 0.0;
                } else {
                    let pending = if target == 1.0 { 1.0 } else { -1.0 };
                    if state_entry.v5 != pending {
                        state_entry.v4 = 0.0;
                        state_entry.v5 = pending;
                    }
                    state_entry.v4 += dt;
                    let delay_key = if target == 1.0 {
                        "pickup_delay_s"
                    } else {
                        "dropout_delay_s"
                    };
                    let delay = element.params.get(delay_key).copied().unwrap_or(0.0);
                    if !delay.is_finite() || delay < 0.0 {
                        return Err(Diagnostic::InvalidValue {
                            element_id: element.id.clone(),
                            parameter: delay_key.to_string(),
                        });
                    }
                    if state_entry.v4 >= delay {
                        state_entry.g = target;
                        state_entry.v4 = 0.0;
                        state_entry.v5 = 0.0;
                    }
                }
            } else {
                state_entry.v4 = 0.0;
                state_entry.v5 = 0.0;
            }
        }
        for (element_id, delay_s, sample) in pending_wave_samples {
            let history = self.transmission_history.entry(element_id).or_default();
            let cutoff = sample.time_s - delay_s;
            while history.len() > 1 && history.get(1).is_some_and(|next| next.time_s < cutoff) {
                history.pop_front();
            }
            history.push_back(sample);
        }
        self.state = state;
        self.time_s += dt;
        Ok(())
    }

    fn update_nonlinear(
        &self,
        index: usize,
        voltages: &[f64],
        working: &mut State,
        dt: f64,
        dc: bool,
        scr_transitions: &mut HashMap<String, ScrStepState>,
    ) -> f64 {
        let element = &self.elements[index];
        let id = element.id.clone();
        let mut change = 0.0;
        match element.kind.as_str() {
            "diode" | "led" | "zener" | "tunnel_diode" => {
                let a = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let b = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let new_voltage = voltages.get(a).copied().unwrap_or(0.0)
                    - voltages.get(b).copied().unwrap_or(0.0);
                let previous = working.elements.entry(id.clone()).or_default();
                change = (new_voltage - previous.v).abs();
                let limit = self.settings.max_diode_step_v;
                previous.v = if change > limit {
                    previous.v + (new_voltage - previous.v).signum() * limit
                } else {
                    new_voltage
                };
            }
            "varactor" => {
                let a = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let b = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let new_voltage = voltages.get(a).copied().unwrap_or(0.0)
                    - voltages.get(b).copied().unwrap_or(0.0);
                let previous = working.elements.entry(id).or_default();
                change = (new_voltage - previous.v).abs();
                previous.v = new_voltage;
            }
            "ota" => {
                let plus = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let minus = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let new_voltage = voltages.get(plus).copied().unwrap_or(0.0)
                    - voltages.get(minus).copied().unwrap_or(0.0);
                let previous = working.elements.entry(id).or_default();
                change = (new_voltage - previous.v).abs();
                previous.v = new_voltage;
            }
            "ota_circuitjs" => {
                let plus = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let minus = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let new_voltage = voltages.get(plus).copied().unwrap_or(0.0)
                    - voltages.get(minus).copied().unwrap_or(0.0);
                let previous = working.elements.entry(id).or_default();
                change = (new_voltage - previous.v).abs();
                previous.v = new_voltage;
            }
            "timer_555" => {
                let pin_voltage = |pin: usize| {
                    self.node_index
                        .get(&element.nodes[pin])
                        .and_then(|node| voltages.get(*node))
                        .copied()
                        .unwrap_or(0.0)
                };
                let control = pin_voltage(4);
                let ground = pin_voltage(7);
                let vcc = pin_voltage(3);
                let trigger = pin_voltage(1);
                let threshold = pin_voltage(2);
                let reset = pin_voltage(6);
                let previous = working.elements.entry(id).or_default();
                let was_high = previous.v5 == 1.0;
                let mut high = pin_voltage(5) > (vcc + ground) * 0.5;
                if threshold > control {
                    high = false;
                }
                let triggered = (control + ground) * 0.5 > trigger;
                if triggered || previous.v4 == 1.0 {
                    high = true;
                }
                let mut trigger_suppressed = false;
                if reset < 0.7 + ground {
                    high = false;
                    trigger_suppressed = triggered;
                }
                change = if high != was_high {
                    self.settings.convergence_tolerance_v * 2.0
                } else {
                    0.0
                };
                previous.v5 = if high { 1.0 } else { 0.0 };
                previous.v4 = if trigger_suppressed { 1.0 } else { 0.0 };
            }
            "monostable" => {
                let trigger = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let input_high = voltages.get(trigger).copied().unwrap_or(0.0)
                    > element.params.get("threshold_v").copied().unwrap_or(2.5);
                let previous = working.elements.entry(id).or_default();
                let was_active = previous.v2 == 1.0;
                let retriggerable =
                    element.params.get("retriggerable").copied().unwrap_or(0.0) == 1.0;
                if dt > 0.0 && input_high && previous.v != 1.0 && (retriggerable || !was_active) {
                    previous.v2 = 1.0;
                    previous.v3 =
                        self.time_s + element.params.get("delay_s").copied().unwrap_or(0.01);
                }
                if dt > 0.0 && previous.v2 == 1.0 && self.time_s + dt > previous.v3 {
                    previous.v2 = 0.0;
                }
                change = if was_active != (previous.v2 == 1.0) {
                    self.settings.convergence_tolerance_v * 2.0
                } else {
                    0.0
                };
                previous.v = if input_high { 1.0 } else { 0.0 };
            }
            "vco" => {
                let cap_a = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                let cap_b = self.node_index.get(&element.nodes[3]).copied().unwrap_or(0);
                let output = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let cap_voltage = voltages.get(cap_b).copied().unwrap_or(0.0)
                    - voltages.get(cap_a).copied().unwrap_or(0.0);
                let output_voltage = voltages.get(output).copied().unwrap_or(0.0);
                let previous = working.elements.entry(id).or_default();
                let was_high = previous.v5 == 1.0;
                let was_direction = previous.v4;
                let mut high = was_high;
                if output_voltage < 2.5 && cap_voltage > 4.5 {
                    high = true;
                } else if output_voltage > 2.5 && cap_voltage < 0.5 {
                    high = false;
                }
                let direction = if high { -1.0 } else { 1.0 };
                if high != was_high || direction != was_direction {
                    change = self.settings.convergence_tolerance_v * 2.0;
                }
                previous.v = output_voltage;
                previous.v3 = cap_voltage;
                previous.v4 = direction;
                previous.v5 = if high { 1.0 } else { 0.0 };
            }
            "phase_comparator" => {
                let first = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let second = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let threshold = element.params.get("high_voltage_v").copied().unwrap_or(5.0) * 0.5;
                let first_high = voltages.get(first).copied().unwrap_or(0.0) > threshold;
                let second_high = voltages.get(second).copied().unwrap_or(0.0) > threshold;
                let previous = working.elements.entry(id).or_default();
                let was_output = (previous.v3 == 1.0, previous.v4 == 1.0);
                let first_rising = dt > 0.0 && first_high && previous.v != 1.0;
                let second_rising = dt > 0.0 && second_high && previous.v2 != 1.0;
                if first_rising {
                    previous.v3 = 1.0;
                }
                if second_rising {
                    previous.v4 = 1.0;
                }
                if previous.v3 == 1.0 && previous.v4 == 1.0 {
                    previous.v3 = 0.0;
                    previous.v4 = 0.0;
                }
                if was_output != (previous.v3 == 1.0, previous.v4 == 1.0) {
                    change = self.settings.convergence_tolerance_v * 2.0;
                }
                previous.v = if first_high { 1.0 } else { 0.0 };
                previous.v2 = if second_high { 1.0 } else { 0.0 };
            }
            "opamp" | "opamp_powered" => {
                let out = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                let output_v = voltages.get(out).copied().unwrap_or(0.0).clamp(-1e9, 1e9);
                let previous = working.elements.entry(id).or_default();
                change = (output_v - previous.v4).abs();
                let gain = element
                    .params
                    .get("open_loop_gain")
                    .copied()
                    .unwrap_or(100000.0);
                let gain_bandwidth = element
                    .params
                    .get("gain_bandwidth_hz")
                    .copied()
                    .unwrap_or(10_000_000.0);
                let slew_rate = element
                    .params
                    .get("slew_rate_v_per_s")
                    .copied()
                    .unwrap_or(500_000.0);
                let output_resistance = element
                    .params
                    .get("output_resistance_ohm")
                    .copied()
                    .unwrap_or(0.01);
                let current_limit = if element.kind == "opamp_powered" {
                    element
                        .params
                        .get("output_current_limit_a")
                        .copied()
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                let output_headroom = element
                    .params
                    .get("output_headroom_v")
                    .copied()
                    .unwrap_or(1.5);
                let (plus, minus) =
                    if element.params.get("invert_inputs").copied().unwrap_or(0.0) == 1.0 {
                        (1, 0)
                    } else {
                        (0, 1)
                    };
                let plus_node = self
                    .node_index
                    .get(&element.nodes[plus])
                    .copied()
                    .unwrap_or(0);
                let minus_node = self
                    .node_index
                    .get(&element.nodes[minus])
                    .copied()
                    .unwrap_or(0);
                let differential = voltages.get(plus_node).copied().unwrap_or(0.0)
                    - voltages.get(minus_node).copied().unwrap_or(0.0);
                let alpha = opamp_pole_fraction(gain_bandwidth, gain, dt, dc);
                let previous_output = previous.v5;
                let raw_target = (alpha * gain * differential + (1.0 - alpha) * previous_output)
                    .clamp(-1e9, 1e9);
                let mut min_v = element.params.get("output_min_v").copied().unwrap_or(-15.0);
                let mut max_v = element.params.get("output_max_v").copied().unwrap_or(15.0);
                if element.kind == "opamp_powered" {
                    let positive_supply =
                        self.node_index.get(&element.nodes[3]).copied().unwrap_or(0);
                    let negative_supply =
                        self.node_index.get(&element.nodes[4]).copied().unwrap_or(0);
                    min_v = min_v.max(
                        voltages.get(negative_supply).copied().unwrap_or(0.0) + output_headroom,
                    );
                    max_v = max_v.min(
                        voltages.get(positive_supply).copied().unwrap_or(0.0) - output_headroom,
                    );
                    if min_v >= max_v {
                        previous.v3 = 2.0;
                        return f64::INFINITY;
                    }
                }
                let rail_limited = raw_target.clamp(min_v, max_v);
                let max_delta = if dc || dt <= 0.0 {
                    f64::INFINITY
                } else {
                    slew_rate * dt
                };
                let limited_target =
                    rail_limited.clamp(previous_output - max_delta, previous_output + max_delta);
                let is_limited = (limited_target - raw_target).abs()
                    > self.settings.convergence_tolerance_v * 0.1;
                let current_limit_direction = if current_limit > 0.0 {
                    let demanded_current = (limited_target - output_v) / output_resistance;
                    if demanded_current > current_limit * 1.0001 {
                        1.0
                    } else if demanded_current < -current_limit * 1.0001 {
                        -1.0
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };
                if (previous.v3 == 1.0) != is_limited
                    || (previous.v2 - limited_target).abs() > self.settings.convergence_tolerance_v
                    || previous.opamp_current_limit_direction != current_limit_direction
                {
                    change = change.max(self.settings.convergence_tolerance_v * 2.0);
                }
                previous.v4 = output_v;
                previous.v2 = limited_target;
                previous.v3 = if is_limited { 1.0 } else { 0.0 };
                previous.opamp_current_limit_direction = current_limit_direction;
            }
            "comparator" | "schmitt_trigger" => {
                let plus = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let minus = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let differential = voltages.get(plus).copied().unwrap_or(0.0)
                    - voltages.get(minus).copied().unwrap_or(0.0);
                let threshold = element.params.get("threshold_v").copied().unwrap_or(0.0);
                let hysteresis = if element.kind == "schmitt_trigger" {
                    element.params.get("hysteresis_v").copied().unwrap_or(1.0)
                } else {
                    0.0
                };
                let previous = working.elements.entry(id).or_default();
                let was_high = previous.v5 == 1.0;
                let now_high = if was_high {
                    differential >= threshold - hysteresis * 0.5
                } else {
                    differential > threshold + hysteresis * 0.5
                };
                previous.v = differential;
                if now_high != was_high {
                    previous.v5 = if now_high { 1.0 } else { 0.0 };
                    change = self.settings.convergence_tolerance_v * 2.0;
                }
            }
            "analog_switch_spst" | "analog_switch_spdt" | "analog_mux_2to1" => {
                let plus = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let minus = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let control = voltages.get(plus).copied().unwrap_or(0.0)
                    - voltages.get(minus).copied().unwrap_or(0.0);
                let on = element.params.get("threshold_on_v").copied().unwrap_or(2.0);
                let off = element
                    .params
                    .get("threshold_off_v")
                    .copied()
                    .unwrap_or(0.8);
                let previous = working.elements.entry(id).or_default();
                let was_on = previous.v5 == 1.0;
                let inverted = element.params.get("invert_control").copied().unwrap_or(0.0) == 1.0;
                let now_on = if inverted {
                    if was_on {
                        control <= on
                    } else {
                        control <= off
                    }
                } else if was_on {
                    control > off
                } else {
                    control >= on
                };
                previous.v = control;
                if now_on != was_on {
                    previous.v5 = if now_on { 1.0 } else { 0.0 };
                    change = self.settings.convergence_tolerance_v * 2.0;
                }
            }
            "analog_mux_2to1_single_ended"
            | "analog_mux_4to1"
            | "analog_mux_8to1"
            | "analog_mux_16to1"
            | "analog_mux_32to1"
            | "analog_mux_64to1" => {
                let previous = working.elements.entry(id).or_default();
                let select_count = match element.kind.as_str() {
                    "analog_mux_16to1" => 4,
                    "analog_mux_32to1" => 5,
                    "analog_mux_64to1" => 6,
                    "analog_mux_8to1" => 3,
                    "analog_mux_2to1_single_ended" => 1,
                    _ => 2,
                };
                let input_count = 1 << select_count;
                let on = element.params.get("threshold_on_v").copied().unwrap_or(2.0);
                let off = element
                    .params
                    .get("threshold_off_v")
                    .copied()
                    .unwrap_or(0.8);
                let select_voltages: Vec<_> = (0..select_count)
                    .map(|bit| {
                        let node = self
                            .node_index
                            .get(&element.nodes[input_count + bit])
                            .copied()
                            .unwrap_or(0);
                        voltages.get(node).copied().unwrap_or(0.0)
                    })
                    .collect();
                let selected =
                    analog_mux_selected_input(&select_voltages, previous.v5 as usize, on, off);
                previous.v = selected as f64;
                if previous.v5 != selected as f64 {
                    previous.v5 = selected as f64;
                    change = self.settings.convergence_tolerance_v * 2.0;
                }
            }
            "scr" => {
                let anode = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let cathode = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let gate = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                let va = voltages.get(anode).copied().unwrap_or(0.0).clamp(-1e6, 1e6);
                let vk = voltages
                    .get(cathode)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(-1e6, 1e6);
                let vg = voltages.get(gate).copied().unwrap_or(0.0).clamp(-1e6, 1e6);
                let previous = working.elements.entry(id.clone()).or_default();
                let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                let was_on_branch = previous.scr_latched
                    && (previous.v - previous.v2).clamp(-1e6, 1e6) > on_voltage;
                let raw_change = (va - previous.v)
                    .abs()
                    .max((vk - previous.v2).abs())
                    .max((vg - previous.v3).abs());
                let limit = self.settings.max_diode_step_v;
                let clamp = |new: f64, old: f64| {
                    if (new - old).abs() > limit {
                        old + (new - old).signum() * limit
                    } else {
                        new
                    }
                };
                previous.v = clamp(va, previous.v);
                previous.v2 = clamp(vk, previous.v2);
                previous.v3 = clamp(vg, previous.v3);
                change = raw_change;

                if !dc {
                    let vak = (va - vk).clamp(-1e6, 1e6);
                    let on_resistance = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    let holding_current = element
                        .params
                        .get("holding_current_a")
                        .copied()
                        .unwrap_or(5e-3);
                    let anode_current = if vak > on_voltage {
                        (vak - on_voltage) / on_resistance
                    } else {
                        0.0
                    };
                    let transition = if previous.scr_latched
                        && scr_transitions.get(&id).copied() == Some(ScrStepState::VerifyPickup)
                    {
                        if was_on_branch {
                            scr_transitions.insert(id.clone(), ScrStepState::Settled);
                            anode_current < holding_current
                        } else {
                            false
                        }
                    } else if previous.scr_latched {
                        !scr_transitions.contains_key(&id) && anode_current < holding_current
                    } else {
                        let gate_forward_voltage = element
                            .params
                            .get("gate_forward_voltage_v")
                            .copied()
                            .unwrap_or(0.6);
                        let gate_resistance = element
                            .params
                            .get("gate_resistance_ohm")
                            .copied()
                            .unwrap_or(100.0);
                        let trigger_current = element
                            .params
                            .get("gate_trigger_current_a")
                            .copied()
                            .unwrap_or(1e-3);
                        let gate_voltage = (vg - vk).clamp(-1e6, 1e6);
                        let gate_current =
                            ((gate_voltage - gate_forward_voltage) / gate_resistance).max(0.0);
                        vak > 0.0
                            && !scr_transitions.contains_key(&id)
                            && gate_current >= trigger_current
                    };
                    if transition {
                        previous.scr_latched = !previous.scr_latched;
                        let transition_state = if previous.scr_latched {
                            ScrStepState::VerifyPickup
                        } else {
                            ScrStepState::Settled
                        };
                        scr_transitions.insert(id, transition_state);
                        change = change.max(self.settings.convergence_tolerance_v * 2.0);
                    } else if previous.scr_latched
                        && was_on_branch
                        && scr_transitions.get(&id).copied() == Some(ScrStepState::VerifyPickup)
                    {
                        scr_transitions.insert(id, ScrStepState::Settled);
                    }
                }
            }
            "diac" => {
                let a = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let b = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let va = voltages.get(a).copied().unwrap_or(0.0).clamp(-1e6, 1e6);
                let vb = voltages.get(b).copied().unwrap_or(0.0).clamp(-1e6, 1e6);
                let previous = working.elements.entry(id.clone()).or_default();
                let was_on_branch = previous.diac_latched
                    && previous.diac_polarity * (previous.v - previous.v2)
                        > element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                let raw_change = (va - previous.v).abs().max((vb - previous.v2).abs());
                previous.v = va;
                previous.v2 = vb;
                change = raw_change;
                if !dc {
                    let voltage = (va - vb).clamp(-1e6, 1e6);
                    let polarity = if voltage >= 0.0 { 1.0 } else { -1.0 };
                    let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                    let on_resistance = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(10.0);
                    let holding_current = element
                        .params
                        .get("holding_current_a")
                        .copied()
                        .unwrap_or(5e-3);
                    let off_conductance = element
                        .params
                        .get("off_conductance_s")
                        .copied()
                        .unwrap_or(1e-9);
                    let current =
                        if previous.diac_latched && previous.diac_polarity * voltage > on_voltage {
                            (previous.diac_polarity * voltage - on_voltage) / on_resistance
                        } else {
                            off_conductance * voltage.abs()
                        };
                    let transition = if previous.diac_latched {
                        !scr_transitions.contains_key(&id) && current < holding_current
                    } else {
                        !scr_transitions.contains_key(&id)
                            && voltage.abs()
                                >= element
                                    .params
                                    .get("breakover_voltage_v")
                                    .copied()
                                    .unwrap_or(30.0)
                    };
                    if transition {
                        previous.diac_latched = !previous.diac_latched;
                        if previous.diac_latched {
                            previous.diac_polarity = polarity;
                        }
                        scr_transitions.insert(id.clone(), ScrStepState::Settled);
                        change = change.max(self.settings.convergence_tolerance_v * 2.0);
                    } else if previous.diac_latched && was_on_branch {
                        scr_transitions.entry(id).or_insert(ScrStepState::Settled);
                    }
                }
            }
            "triac" => {
                let mt1_idx = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let mt2_idx = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let gate_idx = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                let mt1 = voltages
                    .get(mt1_idx)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(-1e6, 1e6);
                let mt2 = voltages
                    .get(mt2_idx)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(-1e6, 1e6);
                let gate = voltages
                    .get(gate_idx)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(-1e6, 1e6);
                let previous = working.elements.entry(id.clone()).or_default();
                let voltage = mt2 - mt1;
                let was_on_branch = previous.triac_latched
                    && previous.triac_polarity * (previous.v2 - previous.v)
                        > element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                change = (mt1 - previous.v)
                    .abs()
                    .max((mt2 - previous.v2).abs())
                    .max((gate - previous.v3).abs());
                previous.v = mt1;
                previous.v2 = mt2;
                previous.v3 = gate;
                if !dc {
                    let on_voltage = element.params.get("on_voltage_v").copied().unwrap_or(1.0);
                    let on_resistance = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(1.0);
                    let holding_current = element
                        .params
                        .get("holding_current_a")
                        .copied()
                        .unwrap_or(5e-3);
                    let gate_drop = element
                        .params
                        .get("gate_forward_voltage_v")
                        .copied()
                        .unwrap_or(0.6);
                    let gate_resistance = element
                        .params
                        .get("gate_resistance_ohm")
                        .copied()
                        .unwrap_or(100.0);
                    let trigger_current = element
                        .params
                        .get("gate_trigger_current_a")
                        .copied()
                        .unwrap_or(1e-3);
                    let main_current = if previous.triac_latched
                        && previous.triac_polarity * voltage > on_voltage
                    {
                        (previous.triac_polarity * voltage - on_voltage) / on_resistance
                    } else {
                        0.0
                    };
                    let gate_current = ((gate - mt1).abs() - gate_drop).max(0.0) / gate_resistance;
                    let transition = if previous.triac_latched {
                        !scr_transitions.contains_key(&id) && main_current < holding_current
                    } else {
                        !scr_transitions.contains_key(&id)
                            && voltage.abs() > on_voltage
                            && gate_current >= trigger_current
                            && (voltage.abs() - on_voltage) / on_resistance >= holding_current
                    };
                    if transition {
                        previous.triac_latched = !previous.triac_latched;
                        if previous.triac_latched {
                            previous.triac_polarity = voltage.signum();
                        }
                        scr_transitions.insert(id.clone(), ScrStepState::Settled);
                        change = change.max(self.settings.convergence_tolerance_v * 2.0);
                    } else if previous.triac_latched && was_on_branch {
                        scr_transitions.entry(id).or_insert(ScrStepState::Settled);
                    }
                }
            }
            "unijunction" => {
                let emitter_idx = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let b1_idx = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let b2_idx = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                let emitter = voltages
                    .get(emitter_idx)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(-1e6, 1e6);
                let b1 = voltages
                    .get(b1_idx)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(-1e6, 1e6);
                let b2 = voltages
                    .get(b2_idx)
                    .copied()
                    .unwrap_or(0.0)
                    .clamp(-1e6, 1e6);
                let previous = working.elements.entry(id.clone()).or_default();
                let old_emitter = previous.v - previous.v2;
                let emitter_voltage = emitter - b1;
                let base_voltage = b2 - b1;
                change = (emitter - previous.v)
                    .abs()
                    .max((b1 - previous.v2).abs())
                    .max((b2 - previous.v3).abs());
                previous.v = emitter;
                previous.v2 = b1;
                previous.v3 = b2;
                if !dc {
                    let valley_voltage = element
                        .params
                        .get("valley_voltage_v")
                        .copied()
                        .unwrap_or(1.5);
                    let on_resistance = element
                        .params
                        .get("on_resistance_ohm")
                        .copied()
                        .unwrap_or(100.0);
                    let valley_current = element
                        .params
                        .get("valley_current_a")
                        .copied()
                        .unwrap_or(1e-3);
                    let intrinsic_ratio = element
                        .params
                        .get("intrinsic_standoff_ratio")
                        .copied()
                        .unwrap_or(0.6);
                    let peak_offset = element
                        .params
                        .get("peak_voltage_offset_v")
                        .copied()
                        .unwrap_or(0.6);
                    let branch_current =
                        if previous.unijunction_latched && emitter_voltage > valley_voltage {
                            (emitter_voltage - valley_voltage) / on_resistance
                        } else {
                            0.0
                        };
                    let transition = if previous.unijunction_latched {
                        !scr_transitions.contains_key(&id) && branch_current < valley_current
                    } else {
                        !scr_transitions.contains_key(&id)
                            && base_voltage > 0.0
                            && emitter_voltage >= intrinsic_ratio * base_voltage + peak_offset
                            && (emitter_voltage - valley_voltage) / on_resistance >= valley_current
                    };
                    if transition {
                        previous.unijunction_latched = !previous.unijunction_latched;
                        scr_transitions.insert(id.clone(), ScrStepState::Settled);
                        change = change.max(self.settings.convergence_tolerance_v * 2.0);
                    } else if previous.unijunction_latched && old_emitter > valley_voltage {
                        scr_transitions.entry(id).or_insert(ScrStepState::Settled);
                    }
                }
            }
            "triode" => {
                let grid_idx = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let plate_idx = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let cathode_idx = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                let grid = voltages.get(grid_idx).copied().unwrap_or(0.0);
                let plate = voltages.get(plate_idx).copied().unwrap_or(0.0);
                let cathode = voltages.get(cathode_idx).copied().unwrap_or(0.0);
                let previous = working.elements.entry(id).or_default();
                change = (grid - previous.v)
                    .abs()
                    .max((plate - previous.v2).abs())
                    .max((cathode - previous.v3).abs());
                previous.v = grid;
                previous.v2 = plate;
                previous.v3 = cathode;
            }
            "vactrol" => {
                let anode = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let cathode = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let new_led_voltage = voltages.get(anode).copied().unwrap_or(0.0)
                    - voltages.get(cathode).copied().unwrap_or(0.0);
                let previous = working.elements.entry(id.clone()).or_default();
                change = (new_led_voltage - previous.v).abs();
                let limit = self.settings.max_diode_step_v;
                previous.v = if change > limit {
                    previous.v + (new_led_voltage - previous.v).signum() * limit
                } else {
                    new_led_voltage
                };
                let led_current = Self::vactrol_led_current(previous.v).0.max(0.0);
                let target = Self::vactrol_target_conductance(element, led_current);
                if previous.g <= 0.0 || !previous.g.is_finite() {
                    previous.g = 1.0
                        / element
                            .params
                            .get("dark_resistance_ohm")
                            .copied()
                            .unwrap_or(10e6);
                }
                previous.g = if dc {
                    target
                } else {
                    Self::vactrol_advance_conductance(element, previous.g, target, dt)
                };
            }
            "phototransistor_opto" => {
                let led_anode = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                let led_cathode = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                let collector = self.node_index.get(&element.nodes[2]).copied().unwrap_or(0);
                let emitter = self.node_index.get(&element.nodes[3]).copied().unwrap_or(0);
                let new_led_voltage = voltages.get(led_anode).copied().unwrap_or(0.0)
                    - voltages.get(led_cathode).copied().unwrap_or(0.0);
                let new_vce = voltages.get(collector).copied().unwrap_or(0.0)
                    - voltages.get(emitter).copied().unwrap_or(0.0);
                let previous = working.elements.entry(id).or_default();
                let led_change = (new_led_voltage - previous.v).abs();
                let limit = self.settings.max_diode_step_v;
                previous.v = if led_change > limit {
                    previous.v + (new_led_voltage - previous.v).signum() * limit
                } else {
                    new_led_voltage
                };
                change = led_change.max((new_vce - previous.v2).abs());
                previous.v2 = new_vce;
            }
            "bjt" | "darlington" => {
                let pnp = element.params.get("pnp").copied().unwrap_or(0.0);
                let pn = if pnp == 0.0 { 1.0 } else { -1.0 };
                let base = voltages
                    .get(self.node_index.get(&element.nodes[0]).copied().unwrap_or(0))
                    .copied()
                    .unwrap_or(0.0);
                let collector = voltages
                    .get(self.node_index.get(&element.nodes[1]).copied().unwrap_or(0))
                    .copied()
                    .unwrap_or(0.0);
                let emitter = voltages
                    .get(self.node_index.get(&element.nodes[2]).copied().unwrap_or(0))
                    .copied()
                    .unwrap_or(0.0);
                let new_vbe = pn * (base - emitter);
                let new_vbc = pn * (base - collector);
                let previous = working.elements.entry(id.clone()).or_default();
                change = (new_vbe - previous.v)
                    .abs()
                    .max((new_vbc - previous.v2).abs());
                let limit = self.settings.max_diode_step_v;
                let clamp = |new: f64, old: f64| {
                    if (new - old).abs() > limit {
                        old + (new - old).signum() * limit
                    } else {
                        new
                    }
                };
                previous.v = clamp(new_vbe, previous.v);
                previous.v2 = clamp(new_vbc, previous.v2);
                if element.kind == "bjt" && !dc {
                    let breakdown = element.params.get("avalanche_be_v").copied().unwrap_or(0.0);
                    if breakdown > 0.0 {
                        let reverse_be = -previous.v;
                        let bc_forward = previous.v2 > 0.0;
                        let sustain = breakdown + 0.4;
                        let snapback_current = ((reverse_be - sustain).max(0.0) / 50.0).max(0.0);
                        if previous.bjt_avalanche_latched {
                            if !bc_forward || snapback_current < 1e-3 {
                                previous.bjt_avalanche_latched = false;
                                change = change.max(self.settings.convergence_tolerance_v * 2.0);
                            }
                        } else if bc_forward && reverse_be >= breakdown + 1.6 {
                            previous.bjt_avalanche_latched = true;
                            change = change.max(self.settings.convergence_tolerance_v * 2.0);
                        }
                    } else {
                        previous.bjt_avalanche_latched = false;
                    }
                }
            }
            "jfet" => {
                let mut nodes = [0.0; 3];
                for (index, node) in element.nodes.iter().take(3).enumerate() {
                    nodes[index] = voltages
                        .get(self.node_index.get(node).copied().unwrap_or(0))
                        .copied()
                        .unwrap_or(0.0)
                        .clamp(-1e6, 1e6);
                }
                let previous = working.elements.entry(id).or_default();
                change = nodes
                    .iter()
                    .zip([previous.v, previous.v2, previous.v3])
                    .map(|(new, old)| (new - old).abs())
                    .fold(0.0_f64, f64::max);
                const LIMIT: f64 = 0.5;
                let clamp = |new: f64, old: f64| new.clamp(old - LIMIT, old + LIMIT);
                previous.v = clamp(nodes[0], previous.v);
                previous.v2 = clamp(nodes[1], previous.v2);
                previous.v3 = clamp(nodes[2], previous.v3);
            }
            "mosfet" | "mosfet_body" => {
                let beta = element.params.get("beta").copied().unwrap_or(0.02);
                let vs = [
                    voltages
                        .get(self.node_index.get(&element.nodes[0]).copied().unwrap_or(0))
                        .copied()
                        .unwrap_or(0.0),
                    voltages
                        .get(self.node_index.get(&element.nodes[1]).copied().unwrap_or(0))
                        .copied()
                        .unwrap_or(0.0),
                    voltages
                        .get(self.node_index.get(&element.nodes[2]).copied().unwrap_or(0))
                        .copied()
                        .unwrap_or(0.0),
                ];
                let body_voltages = Self::mosfet_body_diode_voltages(self, element, voltages);
                let previous = working.elements.entry(id.clone()).or_default();
                let raw = (vs[0] - previous.v)
                    .abs()
                    .max((vs[1] - previous.v2).abs())
                    .max((vs[2] - previous.v3).abs());
                let change_scaled = if beta > 1.0 { raw * 100.0 } else { raw };
                change = change_scaled;
                const LIMIT: f64 = 0.5;
                let clamp = |new: f64, old: f64| new.clamp(old - LIMIT, old + LIMIT);
                previous.v2 = clamp(vs[1], previous.v2);
                previous.v3 = clamp(vs[2], previous.v3);
                previous.v = vs[0];
                let step_limit = self.settings.max_diode_step_v;
                let mut body_change: f64 = 0.0;
                for (index, new_voltage) in body_voltages.into_iter().enumerate() {
                    let old = if index == 0 {
                        &mut previous.v4
                    } else {
                        &mut previous.v5
                    };
                    let delta = new_voltage - *old;
                    body_change = body_change.max(delta.abs());
                    *old = if delta.abs() > step_limit {
                        *old + delta.signum() * step_limit
                    } else {
                        new_voltage
                    };
                }
                if Self::body_diode_enabled(element) {
                    change = change.max(body_change);
                }
            }
            "current_source" => {
                if let Some(max_voltage) = element.params.get("max_voltage_v").copied() {
                    if max_voltage > 0.0 {
                        let a = self.node_index.get(&element.nodes[0]).copied().unwrap_or(0);
                        let b = self.node_index.get(&element.nodes[1]).copied().unwrap_or(0);
                        let va = voltages.get(a).copied().unwrap_or(0.0);
                        let vb = voltages.get(b).copied().unwrap_or(0.0);
                        let previous = working.elements.entry(id).or_default();
                        let new_vd = clamp_compliance_vd(previous.v4, vb - va, max_voltage);
                        change = (new_vd - previous.v4).abs();
                        previous.v4 = new_vd;
                    }
                }
            }
            _ => {}
        }
        change
    }

    fn attempt_step(&mut self, dt: f64) -> Result<(), Diagnostic> {
        let clone_start = if self.perf.enabled {
            Some(Instant::now())
        } else {
            None
        };
        let mut working = self.state.clone();
        for element in &self.elements {
            if matches!(element.kind.as_str(), "opamp" | "opamp_powered") {
                let entry = working.elements.entry(element.id.clone()).or_default();
                entry.v5 = entry.v4;
                entry.v2 = 0.0;
                entry.v3 = 0.0;
                entry.opamp_current_limit_direction = 0.0;
            } else if element.kind == "ota_circuitjs" {
                let entry = working.elements.entry(element.id.clone()).or_default();
                entry.v = 0.0;
                entry.i = 0.0;
            }
        }
        if let Some(start) = clone_start {
            self.perf.clone_ns += start.elapsed().as_nanos() as u64;
        }
        let nonlinear_indices: Vec<usize> = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                matches!(
                    e.kind.as_str(),
                    "diode"
                        | "led"
                        | "zener"
                        | "tunnel_diode"
                        | "diac"
                        | "triac"
                        | "varactor"
                        | "unijunction"
                        | "triode"
                        | "scr"
                        | "bjt"
                        | "darlington"
                        | "jfet"
                        | "mosfet"
                        | "mosfet_body"
                        | "ota"
                        | "ota_circuitjs"
                        | "timer_555"
                        | "monostable"
                        | "vco"
                        | "phase_comparator"
                        | "opamp"
                        | "opamp_powered"
                        | "comparator"
                        | "schmitt_trigger"
                        | "analog_switch_spst"
                        | "analog_switch_spdt"
                        | "analog_mux_2to1"
                        | "analog_mux_2to1_single_ended"
                        | "analog_mux_4to1"
                        | "analog_mux_8to1"
                        | "analog_mux_16to1"
                        | "analog_mux_32to1"
                        | "analog_mux_64to1"
                        | "vactrol"
                        | "phototransistor_opto"
                ) || is_voltage_limited_current(e)
            })
            .map(|(index, _)| index)
            .collect();
        let mut iterations = 0;
        let mut scr_transitions = HashMap::new();
        let mut matrix = std::mem::take(&mut self.scratch);
        loop {
            let stamp_start = if self.perf.enabled {
                Some(Instant::now())
            } else {
                None
            };
            let assembly = self.assemble(&mut matrix, &working, dt, false)?;
            if let Some(start) = stamp_start {
                self.perf.stamp_ns += start.elapsed().as_nanos() as u64;
            }
            let solve_start = if self.perf.enabled {
                Some(Instant::now())
            } else {
                None
            };
            let solution = lu_solve_in_place(&mut matrix.a, &mut matrix.b)?;
            if let Some(start) = solve_start {
                self.perf.solve_ns += start.elapsed().as_nanos() as u64;
            }
            let voltages = self.extract_voltages(&solution);
            let mut max_change = 0.0;
            for &index in &nonlinear_indices {
                let change = self.update_nonlinear(
                    index,
                    &voltages,
                    &mut working,
                    dt,
                    false,
                    &mut scr_transitions,
                );
                if change > max_change {
                    max_change = change;
                }
            }
            max_change = max_change.max(self.update_ota_bias_currents(&solution, &mut working));
            if let Some(element) = self.elements.iter().find(|element| {
                element.kind == "opamp_powered"
                    && working
                        .elements
                        .get(&element.id)
                        .is_some_and(|state| state.v3 == 2.0)
            }) {
                self.scratch = matrix;
                return Err(Diagnostic::InvalidValue {
                    element_id: element.id.clone(),
                    parameter: "supply_rails".to_string(),
                });
            }
            iterations += 1;
            self.total_iterations += 1;
            if nonlinear_indices.is_empty() || max_change <= self.settings.convergence_tolerance_v {
                self.last_step_iterations = iterations;
                self.scratch = matrix;
                return self.commit(working, &solution, &voltages, &assembly, dt);
            }
            if iterations >= self.settings.max_iterations {
                self.scratch = matrix;
                return Err(Diagnostic::NonConvergence {
                    iterations,
                    change_v: max_change,
                });
            }
        }
    }

    pub fn solve_dc(&mut self) -> Result<(u32, f64), Diagnostic> {
        self.analyze();
        let mut working = self.state.clone();
        for element in &self.elements {
            if matches!(element.kind.as_str(), "opamp" | "opamp_powered") {
                let entry = working.elements.entry(element.id.clone()).or_default();
                entry.v5 = entry.v4;
                entry.v2 = 0.0;
                entry.v3 = 0.0;
                entry.opamp_current_limit_direction = 0.0;
            } else if element.kind == "ota_circuitjs" {
                let entry = working.elements.entry(element.id.clone()).or_default();
                entry.v = 0.0;
                entry.i = 0.0;
            }
        }
        let nonlinear_indices: Vec<usize> = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                matches!(
                    e.kind.as_str(),
                    "diode"
                        | "led"
                        | "zener"
                        | "tunnel_diode"
                        | "diac"
                        | "triac"
                        | "varactor"
                        | "unijunction"
                        | "triode"
                        | "scr"
                        | "bjt"
                        | "darlington"
                        | "jfet"
                        | "mosfet"
                        | "mosfet_body"
                        | "ota"
                        | "ota_circuitjs"
                        | "timer_555"
                        | "monostable"
                        | "vco"
                        | "phase_comparator"
                        | "opamp"
                        | "opamp_powered"
                        | "comparator"
                        | "schmitt_trigger"
                        | "analog_switch_spst"
                        | "analog_switch_spdt"
                        | "analog_mux_2to1"
                        | "analog_mux_2to1_single_ended"
                        | "analog_mux_4to1"
                        | "analog_mux_8to1"
                        | "analog_mux_16to1"
                        | "analog_mux_32to1"
                        | "analog_mux_64to1"
                        | "vactrol"
                        | "phototransistor_opto"
                ) || is_voltage_limited_current(e)
            })
            .map(|(index, _)| index)
            .collect();
        let mut matrix = std::mem::take(&mut self.scratch);
        let mut iterations = 0u32;
        let mut max_change: f64;
        let mut no_scr_transitions = HashMap::new();
        loop {
            let assembly = self.assemble(&mut matrix, &working, 1.0, true)?;
            let solution = lu_solve_in_place(&mut matrix.a, &mut matrix.b)?;
            let voltages = self.extract_voltages(&solution);
            max_change = 0.0;
            for &index in &nonlinear_indices {
                let change = self.update_nonlinear(
                    index,
                    &voltages,
                    &mut working,
                    0.0,
                    true,
                    &mut no_scr_transitions,
                );
                if change > max_change {
                    max_change = change;
                }
            }
            max_change = max_change.max(self.update_ota_bias_currents(&solution, &mut working));
            if let Some(element) = self.elements.iter().find(|element| {
                element.kind == "opamp_powered"
                    && working
                        .elements
                        .get(&element.id)
                        .is_some_and(|state| state.v3 == 2.0)
            }) {
                self.scratch = matrix;
                return Err(Diagnostic::InvalidValue {
                    element_id: element.id.clone(),
                    parameter: "supply_rails".to_string(),
                });
            }
            iterations += 1;
            self.total_iterations += 1;
            if nonlinear_indices.is_empty() || max_change <= self.settings.convergence_tolerance_v {
                self.last_step_iterations = iterations;
                self.scratch = matrix;
                self.commit(working, &solution, &voltages, &assembly, 0.0)?;
                return Ok((iterations, max_change));
            }
            if iterations >= self.settings.max_iterations {
                self.scratch = matrix;
                return Err(Diagnostic::NonConvergence {
                    iterations,
                    change_v: max_change,
                });
            }
        }
    }

    pub fn step(&mut self, requested_dt: f64, steps: u64) -> StepOutcome {
        self.step_with_samples(requested_dt, steps, |_| {})
    }

    pub fn step_with_samples<F>(
        &mut self,
        requested_dt: f64,
        steps: u64,
        mut on_accepted: F,
    ) -> StepOutcome
    where
        F: FnMut(&Self),
    {
        let mut outcome = StepOutcome::default();
        self.step_diagnostics.clear();
        if !requested_dt.is_finite() || requested_dt <= 0.0 {
            outcome.failed = true;
            outcome.diagnostics.push(Diagnostic::InvalidValue {
                element_id: "step".to_string(),
                parameter: "dt_s".to_string(),
            });
            return outcome;
        }
        if !self.settings.adaptive {
            self.current_dt = requested_dt
                .min(self.settings.max_dt_s)
                .max(self.settings.min_dt_s);
            self.started = true;
        } else if !self.started {
            self.current_dt = requested_dt
                .min(self.settings.max_dt_s)
                .max(self.settings.min_dt_s);
            self.started = true;
        } else {
            self.current_dt = self
                .current_dt
                .min(self.settings.max_dt_s)
                .max(self.settings.min_dt_s);
        }

        for _ in 0..steps {
            if self.perf.enabled {
                self.perf.steps += 1;
            }
            let saved_dt = self.current_dt;
            let mut dt = self.current_dt;
            for &index in &self.dpdt_indices {
                let element = &self.elements[index];
                if element.params.get("make_before_break") != Some(&1.0) {
                    continue;
                }
                let Some(state) = self.state.elements.get(&element.id) else {
                    continue;
                };
                if state.v5 != 1.0 {
                    continue;
                }
                let position = element.params.get("position").copied().unwrap_or(0.0);
                let remaining = if position != state.g {
                    element
                        .params
                        .get("overlap_time_s")
                        .copied()
                        .unwrap_or(0.001)
                } else {
                    state.v4
                };
                if remaining > 0.0 {
                    dt = dt.min(remaining.max(self.settings.min_dt_s));
                }
            }
            let mut accepted = false;
            for _ in 0..=self.settings.max_halvings {
                match self.attempt_step(dt) {
                    Ok(()) => {
                        accepted = true;
                        outcome.steps_done += 1;
                        outcome.advanced_s += dt;
                        self.current_dt = dt;
                        self.record_mosfet_rating_warnings();
                        self.record_polarized_capacitor_rating_warnings();
                        on_accepted(self);
                        break;
                    }
                    Err(diagnostic) => {
                        self.record_step_diagnostic(diagnostic.clone());
                        outcome.diagnostics.push(diagnostic);
                        dt /= 2.0;
                        if dt < self.settings.min_dt_s {
                            break;
                        }
                    }
                }
            }
            if !accepted {
                self.current_dt = saved_dt;
                outcome.failed = true;
                break;
            }
            if self.settings.adaptive {
                self.good_steps += 1;
                if self.good_steps >= self.settings.good_steps_before_growth {
                    self.current_dt = (self.current_dt * 2.0).min(self.settings.max_dt_s);
                    self.good_steps = 0;
                }
            } else {
                self.current_dt = requested_dt
                    .min(self.settings.max_dt_s)
                    .max(self.settings.min_dt_s);
            }
        }
        outcome
    }
}

impl Default for Circuit {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OHM: &str = "resistance_ohm";
    const VOLT: &str = "voltage_v";
    const CAP: &str = "capacitance_f";
    const IND: &str = "inductance_h";
    const IS: &str = "is_a";

    fn op_add(id: &str, kind: &str, nodes: &[&str]) -> Operation {
        Operation::Add {
            id: id.to_string(),
            kind: kind.to_string(),
            nodes: nodes.iter().map(|n| n.to_string()).collect(),
        }
    }

    fn param(circuit: &mut Circuit, id: &str, key: &str, value: f64) {
        circuit.set_parameter(id, key, value).unwrap();
    }

    #[test]
    fn bjt_avalanche_knee_is_anchored_monotonic_and_bounded() {
        let (at_breakdown, _) = bjt_avalanche(6.0, 6.0, 10e-6, 0.05);
        assert!((at_breakdown - 10e-6).abs() < 1e-12);
        let (below, _) = bjt_avalanche(5.0, 6.0, 10e-6, 0.05);
        assert!(below < 1e-12);
        let (near, g_near) = bjt_avalanche(6.1, 6.0, 10e-6, 0.05);
        let (far, g_far) = bjt_avalanche(100.0, 6.0, 10e-6, 0.05);
        assert!(near > at_breakdown && far > near);
        assert!(g_near.is_finite() && g_far.is_finite());
        assert!((g_far - 10e-6 / (0.05 * std::f64::consts::LN_2)).abs() < 1e-9);
        assert_eq!(bjt_avalanche(100.0, 0.0, 10e-6, 0.05), (0.0, 0.0));
    }

    fn reverse_be_avalanche(noise: f64) -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("supply", "voltage_source", &["supply", "gnd"]),
                op_add("feed", "resistor", &["supply", "emitter"]),
                op_add("q1", "bjt", &["gnd", "gnd", "emitter"]),
            ])
            .unwrap();
        param(&mut circuit, "supply", VOLT, 8.0);
        param(&mut circuit, "feed", OHM, 100_000.0);
        param(&mut circuit, "q1", "avalanche_be_v", 6.0);
        param(&mut circuit, "q1", "avalanche_noise_v", noise);
        circuit
    }

    #[test]
    fn bjt_reverse_be_avalanche_clamps_and_seeded_noise_repeats() {
        let mut first = reverse_be_avalanche(0.02);
        let mut second = reverse_be_avalanche(0.02);
        let mut trace_a = Vec::new();
        let mut trace_b = Vec::new();
        for _ in 0..20 {
            let a = first.step(5e-6, 20);
            let b = second.step(5e-6, 20);
            assert!(!a.failed, "first: {:?}", a.diagnostics);
            assert!(!b.failed, "second: {:?}", b.diagnostics);
            trace_a.push(voltage(&first, "emitter"));
            trace_b.push(voltage(&second, "emitter"));
        }
        assert!(
            trace_a.iter().all(|v| (5.8..6.3).contains(v)),
            "{trace_a:?}"
        );
        assert_eq!(trace_a, trace_b);
        assert!(trace_a.iter().any(|v| *v != trace_a[0]));
        first.reset();
        let reset = first.step(5e-6, 20);
        assert!(!reset.failed, "reset: {:?}", reset.diagnostics);
        assert_eq!(voltage(&first, "emitter"), trace_a[0]);

        let mut below_breakdown = reverse_be_avalanche(0.02);
        param(&mut below_breakdown, "supply", VOLT, 5.0);
        assert!(!below_breakdown.step(5e-6, 20).failed);
        assert_eq!(below_breakdown.state.elements["q1"].v5, 0.0);

        let mut dc = reverse_be_avalanche(0.02);
        dc.solve_dc().unwrap();
        assert_eq!(dc.state.elements["q1"].v5, 0.0);
    }

    #[test]
    fn bjt_avalanche_snapback_latches_and_drops_below_holding_current() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("q1", "bjt", &["b", "c", "e"]),
            ])
            .unwrap();
        param(&mut circuit, "q1", "avalanche_be_v", 6.0);
        let q_index = circuit
            .elements
            .iter()
            .position(|element| element.id == "q1")
            .unwrap();
        let node_voltages = |circuit: &Circuit, emitter: f64| {
            let mut values = vec![0.0; circuit.node_ids.len()];
            values[circuit.node_index["b"]] = 0.0;
            values[circuit.node_index["c"]] = -0.7;
            values[circuit.node_index["gnd"]] = 0.0;
            values[circuit.node_index["e"]] = emitter;
            values
        };
        let mut working = State::default();
        working.elements.insert(
            "q1".into(),
            ElementState {
                v: -8.0,
                v2: 0.7,
                ..ElementState::default()
            },
        );
        let mut transitions = HashMap::new();
        circuit.update_nonlinear(
            q_index,
            &node_voltages(&circuit, 8.0),
            &mut working,
            5e-6,
            false,
            &mut transitions,
        );
        assert!(working.elements["q1"].bjt_avalanche_latched);

        for _ in 0..50 {
            circuit.update_nonlinear(
                q_index,
                &node_voltages(&circuit, 5.8),
                &mut working,
                5e-6,
                false,
                &mut transitions,
            );
        }
        assert!(
            !working.elements["q1"].bjt_avalanche_latched,
            "state: {:?}",
            working.elements["q1"]
        );
    }

    fn divider() -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("r2", "resistor", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        param(&mut circuit, "r2", OHM, 1000.0);
        circuit
    }

    fn rc() -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("c1", "capacitor", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        param(&mut circuit, "c1", CAP, 1e-6);
        circuit
    }

    fn common_emitter_bjt(pnp: bool, base_resistance: f64, collector_resistance: f64) -> Circuit {
        let mut circuit = Circuit::new();
        let operations = if pnp {
            vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("ve", "voltage_source", &["e", "gnd"]),
                op_add("rb", "resistor", &["gnd", "b"]),
                op_add("rc", "resistor", &["gnd", "c"]),
                op_add("q1", "bjt", &["b", "c", "e"]),
            ]
        } else {
            vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("vb", "voltage_source", &["vbase", "gnd"]),
                op_add("vc", "voltage_source", &["vcollector", "gnd"]),
                op_add("rb", "resistor", &["vbase", "b"]),
                op_add("rc", "resistor", &["vcollector", "c"]),
                op_add("q1", "bjt", &["b", "c", "gnd"]),
            ]
        };
        circuit.apply_operations(operations).unwrap();
        if pnp {
            param(&mut circuit, "ve", VOLT, 10.0);
        } else {
            param(&mut circuit, "vb", VOLT, 10.0);
            param(&mut circuit, "vc", VOLT, 10.0);
        }
        param(&mut circuit, "rb", OHM, base_resistance);
        param(&mut circuit, "rc", OHM, collector_resistance);
        param(&mut circuit, "q1", "beta", 100.0);
        param(&mut circuit, "q1", IS, 1e-12);
        param(&mut circuit, "q1", "pnp", if pnp { 1.0 } else { 0.0 });
        circuit
    }

    fn rl() -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("l1", "inductor", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "r1", OHM, 100.0);
        param(&mut circuit, "l1", IND, 0.1);
        circuit
    }

    fn diode_circuit() -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("d1", "diode", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 5.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        param(&mut circuit, "d1", IS, 1e-12);
        circuit
    }

    fn voltage(circuit: &Circuit, node: &str) -> f64 {
        circuit
            .node_voltages()
            .into_iter()
            .find(|(id, _)| id == node)
            .unwrap()
            .1
    }

    #[test]
    fn stamps_matrix_and_solves_known_system() {
        let mut matrix = Matrix::default();
        matrix.reset(3, 3);
        matrix.stamp_conductance(1, 2, 0.01);
        matrix.stamp_voltage_source(1, 0, 10.0, 0);
        let solution = lu_solve_in_place(&mut matrix.a, &mut matrix.b).unwrap();
        assert!((solution[0] - 10.0).abs() < 1e-9);
        assert!((solution[1] - 10.0).abs() < 1e-9);
        assert!(solution[2].abs() < 1e-9);
    }

    #[test]
    fn singular_matrix_is_diagnosed() {
        let mut matrix = vec![vec![1.0, 1.0], vec![1.0, 1.0]];
        let mut rhs = vec![1.0, 2.0];
        assert_eq!(
            lu_solve_in_place(&mut matrix, &mut rhs),
            Err(Diagnostic::SingularMatrix)
        );
    }

    #[test]
    fn resistive_divider_matches_analytic_result() {
        let mut circuit = divider();
        assert!(circuit.diagnostics.is_empty());
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed);
        assert!((voltage(&circuit, "n2") - 5.0).abs() < 1e-9);
        assert!((circuit.measurement("r1", "current").unwrap() - 0.005).abs() < 1e-9);
    }

    #[test]
    fn controlled_voltage_and_current_sources_obey_signed_gain() {
        let mut vcvs = Circuit::new();
        vcvs.apply_operations(vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("control", "voltage_source", &["ctrl", "gnd"]),
            op_add("amp", "vcvs", &["out", "gnd", "ctrl", "gnd"]),
            op_add("load", "resistor", &["out", "gnd"]),
        ])
        .unwrap();
        param(&mut vcvs, "control", VOLT, 2.0);
        param(&mut vcvs, "amp", "gain", -3.0);
        param(&mut vcvs, "amp", "offset_v", 1.5);
        param(&mut vcvs, "load", OHM, 1000.0);
        assert!(!vcvs.step(5e-6, 1).failed);
        assert!((voltage(&vcvs, "out") + 4.5).abs() < 1e-9);

        let mut vccs = Circuit::new();
        vccs.apply_operations(vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("control", "voltage_source", &["ctrl", "gnd"]),
            op_add("amp", "vccs", &["out", "gnd", "ctrl", "gnd"]),
            op_add("load", "resistor", &["out", "gnd"]),
        ])
        .unwrap();
        param(&mut vccs, "control", VOLT, 2.0);
        param(&mut vccs, "amp", "gain", -0.001);
        param(&mut vccs, "amp", "offset_a", 0.0005);
        param(&mut vccs, "load", OHM, 1000.0);
        assert!(!vccs.step(5e-6, 1).failed);
        assert!((voltage(&vccs, "out") - 2.5).abs() < 1e-9);
    }

    #[test]
    fn voltage_controlled_sources_support_independent_affine_inputs() {
        for kind in ["vcvs", "vccs"] {
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("ground", "ground", &["gnd"]),
                    op_add("control_a", "voltage_source", &["a", "gnd"]),
                    op_add("control_b", "voltage_source", &["b", "gnd"]),
                    op_add("amp", kind, &["out", "gnd", "a", "b"]),
                    op_add("load", "resistor", &["out", "gnd"]),
                ])
                .unwrap();
            param(&mut circuit, "control_a", VOLT, 2.0);
            param(&mut circuit, "control_b", VOLT, 1.0);
            param(&mut circuit, "amp", "gain", 2.0);
            param(&mut circuit, "amp", "input_b_trim", 5.0);
            param(&mut circuit, "load", OHM, 1000.0);
            if kind == "vcvs" {
                param(&mut circuit, "amp", "offset_v", 1.0);
            } else {
                param(&mut circuit, "amp", "gain", -0.001);
                param(&mut circuit, "amp", "input_b_trim", -0.003);
                param(&mut circuit, "amp", "offset_a", 0.0005);
            }
            let outcome = circuit.step(5e-6, 1);
            assert!(!outcome.failed, "{kind}: {:?}", outcome.diagnostics);
            let expected = if kind == "vcvs" { 8.0 } else { 4.5 };
            assert!(
                (voltage(&circuit, "out") - expected).abs() < 1e-8,
                "{kind}: out={} expected={expected}",
                voltage(&circuit, "out")
            );
        }
    }

    #[test]
    fn voltage_controlled_sources_stamp_three_independent_inputs() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("control_a", "voltage_source", &["a", "gnd"]),
                op_add("control_b", "voltage_source", &["b", "gnd"]),
                op_add("control_c", "voltage_source", &["c", "gnd"]),
                op_add("amp", "vcvs", &["out", "gnd", "a", "b", "c"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "control_a", VOLT, 2.0);
        param(&mut circuit, "control_b", VOLT, 1.0);
        param(&mut circuit, "control_c", VOLT, 0.5);
        param(&mut circuit, "amp", "input_count", 3.0);
        param(&mut circuit, "amp", "gain", 2.0);
        param(&mut circuit, "amp", "input_b_trim", 5.0);
        param(&mut circuit, "amp", "input_c_gain", 4.0);
        param(&mut circuit, "amp", "offset_v", 1.0);
        param(&mut circuit, "load", OHM, 1000.0);
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!(
            (voltage(&circuit, "out") - 10.0).abs() < 1e-8,
            "out={}",
            voltage(&circuit, "out")
        );
    }

    #[test]
    fn controlled_source_reconnect_updates_input_count_atomically() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![op_add("amp", "vcvs", &["out", "gnd", "a", "b"])])
            .unwrap();
        circuit
            .apply_operations(vec![Operation::Connect {
                id: "amp".to_string(),
                nodes: ["out", "gnd", "a", "b", "c"].map(str::to_string).to_vec(),
            }])
            .unwrap();
        let amp = circuit
            .elements
            .iter()
            .find(|element| element.id == "amp")
            .unwrap();
        assert_eq!(amp.params["input_count"], 3.0);
        assert_eq!(amp.nodes.len(), 5);
        assert!(amp.validate().is_ok());
    }

    #[test]
    fn ota_differential_pair_has_analytic_small_signal_gain_and_current_limit() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["in", "gnd"]),
                op_add("ota", "ota", &["in", "gnd", "out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "input", VOLT, 0.001);
        param(&mut circuit, "ota", "bias_current_a", 0.001);
        param(&mut circuit, "ota", "thermal_voltage_v", 0.026);
        param(&mut circuit, "load", OHM, 1000.0);

        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        let expected_current = 0.001 * (0.001_f64 / 0.052).tanh();
        assert!(
            (voltage(&circuit, "out") + expected_current * 1000.0).abs() < 5e-6,
            "out={} expected={}",
            voltage(&circuit, "out"),
            -expected_current * 1000.0
        );

        param(&mut circuit, "input", VOLT, 1.0);
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!((voltage(&circuit, "out") + 1.0).abs() < 2e-5);
    }

    #[test]
    fn circuitjs_ota_uses_its_external_bias_current_and_differential_outputs() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["plus", "gnd"]),
                op_add("bias", "current_source", &["gnd", "ibias"]),
                op_add(
                    "ota",
                    "ota_circuitjs",
                    &["plus", "gnd", "out", "ibias", "gnd"],
                ),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "input", VOLT, 0.001);
        param(&mut circuit, "bias", "current_a", 0.001);
        param(&mut circuit, "load", OHM, 1000.0);

        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        let expected = -0.001 * (0.001_f64 / 0.052).tanh() * 1000.0;
        assert!(
            (voltage(&circuit, "out") - expected).abs() < 5e-6,
            "out={} expected={} ota_state={:?} nodes={:?} iterations={}",
            voltage(&circuit, "out"),
            expected,
            circuit.state.elements.get("ota"),
            circuit.node_voltages(),
            circuit.last_step_iterations
        );
        assert!((voltage(&circuit, "ibias") + 8.3).abs() < 1e-9);
        assert!((circuit.state.elements["ota"].i - 0.001).abs() < 1e-9);
    }

    #[test]
    fn norton_amplifier_converts_signed_input_current_to_output_voltage() {
        for (source_nodes, expected_output) in [(["gnd", "input"], 0.1), (["input", "gnd"], -0.1)] {
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("ground", "ground", &["gnd"]),
                    op_add("input", "current_source", &source_nodes),
                    op_add("amp", "norton_amp", &["input", "gnd", "out"]),
                    op_add("load", "resistor", &["out", "gnd"]),
                ])
                .unwrap();
            param(&mut circuit, "input", "current_a", 1e-6);
            param(&mut circuit, "amp", "transimpedance_ohm", 100_000.0);
            param(&mut circuit, "load", OHM, 1000.0);

            let outcome = circuit.step(5e-6, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
            assert!((voltage(&circuit, "out") - expected_output).abs() < 1e-9);
        }
    }

    #[test]
    fn timer_555_uses_control_threshold_trigger_priority_and_active_low_reset() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("vcc", "voltage_source", &["vcc", "gnd"]),
                op_add("trigger", "voltage_source", &["trigger", "gnd"]),
                op_add("threshold", "voltage_source", &["threshold", "gnd"]),
                op_add("reset", "voltage_source", &["reset", "gnd"]),
                op_add(
                    "timer",
                    "timer_555",
                    &[
                        "dis",
                        "trigger",
                        "threshold",
                        "vcc",
                        "control",
                        "out",
                        "reset",
                        "gnd",
                    ],
                ),
                op_add("discharge_pullup", "resistor", &["vcc", "dis"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "vcc", VOLT, 5.0);
        param(&mut circuit, "trigger", VOLT, 1.0);
        param(&mut circuit, "threshold", VOLT, 1.0);
        param(&mut circuit, "reset", VOLT, 5.0);
        param(&mut circuit, "discharge_pullup", OHM, 1000.0);
        param(&mut circuit, "load", OHM, 1000.0);

        let step = |circuit: &mut Circuit| {
            let outcome = circuit.step(5e-6, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
            voltage(circuit, "out")
        };
        assert!(step(&mut circuit) > 4.9, "trigger should set the latch");

        param(&mut circuit, "trigger", VOLT, 3.0);
        param(&mut circuit, "threshold", VOLT, 4.0);
        assert!(step(&mut circuit) < 0.1, "threshold should reset the latch");
        assert!(
            voltage(&circuit, "dis") < 0.1,
            "discharge transistor should conduct while low"
        );

        param(&mut circuit, "trigger", VOLT, 1.0);
        assert!(
            step(&mut circuit) > 4.9,
            "trigger must take priority over threshold"
        );
        param(&mut circuit, "reset", VOLT, 0.0);
        assert!(
            step(&mut circuit) < 0.1,
            "active-low reset must override trigger"
        );
    }

    #[test]
    fn timer_555_drives_an_rc_astable_through_repeated_charge_and_discharge_cycles() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("vcc", "voltage_source", &["vcc", "gnd"]),
                op_add("reset", "voltage_source", &["reset", "gnd"]),
                op_add(
                    "timer",
                    "timer_555",
                    &[
                        "dis", "timing", "timing", "vcc", "control", "out", "reset", "gnd",
                    ],
                ),
                op_add("ra", "resistor", &["vcc", "dis"]),
                op_add("rb", "resistor", &["dis", "timing"]),
                op_add("cap", "capacitor", &["timing", "gnd"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "vcc", VOLT, 5.0);
        param(&mut circuit, "reset", VOLT, 5.0);
        param(&mut circuit, "ra", OHM, 100.0);
        param(&mut circuit, "rb", OHM, 100.0);
        param(&mut circuit, "cap", "capacitance_f", 10e-6);
        param(&mut circuit, "load", OHM, 1000.0);

        let mut previous_high = false;
        let mut transitions = 0;
        for _ in 0..2000 {
            let outcome = circuit.step(50e-6, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
            let high = voltage(&circuit, "out") > 2.5;
            if high != previous_high {
                transitions += 1;
                previous_high = high;
            }
        }
        assert!(
            transitions >= 4,
            "only {transitions} transitions; out={}, timing={}, dis={}, ctl={}, state={:?}",
            voltage(&circuit, "out"),
            voltage(&circuit, "timing"),
            voltage(&circuit, "dis"),
            voltage(&circuit, "control"),
            circuit.state.elements.get("timer")
        );
    }

    #[test]
    fn current_conveyor_tracks_x_to_y_voltage_and_transfers_signed_current() {
        for (gain, expected_z) in [(1.0, 0.5), (-1.0, -0.5)] {
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("ground", "ground", &["gnd"]),
                    op_add("input", "current_source", &["gnd", "x"]),
                    op_add("y_drive", "voltage_source", &["y", "gnd"]),
                    op_add("x_load", "resistor", &["x", "gnd"]),
                    op_add("z_load", "resistor", &["z", "gnd"]),
                    op_add("ccii", "current_conveyor", &["x", "y", "z"]),
                ])
                .unwrap();
            param(&mut circuit, "input", "current_a", 0.5e-3);
            param(&mut circuit, "y_drive", VOLT, 1.0);
            param(&mut circuit, "x_load", OHM, 1000.0);
            param(&mut circuit, "z_load", OHM, 1000.0);
            param(&mut circuit, "ccii", "gain", gain);

            let outcome = circuit.step(5e-6, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
            let vx = voltage(&circuit, "x");
            let vy = voltage(&circuit, "y");
            let vz = voltage(&circuit, "z");
            assert!((vx - vy).abs() < 1e-9, "vx={vx}, vy={vy}");
            assert!((vx - 1.0).abs() < 1e-9, "vx={vx}");
            assert!((vz - expected_z).abs() < 1e-9, "vz={vz}");
        }
    }

    #[test]
    fn current_controlled_sources_use_referenced_branch_current() {
        let mut cccs = Circuit::new();
        cccs.apply_operations(vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("drive", "voltage_source", &["ctrl", "gnd"]),
            op_add("control_load", "resistor", &["ctrl", "gnd"]),
            op_add("out", "cccs", &["out", "gnd"]),
            op_add("load", "resistor", &["out", "gnd"]),
        ])
        .unwrap();
        cccs.set_control_element_id("out", "drive".into()).unwrap();
        param(&mut cccs, "drive", VOLT, 2.0);
        param(&mut cccs, "control_load", OHM, 1000.0);
        param(&mut cccs, "out", "gain", 1000.0);
        param(&mut cccs, "out", "offset_a", 0.25);
        param(&mut cccs, "load", OHM, 1.0);
        assert!(!cccs.step(5e-6, 1).failed);
        assert!((voltage(&cccs, "out") - 2.25).abs() < 1e-9);

        let mut ccvs = Circuit::new();
        ccvs.apply_operations(vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("drive", "voltage_source", &["ctrl", "gnd"]),
            op_add("control_load", "resistor", &["ctrl", "gnd"]),
            op_add("out", "ccvs", &["out", "gnd"]),
            op_add("load", "resistor", &["out", "gnd"]),
        ])
        .unwrap();
        ccvs.set_control_element_id("out", "drive".into()).unwrap();
        param(&mut ccvs, "drive", VOLT, 2.0);
        param(&mut ccvs, "control_load", OHM, 1000.0);
        param(&mut ccvs, "out", "gain", 1000.0);
        param(&mut ccvs, "out", "offset_v", 1.0);
        param(&mut ccvs, "load", OHM, 1000.0);
        assert!(!ccvs.step(5e-6, 1).failed);
        assert!((voltage(&ccvs, "out") + 1.0).abs() < 1e-9);
        ccvs.apply_operations(vec![Operation::Remove { id: "drive".into() }])
            .unwrap();
        assert!(ccvs.diagnostics.iter().any(|diagnostic| matches!(diagnostic,
            Diagnostic::InvalidValue { element_id, parameter } if element_id == "out" && parameter == "control_element_id")));
    }

    #[test]
    fn ideal_opamp_tracks_feedback_and_limits_its_output() {
        let mut follower = Circuit::new();
        follower
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("amp", "opamp", &["vin", "out", "out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut follower, "input", VOLT, 2.0);
        param(&mut follower, "load", OHM, 1000.0);
        let outcome = follower.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!((voltage(&follower, "out") - 2.0).abs() < 0.01);

        let mut limited = Circuit::new();
        limited
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("amp", "opamp", &["vin", "gnd", "out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        limited.settings.max_dt_s = 1e-3;
        param(&mut limited, "input", VOLT, 2.0);
        param(&mut limited, "amp", "output_min_v", -5.0);
        param(&mut limited, "amp", "output_max_v", 5.0);
        param(&mut limited, "load", OHM, 1000.0);
        let outcome = limited.step(5e-6, 2);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!(voltage(&limited, "out") <= 5.01 && voltage(&limited, "out") >= 4.9);
    }

    #[test]
    fn opamp_inverting_amplifier_matches_gain_and_recovers_from_rail_limit() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("rin", "resistor", &["vin", "sum"]),
                op_add("amp", "opamp", &["gnd", "sum", "out"]),
                op_add("rf", "resistor", &["out", "sum"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "input", VOLT, 3.0);
        param(&mut circuit, "rin", OHM, 10_000.0);
        param(&mut circuit, "rf", OHM, 100_000.0);
        param(&mut circuit, "load", OHM, 10_000.0);
        let saturated = circuit.step(5e-6, 8);
        assert!(!saturated.failed, "{:?}", saturated.diagnostics);
        assert!((voltage(&circuit, "out") + 15.0).abs() < 0.02);

        param(&mut circuit, "input", VOLT, 0.5);
        let recovered = circuit.step(5e-6, 20);
        assert!(!recovered.failed, "{:?}", recovered.diagnostics);
        assert!(
            (voltage(&circuit, "out") + 5.0).abs() < 0.02,
            "out={}",
            voltage(&circuit, "out")
        );
    }

    #[test]
    fn opamp_bandwidth_and_slew_rate_limit_transient_output() {
        let mut bandwidth = Circuit::new();
        bandwidth
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("amp", "opamp", &["vin", "out", "out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        bandwidth.settings.max_dt_s = 1e-3;
        param(&mut bandwidth, "input", VOLT, 5.0);
        param(&mut bandwidth, "load", OHM, 1000.0);
        param(&mut bandwidth, "amp", "gain_bandwidth_hz", 100.0);
        param(&mut bandwidth, "amp", "slew_rate_v_per_s", 1e9);
        let first = bandwidth.step(1e-3, 1);
        assert!(!first.failed, "{:?}", first.diagnostics);
        let first_output = voltage(&bandwidth, "out");
        assert!((1.7..2.2).contains(&first_output), "{first_output}");
        assert!(!bandwidth.step(1e-3, 10).failed);
        assert!(voltage(&bandwidth, "out") > 4.9);

        let mut slew_limited = Circuit::new();
        slew_limited
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("amp", "opamp", &["vin", "out", "out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        slew_limited.settings.max_dt_s = 1e-3;
        param(&mut slew_limited, "input", VOLT, 5.0);
        param(&mut slew_limited, "load", OHM, 1000.0);
        param(&mut slew_limited, "amp", "gain_bandwidth_hz", 1e9);
        param(&mut slew_limited, "amp", "slew_rate_v_per_s", 1000.0);
        let first = slew_limited.step(1e-3, 1);
        assert!(!first.failed, "{:?}", first.diagnostics);
        assert!((0.99..1.01).contains(&voltage(&slew_limited, "out")));
        let second = slew_limited.step(1e-3, 1);
        assert!(!second.failed, "{:?}", second.diagnostics);
        assert!((1.99..2.01).contains(&voltage(&slew_limited, "out")));
    }

    #[test]
    fn powered_opamp_tracks_supply_rails_and_rejects_invalid_headroom() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("positive", "voltage_source", &["vplus", "gnd"]),
                op_add("negative", "voltage_source", &["vminus", "gnd"]),
                op_add(
                    "amp",
                    "opamp_powered",
                    &["vin", "out", "out", "vplus", "vminus"],
                ),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        circuit.settings.max_dt_s = 1e-3;
        param(&mut circuit, "input", VOLT, 10.0);
        param(&mut circuit, "positive", VOLT, 5.0);
        param(&mut circuit, "negative", VOLT, -5.0);
        param(&mut circuit, "load", OHM, 1000.0);
        param(&mut circuit, "amp", "gain_bandwidth_hz", 1e9);
        param(&mut circuit, "amp", "slew_rate_v_per_s", 1e9);

        let outcome = circuit.step(5e-6, 4);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!((voltage(&circuit, "out") - 3.5).abs() < 0.02);

        param(&mut circuit, "positive", VOLT, 2.0);
        let outcome = circuit.step(5e-6, 4);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!((voltage(&circuit, "out") - 0.5).abs() < 0.02);

        param(&mut circuit, "positive", VOLT, 1.0);
        param(&mut circuit, "negative", VOLT, 0.0);
        let outcome = circuit.step(5e-6, 1);
        assert!(outcome.failed);
        assert!(outcome.diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            Diagnostic::InvalidValue { element_id, parameter }
                if element_id == "amp" && parameter == "supply_rails"
        )));
    }

    #[test]
    fn powered_opamp_limits_both_sourced_and_sunk_output_current() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("positive", "voltage_source", &["vplus", "gnd"]),
                op_add("negative", "voltage_source", &["vminus", "gnd"]),
                op_add(
                    "amp",
                    "opamp_powered",
                    &["vin", "gnd", "out", "vplus", "vminus"],
                ),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "input", VOLT, 10.0);
        param(&mut circuit, "positive", VOLT, 5.0);
        param(&mut circuit, "negative", VOLT, -5.0);
        param(&mut circuit, "load", OHM, 100.0);
        param(&mut circuit, "amp", "gain_bandwidth_hz", 1e9);
        param(&mut circuit, "amp", "slew_rate_v_per_s", 1e9);
        param(&mut circuit, "amp", "output_current_limit_a", 0.02);

        let sourced = circuit.step(5e-6, 4);
        assert!(!sourced.failed, "{:?}", sourced.diagnostics);
        assert!(
            (voltage(&circuit, "out") - 2.0).abs() < 0.03,
            "sourced output was {}",
            voltage(&circuit, "out")
        );

        param(&mut circuit, "input", VOLT, -10.0);
        let sunk = circuit.step(5e-6, 4);
        assert!(!sunk.failed, "{:?}", sunk.diagnostics);
        assert!((voltage(&circuit, "out") + 2.0).abs() < 0.03);
    }

    #[test]
    fn delayed_buffer_delays_stable_edges_and_rejects_short_pulses() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["in", "gnd"]),
                op_add("buffer", "delay_buffer", &["in", "out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        circuit.settings.max_dt_s = 1e-3;
        param(&mut circuit, "input", VOLT, 5.0);
        param(&mut circuit, "buffer", "delay_s", 10e-6);
        param(&mut circuit, "buffer", "threshold_v", 2.5);
        param(&mut circuit, "buffer", "high_voltage_v", 3.3);
        param(&mut circuit, "load", OHM, 1000.0);

        for _ in 0..2 {
            let outcome = circuit.step(5e-6, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
            assert!(voltage(&circuit, "out").abs() < 1e-9);
        }
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!(voltage(&circuit, "out").abs() < 1e-9);
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!(
            (voltage(&circuit, "out") - 3.3).abs() < 1e-9,
            "out={} state={:?}",
            voltage(&circuit, "out"),
            circuit.state.elements.get("buffer")
        );

        param(&mut circuit, "input", VOLT, 0.0);
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        param(&mut circuit, "input", VOLT, 5.0);
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!((voltage(&circuit, "out") - 3.3).abs() < 1e-9);

        param(&mut circuit, "input", VOLT, 0.0);
        for _ in 0..4 {
            let outcome = circuit.step(5e-6, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        }
        assert!(voltage(&circuit, "out").abs() < 1e-9);
    }

    #[test]
    fn monostable_generates_a_fixed_pulse_and_retriggering_extends_it() {
        let build = |retriggerable| {
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("ground", "ground", &["gnd"]),
                    op_add("input", "voltage_source", &["trigger", "gnd"]),
                    op_add("mono", "monostable", &["trigger", "q", "qbar"]),
                    op_add("q_load", "resistor", &["q", "gnd"]),
                    op_add("qbar_load", "resistor", &["qbar", "gnd"]),
                ])
                .unwrap();
            circuit.settings.max_dt_s = 1e-3;
            param(&mut circuit, "input", VOLT, 5.0);
            param(&mut circuit, "input", VOLT, 0.0);
            param(&mut circuit, "mono", "delay_s", 5e-3);
            param(&mut circuit, "mono", "retriggerable", retriggerable);
            param(&mut circuit, "q_load", OHM, 1000.0);
            param(&mut circuit, "qbar_load", OHM, 1000.0);
            circuit
        };

        let mut fixed = build(0.0);
        param(&mut fixed, "input", VOLT, 5.0);
        assert!(!fixed.step(1e-3, 1).failed);
        assert!(voltage(&fixed, "q") > 4.9);
        assert!(voltage(&fixed, "qbar") < 0.1);
        param(&mut fixed, "input", VOLT, 0.0);
        assert!(!fixed.step(1e-3, 4).failed);
        assert!(
            voltage(&fixed, "q") > 4.9,
            "pulse ended before its duration"
        );
        assert!(!fixed.step(1e-3, 2).failed);
        assert!(
            voltage(&fixed, "q") < 0.1,
            "pulse did not end after its duration"
        );
        assert!(voltage(&fixed, "qbar") > 4.9);

        let mut retriggerable = build(1.0);
        param(&mut retriggerable, "input", VOLT, 5.0);
        assert!(!retriggerable.step(1e-3, 1).failed);
        param(&mut retriggerable, "input", VOLT, 0.0);
        assert!(!retriggerable.step(1e-3, 1).failed);
        param(&mut retriggerable, "input", VOLT, 5.0);
        assert!(!retriggerable.step(1e-3, 1).failed);
        param(&mut retriggerable, "input", VOLT, 0.0);
        assert!(!retriggerable.step(1e-3, 3).failed);
        assert!(
            voltage(&retriggerable, "q") > 4.9,
            "retrigger did not extend the pulse"
        );
        assert!(!retriggerable.step(1e-3, 3).failed);
        assert!(
            voltage(&retriggerable, "q") < 0.1,
            "retriggered pulse did not expire"
        );
    }

    #[test]
    fn phototransistor_optocoupler_transfers_led_current_to_collector_load() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("supply", "voltage_source", &["vcc", "gnd"]),
                op_add("led_drive", "voltage_source", &["drive", "gnd"]),
                op_add("led_resistor", "resistor", &["drive", "ledp"]),
                op_add(
                    "opto",
                    "phototransistor_opto",
                    &["ledp", "gnd", "collector", "gnd"],
                ),
                op_add("pullup", "resistor", &["vcc", "collector"]),
            ])
            .unwrap();
        param(&mut circuit, "supply", VOLT, 5.0);
        param(&mut circuit, "led_drive", VOLT, 0.0);
        param(&mut circuit, "led_resistor", OHM, 330.0);
        param(&mut circuit, "pullup", OHM, 10_000.0);
        param(&mut circuit, "opto", "current_transfer_ratio", 1.0);
        param(&mut circuit, "opto", "max_collector_current_a", 1e-4);
        let dark = circuit.step(5e-6, 4);
        assert!(!dark.failed, "{:?}", dark.diagnostics);
        assert!(
            (voltage(&circuit, "collector") - 5.0).abs() < 0.02,
            "collector={} state={:?}",
            voltage(&circuit, "collector"),
            circuit.state.elements.get("opto")
        );
        assert!(
            circuit
                .measurement("opto", "collector_current")
                .unwrap()
                .abs()
                < 1e-7
        );

        param(&mut circuit, "led_drive", VOLT, 5.0);
        let illuminated = circuit.step(5e-6, 12);
        assert!(!illuminated.failed, "{:?}", illuminated.diagnostics);
        let collector_voltage = voltage(&circuit, "collector");
        let collector_current = circuit.measurement("opto", "collector_current").unwrap();
        assert!(
            (4.5..4.7).contains(&collector_voltage),
            "{collector_voltage}"
        );
        assert!(
            (35e-6..45e-6).contains(&collector_current),
            "{collector_current}"
        );
        assert!(circuit.measurement("opto", "led_current").unwrap() > 5e-3);

        param(&mut circuit, "led_drive", VOLT, 0.0);
        let dark_again = circuit.step(5e-6, 12);
        assert!(!dark_again.failed, "{:?}", dark_again.diagnostics);
        assert!((voltage(&circuit, "collector") - 5.0).abs() < 0.02);
    }

    #[test]
    fn comparator_threshold_and_schmitt_hysteresis_switch_output_levels() {
        let mut schmitt = Circuit::new();
        schmitt
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("cmp", "schmitt_trigger", &["vin", "gnd", "out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut schmitt, "input", VOLT, -2.0);
        param(&mut schmitt, "load", OHM, 100_000.0);
        assert!(!schmitt.step(5e-6, 1).failed);
        assert!(voltage(&schmitt, "out") < 0.01);
        param(&mut schmitt, "input", VOLT, 0.6);
        assert!(!schmitt.step(5e-6, 1).failed);
        assert!((voltage(&schmitt, "out") - 5.0).abs() < 0.01);
        param(&mut schmitt, "input", VOLT, 0.0);
        assert!(!schmitt.step(5e-6, 1).failed);
        assert!((voltage(&schmitt, "out") - 5.0).abs() < 0.01);
        param(&mut schmitt, "input", VOLT, -0.6);
        assert!(!schmitt.step(5e-6, 1).failed);
        assert!(voltage(&schmitt, "out") < 0.01);

        let mut comparator = Circuit::new();
        comparator
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("cmp", "comparator", &["vin", "gnd", "out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut comparator, "input", VOLT, -0.01);
        param(&mut comparator, "load", OHM, 100_000.0);
        assert!(!comparator.step(5e-6, 1).failed);
        assert!(voltage(&comparator, "out") < 0.01);
        param(&mut comparator, "input", VOLT, 0.01);
        assert!(!comparator.step(5e-6, 1).failed);
        assert!((voltage(&comparator, "out") - 5.0).abs() < 0.01);
    }

    #[test]
    fn phase_comparator_drives_phase_lead_then_releases_high_impedance() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("supply", "voltage_source", &["vcc", "gnd"]),
                op_add("input_1", "voltage_source", &["in1", "gnd"]),
                op_add("input_2", "voltage_source", &["in2", "gnd"]),
                op_add("phase", "phase_comparator", &["in1", "in2", "out"]),
                op_add("pullup", "resistor", &["vcc", "out"]),
                op_add("pulldown", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "supply", VOLT, 5.0);
        param(&mut circuit, "input_1", VOLT, 0.0);
        param(&mut circuit, "input_2", VOLT, 0.0);
        param(&mut circuit, "pullup", OHM, 10_000.0);
        param(&mut circuit, "pulldown", OHM, 10_000.0);
        assert!(!circuit.step(1e-5, 1).failed);
        assert!((voltage(&circuit, "out") - 2.5).abs() < 0.01);

        param(&mut circuit, "input_1", VOLT, 5.0);
        assert!(!circuit.step(1e-5, 1).failed);
        assert!(
            voltage(&circuit, "out") > 4.9,
            "out={}",
            voltage(&circuit, "out")
        );

        param(&mut circuit, "input_2", VOLT, 5.0);
        assert!(!circuit.step(1e-5, 1).failed);
        assert!((voltage(&circuit, "out") - 2.5).abs() < 0.02);

        param(&mut circuit, "input_1", VOLT, 0.0);
        param(&mut circuit, "input_2", VOLT, 0.0);
        assert!(!circuit.step(1e-5, 1).failed);
        param(&mut circuit, "input_2", VOLT, 5.0);
        assert!(!circuit.step(1e-5, 1).failed);
        assert!(
            voltage(&circuit, "out") < 0.02,
            "out={}",
            voltage(&circuit, "out")
        );
        param(&mut circuit, "input_1", VOLT, 5.0);
        assert!(!circuit.step(1e-5, 1).failed);
        assert!((voltage(&circuit, "out") - 2.5).abs() < 0.02);

        param(&mut circuit, "input_1", VOLT, 0.0);
        param(&mut circuit, "input_2", VOLT, 0.0);
        assert!(!circuit.step(1e-5, 1).failed);
        param(&mut circuit, "input_1", VOLT, 5.0);
        param(&mut circuit, "input_2", VOLT, 5.0);
        assert!(!circuit.step(1e-5, 1).failed);
        assert!((voltage(&circuit, "out") - 2.5).abs() < 0.02);
    }

    #[test]
    fn vco_uses_external_capacitor_and_r1_r2_branches_to_oscillate() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("control", "voltage_source", &["control_v", "gnd"]),
                op_add(
                    "vco",
                    "vco",
                    &["control_v", "out", "cap_a", "cap_b", "r1", "r2"],
                ),
                op_add("timing_cap", "capacitor", &["cap_a", "cap_b"]),
                op_add("r1_load", "resistor", &["r1", "gnd"]),
                op_add("r2_load", "resistor", &["r2", "gnd"]),
                op_add("out_load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "control", VOLT, 2.5);
        param(&mut circuit, "timing_cap", "capacitance_f", 1e-6);
        param(&mut circuit, "r1_load", OHM, 3_000.0);
        param(&mut circuit, "r2_load", OHM, 100_000.0);
        param(&mut circuit, "out_load", OHM, 100_000.0);
        let mut previous = false;
        let mut transitions = 0;
        for _ in 0..10_000 {
            let result = circuit.step(5e-6, 1);
            assert!(!result.failed, "{:?}", result.diagnostics);
            let current = voltage(&circuit, "out") > 2.5;
            if current != previous {
                transitions += 1;
                previous = current;
            }
        }
        assert!(
            transitions >= 4,
            "only {transitions} VCO output transitions"
        );
    }

    #[test]
    fn open_output_comparator_releases_high_state_for_external_pullup() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("input", "voltage_source", &["vin", "gnd"]),
                op_add("pullup_supply", "voltage_source", &["vcc", "gnd"]),
                op_add("pullup", "resistor", &["vcc", "out"]),
                op_add("cmp", "comparator", &["vin", "gnd", "out"]),
            ])
            .unwrap();
        param(&mut circuit, "input", VOLT, -1.0);
        param(&mut circuit, "pullup_supply", VOLT, 5.0);
        param(&mut circuit, "pullup", OHM, 10_000.0);
        param(&mut circuit, "cmp", "open_output", 1.0);
        assert!(!circuit.step(1e-6, 4).failed);
        assert!(voltage(&circuit, "out") < 0.02);

        param(&mut circuit, "input", VOLT, 1.0);
        assert!(!circuit.step(1e-6, 4).failed);
        assert!((voltage(&circuit, "out") - 5.0).abs() < 0.02);
    }

    #[test]
    fn high_value_resistor_divider_is_not_singular() {
        let mut circuit = divider();
        param(&mut circuit, "r1", OHM, 1e11);
        param(&mut circuit, "r2", OHM, 1e11);
        let outcome = circuit.step(5e-6, 1);
        assert!(
            !outcome.failed,
            "high-impedance divider must solve: {:?}",
            outcome.diagnostics
        );
        assert!((voltage(&circuit, "n2") - 5.0).abs() < 1e-9);
    }

    #[test]
    fn rc_transient_matches_analytic_time_constant() {
        let mut circuit = rc();
        let outcome = circuit.step(5e-6, 200);
        assert!(!outcome.failed);
        assert!((circuit.time_s() - 1e-3).abs() < 1e-12);
        let expected = 10.0 * (1.0 - (-1.0_f64).exp());
        assert!((voltage(&circuit, "n2") - expected).abs() < 0.05);
    }

    fn params(pairs: &[(&str, f64)]) -> HashMap<String, f64> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), *value))
            .collect()
    }

    #[test]
    fn sine_source_evaluates_amplitude_bias_frequency() {
        let p = params(&[
            ("amplitude_v", 2.0),
            ("frequency_hz", 100.0),
            ("bias_v", 1.5),
        ]);
        assert!((waveform_voltage("sine_source", &p, 0.0) - 1.5).abs() < 1e-12);
        assert!((waveform_voltage("sine_source", &p, 0.0025) - 3.5).abs() < 1e-12);
        assert!((waveform_voltage("sine_source", &p, 0.0075) - (-0.5)).abs() < 1e-12);
    }

    #[test]
    fn am_source_multiplies_carrier_by_a_sine_envelope() {
        let p = params(&[
            ("carrier_frequency_hz", 100.0),
            ("signal_frequency_hz", 100.0),
            ("amplitude_v", 4.0),
        ]);
        assert!((waveform_voltage("am_source", &p, 0.0)).abs() < 1e-12);
        assert!((waveform_voltage("am_source", &p, 0.0025) - 4.0).abs() < 1e-12);
        assert!((waveform_voltage("am_source", &p, 0.005)).abs() < 1e-12);
        assert!((waveform_voltage("am_source", &p, 0.0075)).abs() < 1e-12);
        assert!((waveform_voltage("am_source", &p, 0.0125) - 4.0).abs() < 1e-12);
    }

    #[test]
    fn fm_source_integrates_deviation_into_carrier_phase() {
        let p = params(&[
            ("carrier_frequency_hz", 100.0),
            ("signal_frequency_hz", 10.0),
            ("deviation_hz", 50.0),
            ("amplitude_v", 2.0),
        ]);
        let expected = |t: f64| {
            let cycles = 100.0 * t
                + 50.0 / (std::f64::consts::TAU * 10.0)
                    * (1.0 - (std::f64::consts::TAU * 10.0 * t).cos());
            2.0 * (std::f64::consts::TAU * cycles).sin()
        };
        for t in [0.0, 0.005, 0.0125, 0.025, 0.05, 0.1] {
            assert!((waveform_voltage("fm_source", &p, t) - expected(t)).abs() < 1e-12);
        }
        let mut unmodulated = p.clone();
        unmodulated.insert("deviation_hz".to_string(), 0.0);
        assert!((waveform_voltage("fm_source", &unmodulated, 0.0025) - 2.0).abs() < 1e-12);
    }

    #[test]
    fn seeded_noise_is_bounded_and_reproducible() {
        let p = params(&[("amplitude_v", 2.0), ("bias_v", 1.0), ("noise_seed", 7.0)]);
        for index in 1..64 {
            let sample = noise_voltage(&p, index);
            assert!(sample >= -1.0 && sample <= 3.0);
            assert_eq!(sample, noise_voltage(&p, index));
        }
        assert_ne!(noise_voltage(&p, 1), noise_voltage(&p, 2));
        let mut other = p.clone();
        other.insert("noise_seed".to_string(), 8.0);
        assert_ne!(noise_voltage(&p, 1), noise_voltage(&other, 1));
    }

    #[test]
    fn voltage_limited_current_source_saturates_inside_compliance() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("source", "current_source", &["n1", "gnd"]),
                op_add("load", "resistor", &["n1", "gnd"]),
                op_add("gnd", "ground", &["gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "source", "current_a", 1e-3);
        param(&mut circuit, "source", "max_voltage_v", 1.0);
        param(&mut circuit, "load", OHM, 500.0);
        assert!(!circuit.step(1e-4, 4).failed);
        assert!((voltage(&circuit, "n1") + 0.5).abs() < 0.02);
        assert!((circuit.measurement("source", "current").unwrap() - 1e-3).abs() < 5e-5);

        param(&mut circuit, "load", OHM, 2000.0);
        assert!(!circuit.step(1e-4, 8).failed);
        let limited = voltage(&circuit, "n1");
        assert!(
            (limited + 0.975).abs() < 0.02,
            "compliance-limited voltage was {limited}"
        );
        let current = circuit.measurement("source", "current").unwrap();
        assert!(
            current > 4e-4 && current < 6e-4,
            "compliance-limited current was {current}"
        );
    }

    #[test]
    fn sweep_source_integrates_linear_log_and_bidirectional_frequency() {
        let linear = params(&[
            ("amplitude_v", 2.0),
            ("min_frequency_hz", 10.0),
            ("max_frequency_hz", 20.0),
            ("sweep_time_s", 1.0),
            ("logarithmic", 0.0),
            ("bidirectional", 1.0),
        ]);
        assert!((waveform_voltage("sweep_source", &linear, 0.0)).abs() < 1e-12);
        assert!((waveform_voltage("sweep_source", &linear, 0.5) - 2.0).abs() < 1e-12);
        assert!((waveform_voltage("sweep_source", &linear, 1.5) + 2.0).abs() < 1e-12);
        assert!((waveform_voltage("sweep_source", &linear, 2.0)).abs() < 1e-12);

        let logarithmic = params(&[
            ("amplitude_v", 1.0),
            ("min_frequency_hz", 10.0),
            ("max_frequency_hz", 100.0),
            ("sweep_time_s", 1.0),
            ("logarithmic", 1.0),
            ("bidirectional", 0.0),
        ]);
        let integrated_cycles =
            10.0 * (std::f64::consts::LN_10 / 2.0).exp_m1() / (std::f64::consts::LN_10);
        assert!(
            (waveform_voltage("sweep_source", &logarithmic, 0.5)
                - (std::f64::consts::TAU * integrated_cycles).sin())
            .abs()
                < 1e-12
        );
        assert!(
            (waveform_voltage("sweep_source", &logarithmic, 1.5)
                - (std::f64::consts::TAU
                    * (10.0 * std::f64::consts::LN_10.exp_m1() / std::f64::consts::LN_10
                        + integrated_cycles))
                    .sin())
            .abs()
                < 1e-12
        );
        let mut logarithmic_bidirectional = logarithmic.clone();
        logarithmic_bidirectional.insert("bidirectional".to_string(), 1.0);
        let reverse_half_cycles =
            100.0 * (1.0 - (-std::f64::consts::LN_10 / 2.0).exp()) / std::f64::consts::LN_10;
        let full_ramp_cycles = 90.0 / std::f64::consts::LN_10;
        assert!(
            (waveform_voltage("sweep_source", &logarithmic_bidirectional, 1.5)
                - (std::f64::consts::TAU * (full_ramp_cycles + reverse_half_cycles)).sin())
            .abs()
                < 1e-12
        );
    }

    #[test]
    fn single_terminal_rail_drives_a_ground_referenced_load() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("vr", "voltage_rail", &["out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "vr", "voltage_v", 9.0);
        param(&mut circuit, "load", OHM, 1000.0);
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!(circuit.diagnostics.is_empty(), "{:?}", circuit.diagnostics);
        assert!((voltage(&circuit, "out") - 9.0).abs() < 1e-9);
        assert!((circuit.measurement("vr", "voltage").unwrap() - 9.0).abs() < 1e-9);
    }

    #[test]
    fn variable_rail_updates_its_output_during_a_run() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("vr", "variable_rail", &["out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "load", OHM, 1000.0);
        assert!(!circuit.step(5e-6, 1).failed);
        assert!((voltage(&circuit, "out") - 5.0).abs() < 1e-9);
        circuit.set_parameter("vr", "voltage_v", 2.25).unwrap();
        assert!(!circuit.step(5e-6, 1).failed);
        assert!((voltage(&circuit, "out") - 2.25).abs() < 1e-9);
    }

    #[test]
    fn clock_source_generates_ground_referenced_logic_levels() {
        let p = params(&[
            ("amplitude_v", 2.5),
            ("bias_v", 2.5),
            ("frequency_hz", 100.0),
            ("duty_cycle", 0.25),
        ]);
        assert!((waveform_voltage("clock_source", &p, 0.0) - 5.0).abs() < 1e-12);
        assert!((waveform_voltage("clock_source", &p, 0.003) - 0.0).abs() < 1e-12);
    }

    #[test]
    fn square_source_respects_phase_and_duty() {
        let p = params(&[
            ("amplitude_v", 2.0),
            ("frequency_hz", 100.0),
            ("duty_cycle", 0.25),
            ("phase_rad", 3.14159265358979),
        ]);
        // phase pi -> first half low when frac < 0.25 corresponds to phase-shifted window
        let at_low = waveform_voltage("square_source", &p, 0.001);
        let at_high = waveform_voltage("square_source", &p, 0.006);
        assert!((at_low - (-2.0)).abs() < 1e-12);
        assert!((at_high - 2.0).abs() < 1e-12);
    }

    #[test]
    fn pulse_source_uses_width_not_duty() {
        let p = params(&[
            ("amplitude_v", 3.0),
            ("frequency_hz", 100.0),
            ("pulse_width_s", 0.002),
        ]);
        assert!((waveform_voltage("pulse_source", &p, 0.0005) - 3.0).abs() < 1e-12);
        assert!((waveform_voltage("pulse_source", &p, 0.0025) - 0.0).abs() < 1e-12);
    }

    #[test]
    fn triangle_and_sawtooth_waveforms_are_bounded_and_symmetric() {
        let p = params(&[("amplitude_v", 1.0), ("frequency_hz", 10.0)]);
        for i in 0..20 {
            let t = 0.05 * i as f64;
            let tri = waveform_voltage("triangle_source", &p, t);
            let saw = waveform_voltage("sawtooth_source", &p, t);
            assert!((-1.0..=1.0).contains(&tri));
            assert!((-1.0..=1.0).contains(&saw));
        }
        assert!((waveform_voltage("triangle_source", &p, 0.0) - (-1.0)).abs() < 1e-12);
        assert!((waveform_voltage("triangle_source", &p, 0.05) - 1.0).abs() < 1e-12);
        assert!((waveform_voltage("sawtooth_source", &p, 0.0) - (-1.0)).abs() < 1e-12);
        assert!(
            (waveform_voltage("sawtooth_source", &p, 0.049) - (2.0 * 0.49 - 1.0)).abs() < 1e-12
        );
    }

    #[test]
    fn square_source_edge_times_match_duty_and_period() {
        // Explicit edge check at solver-relevant timestamps: period 0.01 s, duty 0.25.
        let p = params(&[
            ("amplitude_v", 2.0),
            ("frequency_hz", 100.0),
            ("duty_cycle", 0.25),
        ]);
        assert!((waveform_voltage("square_source", &p, 0.0) - 2.0).abs() < 1e-12);
        assert!((waveform_voltage("square_source", &p, 0.0025) - (-2.0)).abs() < 1e-12);
        assert!((waveform_voltage("square_source", &p, 0.0075) - (-2.0)).abs() < 1e-12);
    }

    #[test]
    fn rl_transient_matches_analytic_time_constant() {
        let mut circuit = rl();
        let outcome = circuit.step(5e-6, 200);
        assert!(!outcome.failed);
        let expected = (10.0 / 100.0) * (1.0 - (-1.0_f64).exp());
        let current = circuit.measurement("l1", "current").unwrap();
        assert!((current - expected).abs() < 0.005);
    }

    #[test]
    fn diode_converges_to_shockley_operating_point() {
        let mut circuit = diode_circuit();
        let outcome = circuit.step(5e-6, 200);
        assert!(
            !outcome.failed,
            "diode step must converge: {:?}",
            outcome.diagnostics
        );
        let diode_voltage = voltage(&circuit, "n2");
        let current = circuit.measurement("d1", "current").unwrap();
        assert!((diode_voltage - 0.576).abs() < 0.02);
        assert!((current - 0.00442).abs() < 0.0002);
    }

    #[test]
    fn diode_series_resistance_reduces_current_and_counts_in_terminal_voltage() {
        let mut ideal = diode_circuit();
        assert!(!ideal.step(5e-6, 200).failed);
        let ideal_current = ideal.measurement("d1", "current").unwrap();

        let mut resistive = diode_circuit();
        param(&mut resistive, "d1", "series_resistance_ohm", 1000.0);
        assert!(!resistive.step(5e-6, 200).failed);
        let current = resistive.measurement("d1", "current").unwrap();
        let terminal_voltage = voltage(&resistive, "n2");
        assert!(current > 0.0 && current < ideal_current * 0.75);
        assert!(terminal_voltage > 2.0);
        assert!(
            (terminal_voltage - current * 1000.0 - 0.6).abs() < 0.2,
            "Vd={terminal_voltage}, I={current}, inferred junction voltage={}",
            terminal_voltage - current * 1000.0
        );
    }

    #[test]
    fn led_uses_the_diode_model_and_reports_forward_current() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("l1", "led", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 5.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        let outcome = circuit.step(5e-6, 200);
        assert!(
            !outcome.failed,
            "LED step must converge: {:?}",
            outcome.diagnostics
        );
        let led_voltage = voltage(&circuit, "n2");
        let current = circuit.measurement("l1", "current").unwrap();
        assert!((led_voltage - 1.8).abs() < 0.3, "led voltage {led_voltage}");
        assert!(current > 0.001 && current < 0.006, "led current {current}");
    }

    #[test]
    fn zener_clamps_reverse_voltage_and_reports_breakdown_current() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("z1", "zener", &["gnd", "n2"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        let outcome = circuit.step(5e-6, 400);
        assert!(
            !outcome.failed,
            "Zener step must converge: {:?}",
            outcome.diagnostics
        );
        let clamped = voltage(&circuit, "n2");
        let current = circuit.measurement("z1", "current").unwrap();
        assert!((clamped - 5.6).abs() < 0.4, "clamped voltage {clamped}");
        assert!(
            current < -0.003 && current > -0.006,
            "breakdown current {current}"
        );
    }

    #[test]
    fn diode_breakdown_parameter_applies_outside_the_zener_kind() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("d1", "diode", &["gnd", "n2"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        param(&mut circuit, "d1", "breakdown_v", 5.6);
        let outcome = circuit.step(5e-6, 400);
        assert!(
            !outcome.failed,
            "custom diode breakdown failed: {:?}",
            outcome.diagnostics
        );
        let clamped = voltage(&circuit, "n2");
        let current = circuit.measurement("d1", "current").unwrap();
        assert!((clamped - 5.6).abs() < 0.4, "clamped voltage {clamped}");
        assert!(
            current < -0.003 && current > -0.006,
            "breakdown current {current}"
        );
    }

    #[test]
    fn zener_conducts_forward_like_a_diode() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("z1", "zener", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 5.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        let outcome = circuit.step(5e-6, 200);
        assert!(
            !outcome.failed,
            "Zener forward step must converge: {:?}",
            outcome.diagnostics
        );
        assert!(circuit.measurement("z1", "current").unwrap() > 0.001);
    }

    #[test]
    fn varactor_capacitance_falls_under_reverse_bias_and_matches_charge_derivative() {
        let c0 = 100e-12;
        let vj = 0.7;
        let grading = 0.5;
        let zero = Circuit::varactor_capacitance(0.0, c0, vj, grading);
        let one = Circuit::varactor_capacitance(-1.0, c0, vj, grading);
        let five = Circuit::varactor_capacitance(-5.0, c0, vj, grading);
        assert!((zero - c0).abs() < 1e-21);
        assert!(zero > one && one > five, "{zero} > {one} > {five}");
        let delta = 1e-5;
        let numerical = (Circuit::varactor_charge(-1.0 + delta, c0, vj, grading)
            - Circuit::varactor_charge(-1.0 - delta, c0, vj, grading))
            / (2.0 * delta);
        assert!((numerical - one).abs() / one < 1e-8, "{numerical} vs {one}");
    }

    #[test]
    fn tunnel_diode_has_a_finite_negative_resistance_region() {
        let (zero_current, _) = Circuit::tunnel_diode_current(0.0);
        let (peak_current, _) = Circuit::tunnel_diode_current(0.1);
        let (negative_slope_current, negative_slope) = Circuit::tunnel_diode_current(0.15);
        let (valley_current, _) = Circuit::tunnel_diode_current(0.5);
        assert!(zero_current.abs() < 1e-12);
        assert!(peak_current > negative_slope_current);
        assert!(negative_slope < 0.0);
        assert!(negative_slope_current > valley_current);
        for voltage in [-1000.0, -1.0, 0.0, 0.1, 0.5, 1000.0] {
            let (current, conductance) = Circuit::tunnel_diode_current(voltage);
            assert!(current.is_finite() && conductance.is_finite());
        }
    }

    #[test]
    fn tunnel_diode_solver_reports_decreasing_current_after_the_peak() {
        let current_at = |supply| {
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("ground", "ground", &["gnd"]),
                    op_add("source", "voltage_source", &["n1", "gnd"]),
                    op_add("tunnel", "tunnel_diode", &["n1", "gnd"]),
                ])
                .unwrap();
            param(&mut circuit, "source", VOLT, supply);
            let (_, residual) = circuit.solve_dc().expect("tunnel diode DC point");
            assert!(residual < 1e-6, "residual {residual}");
            circuit.measurement("tunnel", "current").unwrap()
        };
        let peak = current_at(0.1);
        let after_peak = current_at(0.2);
        assert!(peak > after_peak, "peak {peak}, after-peak {after_peak}");
        assert!(peak > 0.004 && after_peak > 0.002);
    }

    #[test]
    fn automatic_refs_allow_two_independent_source_loops() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ac", "sine_source", &["out", "return"]),
                op_add("load", "resistor", &["out", "return"]),
                op_add("dc", "voltage_source", &["a", "b"]),
                op_add("load2", "resistor", &["a", "b"]),
            ])
            .unwrap();
        assert_eq!(circuit.node_ids[0], "return");
        assert_eq!(circuit.weak_refs.len(), 1);
        assert!(circuit.closed_loop());
        assert!(!circuit.step(5e-6, 1).failed);
    }

    #[test]
    fn floating_nodes_and_singular_matrices_are_reported() {
        let mut circuit = Circuit::new();
        circuit.automatic_refs = false;
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
            ])
            .unwrap();
        assert!(circuit
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::FloatingNode { .. })));
        let outcome = circuit.step(5e-6, 1);
        assert!(outcome.failed);
        assert!(outcome
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::SingularMatrix)));
    }

    #[test]
    fn closed_loop_requires_a_source_ground_and_a_path_through_every_element() {
        let circuit = divider();
        assert!(circuit.closed_loop());
        assert!(circuit.diagnostics.is_empty());

        let mut no_source = Circuit::new();
        no_source
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("r1", "resistor", &["gnd", "n1"]),
                op_add("r2", "resistor", &["n1", "gnd"]),
            ])
            .unwrap();
        assert!(!no_source.closed_loop());
        assert!(no_source
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::NoSource)));
    }

    #[test]
    fn dead_end_element_breaks_the_closed_loop() {
        let mut circuit = divider();
        circuit
            .apply_operations(vec![Operation::Connect {
                id: "r2".to_string(),
                nodes: vec!["n2".to_string(), "n3".to_string()],
            }])
            .unwrap();
        assert!(!circuit.closed_loop());
        assert!(circuit.diagnostics.iter().any(|d| matches!(
            d,
            Diagnostic::OpenPath { element_id } if element_id == "r2"
        )));

        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed);
        assert_eq!(circuit.measurement("r2", "current").unwrap(), 0.0);
    }

    #[test]
    fn unused_pole_on_multi_terminal_device_is_not_an_open_loop() {
        let mut circuit = divider();
        circuit
            .apply_operations(vec![
                Operation::Remove {
                    id: "r2".to_string(),
                },
                op_add("sw", "switch_spdt", &["n2", "gnd", "unused"]),
            ])
            .unwrap();
        assert!(circuit.closed_loop(), "{:?}", circuit.diagnostics);
    }

    #[test]
    fn reconnecting_a_dead_end_restores_the_closed_loop() {
        let mut circuit = divider();
        circuit
            .apply_operations(vec![Operation::Connect {
                id: "r2".to_string(),
                nodes: vec!["n2".to_string(), "n3".to_string()],
            }])
            .unwrap();
        assert!(!circuit.closed_loop());
        circuit
            .apply_operations(vec![Operation::Connect {
                id: "r2".to_string(),
                nodes: vec!["n2".to_string(), "gnd".to_string()],
            }])
            .unwrap();
        assert!(circuit.closed_loop());
    }

    #[test]
    fn invalid_parameters_are_rejected() {
        let mut circuit = divider();
        assert!(matches!(
            circuit.set_parameter("r1", OHM, 0.0),
            Err(Diagnostic::InvalidValue { .. })
        ));
        assert!(matches!(
            circuit.set_parameter("nope", OHM, 1.0),
            Err(Diagnostic::InvalidValue { .. })
        ));
    }

    #[test]
    fn parameter_edit_refreshes_diagnostics() {
        let mut circuit = divider();
        circuit
            .elements
            .iter_mut()
            .find(|e| e.id == "r1")
            .unwrap()
            .params
            .insert(OHM.to_string(), 0.0);
        circuit.refresh_diagnostics();
        assert!(circuit
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::InvalidValue { parameter, .. } if parameter == OHM)));
        param(&mut circuit, "r1", OHM, 1000.0);
        assert!(circuit.diagnostics.is_empty());
    }

    #[test]
    fn rejected_step_restores_previous_accepted_state() {
        let mut circuit = diode_circuit();
        circuit.settings.max_iterations = 1;
        let before = circuit.node_voltages();
        let outcome = circuit.step(5e-6, 1);
        assert!(outcome.failed);
        assert!(outcome
            .diagnostics
            .iter()
            .any(|d| matches!(d, Diagnostic::NonConvergence { .. })));
        assert_eq!(circuit.node_voltages(), before);
        assert_eq!(circuit.time_s(), 0.0);
    }

    fn square_source_circuit() -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "square_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", "amplitude_v", 2.0);
        param(&mut circuit, "v1", "frequency_hz", 100.0);
        param(&mut circuit, "v1", "bias_v", 1.0);
        param(&mut circuit, "v1", "duty_cycle", 0.5);
        param(&mut circuit, "r1", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-3;
        circuit.settings.max_dt_s = 1e-3;
        circuit
    }

    fn transformer_circuit(reverse: f64, load: f64) -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("gnd", "ground", &["gnd"]),
                op_add("src", "sine_source", &["p", "gnd"]),
                op_add("tx", "transformer", &["p", "s", "gnd", "gnd"]),
                op_add("load", "resistor", &["s", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "src", "amplitude_v", 10.0);
        param(&mut circuit, "src", "frequency_hz", 1000.0);
        param(&mut circuit, "tx", "inductance_h", 0.01);
        param(&mut circuit, "tx", "turns_ratio", 2.0);
        param(&mut circuit, "tx", "coupling_coefficient", 0.999);
        param(&mut circuit, "tx", "reverse_polarity", reverse);
        param(&mut circuit, "load", OHM, load);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 2e-6;
        circuit.settings.max_dt_s = 2e-6;
        circuit
    }

    #[test]
    fn transformer_reports_turns_ratio_polarity_and_load_current() {
        let mut circuit = transformer_circuit(0.0, 100.0);
        let mut forward = Vec::new();
        for _ in 0..2000 {
            let outcome = circuit.step(2e-6, 1);
            assert!(
                !outcome.failed,
                "{outcome:?}; diagnostics={:?}",
                circuit.diagnostics
            );
            forward.push((
                circuit.measurement("tx", "voltage").unwrap(),
                circuit.measurement("tx", "secondary_voltage").unwrap(),
                circuit.measurement("tx", "secondary_current").unwrap(),
                circuit.measurement("load", "current").unwrap(),
            ));
        }
        let window = &forward[forward.len() - 500..];
        let primary_peak = window
            .iter()
            .fold(0.0f64, |peak, sample| peak.max(sample.0.abs()));
        let secondary_peak = window
            .iter()
            .fold(0.0f64, |peak, sample| peak.max(sample.1.abs()));
        assert!((primary_peak - 10.0).abs() < 1e-6);
        assert!(
            secondary_peak > 17.0 && secondary_peak < 20.0,
            "secondary peak was {secondary_peak}"
        );
        for (_, voltage, current, load_current) in window {
            assert!(
                (current + load_current).abs() < 1e-6,
                "secondary current {current} does not match load current {load_current} (v2={voltage})"
            );
        }

        let mut reversed = transformer_circuit(1.0, 100.0);
        let mut reverse = Vec::new();
        for _ in 0..2000 {
            assert!(!reversed.step(2e-6, 1).failed);
            reverse.push(reversed.measurement("tx", "secondary_voltage").unwrap());
        }
        for ((_, voltage, _, _), inverted) in
            window.iter().zip(reverse[reverse.len() - 500..].iter())
        {
            assert!(
                (voltage + inverted).abs() < 0.2,
                "reversed polarity should invert secondary: {voltage} vs {inverted}"
            );
        }
    }

    #[test]
    fn transformer_initial_currents_are_armed_on_reset() {
        let mut circuit = transformer_circuit(0.0, 100.0);
        param(&mut circuit, "tx", "initial_primary_current_a", 0.25);
        param(&mut circuit, "tx", "initial_secondary_current_a", -0.1);
        circuit.reset();
        assert!((circuit.measurement("tx", "current").unwrap() - 0.25).abs() < 1e-12);
        assert!((circuit.measurement("tx", "secondary_current").unwrap() + 0.1).abs() < 1e-12);
    }

    #[test]
    fn tapped_transformer_reports_total_secondary_ratio() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("gnd", "ground", &["gnd"]),
                op_add("src", "sine_source", &["p", "gnd"]),
                op_add(
                    "tx",
                    "tapped_transformer",
                    &["p", "gnd", "s_top", "gnd", "s_bottom"],
                ),
                op_add("load", "resistor", &["s_top", "s_bottom"]),
            ])
            .unwrap();
        param(&mut circuit, "src", "amplitude_v", 10.0);
        param(&mut circuit, "src", "frequency_hz", 1000.0);
        param(&mut circuit, "tx", "inductance_h", 0.01);
        param(&mut circuit, "tx", "turns_ratio", 2.0);
        param(&mut circuit, "tx", "coupling_coefficient", 0.999);
        param(&mut circuit, "load", OHM, 100.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 2e-6;
        circuit.settings.max_dt_s = 2e-6;

        let mut primary_peak = 0.0f64;
        let mut secondary_peak = 0.0f64;
        for _ in 0..2000 {
            let outcome = circuit.step(2e-6, 1);
            assert!(
                !outcome.failed,
                "{outcome:?}; diagnostics={:?}",
                circuit.diagnostics
            );
            primary_peak = primary_peak.max(circuit.measurement("tx", "voltage").unwrap().abs());
            secondary_peak = secondary_peak.max(
                circuit
                    .measurement("tx", "secondary_voltage")
                    .unwrap()
                    .abs(),
            );
        }
        assert!((primary_peak - 10.0).abs() < 1e-6);
        assert!(
            secondary_peak > 17.0 && secondary_peak < 20.0,
            "tapped secondary peak was {secondary_peak}"
        );
    }

    #[test]
    fn custom_transformer_tapped_primary_preserves_ratio() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("gnd", "ground", &["gnd"]),
                op_add("src", "sine_source", &["p", "gnd"]),
                op_add("tx", "custom_transformer", &["p", "mid", "gnd", "s", "gnd"]),
                op_add("load", "resistor", &["s", "gnd"]),
            ])
            .unwrap();
        circuit
            .set_winding_description(
                "tx",
                "1+1:1".to_string(),
                ["p", "mid", "gnd", "s", "gnd"]
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
            )
            .unwrap();
        param(&mut circuit, "src", "amplitude_v", 10.0);
        param(&mut circuit, "src", "frequency_hz", 1000.0);
        param(&mut circuit, "tx", "inductance_h", 0.01);
        param(&mut circuit, "tx", "coupling_coefficient", 0.999);
        param(&mut circuit, "load", OHM, 100.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 2e-6;
        circuit.settings.max_dt_s = 2e-6;

        let mut primary_peak = 0.0f64;
        let mut secondary_peak = 0.0f64;
        for _ in 0..2000 {
            assert!(!circuit.step(2e-6, 1).failed);
            primary_peak = primary_peak.max(circuit.measurement("src", "voltage").unwrap().abs());
            secondary_peak = secondary_peak.max(
                circuit
                    .measurement("tx", "winding_3_voltage")
                    .unwrap()
                    .abs(),
            );
        }
        assert!((primary_peak - 10.0).abs() < 1e-6);
        assert!(
            secondary_peak > 4.0 && secondary_peak < 5.2,
            "custom secondary peak was {secondary_peak}"
        );
    }

    #[test]
    fn transmission_line_delays_matched_step_without_reflection() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("gnd", "ground", &["gnd"]),
                op_add("src", "voltage_source", &["src_v", "gnd"]),
                op_add("series", "resistor", &["src_v", "left_a"]),
                op_add(
                    "line",
                    "transmission_line",
                    &["left_a", "right_a", "gnd", "gnd"],
                ),
                op_add("load", "resistor", &["right_a", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "src", VOLT, 2.0);
        param(&mut circuit, "series", OHM, 75.0);
        param(&mut circuit, "line", "delay_s", 1e-3);
        param(&mut circuit, "line", "characteristic_impedance_ohm", 75.0);
        param(&mut circuit, "load", OHM, 75.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-4;
        circuit.settings.max_dt_s = 1e-4;

        let mut before_arrival = 0.0f64;
        for _ in 0..9 {
            let outcome = circuit.step(1e-4, 1);
            assert!(
                !outcome.failed,
                "{outcome:?}; diagnostics={:?}",
                circuit.diagnostics
            );
            before_arrival = circuit.measurement("line", "port2_voltage").unwrap();
        }
        assert!(
            before_arrival.abs() < 1e-9,
            "early output was {before_arrival}"
        );
        for _ in 0..5 {
            let outcome = circuit.step(1e-4, 1);
            assert!(
                !outcome.failed,
                "{outcome:?}; diagnostics={:?}",
                circuit.diagnostics
            );
        }
        let arrived = circuit.measurement("line", "port2_voltage").unwrap();
        assert!((arrived - 1.0).abs() < 0.1, "arrived output was {arrived}");
        circuit.reset();
        assert_eq!(circuit.time_s(), 0.0);
        assert_eq!(circuit.measurement("line", "port2_voltage"), Some(0.0));
        assert!(!circuit.transmission_history.contains_key("line"));
    }

    fn sweep_source_circuit() -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("sweep", "sweep_source", &["out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "sweep", "min_frequency_hz", 10.0);
        param(&mut circuit, "sweep", "max_frequency_hz", 20.0);
        param(&mut circuit, "sweep", "amplitude_v", 2.0);
        param(&mut circuit, "sweep", "sweep_time_s", 0.1);
        param(&mut circuit, "load", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 0.01;
        circuit.settings.max_dt_s = 0.01;
        circuit
    }

    fn modulated_source_circuit(kind: &str) -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("mod", kind, &["out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "mod", "amplitude_v", 4.0);
        param(&mut circuit, "mod", "carrier_frequency_hz", 100.0);
        param(&mut circuit, "mod", "signal_frequency_hz", 100.0);
        param(&mut circuit, "mod", "deviation_hz", 50.0);
        param(&mut circuit, "load", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 0.0025;
        circuit.settings.max_dt_s = 0.0025;
        circuit
    }

    #[test]
    fn am_and_fm_sources_match_their_waveforms_at_solver_timestamps() {
        let mut am = modulated_source_circuit("am_source");
        assert!(!am.step(0.0025, 1).failed);
        assert!(voltage(&am, "out").abs() < 1e-9);
        assert!(!am.step(0.0025, 1).failed);
        assert!((voltage(&am, "out") - 4.0).abs() < 1e-9);
        assert!(!am.step(0.0025, 1).failed);
        assert!(voltage(&am, "out").abs() < 1e-9);

        let mut fm = modulated_source_circuit("fm_source");
        let fm_params = params(&[
            ("amplitude_v", 4.0),
            ("carrier_frequency_hz", 100.0),
            ("signal_frequency_hz", 100.0),
            ("deviation_hz", 50.0),
        ]);
        let mut samples = Vec::new();
        for _ in 0..4 {
            let t = fm.time_s();
            assert!(!fm.step(0.0025, 1).failed);
            let expected = waveform_voltage("fm_source", &fm_params, t);
            assert!((voltage(&fm, "out") - expected).abs() < 1e-9);
            samples.push(voltage(&fm, "out"));
        }
        fm.reset();
        let mut repeated = Vec::new();
        for _ in 0..4 {
            assert!(!fm.step(0.0025, 1).failed);
            repeated.push(voltage(&fm, "out"));
        }
        assert_eq!(samples, repeated);
    }

    #[test]
    fn noise_source_holds_one_sample_per_accepted_step() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("noise", "noise_source", &["out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "noise", "amplitude_v", 2.0);
        param(&mut circuit, "noise", "bias_v", 1.0);
        param(&mut circuit, "noise", "noise_seed", 7.0);
        param(&mut circuit, "load", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-3;
        circuit.settings.max_dt_s = 1e-3;
        let noise_params = params(&[("amplitude_v", 2.0), ("bias_v", 1.0), ("noise_seed", 7.0)]);
        let mut first = Vec::new();
        for index in 1..=6 {
            assert!(!circuit.step(1e-3, 1).failed);
            let value = voltage(&circuit, "out");
            let expected = if index == 1 {
                1.0
            } else {
                noise_voltage(&noise_params, index - 1)
            };
            assert!((value - expected).abs() < 1e-9);
            first.push(value);
        }
        circuit.reset();
        let mut repeated = Vec::new();
        for _ in 0..6 {
            assert!(!circuit.step(1e-3, 1).failed);
            repeated.push(voltage(&circuit, "out"));
        }
        assert_eq!(first, repeated);
    }

    #[test]
    fn rejected_noise_step_does_not_consume_a_sample() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("noise", "noise_source", &["out"]),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "noise", "amplitude_v", 2.0);
        param(&mut circuit, "noise", "noise_seed", 7.0);
        param(&mut circuit, "load", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-3;
        circuit.settings.max_dt_s = 1e-3;
        assert!(!circuit.step(1e-3, 1).failed);
        let expected = voltage(&circuit, "out");
        circuit
            .elements
            .iter_mut()
            .find(|element| element.id == "load")
            .unwrap()
            .params
            .insert(OHM.to_string(), 0.0);
        assert!(circuit.step(1e-3, 1).failed);
        assert!((voltage(&circuit, "out") - expected).abs() < 1e-12);
        param(&mut circuit, "load", OHM, 1000.0);
        assert!(!circuit.step(1e-3, 1).failed);
        assert_eq!(
            voltage(&circuit, "out"),
            noise_voltage(
                &params(&[("amplitude_v", 2.0), ("bias_v", 0.0), ("noise_seed", 7.0),]),
                1
            )
        );
    }

    #[test]
    fn sweep_source_reset_reproduces_accepted_samples() {
        let mut circuit = sweep_source_circuit();
        let mut first = Vec::new();
        for _ in 0..20 {
            let outcome = circuit.step(0.01, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
            first.push(voltage(&circuit, "out"));
        }
        circuit.reset();
        let mut second = Vec::new();
        for _ in 0..20 {
            let outcome = circuit.step(0.01, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
            second.push(voltage(&circuit, "out"));
        }
        assert_eq!(first, second);
    }

    #[test]
    fn sweep_source_depends_on_elapsed_time_not_step_partitioning() {
        let mut fine = sweep_source_circuit();
        let mut coarse = sweep_source_circuit();
        coarse.settings.min_dt_s = 0.02;
        coarse.settings.max_dt_s = 0.02;
        for _ in 0..10 {
            assert!(!fine.step(0.01, 1).failed);
        }
        for _ in 0..5 {
            assert!(!coarse.step(0.02, 1).failed);
        }
        assert!((fine.time_s() - coarse.time_s()).abs() < 1e-12);
        assert!(!fine.step(0.001, 1).failed);
        assert!(!coarse.step(0.001, 1).failed);
        assert!((voltage(&fine, "out") - voltage(&coarse, "out")).abs() < 1e-12);
    }

    #[test]
    fn sweep_source_is_zero_for_dc_analysis() {
        let mut circuit = sweep_source_circuit();
        circuit.solve_dc().unwrap();
        assert!(voltage(&circuit, "out").abs() < 1e-12);
    }

    #[test]
    fn reset_produces_repeatable_waveform_sequence() {
        let mut circuit = square_source_circuit();
        let mut first = Vec::new();
        for _ in 0..20 {
            let outcome = circuit.step(1e-3, 1);
            assert!(!outcome.failed);
            first.push(voltage(&circuit, "n1"));
        }
        circuit.reset();
        let mut second = Vec::new();
        for _ in 0..20 {
            let outcome = circuit.step(1e-3, 1);
            assert!(!outcome.failed);
            second.push(voltage(&circuit, "n1"));
        }
        assert_eq!(first, second, "reset must reproduce the waveform exactly");
    }

    #[test]
    fn rejected_step_leaves_time_and_waveform_unchanged() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "square_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("d1", "diode", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", "amplitude_v", 2.0);
        param(&mut circuit, "v1", "frequency_hz", 100.0);
        param(&mut circuit, "v1", "bias_v", 1.0);
        param(&mut circuit, "v1", "duty_cycle", 0.5);
        param(&mut circuit, "r1", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-4;
        circuit.settings.max_dt_s = 1e-4;
        circuit.settings.max_iterations = 1;
        circuit.settings.max_halvings = 0;
        let before = circuit.node_voltages();
        let outcome = circuit.step(1e-4, 1);
        assert!(
            outcome.failed,
            "step must fail with max_iterations=1: {:?}",
            outcome.diagnostics
        );
        assert_eq!(circuit.time_s(), 0.0);
        assert_eq!(circuit.node_voltages(), before);
    }

    #[test]
    fn rejected_sweep_step_does_not_advance_the_waveform() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("sweep", "sweep_source", &["n1"]),
                op_add("r1", "resistor", &["n1", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "sweep", "min_frequency_hz", 10.0);
        param(&mut circuit, "sweep", "max_frequency_hz", 20.0);
        param(&mut circuit, "sweep", "amplitude_v", 5.0);
        param(&mut circuit, "sweep", "sweep_time_s", 0.1);
        param(&mut circuit, "r1", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-2;
        circuit.settings.max_dt_s = 1e-2;
        for _ in 0..3 {
            let outcome = circuit.step(1e-2, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        }
        circuit
            .elements
            .iter_mut()
            .find(|element| element.id == "r1")
            .unwrap()
            .params
            .insert(OHM.to_string(), 0.0);
        let failed = circuit.step(1e-2, 1);
        assert!(failed.failed);
        assert!(
            (circuit.time_s() - 0.03).abs() < 1e-12,
            "rejected step changed time to {}",
            circuit.time_s()
        );

        param(&mut circuit, "r1", OHM, 1000.0);
        let accepted = circuit.step(1e-2, 1);
        assert!(!accepted.failed, "{:?}", accepted.diagnostics);
        let at_start = params(&[
            ("amplitude_v", 5.0),
            ("min_frequency_hz", 10.0),
            ("max_frequency_hz", 20.0),
            ("sweep_time_s", 0.1),
            ("logarithmic", 0.0),
            ("bidirectional", 1.0),
        ]);
        assert!(
            (voltage(&circuit, "n1") - waveform_voltage("sweep_source", &at_start, 0.03)).abs()
                < 1e-12
        );
    }

    #[test]
    fn half_wave_rectifier_blocks_reverse_halves() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "sine_source", &["n1", "gnd"]),
                op_add("d1", "diode", &["n1", "n2"]),
                op_add("r1", "resistor", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", "amplitude_v", 5.0);
        param(&mut circuit, "v1", "frequency_hz", 1000.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-5;
        circuit.settings.max_dt_s = 1e-5;
        let mut max_out = f64::NEG_INFINITY;
        let mut min_out = f64::INFINITY;
        for _ in 0..200 {
            let outcome = circuit.step(1e-5, 1);
            assert!(
                !outcome.failed,
                "rectifier step failed: {:?}",
                outcome.diagnostics
            );
            let value = voltage(&circuit, "n2");
            max_out = max_out.max(value);
            min_out = min_out.min(value);
        }
        assert!(max_out > 3.0, "rectified peak too low: {max_out}");
        assert!(
            max_out <= 5.0 + 1e-3,
            "rectified peak exceeds amplitude: {max_out}"
        );
        assert!(min_out >= -0.1, "rectified output went negative: {min_out}");
    }

    #[test]
    fn dc_solve_models_waveform_source_as_bias_only() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "sine_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", "amplitude_v", 2.0);
        param(&mut circuit, "v1", "bias_v", 1.0);
        param(&mut circuit, "v1", "frequency_hz", 100.0);
        // t = 0 with phase = pi/2: instantaneous voltage would be bias + amplitude.
        param(&mut circuit, "v1", "phase_rad", std::f64::consts::FRAC_PI_2);
        param(&mut circuit, "r1", OHM, 1000.0);
        circuit.solve_dc().unwrap();
        assert!(
            (voltage(&circuit, "n1") - 1.0).abs() < 1e-9,
            "DC solve must model a sine source as its bias offset, got {}",
            voltage(&circuit, "n1")
        );
    }

    #[test]
    fn transient_step_evaluates_waveform_at_start_of_step() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "square_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", "amplitude_v", 2.0);
        param(&mut circuit, "v1", "frequency_hz", 100.0);
        param(&mut circuit, "v1", "bias_v", 1.0);
        param(&mut circuit, "v1", "duty_cycle", 0.5);
        param(&mut circuit, "r1", OHM, 1000.0);
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-3;
        circuit.settings.max_dt_s = 1e-3;
        let outcome = circuit.step(1e-3, 1);
        assert!(!outcome.failed);
        // t=0, frac=0 -> high half: bias + amplitude.
        assert!((voltage(&circuit, "n1") - 3.0).abs() < 1e-6);
        let outcome = circuit.step(1e-3, 1);
        assert!(!outcome.failed);
        // t=0.001, frac=0.1 -> high half as well (duty 0.5).
        assert!((voltage(&circuit, "n1") - 3.0).abs() < 1e-6);
        let outcome = circuit.step(1e-3, 5);
        assert!(!outcome.failed);
        // t=0.006, frac=0.6 -> low half.
        assert!((voltage(&circuit, "n1") - (-1.0)).abs() < 1e-6);
    }

    #[test]
    fn dc_solve_rc_and_rl_steady_states() {
        let mut rc = rc();
        let (iterations, _change) = rc.solve_dc().unwrap();
        assert!(iterations >= 1);
        assert!((voltage(&rc, "n2") - 10.0).abs() < 1e-6);
        let mut rl = rl();
        rl.solve_dc().unwrap();
        assert!(voltage(&rl, "n2").abs() < 1e-6);
    }

    #[test]
    fn charged_capacitor_discharges_through_resistor() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("c1", "capacitor", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "c1", CAP, 1e-6);
        param(&mut circuit, "c1", "initial_voltage_v", 10.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        circuit.apply_initial_conditions();
        // step until t ~ 2 ms; RC = 1 ms, so v ~ 10 e^{-2}
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-4;
        circuit.settings.max_dt_s = 1e-4;
        let outcome = circuit.step(1e-4, 20);
        assert!(!outcome.failed);
        let expected = 10.0 * (-2.0_f64).exp();
        assert!(
            (voltage(&circuit, "n1") - expected).abs() < 0.2,
            "got {} at t={:.6}",
            voltage(&circuit, "n1"),
            circuit.time_s()
        );
    }

    #[test]
    fn capacitor_esr_matches_an_explicit_series_resistor() {
        fn discharge(with_esr: bool) -> Circuit {
            let mut circuit = Circuit::new();
            let (capacitor_id, load_node, capacitor_node) = if with_esr {
                ("c1", "n1", "n1")
            } else {
                ("c2", "n2", "ncap")
            };
            let mut operations = vec![
                op_add("ground", "ground", &["gnd"]),
                op_add(capacitor_id, "capacitor", &[capacitor_node, "gnd"]),
                op_add("load", "resistor", &[load_node, "gnd"]),
            ];
            if !with_esr {
                operations.insert(2, op_add("esr", "resistor", &["n2", "ncap"]));
            }
            circuit.apply_operations(operations).unwrap();
            param(&mut circuit, capacitor_id, CAP, 1e-6);
            param(&mut circuit, capacitor_id, "initial_voltage_v", 10.0);
            if with_esr {
                param(&mut circuit, capacitor_id, "series_resistance_ohm", 100.0);
            } else {
                param(&mut circuit, "esr", OHM, 100.0);
            }
            param(&mut circuit, "load", OHM, 1000.0);
            circuit.apply_initial_conditions();
            circuit.settings.adaptive = false;
            circuit.settings.min_dt_s = 1e-4;
            circuit.settings.max_dt_s = 1e-4;
            let outcome = circuit.step(1e-4, 20);
            assert!(!outcome.failed);
            circuit
        }

        let esr = discharge(true);
        let explicit = discharge(false);
        assert!(
            (voltage(&esr, "n1") - voltage(&explicit, "n2")).abs() < 1e-9,
            "ESR voltage {} differs from explicit-series voltage {}",
            voltage(&esr, "n1"),
            voltage(&explicit, "n2")
        );
    }

    #[test]
    fn inductor_initial_current_is_applied_and_decays() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("l1", "inductor", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "l1", IND, 0.1);
        param(&mut circuit, "l1", "initial_current_a", 0.5);
        param(&mut circuit, "r1", OHM, 100.0);
        circuit.apply_initial_conditions();
        circuit.settings.adaptive = false;
        circuit.settings.min_dt_s = 1e-3;
        circuit.settings.max_dt_s = 1e-3;
        let outcome = circuit.step(1e-3, 100);
        assert!(!outcome.failed);
        let ic = circuit.measurement("l1", "current").unwrap();
        // RL decay: i(t) = 0.5 exp(-t/(L/R)); t=0.1 s, L/R = 1 ms -> e-100 ~ 0
        assert!(ic.abs() < 1e-6, "expected near-zero current, got {ic}");
        circuit.reset();
        assert_eq!(circuit.time_s(), 0.0);
        circuit.settings.adaptive = false;
        let outcome = circuit.step(1e-3, 1);
        assert!(!outcome.failed);
        let reset_current = circuit.measurement("l1", "current").unwrap();
        assert!(
            reset_current.abs() > 0.01,
            "reset did not restore initial current: {reset_current}"
        );
    }

    #[test]
    fn inductor_integration_modes_and_saturation_follow_provisional_numeric_fixture() {
        fn run(mode: f64, saturation: f64) -> f64 {
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("gnd", "ground", &["gnd"]),
                    op_add("l", "inductor", &["n", "gnd"]),
                    op_add("r", "resistor", &["n", "gnd"]),
                ])
                .unwrap();
            param(&mut circuit, "l", IND, 0.1);
            param(&mut circuit, "l", "initial_current_a", 0.5);
            param(&mut circuit, "l", "integration_mode", mode);
            param(&mut circuit, "l", "saturation_current_a", saturation);
            param(&mut circuit, "r", OHM, 100.0);
            circuit.apply_initial_conditions();
            circuit.settings.adaptive = false;
            circuit.settings.min_dt_s = 1e-3;
            circuit.settings.max_dt_s = 1e-3;
            let outcome = circuit.step(1e-3, 1);
            assert!(!outcome.failed, "{:?}", outcome.diagnostics);
            circuit.measurement("l", "current").unwrap()
        }
        let trapezoidal = run(0.0, 0.0);
        let backward_euler = run(1.0, 0.0);
        assert!(trapezoidal.is_finite() && backward_euler.is_finite());
        assert!(
            (trapezoidal - backward_euler).abs() > 0.01,
            "integration modes were indistinguishable: trap={trapezoidal}, BE={backward_euler}"
        );
        let saturated = run(1.0, 0.5);
        assert!(
            saturated < backward_euler,
            "saturated current {saturated} should decay faster than {backward_euler}"
        );
    }

    #[test]
    fn reset_reapplies_initial_conditions() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("c1", "capacitor", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "c1", CAP, 1e-6);
        param(&mut circuit, "c1", "initial_voltage_v", 10.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        circuit.apply_initial_conditions();
        assert_eq!(voltage(&circuit, "n1"), 0.0);
        let outcome = circuit.step(1e-4, 10);
        assert!(!outcome.failed);
        circuit.reset();
        // after reset, time cleared and the configured initial condition returns
        assert_eq!(circuit.time_s(), 0.0);
        assert!((circuit.state.elements.get("c1").unwrap().v - 10.0).abs() < 1e-12);
    }

    #[test]
    fn polarized_capacitor_reports_reverse_voltage_and_survives_reset() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("c1", "capacitor", &["gnd", "n1"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 5.0);
        param(&mut circuit, "c1", CAP, 1e-6);
        param(&mut circuit, "c1", "polarized", 1.0);
        param(&mut circuit, "c1", "max_reverse_voltage_v", 1.0);
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed);
        assert!(circuit.all_diagnostics().iter().any(|diagnostic| matches!(
            diagnostic,
            Diagnostic::RatingExceeded {
                element_id,
                parameter,
                value,
                limit,
                ..
            } if element_id == "c1" && parameter == "max_reverse_voltage_v" && *value > *limit
        )));

        circuit.reset();
        let capacitor = circuit
            .elements
            .iter()
            .find(|element| element.id == "c1")
            .unwrap();
        assert_eq!(capacitor.params.get("polarized"), Some(&1.0));
        assert_eq!(capacitor.params.get("max_reverse_voltage_v"), Some(&1.0));
        assert_eq!(circuit.time_s(), 0.0);
    }

    #[test]
    fn ordinary_capacitor_does_not_report_reverse_voltage() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("c1", "capacitor", &["gnd", "n1"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 5.0);
        param(&mut circuit, "c1", CAP, 1e-6);
        let outcome = circuit.step(5e-6, 1);
        assert!(!outcome.failed);
        assert!(!circuit
            .all_diagnostics()
            .iter()
            .any(|diagnostic| matches!(diagnostic, Diagnostic::RatingExceeded { .. })));
    }

    #[test]
    fn potentiometer_splits_voltage_at_wiper() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("pot", "potentiometer", &["n1", "gnd", "n2"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "pot", OHM, 1000.0);
        param(&mut circuit, "pot", "wiper_ratio", 0.5);
        let outcome = circuit.step(1e-6, 2);
        assert!(!outcome.failed);
        assert!((voltage(&circuit, "n2") - 5.0).abs() < 1e-6);
        param(&mut circuit, "pot", "wiper_ratio", 0.75);
        let outcome = circuit.step(1e-6, 2);
        assert!(!outcome.failed);
        // wiper voltage = v_a * (bottom / total) = 10 * 750 / 1000 = 7.5
        assert!((voltage(&circuit, "n2") - 7.5).abs() < 1e-6);
        param(&mut circuit, "pot", "wiper_ratio", 0.25);
        let outcome = circuit.step(1e-6, 2);
        assert!(!outcome.failed);
        assert!((voltage(&circuit, "n2") - 2.5).abs() < 1e-6);
    }

    #[test]
    fn spdt_switch_routes_current_to_selected_pole() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("sw", "switch_spdt", &["n1", "na", "nb"]),
                op_add("ra", "resistor", &["na", "gnd"]),
                op_add("rb", "resistor", &["nb", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "ra", OHM, 1000.0);
        param(&mut circuit, "rb", OHM, 1000.0);
        param(&mut circuit, "sw", "position", 0.0);
        let outcome = circuit.step(1e-6, 1);
        assert!(!outcome.failed);
        let va = circuit.measurement("ra", "current").unwrap();
        let vb = circuit.measurement("rb", "current").unwrap();
        assert!((va - 0.01).abs() < 1e-6);
        assert!((vb - 0.0).abs() < 1e-9);
        param(&mut circuit, "sw", "position", 1.0);
        let outcome = circuit.step(1e-6, 2);
        assert!(!outcome.failed);
        let va = circuit.measurement("ra", "current").unwrap();
        let vb = circuit.measurement("rb", "current").unwrap();
        assert!((va - 0.0).abs() < 1e-9);
        assert!((vb - 0.01).abs() < 1e-6);
    }

    #[test]
    fn dpdt_switch_keeps_pole_order_and_timed_make_before_break() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("gnd", "ground", &["gnd"]),
                op_add("va", "voltage_source", &["ca", "gnd"]),
                op_add("vb", "voltage_source", &["cb", "gnd"]),
                op_add("sw", "switch_dpdt", &["ca", "a1", "b1", "cb", "a2", "b2"]),
                op_add("ra1", "resistor", &["a1", "gnd"]),
                op_add("rb1", "resistor", &["b1", "gnd"]),
                op_add("ra2", "resistor", &["a2", "gnd"]),
                op_add("rb2", "resistor", &["b2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "va", VOLT, 10.0);
        param(&mut circuit, "vb", VOLT, 5.0);
        for id in ["ra1", "rb1", "ra2", "rb2"] {
            param(&mut circuit, id, OHM, 1000.0);
        }
        let result = circuit.step(1e-6, 1);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!((voltage(&circuit, "a1") - 10.0).abs() < 2e-5);
        assert!(voltage(&circuit, "b1").abs() < 1e-9);
        assert!((voltage(&circuit, "a2") - 5.0).abs() < 2e-5);
        assert!(voltage(&circuit, "b2").abs() < 1e-9);

        param(&mut circuit, "sw", "position", 1.0);
        let result = circuit.step(1e-6, 1);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!(voltage(&circuit, "a1").abs() < 1e-9);
        assert!((voltage(&circuit, "b1") - 10.0).abs() < 2e-5);
        assert!(voltage(&circuit, "a2").abs() < 1e-9);
        assert!((voltage(&circuit, "b2") - 5.0).abs() < 2e-5);

        param(&mut circuit, "sw", "make_before_break", 1.0);
        param(&mut circuit, "sw", "overlap_time_s", 3e-6);
        param(&mut circuit, "sw", "position", 0.0);
        circuit.settings.adaptive = false;
        let result = circuit.step(1e-6, 1);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!((voltage(&circuit, "a1") - 10.0).abs() < 2e-5);
        assert!((voltage(&circuit, "b1") - 10.0).abs() < 2e-5);
        assert!((voltage(&circuit, "a2") - 5.0).abs() < 2e-5);
        assert!((voltage(&circuit, "b2") - 5.0).abs() < 2e-5);
        assert!((circuit.state.elements["sw"].v4 - 2e-6).abs() < 1e-15);
        // Force an invalid stamp to verify retries cannot consume overlap time.
        circuit
            .elements
            .iter_mut()
            .find(|e| e.id == "sw")
            .unwrap()
            .params
            .insert("resistance_ohm".to_string(), -1.0);
        let saved_time = circuit.time_s();
        let result = circuit.step(1e-6, 1);
        assert!(result.failed);
        assert_eq!(circuit.time_s(), saved_time);
        assert!((circuit.state.elements["sw"].v4 - 2e-6).abs() < 1e-15);
        circuit
            .elements
            .iter_mut()
            .find(|e| e.id == "sw")
            .unwrap()
            .params
            .insert("resistance_ohm".to_string(), 1e-3);
        let result = circuit.step(1e-6, 5);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!((voltage(&circuit, "a1") - 10.0).abs() < 2e-5);
        assert!(voltage(&circuit, "b1").abs() < 1e-9);
        circuit.reset();
        let result = circuit.step(1e-6, 1);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!(voltage(&circuit, "b1").abs() < 1e-9);
        circuit.settings.max_dt_s = 1e-3;
        param(&mut circuit, "sw", "position", 1.0);
        let result = circuit.step(1e-3, 1);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!(
            (result.advanced_s - 3e-6).abs() < 1e-15,
            "overlap boundary must cap a large requested step"
        );
        let result = circuit.step(1e-3, 1);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!(voltage(&circuit, "a1").abs() < 1e-9);
        assert!((voltage(&circuit, "b1") - 10.0).abs() < 2e-5);
    }

    #[test]
    fn filtered_relay_pickup_and_dropout_match_exponential_threshold_timing() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("gnd", "ground", &["gnd"]),
                op_add("drive", "voltage_source", &["drive", "gnd"]),
                op_add("supply", "voltage_source", &["common", "gnd"]),
                op_add(
                    "relay",
                    "relay_spdt",
                    &["drive", "gnd", "common", "no", "nc"],
                ),
                op_add("no-load", "resistor", &["no", "gnd"]),
                op_add("nc-load", "resistor", &["nc", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "drive", VOLT, 12.0);
        param(&mut circuit, "supply", VOLT, 5.0);
        param(&mut circuit, "relay", "resistance_ohm", 100.0);
        // Coil settling is negligible compared with the reference's 1 ms filter.
        param(&mut circuit, "relay", "inductance_h", 1e-6);
        param(&mut circuit, "relay", "pickup_current_a", 0.05);
        param(&mut circuit, "relay", "dropout_current_a", 0.02);
        param(&mut circuit, "relay", "pickup_delay_s", 0.01);
        param(&mut circuit, "relay", "dropout_delay_s", 0.01);
        param(&mut circuit, "relay", "current_filter_s", 0.001);
        circuit.settings.adaptive = false;
        let dt = 5e-6;
        let mut pickup_time = None;
        for _ in 0..4000 {
            let result = circuit.step(dt, 1);
            assert!(!result.failed, "{:?}", result.diagnostics);
            if circuit.state.elements["relay"].g == 1.0 {
                pickup_time = Some(circuit.time_s());
                break;
            }
        }
        let expected_pickup = -0.001 * (1.0_f64 - 0.05 / 0.12).ln() + 0.01;
        assert!((pickup_time.unwrap() - expected_pickup).abs() <= 2.0 * dt);
        assert!(!circuit.step(dt, 10000).failed);
        param(&mut circuit, "drive", VOLT, 0.0);
        let dropout_start = circuit.time_s();
        let mut dropout_time = None;
        for _ in 0..4000 {
            let result = circuit.step(dt, 1);
            assert!(!result.failed, "{:?}", result.diagnostics);
            if circuit.state.elements["relay"].g == 0.0 {
                dropout_time = Some(circuit.time_s() - dropout_start);
                break;
            }
        }
        let expected_dropout = 0.001 * (0.12_f64 / 0.02).ln() + 0.01;
        assert!((dropout_time.unwrap() - expected_dropout).abs() <= 2.0 * dt);
    }

    #[test]
    fn relay_coil_pickup_dropout_hysteresis_pin_order_and_reset() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("gnd", "ground", &["gnd"]),
                op_add("coil_supply", "voltage_source", &["coil_drive", "gnd"]),
                op_add("contact_supply", "voltage_source", &["common", "gnd"]),
                op_add(
                    "relay",
                    "relay_spdt",
                    &["coil_drive", "gnd", "common", "no", "nc"],
                ),
                op_add("no_load", "resistor", &["no", "gnd"]),
                op_add("nc_load", "resistor", &["nc", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "coil_supply", VOLT, 12.0);
        param(&mut circuit, "contact_supply", VOLT, 5.0);
        param(&mut circuit, "relay", "resistance_ohm", 100.0);
        param(&mut circuit, "relay", "inductance_h", 0.1);
        param(&mut circuit, "relay", "pickup_current_a", 0.05);
        param(&mut circuit, "relay", "dropout_current_a", 0.02);
        param(&mut circuit, "relay", "pickup_delay_s", 0.01);
        param(&mut circuit, "relay", "current_filter_s", 0.001);
        param(&mut circuit, "relay", "contact_resistance_ohm", 0.01);
        param(&mut circuit, "no_load", OHM, 1000.0);
        param(&mut circuit, "nc_load", OHM, 1000.0);
        circuit.settings.adaptive = false;
        let result = circuit.step(5e-6, 1);
        assert!(!result.failed, "{:?}", result.diagnostics);
        let expected_average =
            (1.0 - (-result.advanced_s / 0.001).exp()) * circuit.state.elements["relay"].i.abs();
        assert!((circuit.state.elements["relay"].v3 - expected_average).abs() < 1e-14);
        let result = circuit.step(5e-6, 999);
        assert!(!result.failed, "{:?}", result.diagnostics);
        let current = circuit.measurement("relay", "current").unwrap();
        assert!(current > 0.05, "coil current {current}");
        assert_eq!(
            circuit.state.elements["relay"].g, 0.0,
            "pickup delay should hold contacts released"
        );
        assert!(voltage(&circuit, "no") < 0.1);
        assert!(voltage(&circuit, "nc") > 4.9);
        // A pending pickup must continue when current enters the hysteresis band.
        param(&mut circuit, "coil_supply", VOLT, 3.0);
        let result = circuit.step(5e-6, 1500);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert_eq!(
            circuit.state.elements["relay"].g, 1.0,
            "relay should pick up after its delay"
        );
        assert!(voltage(&circuit, "no") > 4.9);

        param(&mut circuit, "coil_supply", VOLT, 3.0);
        let result = circuit.step(5e-6, 1000);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!(circuit.state.elements["relay"].i > 0.02);
        assert_eq!(circuit.state.elements["relay"].g, 1.0);
        assert!(voltage(&circuit, "no") > 4.9);

        param(&mut circuit, "relay", "dropout_delay_s", 0.01);
        param(&mut circuit, "coil_supply", VOLT, 0.0);
        let result = circuit.step(5e-6, 1000);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!(circuit.state.elements["relay"].i.abs() < 0.02);
        assert_eq!(
            circuit.state.elements["relay"].g, 1.0,
            "dropout delay must retain energized contacts"
        );
        assert!(voltage(&circuit, "no") > 4.9);
        let result = circuit.step(5e-6, 1500);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!(circuit.state.elements["relay"].i.abs() < 0.02);
        assert_eq!(circuit.state.elements["relay"].g, 0.0);
        assert!(voltage(&circuit, "nc") > 4.9);
        circuit.reset();
        assert_eq!(
            circuit
                .state
                .elements
                .get("relay")
                .map(|state| state.v4)
                .unwrap_or(0.0),
            0.0
        );
        assert_eq!(
            circuit
                .state
                .elements
                .get("relay")
                .map(|state| state.v5)
                .unwrap_or(0.0),
            0.0
        );
        assert_eq!(
            circuit
                .state
                .elements
                .get("relay")
                .map(|state| state.g)
                .unwrap_or(0.0),
            0.0
        );
        let result = circuit.step(5e-6, 1000);
        assert!(!result.failed, "{:?}", result.diagnostics);
        let reset_current = circuit.state.elements["relay"].i;
        circuit.reset();
        let result = circuit.step(5e-6, 1000);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!((circuit.state.elements["relay"].i - reset_current).abs() < 1e-12);
        assert!(voltage(&circuit, "nc") > 4.9);
    }

    #[test]
    fn paired_relay_coil_drives_separate_spdt_contacts_by_identity() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("gnd", "ground", &["gnd"]),
                op_add("coil_supply", "voltage_source", &["drive", "gnd"]),
                op_add("contact_supply", "voltage_source", &["common", "gnd"]),
                op_add("coil", "relay_coil", &["drive", "gnd"]),
                op_add("contacts", "relay_contact", &["common", "no", "nc"]),
                op_add("no_load", "resistor", &["no", "gnd"]),
                op_add("nc_load", "resistor", &["nc", "gnd"]),
            ])
            .unwrap();
        circuit.set_relay_id("coil", "relay-a".into()).unwrap();
        circuit.set_relay_id("contacts", "relay-a".into()).unwrap();
        param(&mut circuit, "coil_supply", VOLT, 48.0);
        param(&mut circuit, "contact_supply", VOLT, 5.0);
        param(&mut circuit, "coil", "resistance_ohm", 1000.0);
        param(&mut circuit, "coil", "inductance_h", 0.1);
        param(&mut circuit, "coil", "pickup_current_a", 0.03);
        param(&mut circuit, "coil", "dropout_current_a", 0.01);
        param(&mut circuit, "contacts", OHM, 0.01);
        param(&mut circuit, "no_load", OHM, 1000.0);
        param(&mut circuit, "nc_load", OHM, 1000.0);
        assert!(circuit.diagnostics.is_empty(), "{:?}", circuit.diagnostics);
        let result = circuit.step(5e-6, 1000);
        assert!(!result.failed, "{:?}", result.diagnostics);
        assert!(circuit.state.elements["coil"].i > 0.03);
        assert_eq!(circuit.state.elements["coil"].g, 1.0);
        assert!(voltage(&circuit, "no") > 4.9);
        assert!(voltage(&circuit, "nc") < 0.1);
    }

    #[test]
    fn relay_pair_requires_one_coil_and_one_contact_with_shared_id() {
        let mut coil = Element::new(
            "coil".into(),
            "relay_coil".into(),
            vec!["a".into(), "b".into()],
        );
        coil.relay_id = Some("k1".into());
        let mut contact = Element::new(
            "contact".into(),
            "relay_contact".into(),
            vec!["c".into(), "no".into(), "nc".into()],
        );
        contact.relay_id = Some("k1".into());
        let mut circuit = Circuit::new();
        circuit.elements = vec![coil, contact];
        circuit.analyze();
        assert!(!circuit.diagnostics.iter().any(
            |d| matches!(d, Diagnostic::InvalidValue { parameter, .. } if parameter == "relay_pair")
        ));
        circuit.elements.pop();
        circuit.analyze();
        assert!(circuit.diagnostics.iter().any(
            |d| matches!(d, Diagnostic::InvalidValue { parameter, .. } if parameter == "relay_pair")
        ));
    }

    #[test]
    fn relay_hysteresis_edits_reject_invalid_order_without_mutating_state() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![op_add(
                "relay",
                "relay_spdt",
                &["ca", "cb", "com", "no", "nc"],
            )])
            .unwrap();
        assert!(circuit
            .set_parameter("relay", "dropout_current_a", 0.03)
            .is_err());
        assert_eq!(circuit.elements[0].params["dropout_current_a"], 0.01);
    }

    #[test]
    fn adaptive_dt_persists_across_step_calls() {
        let mut batched = divider();
        let mut separate = divider();
        for circuit in [&mut batched, &mut separate] {
            circuit.settings.max_dt_s = 1e-3;
        }
        batched.step(5e-6, 3);
        for _ in 0..3 {
            separate.step(5e-6, 1);
        }
        assert!((separate.current_dt() - batched.current_dt()).abs() < 1e-15);
        assert!((separate.current_dt() - 1e-5).abs() < 1e-15);
        separate.reset();
        assert!(!separate.started);
        assert_eq!(separate.current_dt(), DEFAULT_DT_S);
    }

    #[test]
    fn step_diagnostics_do_not_accumulate_across_calls() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
            ])
            .unwrap();
        for _ in 0..100 {
            circuit.step(5e-6, 1);
        }
        assert!(circuit.step_diagnostics.len() <= MAX_STEP_DIAGNOSTICS);
        assert!(
            circuit.all_diagnostics().len() <= MAX_STEP_DIAGNOSTICS + circuit.diagnostics.len()
        );
    }

    #[test]
    fn successful_step_clears_prior_step_diagnostics() {
        let mut circuit = diode_circuit();
        circuit.settings.max_iterations = 1;
        circuit.step(5e-6, 1);
        assert!(!circuit.step_diagnostics.is_empty());
        circuit.settings.max_iterations = 100;
        circuit.step(5e-6, 1);
        assert!(circuit.step_diagnostics.is_empty());
    }

    #[test]
    fn repeated_runs_are_deterministic() {
        let mut first = diode_circuit();
        let mut second = diode_circuit();
        first.step(5e-6, 20);
        second.step(5e-6, 20);
        assert_eq!(first.node_voltages(), second.node_voltages());
        assert_eq!(first.time_s(), second.time_s());
    }

    #[test]
    fn wires_merge_nodes() {
        let mut circuit = divider();
        circuit
            .apply_operations(vec![op_add("w1", "wire", &["n2", "n3"])])
            .unwrap();
        assert!(circuit.node_ids.contains(&"n2".to_string()));
        assert!(!circuit.node_ids.contains(&"n3".to_string()));
        let wire = circuit.elements.iter().find(|e| e.id == "w1").unwrap();
        assert_eq!(wire.nodes, vec!["n2", "n2"]);
        circuit.step(5e-6, 1);
        assert!((voltage(&circuit, "n2") - 5.0).abs() < 1e-9);
    }

    #[test]
    fn switch_conducts_only_when_closed() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("sw1", "switch", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        param(&mut circuit, "sw1", "resistance_ohm", 1e-3);
        circuit.set_parameter("sw1", "closed", 0.0).unwrap();
        assert!(!circuit.step(5e-6, 5).failed);
        let open_current = circuit.measurement("r1", "current").unwrap();
        assert!(open_current.abs() < 1e-9);
        assert!((voltage(&circuit, "n2") - 10.0).abs() < 1e-9);
        circuit.set_parameter("sw1", "closed", 1.0).unwrap();
        assert!(!circuit.step(5e-6, 5).failed);
        let closed_current = circuit.measurement("r1", "current").unwrap();
        assert!(closed_current > 0.0);
        assert!((voltage(&circuit, "n2")).abs() < 0.01);
    }

    #[test]
    fn voltage_controlled_spst_switches_with_hysteresis_and_finite_off_resistance() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("control", "voltage_source", &["ctrl", "gnd"]),
                op_add("drive", "voltage_source", &["src", "gnd"]),
                op_add("series", "resistor", &["src", "out"]),
                op_add("sw", "analog_switch_spst", &["ctrl", "gnd", "out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "control", VOLT, 3.0);
        param(&mut circuit, "drive", VOLT, 5.0);
        param(&mut circuit, "series", OHM, 1000.0);
        param(&mut circuit, "sw", "on_resistance_ohm", 10.0);
        param(&mut circuit, "sw", "off_resistance_ohm", 1e9);
        assert!(!circuit.step(1e-6, 8).failed);
        assert_eq!(circuit.state.elements["sw"].v5, 1.0);
        assert!(voltage(&circuit, "out") < 0.1);

        param(&mut circuit, "control", VOLT, 1.5);
        assert!(!circuit.step(1e-6, 8).failed);
        assert_eq!(circuit.state.elements["sw"].v5, 1.0);
        param(&mut circuit, "control", VOLT, 0.5);
        assert!(!circuit.step(1e-6, 8).failed);
        assert_eq!(circuit.state.elements["sw"].v5, 0.0);
        assert!(voltage(&circuit, "out") > 4.9);
    }

    #[test]
    fn voltage_controlled_spdt_routes_to_selected_throw() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("control", "voltage_source", &["ctrl", "gnd"]),
                op_add("drive", "voltage_source", &["src", "gnd"]),
                op_add("series", "resistor", &["src", "common"]),
                op_add(
                    "sw",
                    "analog_switch_spdt",
                    &["ctrl", "gnd", "common", "a", "b"],
                ),
                op_add("load_a", "resistor", &["a", "gnd"]),
                op_add("load_b", "resistor", &["b", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "control", VOLT, 0.0);
        param(&mut circuit, "drive", VOLT, 5.0);
        param(&mut circuit, "series", OHM, 1000.0);
        param(&mut circuit, "load_a", OHM, 1000.0);
        param(&mut circuit, "load_b", OHM, 1000.0);
        assert!(!circuit.step(1e-6, 8).failed);
        assert!(voltage(&circuit, "a") > 2.4);
        assert!(voltage(&circuit, "b") < 0.01);

        param(&mut circuit, "control", VOLT, 3.0);
        assert!(!circuit.step(1e-6, 8).failed);
        assert!(voltage(&circuit, "b") > 2.4);
        assert!(voltage(&circuit, "a") < 0.01);
    }

    #[test]
    fn analog_mux_selects_each_input_and_retains_selection_inside_hysteresis_band() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("control", "voltage_source", &["ctrl", "gnd"]),
                op_add("source_a", "voltage_source", &["input_a", "gnd"]),
                op_add("source_b", "voltage_source", &["input_b", "gnd"]),
                op_add(
                    "mux",
                    "analog_mux_2to1",
                    &["ctrl", "gnd", "input_a", "input_b", "out"],
                ),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "control", VOLT, 0.0);
        param(&mut circuit, "source_a", VOLT, 2.0);
        param(&mut circuit, "source_b", VOLT, 4.0);
        param(&mut circuit, "load", OHM, 1000.0);
        param(&mut circuit, "mux", "on_resistance_ohm", 10.0);
        assert!(!circuit.step(1e-6, 8).failed);
        assert!((voltage(&circuit, "out") - 2.0).abs() < 0.03);
        assert_eq!(circuit.state.elements["mux"].v5, 0.0);

        param(&mut circuit, "control", VOLT, 3.0);
        assert!(!circuit.step(1e-6, 8).failed);
        assert!((voltage(&circuit, "out") - 4.0).abs() < 0.05);
        assert_eq!(circuit.state.elements["mux"].v5, 1.0);
        param(&mut circuit, "control", VOLT, 1.5);
        assert!(!circuit.step(1e-6, 8).failed);
        assert_eq!(circuit.state.elements["mux"].v5, 1.0);
        param(&mut circuit, "control", VOLT, 0.5);
        assert!(!circuit.step(1e-6, 8).failed);
        assert_eq!(circuit.state.elements["mux"].v5, 0.0);
        assert!((voltage(&circuit, "out") - 2.0).abs() < 0.03);
    }

    #[test]
    fn single_ended_analog_mux_selects_both_inputs_from_one_control_pin() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("select", "voltage_source", &["sel", "gnd"]),
                op_add("source0", "voltage_source", &["input0", "gnd"]),
                op_add("source1", "voltage_source", &["input1", "gnd"]),
                op_add(
                    "mux",
                    "analog_mux_2to1_single_ended",
                    &["input0", "input1", "sel", "out"],
                ),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "select", VOLT, 0.0);
        param(&mut circuit, "source0", VOLT, 1.0);
        param(&mut circuit, "source1", VOLT, 5.0);
        param(&mut circuit, "load", OHM, 1000.0);
        param(&mut circuit, "mux", "on_resistance_ohm", 10.0);
        assert!(!circuit.step(1e-6, 8).failed);
        assert_eq!(circuit.state.elements["mux"].v5, 0.0);
        assert!((voltage(&circuit, "out") - 1.0).abs() < 0.03);

        param(&mut circuit, "select", VOLT, 3.0);
        assert!(!circuit.step(1e-6, 8).failed);
        assert_eq!(circuit.state.elements["mux"].v5, 1.0);
        assert!((voltage(&circuit, "out") - 5.0).abs() < 0.05);
    }

    #[test]
    fn analog_mux_4to1_selects_all_four_inputs_with_binary_select_order() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("sel0", "voltage_source", &["s0", "gnd"]),
                op_add("sel1", "voltage_source", &["s1", "gnd"]),
                op_add("src0", "voltage_source", &["i0", "gnd"]),
                op_add("src1", "voltage_source", &["i1", "gnd"]),
                op_add("src2", "voltage_source", &["i2", "gnd"]),
                op_add("src3", "voltage_source", &["i3", "gnd"]),
                op_add(
                    "mux",
                    "analog_mux_4to1",
                    &["i0", "i1", "i2", "i3", "s0", "s1", "out"],
                ),
                op_add("load", "resistor", &["out", "gnd"]),
            ])
            .unwrap();
        for (id, value) in [("src0", 1.0), ("src1", 2.0), ("src2", 3.0), ("src3", 4.0)] {
            param(&mut circuit, id, VOLT, value);
        }
        param(&mut circuit, "load", OHM, 1000.0);
        param(&mut circuit, "mux", "on_resistance_ohm", 10.0);
        param(&mut circuit, "sel0", VOLT, 0.0);
        param(&mut circuit, "sel1", VOLT, 0.0);
        assert!(!circuit.step(1e-6, 8).failed);
        assert_eq!(circuit.state.elements["mux"].v5, 0.0);
        assert!((voltage(&circuit, "out") - 1.0).abs() < 0.03);

        for (s0, s1, index) in [(3.0, 0.0, 1.0), (0.0, 3.0, 2.0), (3.0, 3.0, 3.0)] {
            param(&mut circuit, "sel0", VOLT, s0);
            param(&mut circuit, "sel1", VOLT, s1);
            assert!(!circuit.step(1e-6, 8).failed);
            assert_eq!(circuit.state.elements["mux"].v5, index);
            assert!((voltage(&circuit, "out") - (index + 1.0)).abs() < 0.05);
        }
    }

    #[test]
    fn analog_mux_8to1_selects_all_eight_inputs_with_three_binary_bits() {
        let mut circuit = Circuit::new();
        let mut operations = vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("sel0", "voltage_source", &["s0", "gnd"]),
            op_add("sel1", "voltage_source", &["s1", "gnd"]),
            op_add("sel2", "voltage_source", &["s2", "gnd"]),
        ];
        for input in 0..8 {
            operations.push(op_add(
                &format!("src{input}"),
                "voltage_source",
                &[&format!("i{input}"), "gnd"],
            ));
        }
        let mux_nodes: Vec<_> = (0..8)
            .map(|input| format!("i{input}"))
            .chain(["s0".into(), "s1".into(), "s2".into(), "out".into()])
            .collect();
        let mux_refs: Vec<_> = mux_nodes.iter().map(String::as_str).collect();
        operations.push(op_add("mux", "analog_mux_8to1", &mux_refs));
        operations.push(op_add("load", "resistor", &["out", "gnd"]));
        circuit.apply_operations(operations).unwrap();

        for input in 0..8 {
            param(
                &mut circuit,
                &format!("src{input}"),
                VOLT,
                (input + 1) as f64,
            );
        }
        param(&mut circuit, "load", OHM, 1000.0);
        param(&mut circuit, "mux", "on_resistance_ohm", 10.0);
        for index in 0..8 {
            for bit in 0..3 {
                param(
                    &mut circuit,
                    &format!("sel{bit}"),
                    VOLT,
                    if index & (1 << bit) != 0 { 3.0 } else { 0.0 },
                );
            }
            assert!(!circuit.step(1e-6, 8).failed);
            assert_eq!(circuit.state.elements["mux"].v5, index as f64);
            assert!((voltage(&circuit, "out") - (index + 1) as f64).abs() < 0.08);
        }
    }

    #[test]
    fn analog_mux_16to1_selects_all_inputs_across_four_select_bits() {
        let mut circuit = Circuit::new();
        let mut operations = vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("sel0", "voltage_source", &["s0", "gnd"]),
            op_add("sel1", "voltage_source", &["s1", "gnd"]),
            op_add("sel2", "voltage_source", &["s2", "gnd"]),
            op_add("sel3", "voltage_source", &["s3", "gnd"]),
        ];
        for input in 0..16 {
            operations.push(op_add(
                &format!("src{input}"),
                "voltage_source",
                &[&format!("i{input}"), "gnd"],
            ));
        }
        let mux_nodes: Vec<_> = (0..16)
            .map(|input| format!("i{input}"))
            .chain((0..4).map(|bit| format!("s{bit}")))
            .chain(["out".into()])
            .collect();
        let mux_refs: Vec<_> = mux_nodes.iter().map(String::as_str).collect();
        operations.push(op_add("mux", "analog_mux_16to1", &mux_refs));
        operations.push(op_add("load", "resistor", &["out", "gnd"]));
        circuit.apply_operations(operations).unwrap();
        for input in 0..16 {
            param(
                &mut circuit,
                &format!("src{input}"),
                VOLT,
                (input + 1) as f64,
            );
        }
        param(&mut circuit, "load", OHM, 1000.0);
        param(&mut circuit, "mux", "on_resistance_ohm", 10.0);
        for index in 0..16 {
            for bit in 0..4 {
                param(
                    &mut circuit,
                    &format!("sel{bit}"),
                    VOLT,
                    if index & (1 << bit) != 0 { 3.0 } else { 0.0 },
                );
            }
            assert!(!circuit.step(1e-6, 8).failed);
            assert_eq!(circuit.state.elements["mux"].v5, index as f64);
            assert!((voltage(&circuit, "out") - (index + 1) as f64).abs() < 0.2);
        }
    }

    #[test]
    fn analog_mux_32to1_selects_all_inputs_across_five_select_bits() {
        let mut circuit = Circuit::new();
        let mut operations = vec![op_add("ground", "ground", &["gnd"])];
        for bit in 0..5 {
            operations.push(op_add(
                &format!("sel{bit}"),
                "voltage_source",
                &[&format!("s{bit}"), "gnd"],
            ));
        }
        for input in 0..32 {
            operations.push(op_add(
                &format!("src{input}"),
                "voltage_source",
                &[&format!("i{input}"), "gnd"],
            ));
        }
        let mux_nodes: Vec<_> = (0..32)
            .map(|input| format!("i{input}"))
            .chain((0..5).map(|bit| format!("s{bit}")))
            .chain(["out".into()])
            .collect();
        let mux_refs: Vec<_> = mux_nodes.iter().map(String::as_str).collect();
        operations.push(op_add("mux", "analog_mux_32to1", &mux_refs));
        operations.push(op_add("load", "resistor", &["out", "gnd"]));
        circuit.apply_operations(operations).unwrap();
        for input in 0..32 {
            param(
                &mut circuit,
                &format!("src{input}"),
                VOLT,
                (input + 1) as f64,
            );
        }
        param(&mut circuit, "load", OHM, 1000.0);
        param(&mut circuit, "mux", "on_resistance_ohm", 10.0);
        for index in 0..32 {
            for bit in 0..5 {
                param(
                    &mut circuit,
                    &format!("sel{bit}"),
                    VOLT,
                    if index & (1 << bit) != 0 { 3.0 } else { 0.0 },
                );
            }
            assert!(!circuit.step(1e-6, 8).failed);
            assert_eq!(circuit.state.elements["mux"].v5, index as f64);
            assert!((voltage(&circuit, "out") - (index + 1) as f64).abs() < 0.5);
        }
    }

    #[test]
    fn analog_mux_64to1_decodes_all_six_bit_select_values() {
        let mut previous = 0;
        for expected in 0..64 {
            let controls: Vec<_> = (0..6)
                .map(|bit| if expected & (1 << bit) != 0 { 3.0 } else { 0.0 })
                .collect();
            let selected = analog_mux_selected_input(&controls, previous, 2.0, 0.8);
            assert_eq!(selected, expected);
            previous = selected;
        }
    }

    #[test]
    fn analog_mux_64to1_solves_representative_low_middle_and_high_inputs() {
        let mut circuit = Circuit::new();
        let mut operations = vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("rail", "voltage_source", &["top", "gnd"]),
        ];
        for segment in 0..65 {
            let a = if segment == 0 {
                "top".to_string()
            } else {
                format!("l{segment}")
            };
            let b = if segment == 64 {
                "gnd".to_string()
            } else {
                format!("l{}", segment + 1)
            };
            operations.push(op_add(&format!("ladder{segment}"), "resistor", &[&a, &b]));
        }
        for bit in 0..6 {
            operations.push(op_add(
                &format!("sel{bit}"),
                "voltage_source",
                &[&format!("s{bit}"), "gnd"],
            ));
        }
        let mux_nodes: Vec<_> = (0..64)
            .map(|input| format!("l{}", input + 1))
            .chain((0..6).map(|bit| format!("s{bit}")))
            .chain(["out".into()])
            .collect();
        let mux_refs: Vec<_> = mux_nodes.iter().map(String::as_str).collect();
        operations.push(op_add("mux", "analog_mux_64to1", &mux_refs));
        operations.push(op_add("load", "resistor", &["out", "gnd"]));
        circuit.apply_operations(operations).unwrap();
        param(&mut circuit, "rail", VOLT, 65.0);
        param(&mut circuit, "load", OHM, 1e12);
        param(&mut circuit, "mux", "on_resistance_ohm", 10.0);
        param(&mut circuit, "mux", "off_resistance_ohm", 1e18);
        for index in [0, 1, 7, 8, 15, 16, 31, 32, 47, 48, 63] {
            for bit in 0..6 {
                param(
                    &mut circuit,
                    &format!("sel{bit}"),
                    VOLT,
                    if index & (1 << bit) != 0 { 3.0 } else { 0.0 },
                );
            }
            assert!(!circuit.step(1e-6, 1).failed);
            assert_eq!(circuit.state.elements["mux"].v5, index as f64);
            assert!((voltage(&circuit, "out") - (64 - index) as f64).abs() < 0.1);
        }
    }

    #[test]
    fn reset_releases_momentary_switch_and_preserves_latching_switch() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("button", "switch", &["n1", "gnd"]),
                op_add("latch", "switch", &["n2", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "button", "momentary", 1.0);
        param(&mut circuit, "button", "closed", 1.0);
        param(&mut circuit, "latch", "closed", 1.0);
        circuit.reset();
        assert_eq!(circuit.elements[0].params["closed"], 0.0);
        assert_eq!(circuit.elements[1].params["closed"], 1.0);
        circuit.reset();
        assert_eq!(circuit.elements[0].params["closed"], 0.0);
    }

    #[test]
    fn switch_toggle_rejects_invalid_binary_value() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("sw1", "switch", &["n1", "gnd"]),
            ])
            .unwrap();
        assert!(matches!(
            circuit.set_parameter("sw1", "closed", 0.5),
            Err(Diagnostic::InvalidValue { .. })
        ));
    }

    #[test]
    fn bjt_converges_and_scales_with_beta() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n1", "gnd"]),
                op_add("r1", "resistor", &["n1", "n2"]),
                op_add("r2", "resistor", &["n1", "n3"]),
                op_add("q1", "bjt", &["n2", "n3", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        param(&mut circuit, "r1", OHM, 1000000.0);
        param(&mut circuit, "r2", OHM, 1000.0);
        param(&mut circuit, "q1", "beta", 100.0);
        param(&mut circuit, "q1", "is_a", 1e-12);
        let outcome = circuit.step(5e-6, 100);
        assert!(
            !outcome.failed,
            "bjt step must converge: {:?}",
            outcome.diagnostics
        );
        let base_voltage = voltage(&circuit, "n2");
        let collector_voltage = voltage(&circuit, "n3");
        assert!(base_voltage > 0.4 && base_voltage < 0.8);
        let ic = circuit.measurement("q1", "current").unwrap();
        assert!(ic > 0.0);
        let base_current = (10.0 - base_voltage) / 1_000_000.0;
        let gain = ic / base_current;
        assert!(gain > 90.0 && gain < 110.0, "active gain {gain}");
        assert!(collector_voltage > 0.0 && collector_voltage < 10.0);
    }

    #[test]
    fn bjt_cutoff_has_only_reverse_junction_leakage() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("vcc", "voltage_source", &["vcc", "gnd"]),
                op_add("rc", "resistor", &["vcc", "c"]),
                op_add("rb", "resistor", &["b", "gnd"]),
                op_add("q1", "bjt", &["b", "c", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "vcc", VOLT, 5.0);
        param(&mut circuit, "rc", OHM, 10_000.0);
        param(&mut circuit, "rb", OHM, 1_000.0);
        param(&mut circuit, "q1", IS, 1e-12);
        let outcome = circuit.step(5e-6, 100);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        let leakage = circuit.measurement("q1", "current").unwrap();
        assert!(leakage > 0.0 && leakage < 1e-10, "cutoff current {leakage}");
        assert!(voltage(&circuit, "c") > 4.999);
    }

    #[test]
    fn bjt_saturation_clamps_collector_to_base_emitter_region() {
        let mut circuit = common_emitter_bjt(false, 10_000.0, 1_000.0);
        let outcome = circuit.step(5e-6, 100);
        assert!(
            !outcome.failed,
            "bjt saturation failed: {:?}",
            outcome.diagnostics
        );
        let base = voltage(&circuit, "b");
        let collector = voltage(&circuit, "c");
        let collector_current = circuit.measurement("q1", "current").unwrap();
        let load_current = (10.0 - collector) / 1_000.0;
        assert!(collector < base, "collector {collector}, base {base}");
        assert!(collector_current > 0.008 && collector_current <= load_current + 1e-6);
        assert!((collector_current - load_current).abs() < 1e-5);
    }

    #[test]
    fn bjt_pnp_is_the_polarity_mirror_of_npn() {
        let mut npn = common_emitter_bjt(false, 1_000_000.0, 1_000.0);
        let mut pnp = common_emitter_bjt(true, 1_000_000.0, 1_000.0);
        let npn_outcome = npn.step(5e-6, 100);
        let pnp_outcome = pnp.step(5e-6, 100);
        assert!(!npn_outcome.failed, "NPN: {:?}", npn_outcome.diagnostics);
        assert!(!pnp_outcome.failed, "PNP: {:?}", pnp_outcome.diagnostics);
        for (npn_node, pnp_node) in [("b", "b"), ("c", "c")] {
            let npn_voltage = voltage(&npn, npn_node);
            let pnp_voltage = voltage(&pnp, pnp_node);
            assert!((npn_voltage - (10.0 - pnp_voltage)).abs() < 1e-6);
        }
        let npn_current = npn.measurement("q1", "current").unwrap();
        let pnp_current = pnp.measurement("q1", "current").unwrap();
        assert!((npn_current - pnp_current).abs() < 1e-9);
    }

    #[test]
    fn jfet_reaches_idss_at_zero_gate_bias_and_pinches_off() {
        let make_circuit = |gate_voltage| {
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("ground", "ground", &["gnd"]),
                    op_add("vcc", "voltage_source", &["vcc", "gnd"]),
                    op_add("rg", "resistor", &["vcc", "d"]),
                    op_add("vg", "voltage_source", &["g", "gnd"]),
                    op_add("j1", "jfet", &["g", "gnd", "d"]),
                ])
                .unwrap();
            param(&mut circuit, "vcc", VOLT, 20.0);
            param(&mut circuit, "rg", OHM, 1000.0);
            param(&mut circuit, "vg", VOLT, gate_voltage);
            param(&mut circuit, "j1", "idss_a", 0.01);
            param(&mut circuit, "j1", "pinch_off_v", 4.0);
            circuit
        };
        let mut conducting = make_circuit(0.0);
        let outcome = conducting.step(5e-6, 100);
        assert!(
            !outcome.failed,
            "JFET IDSS solve: {:?}",
            outcome.diagnostics
        );
        let ids = conducting.measurement("j1", "current").unwrap();
        assert!(
            (ids - 0.01).abs() < 2e-5,
            "IDSS={ids}, state={:?}, nodes={:?}",
            conducting.state.elements.get("j1"),
            conducting.node_voltages()
        );
        assert!(voltage(&conducting, "d") > 9.9);

        let mut cutoff = make_circuit(-5.0);
        let outcome = cutoff.step(5e-6, 100);
        assert!(
            !outcome.failed,
            "JFET cutoff solve: {:?}",
            outcome.diagnostics
        );
        let cutoff_current = cutoff.measurement("j1", "current").unwrap();
        assert!(cutoff_current >= 0.0 && cutoff_current < 2e-7);
        assert!(voltage(&cutoff, "d") > 9.99);
    }

    #[test]
    fn jfet_p_channel_is_the_voltage_polarity_mirror() {
        let biased_jfet = |p_channel: f64| {
            let polarity = if p_channel == 0.0 { 1.0 } else { -1.0 };
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("ground", "ground", &["gnd"]),
                    op_add("vg", "voltage_source", &["g", "gnd"]),
                    op_add("vd", "voltage_source", &["d", "gnd"]),
                    op_add("j1", "jfet", &["g", "gnd", "d"]),
                ])
                .unwrap();
            param(&mut circuit, "vg", VOLT, -polarity);
            param(&mut circuit, "vd", VOLT, 2.0 * polarity);
            param(&mut circuit, "j1", "idss_a", 0.01);
            param(&mut circuit, "j1", "pinch_off_v", 4.0);
            param(&mut circuit, "j1", "p_channel", p_channel);
            let outcome = circuit.step(5e-6, 100);
            assert!(
                !outcome.failed,
                "JFET polarity solve: {:?}",
                outcome.diagnostics
            );
            circuit
        };
        let n_channel = biased_jfet(0.0);
        let p_channel = biased_jfet(1.0);
        for node in ["g", "d"] {
            assert!(
                (voltage(&n_channel, node) + voltage(&p_channel, node)).abs() < 1e-9,
                "polarity mismatch at {node}"
            );
        }
        let n_current = n_channel.measurement("j1", "current").unwrap();
        let p_current = p_channel.measurement("j1", "current").unwrap();
        assert!(
            (n_current - 0.005).abs() < 1e-8,
            "linear-region ID={n_current}"
        );
        assert!((n_current - p_current).abs() < 1e-9);
    }

    fn triode_test_circuit(grid_voltage: f64) -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("supply", "voltage_source", &["supply", "gnd"]),
                op_add("feed", "resistor", &["supply", "plate"]),
                op_add("grid_drive", "voltage_source", &["grid", "gnd"]),
                op_add("tube", "triode", &["grid", "plate", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "supply", VOLT, 100.0);
        param(&mut circuit, "feed", OHM, 10000.0);
        param(&mut circuit, "grid_drive", VOLT, grid_voltage);
        param(&mut circuit, "tube", "amplification_factor", 20.0);
        param(&mut circuit, "tube", "perveance_a_per_v_3_2", 2e-5);
        circuit
    }

    #[test]
    fn triode_cuts_off_and_grid_voltage_controls_plate_current() {
        let (off_current, off_gp, off_gg) = Circuit::triode_current(100.0, -6.0, 20.0, 2e-5);
        assert_eq!((off_current, off_gp, off_gg), (0.0, 0.0, 0.0));

        let mut cutoff = triode_test_circuit(-6.0);
        assert!(!cutoff.step(5e-6, 1).failed);
        assert!(cutoff.measurement("tube", "current").unwrap().abs() < 1e-12);
        assert!(voltage(&cutoff, "plate") > 99.99);

        let mut conducting = triode_test_circuit(-2.0);
        assert!(!conducting.step(5e-6, 100).failed);
        let active_current = conducting.measurement("tube", "current").unwrap();
        assert!(active_current > 2e-3, "{active_current}");
        assert!(voltage(&conducting, "plate") < 80.0);
        param(&mut conducting, "grid_drive", VOLT, -2.5);
        assert!(!conducting.step(5e-6, 1).failed);
        let less_grid_current = conducting.measurement("tube", "current").unwrap();
        assert!(less_grid_current > 0.0 && less_grid_current < active_current);
    }

    fn unijunction_test_circuit(emitter_supply: f64) -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("base_supply", "voltage_source", &["b2", "gnd"]),
                op_add("emitter_supply", "voltage_source", &["es", "gnd"]),
                op_add("feed", "resistor", &["es", "emitter"]),
                op_add("ujt", "unijunction", &["emitter", "gnd", "b2"]),
            ])
            .unwrap();
        param(&mut circuit, "base_supply", VOLT, 10.0);
        param(&mut circuit, "emitter_supply", VOLT, emitter_supply);
        param(&mut circuit, "feed", OHM, 1000.0);
        param(&mut circuit, "ujt", "intrinsic_standoff_ratio", 0.6);
        param(&mut circuit, "ujt", "peak_voltage_offset_v", 0.6);
        param(&mut circuit, "ujt", "valley_voltage_v", 1.5);
        param(&mut circuit, "ujt", "valley_current_a", 1e-3);
        param(&mut circuit, "ujt", "on_resistance_ohm", 100.0);
        circuit
    }

    #[test]
    fn unijunction_blocks_triggers_into_valley_region_and_drops_below_valley_current() {
        let mut blocked = unijunction_test_circuit(5.0);
        assert!(!blocked.step(5e-6, 1).failed);
        assert!(!blocked
            .state
            .elements
            .get("ujt")
            .is_some_and(|s| s.unijunction_latched));
        assert!(voltage(&blocked, "emitter") > 4.9);

        let mut fired = unijunction_test_circuit(8.0);
        let outcome = fired.step(5e-6, 100);
        assert!(!outcome.failed, "{:?}", outcome.diagnostics);
        assert!(fired.state.elements.get("ujt").unwrap().unijunction_latched);
        assert!(fired.measurement("ujt", "current").unwrap() > 5e-3);
        assert!((1.5..3.0).contains(&voltage(&fired, "emitter")));
        param(&mut fired, "emitter_supply", VOLT, 1.6);
        assert!(!fired.step(5e-6, 1).failed);
        assert!(!fired.state.elements.get("ujt").unwrap().unijunction_latched);
    }

    fn triac_test_circuit(supply_voltage: f64, gate_voltage: f64) -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("supply", "voltage_source", &["supply", "gnd"]),
                op_add("feed", "resistor", &["supply", "mt2"]),
                op_add("gate_drive", "voltage_source", &["gate", "gnd"]),
                op_add("triac", "triac", &["gnd", "mt2", "gate"]),
            ])
            .unwrap();
        param(&mut circuit, "supply", VOLT, supply_voltage);
        param(&mut circuit, "feed", OHM, 100.0);
        param(&mut circuit, "gate_drive", VOLT, gate_voltage);
        param(&mut circuit, "triac", "gate_trigger_current_a", 1e-3);
        param(&mut circuit, "triac", "gate_forward_voltage_v", 0.6);
        param(&mut circuit, "triac", "gate_resistance_ohm", 100.0);
        param(&mut circuit, "triac", "holding_current_a", 5e-3);
        param(&mut circuit, "triac", "on_voltage_v", 1.0);
        param(&mut circuit, "triac", "on_resistance_ohm", 1.0);
        circuit
    }

    #[test]
    fn triac_gate_triggers_both_main_polarities_and_holds_after_gate_removed() {
        for polarity in [1.0, -1.0] {
            let mut circuit = triac_test_circuit(5.0 * polarity, 1.0);
            let outcome = circuit.step(5e-6, 100);
            assert!(
                !outcome.failed,
                "polarity {polarity}: {:?}",
                outcome.diagnostics
            );
            let state = circuit.state.elements.get("triac").unwrap();
            assert!(state.triac_latched, "state {state:?}");
            assert_eq!(state.triac_polarity, polarity);
            assert!(circuit.measurement("triac", "current").unwrap().abs() > 0.02);
            param(&mut circuit, "gate_drive", VOLT, 0.0);
            assert!(!circuit.step(5e-6, 1).failed);
            assert!(circuit.state.elements.get("triac").unwrap().triac_latched);
            param(&mut circuit, "supply", VOLT, 0.5 * polarity);
            assert!(!circuit.step(5e-6, 1).failed);
            assert!(!circuit.state.elements.get("triac").unwrap().triac_latched);
            param(&mut circuit, "supply", VOLT, 5.0 * polarity);
            param(&mut circuit, "gate_drive", VOLT, 1.0);
            assert!(!circuit.step(5e-6, 1).failed);
            assert!(circuit.state.elements.get("triac").unwrap().triac_latched);
            circuit.reset();
            assert!(!circuit
                .state
                .elements
                .get("triac")
                .is_some_and(|s| s.triac_latched));
        }
    }

    fn diac_test_circuit(supply_voltage: f64) -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("supply", "voltage_source", &["supply", "gnd"]),
                op_add("feed", "resistor", &["supply", "a1"]),
                op_add("diac", "diac", &["a1", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "supply", VOLT, supply_voltage);
        param(&mut circuit, "feed", OHM, 1000.0);
        param(&mut circuit, "diac", "breakover_voltage_v", 30.0);
        param(&mut circuit, "diac", "on_voltage_v", 1.0);
        param(&mut circuit, "diac", "on_resistance_ohm", 10.0);
        param(&mut circuit, "diac", "holding_current_a", 5e-3);
        circuit
    }

    #[test]
    fn diac_blocks_below_breakover_and_fires_symmetrically() {
        let mut blocked = diac_test_circuit(20.0);
        let blocked_outcome = blocked.step(5e-6, 100);
        assert!(!blocked_outcome.failed, "{:?}", blocked_outcome.diagnostics);
        assert!(!blocked
            .state
            .elements
            .get("diac")
            .is_some_and(|s| s.diac_latched));
        assert!(voltage(&blocked, "a1") > 19.9);

        for polarity in [1.0, -1.0] {
            let mut fired = diac_test_circuit(40.0 * polarity);
            let outcome = fired.step(5e-6, 100);
            assert!(
                !outcome.failed,
                "DIAC polarity {polarity}: {:?}",
                outcome.diagnostics
            );
            let state = fired.state.elements.get("diac").unwrap();
            assert!(state.diac_latched, "state {state:?}");
            assert_eq!(state.diac_polarity, polarity);
            assert!(fired.measurement("diac", "current").unwrap().abs() > 0.02);
            assert!(voltage(&fired, "a1").abs() < 3.0);
            param(&mut fired, "supply", VOLT, 0.5 * polarity);
            let dropout = fired.step(5e-6, 1);
            assert!(!dropout.failed, "dropout: {:?}", dropout.diagnostics);
            assert!(!fired
                .state
                .elements
                .get("diac")
                .is_some_and(|s| s.diac_latched));
        }
    }

    fn scr_test_circuit(gate_voltage: f64, supply_voltage: f64) -> Circuit {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("supply", "voltage_source", &["supply", "gnd"]),
                op_add("feed", "resistor", &["supply", "anode"]),
                op_add("gate_drive", "voltage_source", &["gate", "gnd"]),
                op_add("scr", "scr", &["anode", "gnd", "gate"]),
            ])
            .unwrap();
        param(&mut circuit, "supply", VOLT, supply_voltage);
        param(&mut circuit, "feed", OHM, 100.0);
        param(&mut circuit, "gate_drive", VOLT, gate_voltage);
        circuit
    }

    fn scr_is_latched(circuit: &Circuit) -> bool {
        circuit
            .state
            .elements
            .get("scr")
            .is_some_and(|state| state.scr_latched)
    }

    #[test]
    fn scr_blocks_forward_current_without_gate_drive() {
        let mut circuit = scr_test_circuit(0.0, 5.0);
        assert!(!circuit.step(5e-6, 1).failed);
        assert!(!scr_is_latched(&circuit));
        assert!(circuit.measurement("scr", "current").unwrap().abs() < 1e-8);
        assert!(circuit.measurement("scr", "voltage").unwrap() > 4.9);
    }

    #[test]
    fn scr_gate_trigger_picks_up_and_latches_after_gate_is_removed() {
        let mut circuit = scr_test_circuit(1.0, 5.0);
        assert!(!circuit.step(5e-6, 1).failed);
        assert!(scr_is_latched(&circuit));
        let picked_up_current = circuit.measurement("scr", "current").unwrap();
        assert!(picked_up_current > 0.02, "{picked_up_current}");

        param(&mut circuit, "gate_drive", VOLT, 0.0);
        assert!(!circuit.step(5e-6, 1).failed);
        assert!(scr_is_latched(&circuit));
        assert!(circuit.measurement("scr", "current").unwrap() > 0.02);
    }

    #[test]
    fn scr_does_not_latch_when_gate_trigger_cannot_reach_holding_current() {
        let mut circuit = scr_test_circuit(1.0, 1.05);
        assert!(!circuit.step(5e-6, 1).failed);
        assert!(
            !scr_is_latched(&circuit),
            "state {:?}, current {}",
            circuit.state.elements.get("scr"),
            circuit.measurement("scr", "current").unwrap()
        );
        param(&mut circuit, "supply", VOLT, 5.0);
        assert!(!circuit.step(5e-6, 1).failed);
        assert!(scr_is_latched(&circuit));
    }

    #[test]
    fn scr_drops_out_below_holding_current() {
        let mut circuit = scr_test_circuit(1.0, 5.0);
        assert!(!circuit.step(5e-6, 1).failed);
        assert!(scr_is_latched(&circuit));
        param(&mut circuit, "gate_drive", VOLT, 0.0);
        param(&mut circuit, "supply", VOLT, 1.05);
        assert!(!circuit.step(5e-6, 1).failed);
        assert!(!scr_is_latched(&circuit));
        assert!(circuit.measurement("scr", "current").unwrap().abs() < 1e-7);
    }

    #[test]
    fn scr_reset_clears_latch_and_repeats_trigger_deterministically() {
        let mut circuit = scr_test_circuit(1.0, 5.0);
        assert!(!circuit.step(5e-6, 1).failed);
        let first = circuit.measurement("scr", "current").unwrap();
        assert!(scr_is_latched(&circuit));
        circuit.reset();
        assert!(!scr_is_latched(&circuit));
        assert!(!circuit.step(5e-6, 1).failed);
        assert!(scr_is_latched(&circuit));
        let repeated = circuit.measurement("scr", "current").unwrap();
        assert!((first - repeated).abs() < 1e-12);
    }

    #[test]
    fn scr_rejected_attempt_does_not_commit_latch() {
        let mut circuit = scr_test_circuit(1.0, 5.0);
        circuit.settings.max_iterations = 1;
        let outcome = circuit.step(5e-6, 1);
        assert!(outcome.failed);
        assert!(!scr_is_latched(&circuit));
        assert_eq!(circuit.time_s(), 0.0);
    }

    #[test]
    fn darlington_has_composite_gain_and_two_junction_be_drop() {
        let biased_device = |kind| {
            let mut circuit = Circuit::new();
            circuit
                .apply_operations(vec![
                    op_add("ground", "ground", &["gnd"]),
                    op_add("vcc", "voltage_source", &["vcc", "gnd"]),
                    op_add("rc", "resistor", &["vcc", "c"]),
                    op_add("rb", "resistor", &["vcc", "b"]),
                    op_add("q1", kind, &["b", "c", "gnd"]),
                ])
                .unwrap();
            param(&mut circuit, "vcc", VOLT, 10.0);
            param(&mut circuit, "rc", OHM, 1000.0);
            param(&mut circuit, "rb", OHM, 1_000_000.0);
            param(&mut circuit, "q1", "beta", 1000.0);
            let outcome = circuit.step(5e-6, 100);
            assert!(!outcome.failed, "{kind} solve: {:?}", outcome.diagnostics);
            circuit
        };
        let circuit = biased_device("darlington");
        let bjt = biased_device("bjt");
        let base = voltage(&circuit, "b");
        assert!(
            (0.9..1.5).contains(&base),
            "two-junction base voltage {base}"
        );
        assert!(base > voltage(&bjt, "b") + 0.4);
        let collector_current = circuit.measurement("q1", "current").unwrap();
        let base_current = (10.0 - base) / 1_000_000.0;
        let gain = collector_current / base_current;
        assert!((800.0..1200.0).contains(&gain), "composite gain {gain}");
        assert!(voltage(&circuit, "c") > 0.0);
    }

    #[test]
    fn darlington_saturation_clamps_collector_and_remains_finite() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("vcc", "voltage_source", &["vcc", "gnd"]),
                op_add("rc", "resistor", &["vcc", "c"]),
                op_add("rb", "resistor", &["vcc", "b"]),
                op_add("q1", "darlington", &["b", "c", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "vcc", VOLT, 10.0);
        param(&mut circuit, "rc", OHM, 1000.0);
        param(&mut circuit, "rb", OHM, 10_000.0);
        let outcome = circuit.step(5e-6, 100);
        assert!(
            !outcome.failed,
            "Darlington saturation: {:?}",
            outcome.diagnostics
        );
        let collector = voltage(&circuit, "c");
        let base = voltage(&circuit, "b");
        let current = circuit.measurement("q1", "current").unwrap();
        assert!(collector < base, "collector={collector}, base={base}");
        assert!(current.is_finite() && current > 0.008 && current <= 0.0101);
    }

    #[test]
    fn mosfet_linear_region_matches_analytic_ids() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("vg", "voltage_source", &["ng", "gnd"]),
                op_add("vd", "voltage_source", &["nd", "gnd"]),
                op_add("m1", "mosfet", &["ng", "gnd", "nd"]),
            ])
            .unwrap();
        param(&mut circuit, "vg", VOLT, 5.0);
        param(&mut circuit, "vd", VOLT, 3.0);
        param(&mut circuit, "m1", "vt", 1.5);
        param(&mut circuit, "m1", "beta", 0.02);
        let outcome = circuit.step(5e-6, 50);
        assert!(
            !outcome.failed,
            "mosfet step must converge: {:?}",
            outcome.diagnostics
        );
        let vds = voltage(&circuit, "nd") - voltage(&circuit, "gnd");
        let vgs = voltage(&circuit, "ng") - voltage(&circuit, "gnd");
        // linear region: ids = beta * ((vgs - vt) * vds - vds^2 / 2)
        let expected = 0.02 * ((5.0 - 1.5) * 3.0 - 3.0 * 3.0 / 2.0);
        assert!((vds - 3.0).abs() < 1e-9);
        assert!((vgs - 5.0).abs() < 1e-9);
        let ids = circuit.measurement("m1", "current").unwrap();
        assert!(
            (ids - expected).abs() < 0.005,
            "ids={ids}, expected={expected}"
        );
    }

    #[test]
    fn mosfet_body_diode_clamps_nmos_and_pmos_loads() {
        let mut nmos = Circuit::new();
        nmos.apply_operations(vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("v1", "voltage_source", &["ns", "gnd"]),
            op_add("r1", "resistor", &["nd", "gnd"]),
            op_add("m1", "mosfet", &["gnd", "ns", "nd"]),
        ])
        .unwrap();
        param(&mut nmos, "v1", VOLT, 5.0);
        param(&mut nmos, "r1", OHM, 1000.0);
        param(&mut nmos, "m1", "body_diode", 1.0);
        let outcome = nmos.step(5e-6, 50);
        assert!(
            !outcome.failed,
            "NMOS body diode must converge: {:?}",
            outcome.diagnostics
        );
        let nmos_drain = voltage(&nmos, "nd");
        assert!((0.3..0.8).contains(&(5.0 - nmos_drain)));

        let mut pmos = Circuit::new();
        pmos.apply_operations(vec![
            op_add("ground", "ground", &["gnd"]),
            op_add("v1", "voltage_source", &["ns", "gnd"]),
            op_add("r1", "resistor", &["nd", "gnd"]),
            op_add("m1", "mosfet", &["ns", "ns", "nd"]),
        ])
        .unwrap();
        param(&mut pmos, "v1", VOLT, 5.0);
        param(&mut pmos, "r1", OHM, 1000.0);
        param(&mut pmos, "m1", "pnp", 1.0);
        param(&mut pmos, "m1", "body_diode", 1.0);
        let outcome = pmos.step(5e-6, 50);
        assert!(
            !outcome.failed,
            "PMOS body diode must converge: {:?}",
            outcome.diagnostics
        );
        let pmos_drain = voltage(&pmos, "nd");
        assert!((0.3..0.8).contains(&(5.0 - pmos_drain)));
    }

    #[test]
    fn mosfet_body_diodes_default_off_for_three_terminal_devices() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["ns", "gnd"]),
                op_add("r1", "resistor", &["nd", "gnd"]),
                op_add("m1", "mosfet", &["gnd", "ns", "nd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 5.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        let outcome = circuit.step(5e-6, 50);
        assert!(
            !outcome.failed,
            "legacy MOSFET without body diodes must converge: {:?}",
            outcome.diagnostics
        );
        assert!(voltage(&circuit, "nd").abs() < 1e-3);
    }

    #[test]
    fn mosfet_rating_exceedances_are_nonfatal_warnings() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("vds", "voltage_source", &["n60", "gnd"]),
                op_add("vg", "voltage_source", &["ng", "gnd"]),
                op_add("r1", "resistor", &["n60", "nd"]),
                op_add("m1", "mosfet", &["ng", "gnd", "nd"]),
            ])
            .unwrap();
        param(&mut circuit, "vds", VOLT, 12.0);
        param(&mut circuit, "vg", VOLT, 10.0);
        param(&mut circuit, "r1", OHM, 5.0);
        param(&mut circuit, "m1", "vt", 2.0);
        param(&mut circuit, "m1", "beta", 0.025);
        param(&mut circuit, "m1", "body_diode", 1.0);
        param(&mut circuit, "m1", "max_vds_v", 5.0);
        param(&mut circuit, "m1", "max_id_a", 0.2);

        let outcome = circuit.step(5e-6, 1);
        assert!(
            !outcome.failed,
            "rating warnings must not stop simulation: {:?}",
            outcome.diagnostics
        );
        assert!(circuit.closed_loop());
        let diagnostics = circuit.all_diagnostics();
        assert!(diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            Diagnostic::RatingExceeded {
                parameter,
                value,
                limit,
                ..
            } if parameter == "max_vds_v" && value > limit
        )));
        assert!(diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            Diagnostic::RatingExceeded {
                parameter,
                value,
                limit,
                ..
            } if parameter == "max_id_a" && value > limit
        )));
        assert!(matches!(
            circuit.set_parameter("m1", "max_id_a", -1.0),
            Err(Diagnostic::InvalidValue { .. })
        ));
    }

    #[test]
    fn mosfet_body_terminal_controls_diode_mapping() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["ns", "gnd"]),
                op_add("r1", "resistor", &["nd", "gnd"]),
                op_add("m1", "mosfet_body", &["gnd", "ns", "nd", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 5.0);
        param(&mut circuit, "r1", OHM, 1000.0);
        let outcome = circuit.step(5e-6, 50);
        assert!(
            !outcome.failed,
            "explicit-body MOSFET must converge: {:?}",
            outcome.diagnostics
        );
        assert!(voltage(&circuit, "nd").abs() < 1e-3);
    }

    #[test]
    fn vactrol_transfer_matches_documented_checkpoints() {
        let element = Element::new(
            "v".to_string(),
            "vactrol".to_string(),
            vec![
                "a".to_string(),
                "b".to_string(),
                "c".to_string(),
                "d".to_string(),
            ],
        );
        let resistance = |current| 1.0 / Circuit::vactrol_target_conductance(&element, current);
        assert!((resistance(0.0) - 10e6).abs() < 1.0);
        assert!((resistance(1e-3) - 30e3).abs() < 1.0);
        assert!((resistance(10e-3) - 4.75e3).abs() < 100.0);
        assert!((resistance(40e-3) - 1.57e3).abs() < 30.0);
        assert!(resistance(100.0) >= 1.5e3);
        assert!(resistance(-1.0) >= 10e6 - 1.0);
    }

    #[test]
    fn vactrol_conductance_update_is_exact_and_bounded() {
        let element = Element::new(
            "v".to_string(),
            "vactrol".to_string(),
            vec![
                "a".to_string(),
                "b".to_string(),
                "c".to_string(),
                "d".to_string(),
            ],
        );
        let from = 1e-7;
        let to = 1e-4;
        let on = element.params.get("turn_on_s").copied().unwrap();
        let advanced = Circuit::vactrol_advance_conductance(&element, from, to, on);
        let expected = from + (to - from) * (1.0 - (-1.0_f64).exp());
        assert!((advanced - expected).abs() < 1e-12);
        assert!(Circuit::vactrol_advance_conductance(&element, from, to, 10.0) <= to);
        assert!(Circuit::vactrol_advance_conductance(&element, to, from, 10.0) >= from);
    }

    #[test]
    fn mosfet_state_stores_gate_voltage() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("vg", "voltage_source", &["ng", "gnd"]),
                op_add("vd", "voltage_source", &["nd", "gnd"]),
                op_add("m1", "mosfet", &["ng", "gnd", "nd"]),
            ])
            .unwrap();
        param(&mut circuit, "vg", VOLT, 5.0);
        param(&mut circuit, "vd", VOLT, 3.0);
        param(&mut circuit, "m1", "vt", 1.5);
        param(&mut circuit, "m1", "beta", 0.02);
        circuit.step(5e-6, 1);
        let stored = circuit.state.elements.get("m1").unwrap().v;
        assert!(
            (stored - 5.0).abs() < 1e-9,
            "state.v must hold gate voltage, got {stored}"
        );
    }

    #[test]
    fn unsupported_kind_is_rejected_at_add_time() {
        let mut circuit = Circuit::new();
        let outcome = circuit.apply_operations(vec![op_add("bad", "vacuum_tube", &["n1", "n2"])]);
        assert!(matches!(
            outcome,
            Err(Diagnostic::InvalidValue { parameter, .. }) if parameter == "kind"
        ));
    }

    #[test]
    #[ignore = "benchmark harness; run with --ignored --nocapture"]
    fn benchmark_divider_chain() {
        let mut circuit = Circuit::new();
        circuit
            .apply_operations(vec![
                op_add("ground", "ground", &["gnd"]),
                op_add("v1", "voltage_source", &["n0", "gnd"]),
            ])
            .unwrap();
        param(&mut circuit, "v1", VOLT, 10.0);
        for i in 0..40 {
            let id = format!("r{i}");
            circuit
                .apply_operations(vec![op_add(
                    &id,
                    "resistor",
                    &[&format!("n{i}"), &format!("n{}", i + 1)],
                )])
                .unwrap();
            param(&mut circuit, &id, OHM, 1000.0);
        }
        circuit
            .apply_operations(vec![op_add("rlast", "resistor", &["n40", "gnd"])])
            .unwrap();
        param(&mut circuit, "rlast", OHM, 1000.0);

        let started = std::time::Instant::now();
        let outcome = circuit.step(5e-6, 1000);
        println!(
            "40-resistor chain, 1000 steps: {:?} (failed={})",
            started.elapsed(),
            outcome.failed
        );
        assert!(!outcome.failed);
    }
}
