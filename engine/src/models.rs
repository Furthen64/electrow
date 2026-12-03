//! Model registry: single source of truth for supported element kinds.
//!
//! The registry feeds validation, parameter defaults and the metadata the UI
//! editor uses. Solver behavior lives in `solver.rs`; keep this module free of
//! numeric logic so the same metadata can be reused by docs/tooling.

pub struct ParamSpec {
    pub key: &'static str,
    pub default: f64,
    pub positive: bool,
    pub binary: bool,
    pub description: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
}

pub struct ModelSpec {
    pub kind: &'static str,
    pub label: &'static str,
    pub terminals: &'static [&'static str],
    pub nonlinear: bool,
    pub description: &'static str,
    pub params: &'static [ParamSpec],
}

static POTENTIOMETER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "resistance_ohm",
        default: 1000.0,
        positive: true,
        binary: false,
        description: "Total resistance (ohms)",
        label: "Resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "wiper_ratio",
        default: 0.5,
        positive: false,
        binary: false,
        description: "Wiper position in [0, 1]: 0 = at terminal a, 1 = at terminal b",
        label: "Wiper position",
        unit: "1",
    },
];

static SPDT_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "position",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0.0 = common connected to pole_a, 1.0 = pole_b",
        label: "Position",
        unit: "1",
    },
    ParamSpec {
        key: "resistance_ohm",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Resistance when engaged (ohms)",
        label: "Resistance",
        unit: "ohm",
    },
];

static SWITCH_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "closed",
        default: 1.0,
        positive: false,
        binary: true,
        description: "1.0 = closed, 0.0 = open",
        label: "Closed",
        unit: "1",
    },
    ParamSpec {
        key: "resistance_ohm",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Resistance when closed (ohms)",
        label: "Resistance",
        unit: "ohm",
    },
];

static BJT_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "beta",
        default: 100.0,
        positive: true,
        binary: false,
        description: "DC current gain",
        label: "Current gain (β)",
        unit: "1",
    },
    ParamSpec {
        key: "is_a",
        default: 1e-12,
        positive: true,
        binary: false,
        description: "Base-emitter saturation current (A)",
        label: "Saturation current",
        unit: "A",
    },
    ParamSpec {
        key: "emission",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Emission coefficient (dimensionless)",
        label: "Emission coefficient",
        unit: "1",
    },
    ParamSpec {
        key: "pnp",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0.0 = NPN, 1.0 = PNP",
        label: "PNP variant",
        unit: "1",
    },
];

static MOSFET_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "pnp",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0.0 = NMOS, 1.0 = PMOS",
        label: "PNP variant",
        unit: "1",
    },
    ParamSpec {
        key: "vt",
        default: 1.5,
        positive: false,
        binary: false,
        description: "Threshold voltage (V)",
        label: "Threshold voltage",
        unit: "V",
    },
    ParamSpec {
        key: "beta",
        default: 0.02,
        positive: true,
        binary: false,
        description: "Transconductance scale (A/V²)",
        label: "Transconductance scale",
        unit: "A/V²",
    },
    ParamSpec {
        key: "body_diode",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Simulate body diodes (0 = no, 1 = yes)",
        label: "Body diodes",
        unit: "1",
    },
    ParamSpec {
        key: "max_vds_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Absolute drain-source voltage rating (0 = unspecified)",
        label: "Maximum VDS",
        unit: "V",
    },
    ParamSpec {
        key: "max_id_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Absolute drain-current rating (0 = unspecified)",
        label: "Maximum drain current",
        unit: "A",
    },
];

static MOSFET_BODY_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "pnp",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0.0 = NMOS, 1.0 = PMOS",
        label: "PNP variant",
        unit: "1",
    },
    ParamSpec {
        key: "vt",
        default: 1.5,
        positive: false,
        binary: false,
        description: "Threshold voltage (V)",
        label: "Threshold voltage",
        unit: "V",
    },
    ParamSpec {
        key: "beta",
        default: 0.02,
        positive: true,
        binary: false,
        description: "Transconductance scale (A/V²)",
        label: "Transconductance scale",
        unit: "A/V²",
    },
    ParamSpec {
        key: "body_diode",
        default: 1.0,
        positive: false,
        binary: true,
        description: "Simulate body diodes (0 = no, 1 = yes)",
        label: "Body diodes",
        unit: "1",
    },
    ParamSpec {
        key: "max_vds_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Absolute drain-source voltage rating (0 = unspecified)",
        label: "Maximum VDS",
        unit: "V",
    },
    ParamSpec {
        key: "max_id_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Absolute drain-current rating (0 = unspecified)",
        label: "Maximum drain current",
        unit: "A",
    },
];

static RESISTOR_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "resistance_ohm",
    default: 1000.0,
    positive: true,
    binary: false,
    description: "Resistance (ohms)",
    label: "Resistance",
    unit: "ohm",
}];

static SINE_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "amplitude_v",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Amplitude (V)",
        label: "Amplitude",
        unit: "V",
    },
    ParamSpec {
        key: "frequency_hz",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Frequency (Hz)",
        label: "Frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "bias_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "DC offset (V)",
        label: "Bias",
        unit: "V",
    },
    ParamSpec {
        key: "phase_rad",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Phase offset (radians)",
        label: "Phase",
        unit: "rad",
    },
];

static SQUARE_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "amplitude_v",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Amplitude (V)",
        label: "Amplitude",
        unit: "V",
    },
    ParamSpec {
        key: "frequency_hz",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Frequency (Hz)",
        label: "Frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "bias_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "DC offset (V)",
        label: "Bias",
        unit: "V",
    },
    ParamSpec {
        key: "phase_rad",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Phase offset (radians)",
        label: "Phase",
        unit: "rad",
    },
    ParamSpec {
        key: "duty_cycle",
        default: 0.5,
        positive: true,
        binary: false,
        description: "High fraction of the period (0, 1]",
        label: "Duty cycle",
        unit: "1",
    },
];

static TRIANGLE_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "amplitude_v",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Amplitude (V)",
        label: "Amplitude",
        unit: "V",
    },
    ParamSpec {
        key: "frequency_hz",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Frequency (Hz)",
        label: "Frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "bias_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "DC offset (V)",
        label: "Bias",
        unit: "V",
    },
    ParamSpec {
        key: "phase_rad",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Phase offset (radians)",
        label: "Phase",
        unit: "rad",
    },
];

static SAWTOOTH_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "amplitude_v",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Amplitude (V)",
        label: "Amplitude",
        unit: "V",
    },
    ParamSpec {
        key: "frequency_hz",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Frequency (Hz)",
        label: "Frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "bias_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "DC offset (V)",
        label: "Bias",
        unit: "V",
    },
    ParamSpec {
        key: "phase_rad",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Phase offset (radians)",
        label: "Phase",
        unit: "rad",
    },
];

static PULSE_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "amplitude_v",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Amplitude (V)",
        label: "Amplitude",
        unit: "V",
    },
    ParamSpec {
        key: "frequency_hz",
        default: 1000.0,
        positive: true,
        binary: false,
        description: "Frequency (Hz)",
        label: "Frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "bias_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "DC offset (V)",
        label: "Bias",
        unit: "V",
    },
    ParamSpec {
        key: "phase_rad",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Phase offset (radians)",
        label: "Phase",
        unit: "rad",
    },
    ParamSpec {
        key: "pulse_width_s",
        default: 1e-4,
        positive: true,
        binary: false,
        description: "High-time width (s)",
        label: "Pulse width",
        unit: "s",
    },
];

static VOLTAGE_SOURCE_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "voltage_v",
    default: 5.0,
    positive: false,
    binary: false,
    description: "Voltage (V)",
    label: "Voltage",
    unit: "V",
}];

static CURRENT_SOURCE_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "current_a",
    default: 1e-3,
    positive: false,
    binary: false,
    description: "Current (A)",
    label: "Current",
    unit: "A",
}];

static CAPACITOR_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "capacitance_f",
        default: 1e-6,
        positive: true,
        binary: false,
        description: "Capacitance (F)",
        label: "Capacitance",
        unit: "F",
    },
    ParamSpec {
        key: "initial_voltage_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Initial capacitor voltage (V) applied on reset and load",
        label: "Initial voltage",
        unit: "V",
    },
];

static INDUCTOR_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "inductance_h",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Inductance (H)",
        label: "Inductance",
        unit: "H",
    },
    ParamSpec {
        key: "initial_current_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Initial inductor current (A) applied on reset and load",
        label: "Initial current",
        unit: "A",
    },
];

static VACTROL_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "dark_resistance_ohm",
        default: 10e6,
        positive: true,
        binary: false,
        description: "LED-off cell resistance (ohms)",
        label: "Dark resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "resistance_at_1ma_ohm",
        default: 30e3,
        positive: true,
        binary: false,
        description: "Cell resistance at 1 mA LED current (ohms)",
        label: "Resistance at 1 mA",
        unit: "ohm",
    },
    ParamSpec {
        key: "response_exponent",
        default: 0.8,
        positive: true,
        binary: false,
        description: "Power-law exponent of the LED/cell transfer curve",
        label: "Response exponent",
        unit: "1",
    },
    ParamSpec {
        key: "minimum_resistance_ohm",
        default: 1.5e3,
        positive: true,
        binary: false,
        description: "Clamped minimum cell resistance (ohms)",
        label: "Minimum resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "turn_on_s",
        default: 2.5e-3,
        positive: true,
        binary: false,
        description: "Conductance rise time constant (s)",
        label: "Turn-on time constant",
        unit: "s",
    },
    ParamSpec {
        key: "turn_off_s",
        default: 8.403422185645153e-3,
        positive: true,
        binary: false,
        description: "Conductance decay time constant (s)",
        label: "Turn-off time constant",
        unit: "s",
    },
];

static DIODE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "is_a",
        default: 1e-12,
        positive: true,
        binary: false,
        description: "Saturation current (A)",
        label: "Saturation current",
        unit: "A",
    },
    ParamSpec {
        key: "emission",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Emission coefficient (dimensionless)",
        label: "Emission coefficient",
        unit: "1",
    },
];

static LED_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "is_a",
        default: 93.2e-12,
        positive: true,
        binary: false,
        description: "Saturation current (A)",
        label: "Saturation current",
        unit: "A",
    },
    ParamSpec {
        key: "emission",
        default: 3.73,
        positive: true,
        binary: false,
        description: "Emission coefficient (dimensionless)",
        label: "Emission coefficient",
        unit: "1",
    },
];

static ZENER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "is_a",
        default: 1.7143528192808883e-7,
        positive: true,
        binary: false,
        description: "Saturation current (A)",
        label: "Saturation current",
        unit: "A",
    },
    ParamSpec {
        key: "emission",
        default: 2.0,
        positive: true,
        binary: false,
        description: "Emission coefficient (dimensionless)",
        label: "Emission coefficient",
        unit: "1",
    },
    ParamSpec {
        key: "breakdown_v",
        default: 5.6,
        positive: true,
        binary: false,
        description: "Reverse breakdown voltage (V)",
        label: "Breakdown voltage",
        unit: "V",
    },
];

#[derive(Clone, Copy)]
pub struct PresetSpec {
    pub name: &'static str,
    pub params: &'static [(&'static str, f64)],
}

pub static DIODE_PRESETS: &[PresetSpec] = &[
    PresetSpec {
        name: "default",
        params: &[("is_a", 1.7143528192808883e-7), ("emission", 2.0)],
    },
    PresetSpec {
        name: "spice-default",
        params: &[("is_a", 1e-14), ("emission", 1.0)],
    },
    PresetSpec {
        name: "1N5711",
        params: &[("is_a", 315e-9), ("emission", 2.03)],
    },
    PresetSpec {
        name: "1N4004",
        params: &[("is_a", 18.8e-9), ("emission", 2.0)],
    },
];

pub static LED_PRESETS: &[PresetSpec] = &[
    PresetSpec {
        name: "default-led",
        params: &[("is_a", 93.2e-12), ("emission", 3.73)],
    },
    PresetSpec {
        name: "old-default-led",
        params: &[("is_a", 2.2349907006671927e-18), ("emission", 2.0)],
    },
    PresetSpec {
        name: "default-optocoupler-led",
        params: &[("is_a", 1.714e-7), ("emission", 4.077)],
    },
];

pub static ZENER_PRESETS: &[PresetSpec] = &[PresetSpec {
    name: "default-zener",
    params: &[
        ("is_a", 1.7143528192808883e-7),
        ("emission", 2.0),
        ("breakdown_v", 5.6),
    ],
}];

pub static MOSFET_PRESETS: &[PresetSpec] = &[
    PresetSpec {
        name: "small-nmos-50v-200ma",
        params: &[
            ("pnp", 0.0),
            ("vt", 2.0),
            ("beta", 0.025),
            ("body_diode", 1.0),
            ("max_vds_v", 50.0),
            ("max_id_a", 0.2),
        ],
    },
    PresetSpec {
        name: "power-nmos-50v-5a",
        params: &[
            ("pnp", 0.0),
            ("vt", 2.0),
            ("beta", 2.5),
            ("body_diode", 1.0),
            ("max_vds_v", 50.0),
            ("max_id_a", 5.0),
        ],
    },
];

pub fn presets_for(kind: &str) -> &'static [PresetSpec] {
    match kind {
        "diode" => DIODE_PRESETS,
        "led" => LED_PRESETS,
        "zener" => ZENER_PRESETS,
        "mosfet" | "mosfet_body" => MOSFET_PRESETS,
        _ => &[],
    }
}

pub fn preset_by_name(kind: &str, name: &str) -> Option<&'static PresetSpec> {
    presets_for(kind).iter().find(|preset| preset.name == name)
}

pub static MODELS: &[ModelSpec] = &[
    ModelSpec {
        kind: "wire",
        label: "Wire",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal wire",
        params: &[],
    },
    ModelSpec {
        kind: "ground",
        label: "Ground",
        terminals: &["gnd"],
        nonlinear: false,
        description: "Ground reference",
        params: &[],
    },
    ModelSpec {
        kind: "resistor",
        label: "Resistor",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal resistor",
        params: RESISTOR_PARAMS,
    },
    ModelSpec {
        kind: "voltage_source",
        label: "Voltage source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal independent voltage source",
        params: VOLTAGE_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "sine_source",
        label: "Sine voltage source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal independent sine voltage source",
        params: SINE_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "square_source",
        label: "Square voltage source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal independent square voltage source",
        params: SQUARE_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "triangle_source",
        label: "Triangle voltage source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal independent triangle voltage source",
        params: TRIANGLE_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "sawtooth_source",
        label: "Sawtooth voltage source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal independent sawtooth voltage source",
        params: SAWTOOTH_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "pulse_source",
        label: "Pulse voltage source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal independent pulse voltage source",
        params: PULSE_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "current_source",
        label: "Current source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal independent current source",
        params: CURRENT_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "capacitor",
        label: "Capacitor",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal capacitor (trapezoidal)",
        params: CAPACITOR_PARAMS,
    },
    ModelSpec {
        kind: "inductor",
        label: "Inductor",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal inductor (trapezoidal)",
        params: INDUCTOR_PARAMS,
    },
    ModelSpec {
        kind: "diode",
        label: "Diode",
        terminals: &["anode", "cathode"],
        nonlinear: true,
        description: "Ideal diode (Shockley, forward-only)",
        params: DIODE_PARAMS,
    },
    ModelSpec {
        kind: "led",
        label: "LED",
        terminals: &["anode", "cathode"],
        nonlinear: true,
        description: "Light-emitting diode (Shockley) with current-driven display",
        params: LED_PARAMS,
    },
    ModelSpec {
        kind: "zener",
        label: "Zener diode",
        terminals: &["anode", "cathode"],
        nonlinear: true,
        description: "Diode with reverse breakdown based on breakdown voltage",
        params: ZENER_PARAMS,
    },
    ModelSpec {
        kind: "vactrol",
        label: "Vactrol",
        terminals: &["led_anode", "led_cathode", "cell_a", "cell_b"],
        nonlinear: true,
        description: "Four-terminal resistive optocoupler with first-order cell conductance",
        params: VACTROL_PARAMS,
    },
    ModelSpec {
        kind: "potentiometer",
        label: "Potentiometer",
        terminals: &["a", "b", "wiper"],
        nonlinear: false,
        description: "Three-terminal voltage divider with a wiper",
        params: POTENTIOMETER_PARAMS,
    },
    ModelSpec {
        kind: "switch_spdt",
        label: "SPDT switch",
        terminals: &["common", "pole_a", "pole_b"],
        nonlinear: false,
        description: "Single-pole double-throw switch (changeover)",
        params: SPDT_PARAMS,
    },
    ModelSpec {
        kind: "switch",
        label: "Switch (SPST)",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal switch (closed = small resistance, open = no connection)",
        params: SWITCH_PARAMS,
    },
    ModelSpec {
        kind: "bjt",
        label: "BJT",
        terminals: &["base", "collector", "emitter"],
        nonlinear: true,
        description: "Simplified BJT: Shockley BE + beta-controlled collector current",
        params: BJT_PARAMS,
    },
    ModelSpec {
        kind: "mosfet",
        label: "MOSFET",
        terminals: &["gate", "source", "drain"],
        nonlinear: true,
        description: "Simplified MOSFET: square-law (off/linear/saturation) with optional body diodes tied to the source (NMOS) or drain (PMOS)",
        params: MOSFET_PARAMS,
    },
    ModelSpec {
        kind: "mosfet_body",
        label: "MOSFET (bulk)",
        terminals: &["gate", "source", "drain", "body"],
        nonlinear: true,
        description: "Square-law MOSFET with body diodes and an explicit bulk terminal",
        params: MOSFET_BODY_PARAMS,
    },
];

pub fn model_spec(kind: &str) -> Option<&'static ModelSpec> {
    MODELS.iter().find(|spec| spec.kind == kind)
}

pub fn supported_kinds() -> Vec<&'static str> {
    MODELS.iter().map(|spec| spec.kind).collect()
}

impl ModelSpec {
    pub fn param(&self, key: &str) -> Option<&'static ParamSpec> {
        self.params.iter().find(|param| param.key == key)
    }

    pub fn default_params(&self) -> std::collections::HashMap<String, f64> {
        self.params
            .iter()
            .map(|param| (param.key.to_string(), param.default))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_covers_supported_kinds() {
        for kind in [
            "wire",
            "ground",
            "resistor",
            "voltage_source",
            "current_source",
            "capacitor",
            "inductor",
            "diode",
            "led",
            "zener",
            "switch",
            "bjt",
            "mosfet",
            "vactrol",
        ] {
            assert!(model_spec(kind).is_some(), "missing {kind}");
        }
    }

    #[test]
    fn unsupported_kind_returns_none() {
        assert!(model_spec("vacuum_tube").is_none());
    }

    #[test]
    fn every_param_has_a_default() {
        for spec in MODELS {
            for param in spec.params {
                assert!(param.default.is_finite());
            }
        }
    }

    #[test]
    fn mosfet_variant_presets_fit_model_parameters() {
        let presets = presets_for("mosfet");
        assert_eq!(presets.len(), 2);
        for preset in presets {
            for (key, value) in preset.params {
                let spec = param_spec("mosfet", key).expect("preset parameter must exist");
                assert_eq!(
                    check_param_value(spec, *value),
                    None,
                    "invalid {} in {}",
                    key,
                    preset.name
                );
            }
        }
        assert_eq!(
            preset_by_name("mosfet", "small-nmos-50v-200ma")
                .unwrap()
                .params
                .iter()
                .find(|(key, _)| *key == "max_id_a")
                .unwrap()
                .1,
            0.2
        );
        assert_eq!(
            preset_by_name("mosfet", "power-nmos-50v-5a")
                .unwrap()
                .params
                .iter()
                .find(|(key, _)| *key == "max_id_a")
                .unwrap()
                .1,
            5.0
        );
    }
}

pub fn check_param_value(spec: &ParamSpec, value: f64) -> Option<&'static str> {
    if !value.is_finite() {
        return Some("must be finite");
    }
    if spec.binary && value != 0.0 && value != 1.0 {
        return Some("must be 0.0 or 1.0");
    }
    if spec.positive && value <= 0.0 {
        return Some("must be positive");
    }
    if matches!(spec.key, "max_vds_v" | "max_id_a") && value < 0.0 {
        return Some("must be non-negative");
    }
    None
}

pub fn param_spec(kind: &str, key: &str) -> Option<&'static ParamSpec> {
    model_spec(kind)?.param(key)
}

pub fn metadata_json() -> crate::json::Value {
    use crate::json::Value;
    let models: Vec<Value> = MODELS
        .iter()
        .map(|spec| {
            let params: Vec<Value> = spec
                .params
                .iter()
                .map(|param| {
                    Value::Object(vec![
                        ("key".to_string(), Value::String(param.key.to_string())),
                        ("label".to_string(), Value::String(param.label.to_string())),
                        ("unit".to_string(), Value::String(param.unit.to_string())),
                        ("default".to_string(), Value::Number(param.default)),
                        ("positive".to_string(), Value::Bool(param.positive)),
                        ("binary".to_string(), Value::Bool(param.binary)),
                        (
                            "description".to_string(),
                            Value::String(param.description.to_string()),
                        ),
                    ])
                })
                .collect();
            let presets: Vec<Value> = presets_for(spec.kind)
                .iter()
                .map(|preset| {
                    Value::Object(vec![
                        ("name".to_string(), Value::String(preset.name.to_string())),
                        (
                            "params".to_string(),
                            Value::Object(
                                preset
                                    .params
                                    .iter()
                                    .map(|(key, value)| (key.to_string(), Value::Number(*value)))
                                    .collect(),
                            ),
                        ),
                    ])
                })
                .collect();
            Value::Object(vec![
                ("kind".to_string(), Value::String(spec.kind.to_string())),
                ("label".to_string(), Value::String(spec.label.to_string())),
                (
                    "terminals".to_string(),
                    Value::Array(
                        spec.terminals
                            .iter()
                            .map(|t| Value::String(t.to_string()))
                            .collect(),
                    ),
                ),
                ("nonlinear".to_string(), Value::Bool(spec.nonlinear)),
                (
                    "description".to_string(),
                    Value::String(spec.description.to_string()),
                ),
                ("params".to_string(), Value::Array(params)),
                ("presets".to_string(), Value::Array(presets)),
            ])
        })
        .collect();
    Value::Object(vec![
        ("v".to_string(), Value::Number(1.0)),
        ("models".to_string(), Value::Array(models)),
    ])
}
