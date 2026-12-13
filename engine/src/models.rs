//! Model registry: single source of truth for supported element kinds.
//!
//! The registry feeds validation, parameter defaults and the metadata the UI
//! editor uses. Solver behavior lives in `solver.rs`; keep this module free of
//! numeric logic so the same metadata can be reused by docs/tooling.

#[derive(Clone, Copy)]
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

#[derive(Clone, Debug, PartialEq)]
pub struct CustomWinding {
    pub ratio: f64,
    pub node_a: usize,
    pub node_b: usize,
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CustomTransformerDescription {
    pub windings: Vec<CustomWinding>,
    pub node_count: usize,
    pub separators: Vec<char>,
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
        description: "Wiper position in [0, 1]: 0 = at terminal b, 1 = at terminal a",
        label: "Wiper position",
        unit: "1",
    },
    ParamSpec {
        key: "wiper_pin_offset",
        default: 0.0,
        positive: false,
        binary: false,
        description:
            "Signed perpendicular distance of the fixed wiper pin from the resistor midpoint",
        label: "Wiper pin offset",
        unit: "grid",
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

static DPDT_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "position",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0 connects both commons to pole_a; 1 connects both to pole_b",
        label: "Position",
        unit: "1",
    },
    ParamSpec {
        key: "resistance_ohm",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Closed contact resistance per pole (ohms)",
        label: "Contact resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "make_before_break",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Both throws conduct briefly when position changes",
        label: "Make before break",
        unit: "1",
    },
    ParamSpec {
        key: "overlap_time_s",
        default: 0.001,
        positive: false,
        binary: false,
        description: "Accepted simulation time for contact overlap after changing position",
        label: "Overlap time",
        unit: "s",
    },
];

static SWITCH_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "momentary",
        default: 0.0,
        positive: false,
        binary: true,
        description: "1 = momentary push-button; resets released",
        label: "Momentary",
        unit: "1",
    },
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

static RELAY_COIL_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "resistance_ohm",
        default: 1000.0,
        positive: true,
        binary: false,
        description: "Coil winding resistance (ohms)",
        label: "Coil resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "inductance_h",
        default: 0.1,
        positive: true,
        binary: false,
        description: "Coil inductance (H)",
        label: "Coil inductance",
        unit: "H",
    },
    ParamSpec {
        key: "pickup_current_a",
        default: 0.02,
        positive: true,
        binary: false,
        description: "Current required to pick up the relay (A)",
        label: "Pickup current",
        unit: "A",
    },
    ParamSpec {
        key: "dropout_current_a",
        default: 0.01,
        positive: true,
        binary: false,
        description: "Current below which the relay drops out (A)",
        label: "Dropout current",
        unit: "A",
    },
    ParamSpec {
        key: "pickup_delay_s",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Provisional accepted-simulation-time delay before pickup (s)",
        label: "Pickup delay",
        unit: "s",
    },
    ParamSpec {
        key: "dropout_delay_s",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Provisional accepted-simulation-time delay before dropout (s)",
        label: "Dropout delay",
        unit: "s",
    },
    ParamSpec {
        key: "current_filter_s",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Time constant for filtering absolute coil current; 0 disables filtering",
        label: "Current filter",
        unit: "s",
    },
];

static RELAY_CONTACT_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "resistance_ohm",
    default: 1e-3,
    positive: true,
    binary: false,
    description: "Closed contact resistance (ohms)",
    label: "Contact resistance",
    unit: "ohm",
}];

static RELAY_SPDT_CONTACT_RESISTANCE: ParamSpec = ParamSpec {
    key: "contact_resistance_ohm",
    default: 1e-3,
    positive: true,
    binary: false,
    description: "Closed contact resistance (ohms)",
    label: "Contact resistance",
    unit: "ohm",
};

static RELAY_SPDT_PARAMS: &[ParamSpec] = &[
    RELAY_COIL_PARAMS[6],
    RELAY_COIL_PARAMS[4],
    RELAY_COIL_PARAMS[5],
    RELAY_COIL_PARAMS[0],
    RELAY_COIL_PARAMS[1],
    RELAY_COIL_PARAMS[2],
    RELAY_COIL_PARAMS[3],
    RELAY_SPDT_CONTACT_RESISTANCE,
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
        description: "Shared base-emitter/base-collector junction saturation current (A)",
        label: "Junction saturation current",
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
    ParamSpec {
        key: "avalanche_be_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Reverse base-emitter breakdown voltage; zero disables avalanche (V)",
        label: "B-E avalanche voltage",
        unit: "V",
    },
    ParamSpec {
        key: "avalanche_bc_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Reverse base-collector breakdown voltage; zero disables avalanche (V)",
        label: "B-C avalanche voltage",
        unit: "V",
    },
    ParamSpec {
        key: "avalanche_current_a",
        default: 1e-5,
        positive: true,
        binary: false,
        description: "Reverse-junction current at the breakdown voltage (A)",
        label: "Avalanche test current",
        unit: "A",
    },
    ParamSpec {
        key: "avalanche_knee_v",
        default: 0.05,
        positive: true,
        binary: false,
        description: "Soft-knee width for reverse-junction avalanche (V)",
        label: "Avalanche knee width",
        unit: "V",
    },
    ParamSpec {
        key: "avalanche_noise_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Peak equivalent voltage of seeded B-E avalanche noise (V)",
        label: "B-E avalanche noise peak",
        unit: "V",
    },
    ParamSpec {
        key: "avalanche_noise_seed",
        default: 1.0,
        positive: false,
        binary: false,
        description: "Seed for repeatable B-E avalanche noise samples",
        label: "Avalanche noise seed",
        unit: "1",
    },
];

static JFET_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "idss_a",
        default: 0.01,
        positive: true,
        binary: false,
        description: "Drain current at VGS = 0 in saturation (A)",
        label: "IDSS",
        unit: "A",
    },
    ParamSpec {
        key: "pinch_off_v",
        default: 4.0,
        positive: true,
        binary: false,
        description: "Magnitude of gate-source voltage at channel cutoff (V)",
        label: "Pinch-off voltage",
        unit: "V",
    },
    ParamSpec {
        key: "p_channel",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0.0 = N-channel, 1.0 = P-channel",
        label: "P-channel",
        unit: "1",
    },
];

static DARLINGTON_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "beta",
        default: 10000.0,
        positive: true,
        binary: false,
        description: "Effective composite DC current gain",
        label: "Composite current gain (β)",
        unit: "1",
    },
    ParamSpec {
        key: "is_a",
        default: 1e-12,
        positive: true,
        binary: false,
        description: "Effective composite junction saturation current (A)",
        label: "Effective saturation current",
        unit: "A",
    },
    ParamSpec {
        key: "emission",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Emission coefficient per base-emitter junction",
        label: "Junction emission coefficient",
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

static SCR_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "gate_trigger_current_a",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Gate current required to trigger while anode is forward biased (A)",
        label: "Gate trigger current",
        unit: "A",
    },
    ParamSpec {
        key: "gate_forward_voltage_v",
        default: 0.6,
        positive: true,
        binary: false,
        description: "Gate-cathode forward drop used by the piecewise-linear gate junction (V)",
        label: "Gate forward voltage",
        unit: "V",
    },
    ParamSpec {
        key: "gate_resistance_ohm",
        default: 100.0,
        positive: true,
        binary: false,
        description: "Dynamic resistance of the conducting gate-cathode junction (ohms)",
        label: "Gate resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "holding_current_a",
        default: 5e-3,
        positive: true,
        binary: false,
        description: "Anode current below which an established latch resets (A)",
        label: "Holding current",
        unit: "A",
    },
    ParamSpec {
        key: "on_voltage_v",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Piecewise-linear on-state voltage drop (V)",
        label: "On voltage",
        unit: "V",
    },
    ParamSpec {
        key: "on_resistance_ohm",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Finite on-state differential resistance (ohms)",
        label: "On resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "off_conductance_s",
        default: 1e-9,
        positive: true,
        binary: false,
        description: "Finite off-state leakage conductance (siemens)",
        label: "Off conductance",
        unit: "S",
    },
];

static DIAC_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "breakover_voltage_v",
        default: 30.0,
        positive: true,
        binary: false,
        description: "Magnitude of the bidirectional breakover voltage (V)",
        label: "Breakover voltage",
        unit: "V",
    },
    ParamSpec {
        key: "holding_current_a",
        default: 5e-3,
        positive: true,
        binary: false,
        description: "Current below which the conducting state resets (A)",
        label: "Holding current",
        unit: "A",
    },
    ParamSpec {
        key: "on_voltage_v",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Piecewise-linear on-state voltage drop magnitude (V)",
        label: "On voltage",
        unit: "V",
    },
    ParamSpec {
        key: "on_resistance_ohm",
        default: 10.0,
        positive: true,
        binary: false,
        description: "Finite on-state differential resistance (ohms)",
        label: "On resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "off_conductance_s",
        default: 1e-9,
        positive: true,
        binary: false,
        description: "Finite off-state leakage conductance (siemens)",
        label: "Off conductance",
        unit: "S",
    },
];

static TRIAC_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "gate_trigger_current_a",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Gate current magnitude required to trigger either main-terminal polarity (A)",
        label: "Gate trigger current",
        unit: "A",
    },
    ParamSpec {
        key: "gate_forward_voltage_v",
        default: 0.6,
        positive: true,
        binary: false,
        description: "Magnitude of the piecewise-linear gate junction drop (V)",
        label: "Gate forward voltage",
        unit: "V",
    },
    ParamSpec {
        key: "gate_resistance_ohm",
        default: 100.0,
        positive: true,
        binary: false,
        description: "Dynamic resistance of the conducting gate branch (ohms)",
        label: "Gate resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "holding_current_a",
        default: 5e-3,
        positive: true,
        binary: false,
        description: "Main-terminal current below which the conducting state resets (A)",
        label: "Holding current",
        unit: "A",
    },
    ParamSpec {
        key: "on_voltage_v",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Piecewise-linear on-state voltage drop magnitude (V)",
        label: "On voltage",
        unit: "V",
    },
    ParamSpec {
        key: "on_resistance_ohm",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Finite on-state differential resistance (ohms)",
        label: "On resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "off_conductance_s",
        default: 1e-9,
        positive: true,
        binary: false,
        description: "Finite off-state leakage conductance (siemens)",
        label: "Off conductance",
        unit: "S",
    },
];

static VARACTOR_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "capacitance_f",
        default: 1e-10,
        positive: true,
        binary: false,
        description: "Zero-bias junction capacitance (F)",
        label: "Zero-bias capacitance",
        unit: "F",
    },
    ParamSpec {
        key: "junction_voltage_v",
        default: 0.7,
        positive: true,
        binary: false,
        description: "Junction potential controlling reverse-bias capacitance (V)",
        label: "Junction voltage",
        unit: "V",
    },
    ParamSpec {
        key: "grading_coefficient",
        default: 0.5,
        positive: true,
        binary: false,
        description: "Junction grading coefficient in the depletion-capacitance law",
        label: "Grading coefficient",
        unit: "1",
    },
    ParamSpec {
        key: "initial_voltage_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Initial voltage across the junction (V)",
        label: "Initial voltage",
        unit: "V",
    },
];

static UNIJUNCTION_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "intrinsic_standoff_ratio",
        default: 0.6,
        positive: true,
        binary: false,
        description: "Fraction of base-to-base voltage that sets the emitter peak trigger level",
        label: "Standoff ratio",
        unit: "1",
    },
    ParamSpec {
        key: "interbase_resistance_ohm",
        default: 10000.0,
        positive: true,
        binary: false,
        description: "Resistance between base 2 and base 1 (ohms)",
        label: "Interbase resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "peak_voltage_offset_v",
        default: 0.6,
        positive: true,
        binary: false,
        description: "Emitter junction offset added to the peak trigger voltage (V)",
        label: "Peak voltage offset",
        unit: "V",
    },
    ParamSpec {
        key: "valley_voltage_v",
        default: 1.5,
        positive: true,
        binary: false,
        description: "Emitter-to-base 1 voltage at the conducting valley (V)",
        label: "Valley voltage",
        unit: "V",
    },
    ParamSpec {
        key: "valley_current_a",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Current below which the conducting state resets (A)",
        label: "Valley current",
        unit: "A",
    },
    ParamSpec {
        key: "on_resistance_ohm",
        default: 100.0,
        positive: true,
        binary: false,
        description: "Finite emitter branch resistance after triggering (ohms)",
        label: "On resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "off_conductance_s",
        default: 1e-9,
        positive: true,
        binary: false,
        description: "Finite off-state leakage conductance (siemens)",
        label: "Off conductance",
        unit: "S",
    },
];

static TRIODE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "amplification_factor",
        default: 20.0,
        positive: true,
        binary: false,
        description: "Grid-to-plate amplification factor μ",
        label: "Amplification factor",
        unit: "1",
    },
    ParamSpec {
        key: "perveance_a_per_v_3_2",
        default: 2e-5,
        positive: true,
        binary: false,
        description: "Child-Langmuir current coefficient in A/V^(3/2)",
        label: "Perveance",
        unit: "A/V^1.5",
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

static VCVS_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "input_count", default: 2.0, positive: false, binary: false, description: "Number of voltage control inputs (1–8)", label: "Input count", unit: "1" },
    ParamSpec {
        key: "gain",
        default: 1.0,
        positive: false,
        binary: false,
        description: "Signed voltage gain",
        label: "Gain",
        unit: "1",
    },
    ParamSpec {
        key: "input_b_trim",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Additional coefficient on control input B; total B coefficient is -gain plus this value",
        label: "B input trim",
        unit: "1",
    },
    ParamSpec { key: "input_c_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input C", label: "Input C gain", unit: "1" },
    ParamSpec { key: "input_d_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input D", label: "Input D gain", unit: "1" },
    ParamSpec { key: "input_e_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input E", label: "Input E gain", unit: "1" },
    ParamSpec { key: "input_f_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input F", label: "Input F gain", unit: "1" },
    ParamSpec { key: "input_g_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input G", label: "Input G gain", unit: "1" },
    ParamSpec { key: "input_h_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input H", label: "Input H gain", unit: "1" },
    ParamSpec {
        key: "offset_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Output voltage added to the gain-controlled voltage",
        label: "Voltage offset",
        unit: "V",
    },
];

static VCCS_PARAMS: &[ParamSpec] = &[
    ParamSpec { key: "input_count", default: 2.0, positive: false, binary: false, description: "Number of voltage control inputs (1–8)", label: "Input count", unit: "1" },
    ParamSpec {
        key: "gain",
        default: 1.0,
        positive: false,
        binary: false,
        description: "Signed transconductance",
        label: "Transconductance",
        unit: "S",
    },
    ParamSpec {
        key: "input_b_trim",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Additional coefficient on control input B; total B coefficient is -gain plus this value",
        label: "B input trim",
        unit: "S",
    },
    ParamSpec { key: "input_c_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input C", label: "Input C gain", unit: "S" },
    ParamSpec { key: "input_d_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input D", label: "Input D gain", unit: "S" },
    ParamSpec { key: "input_e_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input E", label: "Input E gain", unit: "S" },
    ParamSpec { key: "input_f_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input F", label: "Input F gain", unit: "S" },
    ParamSpec { key: "input_g_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input G", label: "Input G gain", unit: "S" },
    ParamSpec { key: "input_h_gain", default: 0.0, positive: false, binary: false, description: "Coefficient on control input H", label: "Input H gain", unit: "S" },
    ParamSpec {
        key: "offset_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Output current added to the gain-controlled current",
        label: "Current offset",
        unit: "A",
    },
];

static CCCS_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "gain",
        default: 1.0,
        positive: false,
        binary: false,
        description: "Signed current gain",
        label: "Gain",
        unit: "1",
    },
    ParamSpec {
        key: "offset_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Output current added to the gain-controlled current",
        label: "Current offset",
        unit: "A",
    },
];

static CCVS_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "gain",
        default: 1.0,
        positive: false,
        binary: false,
        description: "Signed transresistance",
        label: "Transresistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "offset_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Output voltage added to the current-controlled voltage",
        label: "Voltage offset",
        unit: "V",
    },
];

static CURRENT_CONVEYOR_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "gain",
    default: 1.0,
    positive: false,
    binary: false,
    description: "Current transfer from X to Z; use -1 for a CCII−",
    label: "Current gain",
    unit: "1",
}];

static OTA_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "bias_current_a",
        default: 0.001,
        positive: true,
        binary: false,
        description: "Bias current setting for the OTA differential pair",
        label: "Bias current",
        unit: "A",
    },
    ParamSpec {
        key: "thermal_voltage_v",
        default: 0.026,
        positive: true,
        binary: false,
        description: "Thermal voltage setting the differential pair transfer curve",
        label: "Thermal voltage",
        unit: "V",
    },
    ParamSpec {
        key: "output_resistance_ohm",
        default: 1e9,
        positive: true,
        binary: false,
        description: "Finite output resistance to ground",
        label: "Output resistance",
        unit: "ohm",
    },
];

static OTA_CIRCUITJS_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "positive_supply_v",
        default: 9.0,
        positive: true,
        binary: false,
        description: "Positive rail used by the hidden CircuitJS OTA composite",
        label: "Positive supply",
        unit: "V",
    },
    ParamSpec {
        key: "negative_supply_v",
        default: -9.0,
        positive: false,
        binary: false,
        description: "Negative rail used by the hidden CircuitJS OTA composite",
        label: "Negative supply",
        unit: "V",
    },
    ParamSpec {
        key: "thermal_voltage_v",
        default: 0.026,
        positive: true,
        binary: false,
        description: "Thermal voltage setting the differential-pair transfer curve",
        label: "Thermal voltage",
        unit: "V",
    },
    ParamSpec {
        key: "output_resistance_ohm",
        default: 1e9,
        positive: true,
        binary: false,
        description: "Finite differential output resistance",
        label: "Output resistance",
        unit: "ohm",
    },
];

static NORTON_AMP_PARAMS: &[ParamSpec] = &[ParamSpec {
    key: "transimpedance_ohm",
    default: 1_000_000.0,
    positive: true,
    binary: false,
    description: "Output voltage per differential input current",
    label: "Transimpedance",
    unit: "ohm",
}];

static OPAMP_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "open_loop_gain",
        default: 100000.0,
        positive: true,
        binary: false,
        description: "Differential voltage gain before output limiting",
        label: "Open-loop gain",
        unit: "V/V",
    },
    ParamSpec {
        key: "output_min_v",
        default: -15.0,
        positive: false,
        binary: false,
        description: "Lower output limit (V)",
        label: "Output minimum",
        unit: "V",
    },
    ParamSpec {
        key: "output_max_v",
        default: 15.0,
        positive: false,
        binary: false,
        description: "Upper output limit (V)",
        label: "Output maximum",
        unit: "V",
    },
    ParamSpec {
        key: "output_resistance_ohm",
        default: 0.01,
        positive: true,
        binary: false,
        description: "Small output resistance used by the bounded ideal model",
        label: "Output resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "gain_bandwidth_hz",
        default: 10_000_000.0,
        positive: true,
        binary: false,
        description: "Gain-bandwidth product setting the dominant-pole response",
        label: "Gain bandwidth",
        unit: "Hz",
    },
    ParamSpec {
        key: "slew_rate_v_per_s",
        default: 500_000.0,
        positive: true,
        binary: false,
        description: "Maximum output change per second",
        label: "Slew rate",
        unit: "V/s",
    },
    ParamSpec {
        key: "invert_inputs",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Swap the electrical roles of the plus and minus pins",
        label: "Invert inputs",
        unit: "1",
    },
];

static POWERED_OPAMP_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "output_current_limit_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Maximum sourced or sunk output current; zero disables current limiting",
        label: "Output current limit",
        unit: "A",
    },
    ParamSpec {
        key: "open_loop_gain",
        default: 100000.0,
        positive: true,
        binary: false,
        description: "Differential voltage gain before output limiting",
        label: "Open-loop gain",
        unit: "V/V",
    },
    ParamSpec {
        key: "output_min_v",
        default: -15.0,
        positive: false,
        binary: false,
        description: "Absolute lower output limit (V)",
        label: "Output minimum",
        unit: "V",
    },
    ParamSpec {
        key: "output_max_v",
        default: 15.0,
        positive: false,
        binary: false,
        description: "Absolute upper output limit (V)",
        label: "Output maximum",
        unit: "V",
    },
    ParamSpec {
        key: "output_resistance_ohm",
        default: 0.01,
        positive: true,
        binary: false,
        description: "Small output resistance used by the bounded model",
        label: "Output resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "gain_bandwidth_hz",
        default: 10_000_000.0,
        positive: true,
        binary: false,
        description: "Gain-bandwidth product setting the dominant-pole response",
        label: "Gain bandwidth",
        unit: "Hz",
    },
    ParamSpec {
        key: "slew_rate_v_per_s",
        default: 500_000.0,
        positive: true,
        binary: false,
        description: "Maximum output change per second",
        label: "Slew rate",
        unit: "V/s",
    },
    ParamSpec {
        key: "output_headroom_v",
        default: 1.5,
        positive: false,
        binary: false,
        description: "Minimum distance between the output and either supply rail",
        label: "Output headroom",
        unit: "V",
    },
    ParamSpec {
        key: "invert_inputs",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Swap the electrical roles of the plus and minus pins",
        label: "Invert inputs",
        unit: "1",
    },
];

static DELAY_BUFFER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "delay_s",
        default: 1e-3,
        positive: false,
        binary: false,
        description: "Input stability time before the output changes",
        label: "Delay",
        unit: "s",
    },
    ParamSpec {
        key: "threshold_v",
        default: 2.5,
        positive: false,
        binary: false,
        description: "Input voltage above which the buffer detects a high state",
        label: "Threshold",
        unit: "V",
    },
    ParamSpec {
        key: "high_voltage_v",
        default: 5.0,
        positive: false,
        binary: false,
        description: "Output voltage for a high logic state",
        label: "High logic voltage",
        unit: "V",
    },
];

static MONOSTABLE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "delay_s",
        default: 0.01,
        positive: false,
        binary: false,
        description: "Output pulse duration after a rising trigger edge",
        label: "Pulse duration",
        unit: "s",
    },
    ParamSpec {
        key: "retriggerable",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Allow rising trigger edges to restart an active pulse",
        label: "Retriggerable",
        unit: "1",
    },
    ParamSpec {
        key: "threshold_v",
        default: 2.5,
        positive: false,
        binary: false,
        description: "Trigger input voltage above which a high state is detected",
        label: "Trigger threshold",
        unit: "V",
    },
    ParamSpec {
        key: "high_voltage_v",
        default: 5.0,
        positive: false,
        binary: false,
        description: "Output voltage for a high logic state",
        label: "High logic voltage",
        unit: "V",
    },
    ParamSpec {
        key: "output_resistance_ohm",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Finite output driver resistance",
        label: "Output resistance",
        unit: "ohm",
    },
];

static PHASE_COMPARATOR_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "high_voltage_v",
        default: 5.0,
        positive: true,
        binary: false,
        description: "High output level and twice the input transition threshold",
        label: "High logic voltage",
        unit: "V",
    },
    ParamSpec {
        key: "output_resistance_ohm",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Finite output-driver resistance used by Electrow's analog model",
        label: "Output resistance",
        unit: "ohm",
    },
];

static COMPARATOR_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "open_output",
        default: 0.0,
        positive: false,
        binary: true,
        description: "1 = release the high output state for an external pull-up",
        label: "Open output",
        unit: "1",
    },
    ParamSpec {
        key: "threshold_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Input differential threshold (V)",
        label: "Threshold",
        unit: "V",
    },
    ParamSpec {
        key: "hysteresis_v",
        default: 0.0,
        positive: false,
        binary: false,
        description:
            "Input hysteresis width; positive input trips high above threshold plus half this value",
        label: "Hysteresis",
        unit: "V",
    },
    ParamSpec {
        key: "low_output_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Low output voltage (V)",
        label: "Low output",
        unit: "V",
    },
    ParamSpec {
        key: "high_output_v",
        default: 5.0,
        positive: false,
        binary: false,
        description: "High output voltage (V)",
        label: "High output",
        unit: "V",
    },
    ParamSpec {
        key: "output_resistance_ohm",
        default: 10.0,
        positive: true,
        binary: false,
        description: "Output resistance (ohms)",
        label: "Output resistance",
        unit: "ohm",
    },
];

static ANALOG_SWITCH_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "threshold_on_v",
        default: 2.0,
        positive: false,
        binary: false,
        description: "Control voltage that selects the on state (V)",
        label: "On threshold",
        unit: "V",
    },
    ParamSpec {
        key: "threshold_off_v",
        default: 0.8,
        positive: false,
        binary: false,
        description: "Control voltage that selects the off state (V)",
        label: "Off threshold",
        unit: "V",
    },
    ParamSpec {
        key: "on_resistance_ohm",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Resistance through a conducting channel (ohms)",
        label: "On resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "off_resistance_ohm",
        default: 1e9,
        positive: true,
        binary: false,
        description: "Resistance through an open channel (ohms)",
        label: "Off resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "invert_control",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Activate the on state below the control threshold",
        label: "Invert control",
        unit: "1",
    },
    ParamSpec {
        key: "pulldown",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Connect open switch ports to ground through the off resistance",
        label: "Off-state pull-downs",
        unit: "1",
    },
    ParamSpec {
        key: "swap_poles",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Select pole A when the control state is on",
        label: "Swap pole selection",
        unit: "1",
    },
];

static ANALOG_MUX_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "threshold_on_v",
        default: 2.0,
        positive: false,
        binary: false,
        description: "Control voltage that selects the on state (V)",
        label: "On threshold",
        unit: "V",
    },
    ParamSpec {
        key: "threshold_off_v",
        default: 0.8,
        positive: false,
        binary: false,
        description: "Control voltage that selects the off state (V)",
        label: "Off threshold",
        unit: "V",
    },
    ParamSpec {
        key: "on_resistance_ohm",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Resistance through a conducting channel (ohms)",
        label: "On resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "off_resistance_ohm",
        default: 1e9,
        positive: true,
        binary: false,
        description: "Resistance through an open channel (ohms)",
        label: "Off resistance",
        unit: "ohm",
    },
];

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

static SWEEP_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "min_frequency_hz",
        default: 20.0,
        positive: true,
        binary: false,
        description: "Sweep start frequency (Hz)",
        label: "Minimum frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "max_frequency_hz",
        default: 4000.0,
        positive: true,
        binary: false,
        description: "Sweep end frequency (Hz)",
        label: "Maximum frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "amplitude_v",
        default: 5.0,
        positive: true,
        binary: false,
        description: "Peak voltage (V)",
        label: "Amplitude",
        unit: "V",
    },
    ParamSpec {
        key: "sweep_time_s",
        default: 0.1,
        positive: true,
        binary: false,
        description: "Duration of one min-to-max frequency sweep (s)",
        label: "Sweep time",
        unit: "s",
    },
    ParamSpec {
        key: "logarithmic",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0 = linear frequency sweep, 1 = logarithmic frequency sweep",
        label: "Logarithmic",
        unit: "1",
    },
    ParamSpec {
        key: "bidirectional",
        default: 1.0,
        positive: false,
        binary: true,
        description: "0 = restart at minimum after each sweep, 1 = sweep back to minimum",
        label: "Bidirectional",
        unit: "1",
    },
];

static AM_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "carrier_frequency_hz",
        default: 1000.0,
        positive: true,
        binary: false,
        description: "Carrier frequency (Hz)",
        label: "Carrier frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "signal_frequency_hz",
        default: 40.0,
        positive: true,
        binary: false,
        description: "Modulating signal frequency (Hz)",
        label: "Signal frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "amplitude_v",
        default: 5.0,
        positive: true,
        binary: false,
        description: "Peak carrier amplitude (V)",
        label: "Amplitude",
        unit: "V",
    },
];

static FM_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "carrier_frequency_hz",
        default: 800.0,
        positive: true,
        binary: false,
        description: "Unmodulated carrier frequency (Hz)",
        label: "Carrier frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "signal_frequency_hz",
        default: 40.0,
        positive: true,
        binary: false,
        description: "Modulating signal frequency (Hz)",
        label: "Signal frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "amplitude_v",
        default: 5.0,
        positive: true,
        binary: false,
        description: "Peak carrier amplitude (V)",
        label: "Amplitude",
        unit: "V",
    },
    ParamSpec {
        key: "deviation_hz",
        default: 200.0,
        positive: false,
        binary: false,
        description: "Peak frequency deviation (Hz)",
        label: "Deviation",
        unit: "Hz",
    },
];

static NOISE_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "amplitude_v",
        default: 5.0,
        positive: true,
        binary: false,
        description: "Peak noise amplitude; samples lie in ±amplitude around the bias (V)",
        label: "Amplitude",
        unit: "V",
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
        key: "noise_seed",
        default: 1.0,
        positive: false,
        binary: false,
        description: "Seed for the reproducible sample sequence (integer-valued)",
        label: "Noise seed",
        unit: "1",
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

static VARIABLE_RAIL_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "min_voltage_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Minimum slider voltage (V)",
        label: "Minimum voltage",
        unit: "V",
    },
    ParamSpec {
        key: "max_voltage_v",
        default: 5.0,
        positive: false,
        binary: false,
        description: "Maximum slider voltage (V)",
        label: "Maximum voltage",
        unit: "V",
    },
    ParamSpec {
        key: "voltage_v",
        default: 5.0,
        positive: false,
        binary: false,
        description: "Current slider voltage (V)",
        label: "Voltage",
        unit: "V",
    },
];

static CLOCK_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "amplitude_v",
        default: 2.5,
        positive: true,
        binary: false,
        description: "Half the high-to-low clock swing (V)",
        label: "Amplitude",
        unit: "V",
    },
    ParamSpec {
        key: "frequency_hz",
        default: 100.0,
        positive: true,
        binary: false,
        description: "Clock frequency (Hz)",
        label: "Frequency",
        unit: "Hz",
    },
    ParamSpec {
        key: "bias_v",
        default: 2.5,
        positive: false,
        binary: false,
        description: "Clock midpoint voltage (V)",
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

static CURRENT_SOURCE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "current_a",
        default: 1e-3,
        positive: false,
        binary: false,
        description: "Current (A)",
        label: "Current",
        unit: "A",
    },
    ParamSpec {
        key: "max_voltage_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Compliance voltage (V); 0 means an ideal unlimited source",
        label: "Max voltage",
        unit: "V",
    },
];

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
    ParamSpec {
        key: "series_resistance_ohm",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Non-negative capacitor equivalent series resistance (ohms)",
        label: "Series resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "polarized",
        default: 0.0,
        positive: false,
        binary: true,
        description: "1 = polarized capacitor with terminal a as the positive plate",
        label: "Polarized",
        unit: "1",
    },
    ParamSpec {
        key: "max_reverse_voltage_v",
        default: 1.0,
        positive: false,
        binary: false,
        description: "Maximum reverse voltage (V); a polarized capacitor exceeding it reports a rating warning",
        label: "Max reverse voltage",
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
    ParamSpec {
        key: "saturation_current_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Provisional saturation knee current (A); zero disables the approximation",
        label: "Saturation current",
        unit: "A",
    },
    ParamSpec {
        key: "integration_mode",
        default: 0.0,
        positive: false,
        binary: true,
        description: "Provisional integration choice: 0 trapezoidal, 1 backward Euler",
        label: "Integration mode (0 trapezoidal, 1 backward Euler)",
        unit: "1",
    },
];

static TRANSFORMER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "inductance_h",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Primary winding inductance (H)",
        label: "Primary inductance",
        unit: "H",
    },
    ParamSpec {
        key: "turns_ratio",
        default: 1.0,
        positive: true,
        binary: false,
        description:
            "Secondary-to-primary turns ratio (N2/N1); secondary inductance scales with its square",
        label: "Turns ratio",
        unit: "1",
    },
    ParamSpec {
        key: "coupling_coefficient",
        default: 0.999,
        positive: true,
        binary: false,
        description: "Coupling coefficient in (0, 1)",
        label: "Coupling",
        unit: "1",
    },
    ParamSpec {
        key: "reverse_polarity",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0 = dotted ends on the same side, 1 = secondary polarity reversed",
        label: "Reverse polarity",
        unit: "1",
    },
    ParamSpec {
        key: "backward_euler",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0 = trapezoidal integration, 1 = backward Euler",
        label: "Backward Euler",
        unit: "1",
    },
    ParamSpec {
        key: "initial_primary_current_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Initial primary winding current (A) applied on reset and load",
        label: "Initial primary current",
        unit: "A",
    },
    ParamSpec {
        key: "initial_secondary_current_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Initial secondary winding current (A) applied on reset and load",
        label: "Initial secondary current",
        unit: "A",
    },
];

static TAPPED_TRANSFORMER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "inductance_h",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Primary winding inductance (H)",
        label: "Primary inductance",
        unit: "H",
    },
    ParamSpec {
        key: "turns_ratio",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Total secondary-to-primary turns ratio (N2/N1)",
        label: "Turns ratio",
        unit: "1",
    },
    ParamSpec {
        key: "coupling_coefficient",
        default: 0.999,
        positive: true,
        binary: false,
        description: "Coupling coefficient in (0, 1)",
        label: "Coupling",
        unit: "1",
    },
    ParamSpec {
        key: "backward_euler",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0 = trapezoidal integration, 1 = backward Euler",
        label: "Backward Euler",
        unit: "1",
    },
];

static CUSTOM_TRANSFORMER_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "inductance_h",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "Inductance for a winding with a turns ratio of 1 (H)",
        label: "Base inductance",
        unit: "H",
    },
    ParamSpec {
        key: "coupling_coefficient",
        default: 0.999,
        positive: true,
        binary: false,
        description: "Pairwise coupling coefficient in (0, 1)",
        label: "Coupling",
        unit: "1",
    },
    ParamSpec {
        key: "backward_euler",
        default: 0.0,
        positive: false,
        binary: true,
        description: "0 = trapezoidal integration, 1 = backward Euler",
        label: "Backward Euler",
        unit: "1",
    },
];

static TRANSMISSION_LINE_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "delay_s",
        default: 1e-3,
        positive: true,
        binary: false,
        description: "One-way propagation delay (s)",
        label: "Delay",
        unit: "s",
    },
    ParamSpec {
        key: "characteristic_impedance_ohm",
        default: 75.0,
        positive: true,
        binary: false,
        description: "Differential characteristic impedance (ohm)",
        label: "Characteristic impedance",
        unit: "ohm",
    },
    ParamSpec {
        key: "width",
        default: 32.0,
        positive: true,
        binary: false,
        description: "Schematic separation between the two conductors (px)",
        label: "Width",
        unit: "px",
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

static PHOTOTRANSISTOR_OPTO_PARAMS: &[ParamSpec] = &[
    ParamSpec {
        key: "current_transfer_ratio",
        default: 1.0,
        positive: true,
        binary: false,
        description: "Collector-current gain relative to LED current",
        label: "Current transfer ratio",
        unit: "A/A",
    },
    ParamSpec {
        key: "max_collector_current_a",
        default: 1e-4,
        positive: true,
        binary: false,
        description: "Maximum collector current in the illuminated state",
        label: "Maximum collector current",
        unit: "A",
    },
    ParamSpec {
        key: "saturation_voltage_v",
        default: 0.2,
        positive: true,
        binary: false,
        description: "Collector-emitter voltage at which the output current reaches its limit",
        label: "Saturation voltage",
        unit: "V",
    },
    ParamSpec {
        key: "dark_current_a",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Collector leakage current with the LED off",
        label: "Dark current",
        unit: "A",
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
    ParamSpec {
        key: "breakdown_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Reverse breakdown voltage (0 disables breakdown)",
        label: "Breakdown voltage",
        unit: "V",
    },
    ParamSpec {
        key: "series_resistance_ohm",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Internal series resistance (ohms)",
        label: "Series resistance",
        unit: "ohm",
    },
];

static TUNNEL_DIODE_PARAMS: &[ParamSpec] = &[];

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
    ParamSpec {
        key: "breakdown_v",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Reverse breakdown voltage (0 disables breakdown)",
        label: "Breakdown voltage",
        unit: "V",
    },
    ParamSpec {
        key: "series_resistance_ohm",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Internal series resistance (ohms)",
        label: "Series resistance",
        unit: "ohm",
    },
    ParamSpec {
        key: "color_r",
        default: 1.0,
        positive: false,
        binary: false,
        description: "Red display component in [0, 1]",
        label: "Display red",
        unit: "1",
    },
    ParamSpec {
        key: "color_g",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Green display component in [0, 1]",
        label: "Display green",
        unit: "1",
    },
    ParamSpec {
        key: "color_b",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Blue display component in [0, 1]",
        label: "Display blue",
        unit: "1",
    },
    ParamSpec {
        key: "max_brightness_current_a",
        default: 0.01,
        positive: true,
        binary: false,
        description: "Current at which the LED display reaches maximum brightness",
        label: "Maximum brightness current",
        unit: "A",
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
    ParamSpec {
        key: "series_resistance_ohm",
        default: 0.0,
        positive: false,
        binary: false,
        description: "Internal series resistance (ohms)",
        label: "Series resistance",
        unit: "ohm",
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
        params: &[
            ("is_a", 1.7143528192808883e-7),
            ("emission", 2.0),
            ("breakdown_v", 0.0),
            ("series_resistance_ohm", 0.0),
        ],
    },
    PresetSpec {
        name: "spice-default",
        params: &[
            ("is_a", 1e-14),
            ("emission", 1.0),
            ("breakdown_v", 0.0),
            ("series_resistance_ohm", 0.0),
        ],
    },
    PresetSpec {
        name: "1N5711",
        params: &[
            ("is_a", 315e-9),
            ("emission", 2.03),
            ("breakdown_v", 70.0),
            ("series_resistance_ohm", 2.8),
        ],
    },
    PresetSpec {
        name: "1N5712",
        params: &[
            ("is_a", 680e-12),
            ("emission", 1.003),
            ("breakdown_v", 20.0),
            ("series_resistance_ohm", 12.0),
        ],
    },
    PresetSpec {
        name: "BAT85",
        params: &[
            ("is_a", 2.076e-7),
            ("emission", 1.023),
            ("breakdown_v", 33.0),
            ("series_resistance_ohm", 2.326),
        ],
    },
    PresetSpec {
        name: "1N4004",
        params: &[
            ("is_a", 18.8e-9),
            ("emission", 2.0),
            ("breakdown_v", 400.0),
            ("series_resistance_ohm", 28.6e-3),
        ],
    },
    PresetSpec {
        name: "1N4148",
        params: &[
            ("is_a", 4.352e-9),
            ("emission", 1.906),
            ("breakdown_v", 75.0),
            ("series_resistance_ohm", 0.6458),
        ],
    },
];

pub static LED_PRESETS: &[PresetSpec] = &[
    PresetSpec {
        name: "default-led",
        params: &[
            ("is_a", 93.2e-12),
            ("emission", 3.73),
            ("breakdown_v", 0.0),
            ("series_resistance_ohm", 0.0),
        ],
    },
    PresetSpec {
        name: "old-default-led",
        params: &[
            ("is_a", 2.2349907006671927e-18),
            ("emission", 2.0),
            ("breakdown_v", 0.0),
            ("series_resistance_ohm", 0.0),
        ],
    },
    PresetSpec {
        name: "default-optocoupler-led",
        params: &[
            ("is_a", 1.714e-7),
            ("emission", 4.077),
            ("breakdown_v", 0.0),
            ("series_resistance_ohm", 0.0),
        ],
    },
];

pub static ZENER_PRESETS: &[PresetSpec] = &[PresetSpec {
    name: "default-zener",
    params: &[
        ("is_a", 1.7143528192808883e-7),
        ("emission", 2.0),
        ("series_resistance_ohm", 0.0),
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

pub static VOLTAGE_RAIL_PRESETS: &[PresetSpec] = &[
    PresetSpec {
        name: "battery-1.5v",
        params: &[("voltage_v", 1.5)],
    },
    PresetSpec {
        name: "logic-3.3v",
        params: &[("voltage_v", 3.3)],
    },
    PresetSpec {
        name: "logic-5v",
        params: &[("voltage_v", 5.0)],
    },
    PresetSpec {
        name: "battery-9v",
        params: &[("voltage_v", 9.0)],
    },
    PresetSpec {
        name: "supply-12v",
        params: &[("voltage_v", 12.0)],
    },
];

pub static VARIABLE_RAIL_PRESETS: &[PresetSpec] = &[
    PresetSpec {
        name: "variable-0-to-3.3v",
        params: &[
            ("min_voltage_v", 0.0),
            ("max_voltage_v", 3.3),
            ("voltage_v", 3.3),
        ],
    },
    PresetSpec {
        name: "variable-0-to-5v",
        params: &[
            ("min_voltage_v", 0.0),
            ("max_voltage_v", 5.0),
            ("voltage_v", 5.0),
        ],
    },
    PresetSpec {
        name: "variable-0-to-12v",
        params: &[
            ("min_voltage_v", 0.0),
            ("max_voltage_v", 12.0),
            ("voltage_v", 12.0),
        ],
    },
];

pub fn presets_for(kind: &str) -> &'static [PresetSpec] {
    match kind {
        "diode" => DIODE_PRESETS,
        "led" => LED_PRESETS,
        "zener" => ZENER_PRESETS,
        "mosfet" | "mosfet_body" => MOSFET_PRESETS,
        "voltage_rail" => VOLTAGE_RAIL_PRESETS,
        "variable_rail" => VARIABLE_RAIL_PRESETS,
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
        kind: "voltage_rail",
        label: "Voltage rail",
        terminals: &["out"],
        nonlinear: false,
        description: "Ground-referenced DC voltage rail",
        params: VOLTAGE_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "variable_rail",
        label: "Variable voltage rail",
        terminals: &["out"],
        nonlinear: false,
        description: "Ground-referenced voltage rail with a live adjustable output",
        params: VARIABLE_RAIL_PARAMS,
    },
    ModelSpec {
        kind: "clock_source",
        label: "Clock",
        terminals: &["out"],
        nonlinear: false,
        description: "Ground-referenced square-wave clock output",
        params: CLOCK_SOURCE_PARAMS,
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
        kind: "vcvs",
        label: "Voltage controlled voltage source",
        terminals: &["out+", "out-", "control+", "control-"],
        nonlinear: false,
        description: "Ideal voltage source with output voltage gain × control voltage",
        params: VCVS_PARAMS,
    },
    ModelSpec {
        kind: "vccs",
        label: "Voltage controlled current source",
        terminals: &["out+", "out-", "control+", "control-"],
        nonlinear: false,
        description: "Ideal current source with output current gain × control voltage",
        params: VCCS_PARAMS,
    },
    ModelSpec {
        kind: "cccs",
        label: "Current controlled current source",
        terminals: &["out+", "out-"],
        nonlinear: false,
        description: "Ideal current source controlled by the signed current through a referenced voltage source",
        params: CCCS_PARAMS,
    },
    ModelSpec {
        kind: "ccvs",
        label: "Current controlled voltage source",
        terminals: &["out+", "out-"],
        nonlinear: false,
        description: "Ideal voltage source controlled by the signed current through a referenced voltage source",
        params: CCVS_PARAMS,
    },
    ModelSpec {
        kind: "current_conveyor",
        label: "Second-generation current conveyor",
        terminals: &["X", "Y", "Z"],
        nonlinear: false,
        description: "CCII with Vx = Vy and Iz = gain × Ix",
        params: CURRENT_CONVEYOR_PARAMS,
    },
    ModelSpec {
        kind: "ota",
        label: "Operational transconductance amplifier",
        terminals: &["plus", "minus", "out"],
        nonlinear: true,
        description: "Differential-pair OTA with a set bias current, tanh-limited output current and finite output resistance",
        params: OTA_PARAMS,
    },
    ModelSpec {
        kind: "ota_circuitjs",
        label: "CircuitJS OTA composite",
        terminals: &["plus", "minus", "out_a", "ibias", "out_b"],
        nonlinear: true,
        description: "Five-terminal OTA approximation with an external Iabc input and differential current outputs",
        params: OTA_CIRCUITJS_PARAMS,
    },
    ModelSpec {
        kind: "norton_amp",
        label: "Norton amplifier",
        terminals: &["in+", "in-", "out"],
        nonlinear: false,
        description: "Ideal current-input amplifier with zero differential input voltage and editable transimpedance",
        params: NORTON_AMP_PARAMS,
    },
    ModelSpec {
        kind: "timer_555",
        label: "555 timer",
        terminals: &["discharge", "trigger", "threshold", "vcc", "control", "out", "reset", "gnd"],
        nonlinear: true,
        description: "Comparator-driven 555 latch with reset priority, control-voltage divider, discharge transistor and resistive output stage",
        params: &[],
    },
    ModelSpec {
        kind: "opamp",
        label: "Ideal op-amp",
        terminals: &["plus", "minus", "out"],
        nonlinear: true,
        description: "High-gain differential amplifier with bounded output and selectable input orientation",
        params: OPAMP_PARAMS,
    },
    ModelSpec {
        kind: "opamp_powered",
        label: "Powered op-amp",
        terminals: &["plus", "minus", "out", "v+", "v-"],
        nonlinear: true,
        description: "Bounded op-amp with differential inputs, explicit power pins, finite bandwidth and slew rate",
        params: POWERED_OPAMP_PARAMS,
    },
    ModelSpec {
        kind: "delay_buffer",
        label: "Delayed buffer",
        terminals: &["in", "out"],
        nonlinear: false,
        description: "Thresholded logic buffer with a stability delay and ground-referenced output",
        params: DELAY_BUFFER_PARAMS,
    },
    ModelSpec {
        kind: "monostable",
        label: "Monostable",
        terminals: &["trigger", "q", "qbar"],
        nonlinear: true,
        description: "Rising-edge-triggered pulse generator with optional retriggering and complementary outputs",
        params: MONOSTABLE_PARAMS,
    },
    ModelSpec {
        kind: "vco",
        label: "VCO",
        terminals: &["input", "out", "cap_a", "cap_b", "r1", "r2"],
        nonlinear: true,
        description: "Current-controlled capacitor oscillator with a logic-level output",
        params: &[],
    },
    ModelSpec {
        kind: "phase_comparator",
        label: "Phase comparator",
        terminals: &["input_1", "input_2", "out"],
        nonlinear: true,
        description: "Rising-edge phase detector with high, low and high-impedance output states",
        params: PHASE_COMPARATOR_PARAMS,
    },
    ModelSpec {
        kind: "comparator",
        label: "Comparator",
        terminals: &["plus", "minus", "out"],
        nonlinear: true,
        description: "Threshold comparator with defined low/high output levels",
        params: COMPARATOR_PARAMS,
    },
    ModelSpec {
        kind: "schmitt_trigger",
        label: "Schmitt trigger",
        terminals: &["plus", "minus", "out"],
        nonlinear: true,
        description: "Comparator with hysteresis between rising and falling thresholds",
        params: COMPARATOR_PARAMS,
    },
    ModelSpec {
        kind: "analog_switch_spst",
        label: "Analog switch (SPST)",
        terminals: &["control+", "control-", "a", "b"],
        nonlinear: true,
        description: "Voltage-controlled single-pole switch with finite on/off resistance and hysteresis",
        params: ANALOG_SWITCH_PARAMS,
    },
    ModelSpec {
        kind: "analog_switch_spdt",
        label: "Analog switch (SPDT)",
        terminals: &["control+", "control-", "common", "pole_a", "pole_b"],
        nonlinear: true,
        description: "Voltage-controlled changeover switch with finite on/off resistance and hysteresis",
        params: ANALOG_SWITCH_PARAMS,
    },
    ModelSpec {
        kind: "analog_mux_2to1_single_ended",
        label: "Analog multiplexer (2:1, single-ended select)",
        terminals: &["input_0", "input_1", "select_0", "out"],
        nonlinear: true,
        description: "Two-input analog multiplexer with a single-ended voltage select and finite channel resistance",
        params: ANALOG_MUX_PARAMS,
    },
    ModelSpec {
        kind: "analog_mux_2to1",
        label: "Analog multiplexer (2:1)",
        terminals: &["select+", "select-", "input_a", "input_b", "out"],
        nonlinear: true,
        description: "Voltage-controlled two-input analog multiplexer with finite on/off resistance and hysteresis",
        params: ANALOG_MUX_PARAMS,
    },
    ModelSpec {
        kind: "analog_mux_4to1",
        label: "Analog multiplexer (4:1)",
        terminals: &["input_0", "input_1", "input_2", "input_3", "select_0", "select_1", "out"],
        nonlinear: true,
        description: "Two-bit voltage-selected four-input analog multiplexer with finite on/off resistance",
        params: ANALOG_MUX_PARAMS,
    },
    ModelSpec {
        kind: "analog_mux_8to1",
        label: "Analog multiplexer (8:1)",
        terminals: &["input_0", "input_1", "input_2", "input_3", "input_4", "input_5", "input_6", "input_7", "select_0", "select_1", "select_2", "out"],
        nonlinear: true,
        description: "Three-bit voltage-selected eight-input analog multiplexer with finite on/off resistance",
        params: ANALOG_MUX_PARAMS,
    },
    ModelSpec {
        kind: "analog_mux_16to1",
        label: "Analog multiplexer (16:1)",
        terminals: &["input_0", "input_1", "input_2", "input_3", "input_4", "input_5", "input_6", "input_7", "input_8", "input_9", "input_10", "input_11", "input_12", "input_13", "input_14", "input_15", "select_0", "select_1", "select_2", "select_3", "out"],
        nonlinear: true,
        description: "Four-bit voltage-selected sixteen-input analog multiplexer with finite on/off resistance",
        params: ANALOG_MUX_PARAMS,
    },
    ModelSpec {
        kind: "analog_mux_32to1",
        label: "Analog multiplexer (32:1)",
        terminals: &["input_0", "input_1", "input_2", "input_3", "input_4", "input_5", "input_6", "input_7", "input_8", "input_9", "input_10", "input_11", "input_12", "input_13", "input_14", "input_15", "input_16", "input_17", "input_18", "input_19", "input_20", "input_21", "input_22", "input_23", "input_24", "input_25", "input_26", "input_27", "input_28", "input_29", "input_30", "input_31", "select_0", "select_1", "select_2", "select_3", "select_4", "out"],
        nonlinear: true,
        description: "Five-bit voltage-selected thirty-two-input analog multiplexer with finite on/off resistance",
        params: ANALOG_MUX_PARAMS,
    },
    ModelSpec {
        kind: "analog_mux_64to1",
        label: "Analog multiplexer (64:1)",
        terminals: &[
            "input_0", "input_1", "input_2", "input_3", "input_4", "input_5", "input_6", "input_7",
            "input_8", "input_9", "input_10", "input_11", "input_12", "input_13", "input_14", "input_15",
            "input_16", "input_17", "input_18", "input_19", "input_20", "input_21", "input_22", "input_23",
            "input_24", "input_25", "input_26", "input_27", "input_28", "input_29", "input_30", "input_31",
            "input_32", "input_33", "input_34", "input_35", "input_36", "input_37", "input_38", "input_39",
            "input_40", "input_41", "input_42", "input_43", "input_44", "input_45", "input_46", "input_47",
            "input_48", "input_49", "input_50", "input_51", "input_52", "input_53", "input_54", "input_55",
            "input_56", "input_57", "input_58", "input_59", "input_60", "input_61", "input_62", "input_63",
            "select_0", "select_1", "select_2", "select_3", "select_4", "select_5", "out",
        ],
        nonlinear: true,
        description: "Six-bit voltage-selected sixty-four-input analog multiplexer with finite on/off resistance",
        params: ANALOG_MUX_PARAMS,
    },
    ModelSpec {
        kind: "sine_source",
        label: "AC Voltage Source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Ideal independent AC voltage source",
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
        kind: "sweep_source",
        label: "Swept-frequency voltage source",
        terminals: &["out"],
        nonlinear: false,
        description: "Ground-referenced sinusoidal source with linear or logarithmic frequency sweep",
        params: SWEEP_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "am_source",
        label: "AM voltage source",
        terminals: &["out"],
        nonlinear: false,
        description: "Ground-referenced amplitude-modulated sine source",
        params: AM_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "fm_source",
        label: "FM voltage source",
        terminals: &["out"],
        nonlinear: false,
        description: "Ground-referenced frequency-modulated sine source",
        params: FM_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "noise_source",
        label: "Noise voltage source",
        terminals: &["out"],
        nonlinear: false,
        description: "Ground-referenced seeded sample-and-hold noise source",
        params: NOISE_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "current_source",
        label: "Current source",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Independent current source with optional voltage compliance limit",
        params: CURRENT_SOURCE_PARAMS,
    },
    ModelSpec {
        kind: "capacitor",
        label: "Capacitor",
        terminals: &["a", "b"],
        nonlinear: false,
        description: "Capacitor (trapezoidal, with optional polarized variant)",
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
        kind: "tunnel_diode",
        label: "Tunnel diode",
        terminals: &["anode", "cathode"],
        nonlinear: true,
        description: "Fixed piecewise tunnel-diode I-V model with a negative-resistance region",
        params: TUNNEL_DIODE_PARAMS,
    },
    ModelSpec {
        kind: "transformer",
        label: "Coupled inductors / transformer",
        terminals: &["primary_a", "secondary_a", "primary_b", "secondary_b"],
        nonlinear: false,
        description: "Two magnetically coupled windings with explicit turns ratio, polarity and coupling coefficient",
        params: TRANSFORMER_PARAMS,
    },
    ModelSpec {
        kind: "tapped_transformer",
        label: "Tapped transformer",
        terminals: &["primary_a", "primary_b", "secondary_a", "secondary_tap", "secondary_b"],
        nonlinear: false,
        description: "Transformer with a center-tapped secondary winding",
        params: TAPPED_TRANSFORMER_PARAMS,
    },
    ModelSpec {
        kind: "custom_transformer",
        label: "Custom transformer",
        terminals: &[],
        nonlinear: false,
        description: "Variable-coil transformer; winding_description defines turns, polarity and taps",
        params: CUSTOM_TRANSFORMER_PARAMS,
    },
    ModelSpec {
        kind: "transmission_line",
        label: "Transmission line",
        terminals: &["port1_a", "port2_a", "port1_b", "port2_b"],
        nonlinear: false,
        description: "Lossless two-conductor line with propagation delay",
        params: TRANSMISSION_LINE_PARAMS,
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
        kind: "phototransistor_opto",
        label: "Phototransistor optocoupler",
        terminals: &["led_anode", "led_cathode", "collector", "emitter"],
        nonlinear: true,
        description: "LED-driven phototransistor with configurable current transfer, dark current and saturation voltage",
        params: PHOTOTRANSISTOR_OPTO_PARAMS,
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
        kind: "switch_dpdt",
        label: "DPDT switch",
        terminals: &["common_a", "pole_a1", "pole_b1", "common_b", "pole_a2", "pole_b2"],
        nonlinear: false,
        description: "Two ganged SPDT poles; overlap mode is provisional",
        params: DPDT_PARAMS,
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
        kind: "relay_coil",
        label: "Relay coil",
        terminals: &["coil_a", "coil_b"],
        nonlinear: false,
        description: "Resistive-inductive coil; picks up at |i| >= pickup current, drops below dropout current; relay_id links one SPDT contact set",
        params: RELAY_COIL_PARAMS,
    },
    ModelSpec {
        kind: "relay_contact",
        label: "Relay SPDT contacts",
        terminals: &["common", "normally_open", "normally_closed"],
        nonlinear: false,
        description: "Normally-open/normally-closed contacts driven by the paired coil; |i| between dropout and pickup retains state",
        params: RELAY_CONTACT_PARAMS,
    },
    ModelSpec {
        kind: "relay_spdt",
        label: "Standard SPDT relay",
        terminals: &["coil_a", "coil_b", "common", "normally_open", "normally_closed"],
        nonlinear: false,
        description: "Integrated relay; picks up at |i| >= pickup current, drops below dropout current and retains state between thresholds",
        params: RELAY_SPDT_PARAMS,
    },
    ModelSpec {
        kind: "bjt",
        label: "BJT",
        terminals: &["base", "collector", "emitter"],
        nonlinear: true,
        description: "Simplified two-junction Ebers-Moll BJT with beta-derived forward/reverse gain",
        params: BJT_PARAMS,
    },
    ModelSpec {
        kind: "jfet",
        label: "JFET",
        terminals: &["gate", "source", "drain"],
        nonlinear: true,
        description: "Depletion-mode Shockley JFET with explicit IDSS and pinch-off voltage",
        params: JFET_PARAMS,
    },
    ModelSpec {
        kind: "darlington",
        label: "Darlington",
        terminals: &["base", "collector", "emitter"],
        nonlinear: true,
        description: "Effective two-junction Darlington approximation with composite gain",
        params: DARLINGTON_PARAMS,
    },
    ModelSpec {
        kind: "diac",
        label: "DIAC",
        terminals: &["a1", "a2"],
        nonlinear: true,
        description: "Bidirectional breakover switch with hysteresis and holding-current dropout",
        params: DIAC_PARAMS,
    },
    ModelSpec {
        kind: "triode",
        label: "Triode",
        terminals: &["grid", "plate", "cathode"],
        nonlinear: true,
        description: "Simplified Child-Langmuir triode with grid-controlled plate current and cutoff",
        params: TRIODE_PARAMS,
    },
    ModelSpec {
        kind: "unijunction",
        label: "Unijunction transistor",
        terminals: &["emitter", "b1", "b2"],
        nonlinear: true,
        description: "Emitter peak-triggered latching device with an interbase resistor and valley-current dropout",
        params: UNIJUNCTION_PARAMS,
    },
    ModelSpec {
        kind: "varactor",
        label: "Varactor",
        terminals: &["anode", "cathode"],
        nonlinear: true,
        description: "Junction capacitor with depletion capacitance that decreases under reverse bias",
        params: VARACTOR_PARAMS,
    },
    ModelSpec {
        kind: "triac",
        label: "TRIAC",
        terminals: &["mt1", "mt2", "gate"],
        nonlinear: true,
        description: "Simplified bidirectional gate-triggered latching switch with holding-current dropout",
        params: TRIAC_PARAMS,
    },
    ModelSpec {
        kind: "scr",
        label: "SCR",
        terminals: &["anode", "cathode", "gate"],
        nonlinear: true,
        description: "Simplified gate-triggered latching rectifier with gate-current pickup and anode holding-current dropout",
        params: SCR_PARAMS,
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

pub fn parse_custom_transformer_description(
    description: &str,
) -> Result<CustomTransformerDescription, &'static str> {
    if description.is_empty() || description.len() > 512 {
        return Err("winding_description must contain 1 to 512 bytes");
    }

    let mut ratios = Vec::new();
    let mut separators = Vec::new();
    let mut token = String::new();
    for character in description.chars() {
        if matches!(character, ',' | '+' | ':')
            && !(character == '+' && matches!(token.chars().last(), Some('e' | 'E')))
        {
            if token.trim().is_empty() {
                return Err("winding_description has an empty winding");
            }
            let ratio = token
                .trim()
                .parse::<f64>()
                .map_err(|_| "winding_description contains an invalid turns ratio")?;
            if !ratio.is_finite() || ratio == 0.0 || ratio.abs() > 1e6 {
                return Err("winding turns ratios must be finite, nonzero and at most 1e6");
            }
            ratios.push(ratio);
            separators.push(character);
            token.clear();
        } else {
            token.push(character);
        }
    }
    if token.trim().is_empty() {
        return Err("winding_description has an empty winding");
    }
    let ratio = token
        .trim()
        .parse::<f64>()
        .map_err(|_| "winding_description contains an invalid turns ratio")?;
    if !ratio.is_finite() || ratio == 0.0 || ratio.abs() > 1e6 {
        return Err("winding turns ratios must be finite, nonzero and at most 1e6");
    }
    ratios.push(ratio);

    if ratios.len() < 2 || ratios.len() > 16 || separators.len() + 1 != ratios.len() {
        return Err("winding_description must define 2 to 16 windings");
    }
    let colons: Vec<usize> = separators
        .iter()
        .enumerate()
        .filter_map(|(index, separator)| (*separator == ':').then_some(index))
        .collect();
    if colons.len() != 1 || colons[0] + 1 == ratios.len() {
        return Err(
            "winding_description must separate primary and secondary windings with one ':'",
        );
    }
    let primary_count = colons[0] + 1;
    let mut next_node = 0;
    let mut windings = Vec::with_capacity(ratios.len());
    for (index, ratio) in ratios.into_iter().enumerate() {
        let node_a = if index > 0 && separators[index - 1] == '+' {
            next_node - 1
        } else {
            next_node
        };
        let node_b = node_a + 1;
        next_node = node_b + 1;
        windings.push(CustomWinding {
            ratio,
            node_a,
            node_b,
            primary: index < primary_count,
        });
    }
    if next_node > 32 {
        return Err("winding_description uses too many terminals");
    }
    Ok(CustomTransformerDescription {
        windings,
        node_count: next_node,
        separators,
    })
}

pub fn default_custom_transformer_description(terminal_count: usize) -> Option<String> {
    if !(4..=32).contains(&terminal_count) {
        return None;
    }
    let (primary, secondary_count) = if terminal_count % 2 == 1 {
        ("1+1", (terminal_count - 5) / 2)
    } else {
        ("1", terminal_count / 2 - 2)
    };
    let secondary = std::iter::repeat_n("1", secondary_count)
        .collect::<Vec<_>>()
        .join(",");
    Some(format!(
        "{primary}:1{suffix}",
        suffix = if secondary.is_empty() {
            String::new()
        } else {
            format!(",{secondary}")
        }
    ))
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
            "voltage_rail",
            "variable_rail",
            "clock_source",
            "sweep_source",
            "resistor",
            "voltage_source",
            "vcvs",
            "vccs",
            "cccs",
            "ccvs",
            "current_conveyor",
            "opamp",
            "delay_buffer",
            "monostable",
            "comparator",
            "schmitt_trigger",
            "current_source",
            "capacitor",
            "inductor",
            "diode",
            "led",
            "zener",
            "diac",
            "triac",
            "varactor",
            "unijunction",
            "triode",
            "switch",
            "bjt",
            "jfet",
            "darlington",
            "scr",
            "mosfet",
            "vactrol",
            "phototransistor_opto",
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
    fn capacitor_esr_must_be_non_negative() {
        let capacitor = model_spec("capacitor").unwrap();
        let esr = capacitor.param("series_resistance_ohm").unwrap();
        assert!(check_model_param_value("capacitor", esr, 0.0).is_none());
        assert!(check_model_param_value("capacitor", esr, 1.0).is_none());
        assert_eq!(
            check_model_param_value("capacitor", esr, -1.0),
            Some("must be non-negative")
        );
    }

    #[test]
    fn capacitor_polarized_params_are_validated() {
        let capacitor = model_spec("capacitor").unwrap();
        let polarized = capacitor.param("polarized").unwrap();
        assert!(check_model_param_value("capacitor", polarized, 0.0).is_none());
        assert!(check_model_param_value("capacitor", polarized, 1.0).is_none());
        assert_eq!(
            check_model_param_value("capacitor", polarized, 2.0),
            Some("must be 0.0 or 1.0")
        );
        let limit = capacitor.param("max_reverse_voltage_v").unwrap();
        assert_eq!(limit.default, 1.0);
        assert!(check_model_param_value("capacitor", limit, 0.0).is_none());
        assert_eq!(
            check_model_param_value("capacitor", limit, -1.0),
            Some("must be non-negative")
        );
    }

    #[test]
    fn scr_registry_and_conductance_bounds_are_valid() {
        let scr = model_spec("scr").unwrap();
        assert_eq!(scr.terminals, &["anode", "cathode", "gate"]);
        assert_eq!(scr.default_params()["gate_trigger_current_a"], 1e-3);
        assert!(
            check_model_param_value("scr", scr.param("on_resistance_ohm").unwrap(), 1e-12)
                .is_some()
        );
        assert!(
            check_model_param_value("scr", scr.param("gate_resistance_ohm").unwrap(), 1e-12)
                .is_some()
        );
        assert!(
            check_model_param_value("scr", scr.param("holding_current_a").unwrap(), 1e-3).is_none()
        );
    }

    #[test]
    fn new_semiconductor_parameters_have_finite_model_limits() {
        let jfet = model_spec("jfet").unwrap();
        assert!(check_model_param_value("jfet", jfet.param("idss_a").unwrap(), 1e-12).is_none());
        assert!(
            check_model_param_value("jfet", jfet.param("pinch_off_v").unwrap(), 1e-6).is_none()
        );
        assert!(check_model_param_value("jfet", jfet.param("pinch_off_v").unwrap(), 0.0).is_some());
        let darlington = model_spec("darlington").unwrap();
        assert!(
            check_model_param_value("darlington", darlington.param("beta").unwrap(), 1e9).is_none()
        );
        assert!(
            check_model_param_value("darlington", darlington.param("beta").unwrap(), 1e10)
                .is_some()
        );
        assert!(
            check_model_param_value("darlington", darlington.param("emission").unwrap(), 1e-3)
                .is_none()
        );
        assert!(
            check_model_param_value("darlington", darlington.param("emission").unwrap(), 1e-4)
                .is_some()
        );
    }

    #[test]
    fn led_display_parameters_are_bounded_and_have_reference_defaults() {
        let led = model_spec("led").unwrap();
        assert_eq!(led.default_params()["color_r"], 1.0);
        assert_eq!(led.default_params()["color_g"], 0.0);
        assert_eq!(led.default_params()["color_b"], 0.0);
        assert_eq!(led.default_params()["max_brightness_current_a"], 0.01);
        for key in ["color_r", "color_g", "color_b"] {
            let spec = led.param(key).unwrap();
            assert!(check_model_param_value("led", spec, 0.0).is_none());
            assert!(check_model_param_value("led", spec, 1.0).is_none());
            assert!(check_model_param_value("led", spec, -0.01).is_some());
            assert!(check_model_param_value("led", spec, 1.01).is_some());
        }
        let brightness = led.param("max_brightness_current_a").unwrap();
        assert!(check_model_param_value("led", brightness, 0.01).is_none());
        assert!(check_model_param_value("led", brightness, 0.0).is_some());
    }

    #[test]
    fn custom_transformer_description_maps_taps_and_polarity() {
        let parsed = parse_custom_transformer_description("1+1:-2,0.5").unwrap();
        assert_eq!(parsed.node_count, 7);
        assert_eq!(parsed.windings.len(), 4);
        assert_eq!(
            (parsed.windings[0].node_a, parsed.windings[0].node_b),
            (0, 1)
        );
        assert_eq!(
            (parsed.windings[1].node_a, parsed.windings[1].node_b),
            (1, 2)
        );
        assert_eq!(
            (parsed.windings[2].node_a, parsed.windings[2].node_b),
            (3, 4)
        );
        assert_eq!(
            (parsed.windings[3].node_a, parsed.windings[3].node_b),
            (5, 6)
        );
        assert!(parsed.windings[0].primary && parsed.windings[1].primary);
        assert!(!parsed.windings[2].primary && !parsed.windings[3].primary);
        assert_eq!(parsed.windings[2].ratio, -2.0);
    }

    #[test]
    fn relay_delay_metadata_accepts_zero_and_rejects_negative_values() {
        for kind in ["relay_coil", "relay_spdt"] {
            for key in ["pickup_delay_s", "dropout_delay_s", "current_filter_s"] {
                let spec =
                    param_spec(kind, key).expect("relay delay must be editable and persisted");
                assert_eq!(check_model_param_value(kind, spec, 0.0), None);
                assert_eq!(check_model_param_value(kind, spec, 0.03), None);
                assert!(check_model_param_value(kind, spec, -0.01).is_some());
            }
        }
    }

    #[test]
    fn custom_transformer_description_rejects_bad_separators_and_ratios() {
        for description in ["", "1:1:1", "1:0", "1,,1", "1:", ":1", "1e999:1"] {
            assert!(
                parse_custom_transformer_description(description).is_err(),
                "accepted invalid description {description:?}"
            );
        }
    }

    #[test]
    fn custom_transformer_default_description_matches_terminal_count() {
        for (terminals, description) in [(4, "1:1"), (5, "1+1:1"), (6, "1:1,1")] {
            let actual = default_custom_transformer_description(terminals).unwrap();
            assert_eq!(actual, description);
            assert_eq!(
                parse_custom_transformer_description(&actual)
                    .unwrap()
                    .node_count,
                terminals
            );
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
    if matches!(
        spec.key,
        "max_vds_v"
            | "max_id_a"
            | "series_resistance_ohm"
            | "max_reverse_voltage_v"
            | "avalanche_be_v"
            | "avalanche_bc_v"
            | "avalanche_noise_v"
    ) && value < 0.0
    {
        return Some("must be non-negative");
    }
    None
}

pub fn check_model_param_value(kind: &str, spec: &ParamSpec, value: f64) -> Option<&'static str> {
    if let Some(reason) = check_param_value(spec, value) {
        return Some(reason);
    }
    match (kind, spec.key) {
        ("vcvs" | "vccs", "input_count")
            if !(1.0..=8.0).contains(&value) || value.fract() != 0.0 =>
        {
            Some("must be an integer from 1 through 8")
        }
        ("vcvs" | "ccvs", "offset_v") | ("vccs" | "cccs", "offset_a") if value.abs() > 1e12 => {
            Some("magnitude must be at most 1e12")
        }
        ("vcvs" | "vccs", "input_b_trim") if value.abs() > 1e12 => {
            Some("magnitude must be at most 1e12")
        }
        ("delay_buffer", "delay_s") if value < 0.0 => Some("must be nonnegative"),
        ("delay_buffer", "high_voltage_v") if value < 0.0 => Some("must be nonnegative"),
        ("monostable", "delay_s") if value < 0.0 => Some("must be nonnegative"),
        ("monostable", "high_voltage_v") if value < 0.0 => Some("must be nonnegative"),
        ("phototransistor_opto", "dark_current_a") if value < 0.0 => Some("must be nonnegative"),
        ("opamp_powered", "output_headroom_v") if value < 0.0 => Some("must be nonnegative"),
        ("opamp_powered", "output_current_limit_a") if value < 0.0 => {
            Some("must be nonnegative; zero disables current limiting")
        }
        ("current_conveyor", "gain") if value.abs() > 1e6 => Some("magnitude must be at most 1e6"),
        ("ota", "bias_current_a") if value > 1.0 => Some("must be at most 1 A"),
        ("ota", "thermal_voltage_v") if value > 1.0 => Some("must be at most 1 V"),
        ("ota", "output_resistance_ohm") if value > 1e15 => Some("must be at most 1e15 ohms"),
        ("ota_circuitjs", "positive_supply_v") if !(5.0..=20.0).contains(&value) => {
            Some("must be in [5, 20] V")
        }
        ("ota_circuitjs", "negative_supply_v") if !(-20.0..=-5.0).contains(&value) => {
            Some("must be in [-20, -5] V")
        }
        ("ota_circuitjs", "thermal_voltage_v") if value > 1.0 => Some("must be at most 1 V"),
        ("ota_circuitjs", "output_resistance_ohm") if value > 1e15 => {
            Some("must be at most 1e15 ohms")
        }
        ("norton_amp", "transimpedance_ohm") if value > 1e15 => Some("must be at most 1e15 ohms"),
        ("diode" | "led" | "zener", "is_a") if value > 1e6 => Some("must be at most 1e6 A"),
        ("diode" | "led" | "zener", "emission") if !(1e-3..=100.0).contains(&value) => {
            Some("must be in [1e-3, 100]")
        }
        ("diode" | "led", "breakdown_v") if value > 1e6 => Some("must be at most 1e6 V"),
        ("diode" | "led" | "zener", "series_resistance_ohm") if value > 1e9 => {
            Some("must be at most 1e9 ohms")
        }
        ("led", "color_r" | "color_g" | "color_b") if !(0.0..=1.0).contains(&value) => {
            Some("must be in [0, 1]")
        }
        ("switch_dpdt", "overlap_time_s") if value < 0.0 => Some("must be nonnegative"),
        ("potentiometer", "wiper_pin_offset") if value.abs() > 1e6 => {
            Some("magnitude must be at most 1e6")
        }
        (
            "relay_coil" | "relay_spdt",
            "pickup_delay_s" | "dropout_delay_s" | "current_filter_s",
        ) if value < 0.0 => Some("must be nonnegative"),
        ("jfet", "idss_a") if value > 1e6 => Some("must be at most 1e6 A"),
        ("jfet", "pinch_off_v") if !(1e-6..=1e6).contains(&value) => {
            Some("must be in [1e-6, 1e6] V")
        }
        ("darlington", "beta") if value > 1e9 => Some("must be at most 1e9"),
        ("darlington", "is_a") if value > 1e-3 => Some("must be at most 1e-3 A"),
        ("darlington", "emission") if value < 1e-3 => Some("must be at least 1e-3"),
        ("bjt", "avalanche_be_v" | "avalanche_bc_v") if value > 1e6 => {
            Some("must be at most 1e6 V")
        }
        ("bjt", "avalanche_noise_v") if value > 1e6 => Some("must be at most 1e6 V"),
        ("bjt", "avalanche_current_a") if value > 1.0 => Some("must be at most 1 A"),
        ("bjt", "avalanche_knee_v") if value > 1e6 => Some("must be at most 1e6 V"),
        ("darlington", "emission") if value > 100.0 => Some("must be at most 100"),
        ("scr", "gate_trigger_current_a") if value > 1e3 => Some("must be at most 1e3 A"),
        ("scr", "gate_forward_voltage_v") if value > 100.0 => Some("must be at most 100 V"),
        ("scr", "gate_resistance_ohm") if !(1e-6..=1e9).contains(&value) => {
            Some("must be in [1e-6, 1e9] ohms")
        }
        ("scr", "holding_current_a") if value > 1e6 => Some("must be at most 1e6 A"),
        ("scr", "on_voltage_v") if value > 1e3 => Some("must be at most 1e3 V"),
        ("scr", "on_resistance_ohm") if !(1e-6..=1e9).contains(&value) => {
            Some("must be in [1e-6, 1e9] ohms")
        }
        ("scr", "off_conductance_s") if value > 1e3 => Some("must be at most 1e3 S"),
        ("diac", "breakover_voltage_v" | "on_voltage_v") if value > 1e3 => {
            Some("must be at most 1e3 V")
        }
        ("diac", "holding_current_a") if value > 1e6 => Some("must be at most 1e6 A"),
        ("diac", "on_resistance_ohm") if !(1e-6..=1e9).contains(&value) => {
            Some("must be in [1e-6, 1e9] ohms")
        }
        ("diac", "off_conductance_s") if value > 1e3 => Some("must be at most 1e3 S"),
        ("triac", "gate_trigger_current_a") if value > 1e3 => Some("must be at most 1e3 A"),
        ("triac", "gate_forward_voltage_v") if value > 100.0 => Some("must be at most 100 V"),
        ("triac", "gate_resistance_ohm") if !(1e-6..=1e9).contains(&value) => {
            Some("must be in [1e-6, 1e9] ohms")
        }
        ("triac", "holding_current_a") if value > 1e6 => Some("must be at most 1e6 A"),
        ("triac", "on_voltage_v") if value > 1e3 => Some("must be at most 1e3 V"),
        ("triac", "on_resistance_ohm") if !(1e-6..=1e9).contains(&value) => {
            Some("must be in [1e-6, 1e9] ohms")
        }
        ("triac", "off_conductance_s") if value > 1e3 => Some("must be at most 1e3 S"),
        ("varactor", "capacitance_f") if !(1e-18..=1.0).contains(&value) => {
            Some("must be in [1e-18, 1] F")
        }
        ("varactor", "junction_voltage_v") if !(1e-6..=1e6).contains(&value) => {
            Some("must be in [1e-6, 1e6] V")
        }
        ("varactor", "grading_coefficient") if !(1e-3..=1.0).contains(&value) => {
            Some("must be in [1e-3, 1]")
        }
        ("varactor", "initial_voltage_v") if value.abs() > 1e6 => {
            Some("magnitude must be at most 1e6 V")
        }
        ("unijunction", "intrinsic_standoff_ratio") if !(1e-3..1.0).contains(&value) => {
            Some("must be in [1e-3, 1)")
        }
        ("unijunction", "interbase_resistance_ohm" | "on_resistance_ohm")
            if !(1e-6..=1e9).contains(&value) =>
        {
            Some("must be in [1e-6, 1e9] ohms")
        }
        ("unijunction", "peak_voltage_offset_v" | "valley_voltage_v") if value > 1e3 => {
            Some("must be at most 1e3 V")
        }
        ("unijunction", "valley_current_a") if value > 1e6 => Some("must be at most 1e6 A"),
        ("unijunction", "off_conductance_s") if value > 1e3 => Some("must be at most 1e3 S"),
        ("triode", "amplification_factor") if value > 1e3 => Some("must be at most 1e3"),
        ("triode", "perveance_a_per_v_3_2") if value > 1.0 => Some("must be at most 1 A/V^(3/2)"),
        _ => None,
    }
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
