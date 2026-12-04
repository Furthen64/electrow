"""Python-side API tests against the real Rust worker and HTTP server."""

import json
import os
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from http.server import ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

CIRCUITS_DIR = tempfile.TemporaryDirectory()
os.environ["ELECTROW_CIRCUITS_DIR"] = CIRCUITS_DIR.name

from backend import server
from backend.engine_client import EngineClient, EngineError


def http_json(base, path, payload=None, headers=None):
    request_headers = {"Content-Type": "application/json"}
    if headers:
        request_headers.update(headers)
    data = json.dumps(payload).encode() if payload is not None else None
    request = urllib.request.Request(base + path, data=data, headers=request_headers)
    try:
        with urllib.request.urlopen(request, timeout=5) as response:
            return response.status, json.loads(response.read())
    except urllib.error.HTTPError as error:
        with error:
            return error.code, json.loads(error.read())


class EngineClientTests(unittest.TestCase):
    def setUp(self):
        self.client = EngineClient()

    def tearDown(self):
        self.client.stop()

    def test_protocol_and_revisions(self):
        hello = self.client.hello()
        self.assertEqual(hello["protocol"], 1)
        created = self.client.command("create", {"circuit_id": "api-test"})
        self.assertEqual(created["revision"], 1)
        with self.assertRaises(EngineError) as stale:
            self.client.command("parameter_edit", {
                "base_revision": 99,
                "element_id": "r1",
                "params": {"resistance_ohm": 1000},
            })
        self.assertEqual(stale.exception.code, "stale_revision")

    def test_unknown_command_and_invalid_document(self):
        self.client.command("create")
        with self.assertRaises(EngineError) as unknown:
            self.client.command("nonexistent")
        self.assertEqual(unknown.exception.code, "unknown_command")
        with self.assertRaises(EngineError) as invalid:
            self.client.command("load_circuit", {
                "format": "electrow-json",
                "dump": json.dumps({"format": "electrow-circuit", "version": 99}),
            })
        self.assertEqual(invalid.exception.code, "invalid_document")

    def test_shareable_link_round_trip(self):
        decoded = self.client.command("decode_link", {
            "kind": "electrow",
            "payload": "JCAxCg",
        })
        self.assertTrue(decoded["text"].startswith("$ "))

        self.client.command("create", {"circuit_id": "link-api"})
        self.client.command("topology_edit", {
            "base_revision": 1,
            "ops": [{
                "op": "add",
                "element_id": "r1",
                "kind": "resistor",
                "node_ids": ["n0", "n1"],
                "geometry": {"x1": 100, "y1": 50, "x2": 180, "y2": 50},
            }],
        })
        encoded = self.client.command("encode_link", {})
        self.assertEqual(encoded["format"], "text")
        self.assertEqual(encoded["element_count"], 1)
        self.assertTrue(encoded["payload"])

        decoded = self.client.command("decode_link", {
            "kind": "electrow",
            "payload": encoded["payload"],
        })
        preview = self.client.command("import_preview", {
            "format": "text",
            "dump": decoded["text"],
        })
        self.assertEqual(preview["element_count"], 1)

        with self.assertRaises(EngineError) as oversized:
            self.client.command("decode_link", {
                "kind": "electrow",
                "payload": "A" * 40_000,
            })
        self.assertEqual(oversized.exception.code, "link_too_large")

    def test_step_snapshot_and_subscription(self):
        self.client.command("create", {"circuit_id": "api-step"})
        self.client.command("topology_edit", {
            "base_revision": 1,
            "ops": [
                {"op": "add", "element_id": "g", "kind": "ground", "node_ids": ["n0"]},
                {"op": "add", "element_id": "v1", "kind": "voltage_source", "node_ids": ["n0", "n1"]},
                {"op": "add", "element_id": "r1", "kind": "resistor", "node_ids": ["n1", "n0"]},
            ],
        })
        self.client.command("subscribe", {
            "stream_id": "scope-1",
            "signals": [{
                "id": "vout",
                "element_id": "r1",
                "quantity": "voltage",
                "unit": "V",
            }],
        })
        self.client.command("step", {"dt_s": 5e-6, "steps": 10})
        snapshot = self.client.command("snapshot")
        self.assertAlmostEqual(snapshot["simulation_time_s"], 5e-5, places=12)
        self.assertEqual(len(snapshot["measurements"]), 1)
        self.client.command("reset")
        self.assertEqual(self.client.command("snapshot")["simulation_time_s"], 0.0)

    def test_open_loop_blocks_run_and_step_until_repaired(self):
        client = self.client
        client.command("create", {"circuit_id": "api-open-loop"})
        client.command("topology_edit", {
            "base_revision": 1,
            "ops": [
                {"op": "add", "element_id": "g", "kind": "ground", "node_ids": ["gnd"]},
                {"op": "add", "element_id": "v", "kind": "voltage_source", "node_ids": ["gnd", "n1"]},
                {"op": "add", "element_id": "r1", "kind": "resistor", "node_ids": ["n1", "n2"]},
                {"op": "add", "element_id": "r2", "kind": "resistor", "node_ids": ["n2", "gnd"]},
            ],
        })
        client.command("run")
        self.assertTrue(client.command("snapshot")["closed_loop"])
        client.command("topology_edit", {
            "base_revision": client.command("snapshot")["revision"],
            "ops": [{"op": "connect", "element_id": "r2", "node_ids": ["n2", "n3"]}],
        })
        snapshot = client.command("snapshot")
        self.assertFalse(snapshot["closed_loop"])
        self.assertEqual(snapshot["status"], "failed")
        self.assertFalse(snapshot["running"])
        self.assertIn("open_path", [d["kind"] for d in snapshot["diagnostics"]])
        with self.assertRaises(EngineError) as refused_run:
            client.command("run")
        self.assertEqual(refused_run.exception.code, "open_loop")
        with self.assertRaises(EngineError) as refused_step:
            client.command("step", {"dt_s": 5e-6, "steps": 1})
        self.assertEqual(refused_step.exception.code, "open_loop")

        client.command("topology_edit", {
            "base_revision": client.command("snapshot")["revision"],
            "ops": [{"op": "connect", "element_id": "r2", "node_ids": ["n2", "gnd"]}],
        })
        snapshot = client.command("snapshot")
        self.assertTrue(snapshot["closed_loop"])
        self.assertEqual(snapshot["status"], "ready")
        client.command("run")
        self.assertTrue(client.command("snapshot")["running"])

    def test_acquisition_command_returns_each_accepted_step(self):
        self.client.command("create", {"circuit_id": "api-acquisition"})
        self.client.command("topology_edit", {
            "base_revision": 1,
            "ops": [
                {"op": "add", "element_id": "g", "kind": "ground", "node_ids": ["gnd"]},
                {"op": "add", "element_id": "v", "kind": "voltage_source", "node_ids": ["gnd", "n1"]},
                {"op": "add", "element_id": "r", "kind": "resistor", "node_ids": ["n1", "gnd"]},
            ],
        })
        self.client.command("parameter_edit", {"base_revision": 2, "element_id": "v", "params": {"voltage_v": 5}})
        self.client.command("parameter_edit", {"base_revision": 3, "element_id": "r", "params": {"resistance_ohm": 1000}})
        self.client.command("subscribe", {
            "stream_id": "scope",
            "signals": [{"id": "vout", "element_id": "r", "quantity": "voltage", "unit": "V"}],
        })
        self.client.command("step", {"dt_s": 5e-6, "steps": 7})
        first = self.client.command("acquire", {"cursor": 0, "epoch": 0, "limit": 3})
        self.assertEqual(len(first["samples"]), 3)
        self.assertEqual(first["samples"][0]["cursor"], 1)
        self.assertEqual(first["samples"][0]["values"]["vout"], -5)
        self.assertEqual(first["samples"][0]["gap_before"], False)
        second = self.client.command("acquire", {"cursor": first["next_cursor"], "epoch": first["epoch"]})
        self.assertEqual(len(second["samples"]), 4)
        self.assertGreater(second["samples"][0]["time_s"], first["samples"][-1]["time_s"])
        self.client.command("reset")
        reset = self.client.command("acquire", {"cursor": second["next_cursor"], "epoch": second["epoch"]})
        self.assertTrue(reset["reset"])
        self.assertEqual(reset["samples"], [])

    def test_node_differential_power_and_unavailable_signals(self):
        self.client.command("create", {"circuit_id": "api-measurements"})
        self.client.command("topology_edit", {
            "base_revision": 1,
            "ops": [
                {"op": "add", "element_id": "g", "kind": "ground", "node_ids": ["gnd"]},
                {"op": "add", "element_id": "v", "kind": "voltage_source", "node_ids": ["gnd", "n1"]},
                {"op": "add", "element_id": "r", "kind": "resistor", "node_ids": ["n1", "gnd"]},
            ],
        })
        self.client.command("parameter_edit", {
            "base_revision": 2,
            "element_id": "v",
            "params": {"voltage_v": 10},
        })
        self.client.command("parameter_edit", {
            "base_revision": 3,
            "element_id": "r",
            "params": {"resistance_ohm": 1000},
        })
        self.client.command("step", {"dt_s": 5e-6, "steps": 1})
        self.client.command("subscribe", {
            "stream_id": "quantities",
            "signals": [
                {"id": "node", "element_id": "", "quantity": "node_voltage", "unit": "V", "node_id": "n1"},
                {"id": "diff", "element_id": "", "quantity": "differential_voltage", "unit": "V", "node_id": "n1", "reference_node_id": "gnd"},
                {"id": "power", "element_id": "r", "quantity": "power", "unit": "W"},
                {"id": "missing", "element_id": "", "quantity": "node_voltage", "unit": "V", "node_id": "absent"},
            ],
        })
        measurements = {m["id"]: m for m in self.client.command("snapshot")["measurements"]}
        self.assertAlmostEqual(measurements["node"]["value"], -10.0, places=9)
        self.assertTrue(measurements["node"]["available"])
        self.assertAlmostEqual(measurements["diff"]["value"], -10.0, places=9)
        self.assertTrue(measurements["diff"]["available"])
        self.assertAlmostEqual(measurements["power"]["value"], 0.1, places=9)
        self.assertEqual(measurements["power"]["unit"], "W")
        self.assertFalse(measurements["missing"]["available"])
        self.assertEqual(measurements["missing"]["value"], 0)
        with self.assertRaises(EngineError) as bad:
            self.client.command("subscribe", {
                "stream_id": "bad",
                "signals": [{"id": "bad", "element_id": "", "quantity": "node_voltage", "unit": "V", "node_id": ""}],
            })
        self.assertEqual(bad.exception.code, "bad_request")

    def test_read_does_not_use_windows_incompatible_select(self):
        import select
        from unittest import mock

        def windows_select(*_args, **_kwargs):
            raise OSError("[WinError 10093] select.select does not support pipes on Windows")

        with mock.patch.object(select, "select", side_effect=windows_select):
            hello = self.client.hello()
            created = self.client.command("create", {"circuit_id": "pipe-test"})
        self.assertEqual(hello["protocol"], 1)
        self.assertEqual(created["revision"], 1)

    def test_timeout_resets_worker(self):
        from unittest import mock

        with mock.patch("backend.engine_client.READ_TIMEOUT_S", 0.1), \
             mock.patch.object(EngineClient, "_reader_loop", lambda self, stdout, responses: None):
            with self.assertRaises(RuntimeError) as timed_out:
                self.client.hello()
        self.assertIn("did not respond", str(timed_out.exception))
        self.assertIsNone(self.client.process)


class SettingsAndDcTests(unittest.TestCase):
    def setUp(self):
        self.client = EngineClient()

    def tearDown(self):
        self.client.stop()

    def test_set_settings_round_trips_snapshot_and_export(self):
        self.client.command("create", {"circuit_id": "settings-test"})
        result = self.client.command("set_settings", {
            "min_dt_s": 1e-9, "max_dt_s": 1e-3, "adaptive": False,
        })
        self.assertEqual(result["adaptive"], False)
        with self.assertRaises(EngineError) as invalid:
            self.client.command("set_settings", {"min_dt_s": 1e-3, "max_dt_s": 1e-4})
        self.assertEqual(invalid.exception.code, "bad_request")
        snapshot = self.client.command("snapshot")
        self.assertEqual(snapshot["settings"]["adaptive"], False)
        self.assertEqual(snapshot["settings"]["min_dt_s"], 1e-9)
        exported = self.client.command("export_circuit")
        self.assertEqual(exported["options"]["adjust_time_step"], False)
        self.assertEqual(exported["options"]["min_time_step_s"], 1e-9)

    def test_dc_command_solves_divider(self):
        ops = []
        for idx, (kind, nodes) in enumerate([
            ("ground", ["gnd"]), ("voltage_source", ["n1", "gnd"]),
            ("resistor", ["n1", "n2"]), ("resistor", ["n2", "gnd"]),
        ]):
            ops.append({"op": "add", "element_id": ["g1", "v1", "r1", "r2"][idx],
                        "kind": kind, "node_ids": nodes})
        self.client.command("create", {"circuit_id": "dc-test"})
        self.client.command("topology_edit", {"base_revision": 1, "ops": ops})
        self.client.command("parameter_edit", {
            "base_revision": 2, "element_id": "v1", "params": {"voltage_v": 10.0},
        })
        self.client.command("parameter_edit", {
            "base_revision": 3, "element_id": "r1", "params": {"resistance_ohm": 1000.0},
        })
        self.client.command("parameter_edit", {
            "base_revision": 4, "element_id": "r2", "params": {"resistance_ohm": 1000.0},
        })
        result = self.client.command("dc")
        self.assertTrue(result["converged"])
        snapshot = self.client.command("snapshot")
        node_voltages = {n["id"]: n["voltage_v"] for n in snapshot["nodes"]}
        self.assertAlmostEqual(node_voltages["n2"], 5.0, places=3)

    def test_set_speed_validates_and_reports(self):
        result = self.client.set_speed_payload({"speed": 2.5})
        self.assertEqual(result["speed"], 2.5)
        with self.assertRaises(ValueError):
            self.client.set_speed_payload({"speed": 0})
        with self.assertRaises(ValueError):
            self.client.set_speed_payload({"speed": "fast"})


class SpstToggleTests(unittest.TestCase):
    def setUp(self):
        self.client = EngineClient()

    def tearDown(self):
        self.client.stop()

    def test_run_stays_active_and_current_updates(self):
        client = self.client
        client.command("create", {"circuit_id": "run-switch"})
        client.command("topology_edit", {
            "base_revision": 1,
            "ops": [
                {"op": "add", "element_id": "v1", "kind": "voltage_source", "node_ids": ["n1", "gnd"]},
                {"op": "add", "element_id": "gnd1", "kind": "ground", "node_ids": ["gnd"]},
                {"op": "add", "element_id": "sw", "kind": "switch", "node_ids": ["n1", "n2"]},
                {"op": "add", "element_id": "r1", "kind": "resistor", "node_ids": ["n2", "gnd"]},
            ],
        })
        client.command("parameter_edit", {
            "base_revision": 2, "element_id": "v1", "params": {"voltage_v": 10.0},
        })
        client.command("subscribe", {
            "stream_id": "sw",
            "signals": [{"id": "i:sw", "element_id": "sw", "quantity": "current", "unit": "A"}],
        })
        client.command("run")
        client.command("step", {"dt_s": 5e-6, "steps": 100})
        closed = client.command("snapshot")["measurements"][0]["value"]
        self.assertGreater(closed, 0.0)
        run_state = client.command("snapshot")["running"]
        self.assertTrue(run_state)
        client.command("parameter_edit", {
            "base_revision": 3, "element_id": "sw", "params": {"closed": 0.0},
        })
        client.command("step", {"dt_s": 5e-6, "steps": 50})
        opened = client.command("snapshot")["measurements"][0]["value"]
        self.assertAlmostEqual(opened, 0.0, places=12)
        run_state = client.command("snapshot")["running"]
        self.assertTrue(run_state)

    def test_toggle_changes_engine_current(self):
        client = self.client
        client.command("create", {"circuit_id": "switch-demo"})
        client.command("topology_edit", {
            "base_revision": 1,
            "ops": [
                {"op": "add", "element_id": "v1", "kind": "voltage_source", "node_ids": ["n1", "gnd"]},
                {"op": "add", "element_id": "gnd1", "kind": "ground", "node_ids": ["gnd"]},
                {"op": "add", "element_id": "sw", "kind": "switch", "node_ids": ["n1", "n2"]},
                {"op": "add", "element_id": "r1", "kind": "resistor", "node_ids": ["n2", "gnd"]},
            ],
        })
        client.command("parameter_edit", {
            "base_revision": 2, "element_id": "v1", "params": {"voltage_v": 10.0},
        })
        client.command("subscribe", {
            "stream_id": "sw",
            "signals": [{"id": "i:sw", "element_id": "sw", "quantity": "current", "unit": "A"}],
        })
        client.command("step", {"dt_s": 5e-6, "steps": 200})
        closed = client.command("snapshot")["measurements"][0]["value"]
        self.assertGreater(closed, 0.0)
        client.command("parameter_edit", {
            "base_revision": 3, "element_id": "sw", "params": {"closed": 0.0},
        })
        client.command("step", {"dt_s": 5e-6, "steps": 50})
        opened = client.command("snapshot")["measurements"][0]["value"]
        self.assertAlmostEqual(opened, 0.0, places=12)
        client.command("parameter_edit", {
            "base_revision": 4, "element_id": "sw", "params": {"closed": 1.0},
        })
        client.command("step", {"dt_s": 5e-6, "steps": 50})
        reclosed = client.command("snapshot")["measurements"][0]["value"]
        self.assertGreater(reclosed, 0.0)


class RegistryAndAtomicEditTests(unittest.TestCase):
    def setUp(self):
        self.client = EngineClient()

    def tearDown(self):
        self.client.stop()

    def test_model_list_exposes_registry(self):
        result = self.client.command("model_list")
        kinds = {model["kind"]: model for model in result["models"]}
        self.assertIn("vactrol", kinds)
        self.assertEqual(len(kinds["vactrol"]["terminals"]), 4)
        self.assertEqual(kinds["vactrol"]["terminals"], ["led_anode", "led_cathode", "cell_a", "cell_b"])
        bjt = kinds["bjt"]
        keys = {param["key"] for param in bjt["params"]}
        self.assertIn("emission", keys)
        self.assertIn("pnp", keys)

    def test_multi_key_edit_rejects_atomically(self):
        self.client.command("create", {"circuit_id": "atomic"})
        self.client.command("topology_edit", {
            "base_revision": 1,
            "ops": [{"op": "add", "element_id": "d1", "kind": "diode", "node_ids": ["n0", "n1"]}],
        })
        with self.assertRaises(EngineError) as failure:
            self.client.command("parameter_edit", {
                "base_revision": 2,
                "element_id": "d1",
                "params": {"emission": 2.5, "is_a": -1.0},
            })
        self.assertEqual(failure.exception.code, "bad_request")
        snapshot = self.client.command("snapshot")
        self.assertEqual(snapshot["revision"], 2)
        # neither key applied
        export = self.client.command("export_circuit")
        element = next(e for e in export["elements"] if e["id"] == "d1")
        self.assertEqual(element["params"]["emission"], 1.0)
        self.assertEqual(element["params"]["is_a"], 1e-12)

    def test_repeat_edits_and_stale_revision(self):
        self.client.command("create", {"circuit_id": "stale"})
        self.client.command("topology_edit", {
            "base_revision": 1,
            "ops": [{"op": "add", "element_id": "r1", "kind": "resistor", "node_ids": ["n0", "n1"]}],
        })
        self.client.command("parameter_edit", {
            "base_revision": 2, "element_id": "r1",
            "params": {"resistance_ohm": 1000},
        })
        with self.assertRaises(EngineError) as stale:
            self.client.command("parameter_edit", {
                "base_revision": 2, "element_id": "r1",
                "params": {"resistance_ohm": 2000},
            })
        self.assertEqual(stale.exception.code, "stale_revision")
        self.client.command("parameter_edit", {
            "base_revision": 3, "element_id": "r1",
            "params": {"resistance_ohm": 2000},
        })
        export = self.client.command("export_circuit")
        element = next(e for e in export["elements"] if e["id"] == "r1")
        self.assertEqual(element["params"]["resistance_ohm"], 2000)

    def test_vactrol_terminal_order(self):
        self.client.command("create", {"circuit_id": "vactrol"})
        self.client.command("topology_edit", {
            "base_revision": 1,
            "ops": [{"op": "add", "element_id": "vact", "kind": "vactrol",
                     "node_ids": ["led_a", "led_k", "cell_a", "cell_b"]}],
        })
        export = self.client.command("export_circuit")
        element = next(e for e in export["elements"] if e["id"] == "vact")
        self.assertEqual(element["nodes"], ["led_a", "led_k", "cell_a", "cell_b"])

    def test_export_text_round_trip_and_skip_note(self):
        self.client.command("create", {"circuit_id": "export-text"})
        dump = (
            "$ 1 5.0E-6 10 63 10.0 62\n"
            "v 112 368 112 48 0 0 0 40.0 10.0 0.0\n"
            "r 112 48 240 48 0 1000\n"
            "g 112 368 112 368 0\n"
        )
        self.client.command("load_circuit", {"dump": dump, "format": "text"})
        result = self.client.command("export_text")
        self.assertEqual(result["type"], "text")
        self.assertTrue(result["text"].startswith("$ "))
        self.assertIn("r ", result["text"])
        self.assertEqual(result["skipped"], [])
        self.assertEqual(result["warnings"], [])

        # An element added without any geometry is reported as skipped
        self.client.command("topology_edit", {
            "base_revision": 2,
            "ops": [{"op": "add", "element_id": "d1", "kind": "diode",
                     "node_ids": ["n2", "n3"]}],
        })
        result = self.client.command("export_text")
        self.assertEqual([entry["element_id"] for entry in result["skipped"]], ["d1"])
        self.assertEqual(result["skipped"][0]["reason"], "missing geometry")


class HttpApiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.httpd = ThreadingHTTPServer(("127.0.0.1", 0), server.Handler)
        cls.thread = threading.Thread(target=cls.httpd.serve_forever, daemon=True)
        cls.thread.start()
        cls.base = f"http://127.0.0.1:{cls.httpd.server_address[1]}"

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()
        cls.httpd.server_close()
        server.engine.stop()

    def test_open_loop_error_maps_to_client_http_status(self):
        http_json(self.base, "/api/command", {
            "v": 1, "id": "ol-create", "cmd": "create", "args": {"circuit_id": "http-open-loop"},
        })
        http_json(self.base, "/api/command", {
            "v": 1, "id": "ol-topology", "cmd": "topology_edit", "args": {
                "base_revision": 1,
                "ops": [{"op": "add", "element_id": "r", "kind": "resistor", "node_ids": ["n0", "n1"]}],
            },
        })
        status, response = http_json(self.base, "/api/command", {
            "v": 1, "id": "ol-run", "cmd": "run", "args": {},
        })
        self.assertEqual(status, 400)
        self.assertEqual(response["error"]["code"], "open_loop")

    def test_acquisition_command_available_over_http(self):
        status, _ = http_json(self.base, "/api/command", {
            "v": 1, "id": "acq-create", "cmd": "create", "args": {"circuit_id": "http-acquisition"},
        })
        self.assertEqual(status, 200)
        status, _ = http_json(self.base, "/api/command", {
            "v": 1, "id": "acq-topology", "cmd": "topology_edit", "args": {
                "base_revision": 1,
                "ops": [
                    {"op": "add", "element_id": "g", "kind": "ground", "node_ids": ["gnd"]},
                    {"op": "add", "element_id": "v", "kind": "voltage_source", "node_ids": ["gnd", "n1"]},
                    {"op": "add", "element_id": "r", "kind": "resistor", "node_ids": ["n1", "gnd"]},
                ],
            },
        })
        self.assertEqual(status, 200)
        for revision, element, params in (
            (2, "v", {"voltage_v": 5}),
            (3, "r", {"resistance_ohm": 1000}),
        ):
            status, _ = http_json(self.base, "/api/command", {
                "v": 1, "id": f"acq-param-{revision}", "cmd": "parameter_edit", "args": {
                    "base_revision": revision, "element_id": element, "params": params,
                },
            })
            self.assertEqual(status, 200)
        status, _ = http_json(self.base, "/api/command", {
            "v": 1, "id": "acq-subscribe", "cmd": "subscribe", "args": {
                "stream_id": "http-scope",
                "signals": [{"id": "vout", "element_id": "r", "quantity": "voltage", "unit": "V"}],
            },
        })
        self.assertEqual(status, 200)
        http_json(self.base, "/api/command", {
            "v": 1, "id": "acq-step", "cmd": "step", "args": {"dt_s": 5e-6, "steps": 4},
        })
        status, response = http_json(self.base, "/api/command", {
            "v": 1, "id": "acq-page", "cmd": "acquire", "args": {"cursor": 0, "epoch": 0},
        })
        self.assertEqual(status, 200)
        self.assertEqual(len(response["result"]["samples"]), 4)
        self.assertEqual(response["result"]["samples"][0]["values"]["vout"], -5)

    def test_health_snapshot_and_command(self):
        status, health = http_json(self.base, "/api/health")
        self.assertEqual(status, 200)
        self.assertEqual(health["protocol"], 1)
        status, created = http_json(self.base, "/api/command", {
            "v": 1, "id": "py-1", "cmd": "create", "args": {},
        })
        self.assertEqual(status, 200)
        revision = created["result"]["revision"]
        self.assertGreaterEqual(revision, 1)
        status, snapshot = http_json(self.base, "/api/snapshot")
        self.assertEqual(status, 200)
        self.assertEqual(snapshot["result"]["revision"], revision)

    def test_geometry_round_trip_via_file_save_and_load(self):
        status, created = http_json(self.base, "/api/command", {"v": 1, "id": "rt-create", "cmd": "create", "args": {"circuit_id": "geometry-roundtrip"}})
        self.assertEqual(status, 200)
        status, added = http_json(self.base, "/api/command", {
            "v": 1, "id": "rt-add", "cmd": "topology_edit",
            "args": {"base_revision": 1, "ops": [{"op": "add", "element_id": "r1", "kind": "resistor", "node_ids": ["a", "b"], "geometry": {"x1": 100, "y1": 50, "x2": 180, "y2": 50}}]},
        })
        self.assertEqual(status, 200)
        status, saved = http_json(self.base, "/api/circuit/save", {"v": 1, "id": "rt-save", "name": "geometry-rt"})
        self.assertEqual(status, 200)
        http_json(self.base, "/api/command", {"v": 1, "id": "rt-reset", "cmd": "create", "args": {"circuit_id": "geometry-roundtrip-fresh"}})
        status, loaded = http_json(self.base, "/api/circuit/load", {"v": 1, "id": "rt-load", "name": "geometry-rt"})
        self.assertEqual(status, 200)
        status, export = http_json(self.base, "/api/command", {"v": 1, "id": "rt-export", "cmd": "export_circuit", "args": {}})
        self.assertEqual(status, 200)
        element = next(e for e in export["result"]["elements"] if e["id"] == "r1")
        self.assertEqual(element["geometry"]["x1"], 100)
        self.assertEqual(element["geometry"]["y1"], 50)
        self.assertEqual(element["geometry"]["x2"], 180)
        self.assertEqual(element["geometry"]["y2"], 50)

    def test_legacy_document_without_geometry_loads(self):
        legacy = server.CIRCUITS_ROOT / "legacy-rt.json"
        legacy.write_text(json.dumps({
            "format": "electrow-circuit",
            "version": 1,
            "circuit_id": "legacy",
            "elements": [{"id": "r1", "kind": "resistor", "nodes": ["a", "b"], "params": {"resistance_ohm": 1000}}],
        }), encoding="utf-8")
        status, loaded = http_json(self.base, "/api/circuit/load", {"v": 1, "id": "legacy-load", "name": "legacy-rt"})
        self.assertEqual(status, 200)
        status, export = http_json(self.base, "/api/command", {"v": 1, "id": "legacy-export", "cmd": "export_circuit", "args": {}})
        self.assertEqual(status, 200)
        element = next(e for e in export["result"]["elements"] if e["id"] == "r1")
        self.assertNotIn("geometry", element)
        self.assertEqual(element["nodes"], ["a", "b"])

    def test_admin_log_endpoint(self):
        http_json(self.base, "/api/command", {
            "v": 1, "id": "log-check", "cmd": "create", "args": {},
        })
        status, logs = http_json(self.base, "/api/logs")
        self.assertEqual(status, 200)
        self.assertIn("entries", logs)
        messages = [entry["message"] for entry in logs["entries"]]
        self.assertTrue(any("engine create ok" in message for message in messages))
        with urllib.request.urlopen(self.base + "/admin", timeout=5) as response:
            self.assertEqual(response.status, 200)
            self.assertIn(b"Backend log", response.read())

    def test_client_errors_and_host_check(self):
        http_json(self.base, "/api/command", {
            "v": 1, "id": "setup", "cmd": "create", "args": {},
        })
        status, response = http_json(self.base, "/api/command", {
            "v": 1, "id": "py-2", "cmd": "topology_edit",
            "args": {"base_revision": 42, "ops": []},
        })
        self.assertEqual(status, 400)
        self.assertEqual(response["error"]["code"], "stale_revision")
        status, _ = http_json(self.base, "/api/health", headers={"Host": "evil.example"})
        self.assertEqual(status, 403)
        server.allow_lan = True
        try:
            status, health = http_json(
                self.base,
                "/api/health",
                headers={"Host": "192.168.1.155:8090", "Origin": "http://192.168.1.155:8090"},
            )
            self.assertEqual(status, 200)
            self.assertEqual(health["protocol"], 1)
        finally:
            server.allow_lan = False
        status, bad_document = http_json(self.base, "/api/command", {
            "v": 1,
            "id": "py-3",
            "cmd": "load_circuit",
            "args": {"format": "electrow-json", "dump": '{"version": 99}'},
        })
        self.assertEqual(status, 400)
        self.assertEqual(bad_document["error"]["code"], "invalid_document")


if __name__ == "__main__":
    unittest.main(verbosity=2)
