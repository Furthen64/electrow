# Future AC analysis mode

AC analysis would complement the existing transient simulation with a frequency-domain small-signal analysis. It should calculate a DC operating point, linearize nonlinear devices around that point, and solve the resulting complex-valued circuit equations across a configurable frequency sweep.

Potential results include gain, phase, impedance, and Bode plots. AC sources need separate small-signal magnitude and phase settings; their transient waveform settings should remain independent. Explicit and automatic voltage references should use the same semantics as the rest of the simulator.

Design and validation should cover floating sections, multiple sources, reactive components, nonlinear operating points, singular circuits, and comparisons with known analytical results. This is a future feature, not an implementation of AC analysis.
