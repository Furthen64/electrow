# 24. Audio, data and embedding

## Current behavior

Electrow returns current snapshots through a local API. It has no sampled input component, data recorder, audio playback or WAV output. CircuitJS examples and the Vactrol fork provide references for audio and sampled data workflows.

## Work

- [ ] Define a bounded sampled input format with timestamps or a fixed rate, units and repeat/hold behavior. Add data input and export, building on [Task 14](14-scope-channels-and-acquisition.md) for recorded output.
- [ ] Add audio file input with documented channel selection, amplitude mapping and end-of-file behavior. Keep source sampling keyed to simulated time.
- [ ] Add audio output with a documented sample clock, interpolation/resampling, clipping and WAV encoding. Use accepted engine samples and retain the solver's independent timestep control. Add browser playback after file output is verified.
- [ ] Assess the CircuitJS embedding use cases, starting with a read-only circuit view and measurement access. If adding external voltage inputs and controlled simulation from a host page, define the commands, origin rules and circuit lifetime explicitly.

## Acceptance checks

- [ ] Feed a known data trace into a circuit and verify timing and reset behavior. Export measured data and check timestamps, units and sample counts.
- [ ] Process a short known tone through a simple filter. Verify WAV rate, duration, channel count, clipping and measured attenuation with variable solver steps.
- [ ] Load a same-origin embedding example and exercise its supported controls. Verify origin and payload handling for any external control interface.

Electrow entry points are [engine stepping and snapshots](../engine/src/lib.rs), [worker client](../backend/engine_client.py) and [browser transport](../web/js/transport.js). CircuitJS behavior references include `DataInputElm.java`, `DataRecorderElm.java`, `AudioInputElm.java`, `AudioOutputElm.java`, `ExtVoltageElm.java` and the reference `war/jsinterface.html`. See the existing [fork feature analysis](../Docs/fork-features.md).
