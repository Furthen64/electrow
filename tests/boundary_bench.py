"""Measure Python<->Rust worker command overhead with the real binary."""

import json
import statistics
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from backend.engine_client import EngineClient


def measure(client, cmd, args, count, warmup=20):
    for _ in range(warmup):
        client.command(cmd, args)
    samples = []
    request_bytes = []
    response_bytes = []
    for _ in range(count):
        started = time.perf_counter()
        result = client.command(cmd, args)
        samples.append((time.perf_counter() - started) * 1000.0)
        request_bytes.append(
            len(json.dumps({"v": 1, "id": "bench", "cmd": cmd, "args": args},
                           separators=(",", ":")).encode("utf-8"))
        )
        response_bytes.append(
            len(json.dumps({"v": 1, "id": "bench", "ok": True, "result": result},
                           separators=(",", ":")).encode("utf-8"))
        )
    samples.sort()
    return {
        "mean_ms": statistics.mean(samples),
        "p50_ms": samples[len(samples) // 2],
        "p95_ms": samples[int(len(samples) * 0.95)],
        "request_bytes": statistics.mean(request_bytes),
        "response_bytes": statistics.mean(response_bytes),
    }


def main():
    client = EngineClient()
    try:
        client.command("create", {"circuit_id": "bench"})
        client.command("topology_edit", {
            "base_revision": 1,
            "ops": [
                {"op": "add", "element_id": "g", "kind": "ground", "node_ids": ["gnd"]},
                {"op": "add", "element_id": "v", "kind": "voltage_source", "node_ids": ["gnd", "n1"]},
                {"op": "add", "element_id": "r", "kind": "resistor", "node_ids": ["n1", "gnd"]},
            ],
        })
        client.command("parameter_edit", {"base_revision": 2, "element_id": "v", "params": {"voltage_v": 5}})
        client.command("parameter_edit", {"base_revision": 3, "element_id": "r", "params": {"resistance_ohm": 1000}})
        client.command("subscribe", {
            "stream_id": "bench-scope",
            "signals": [
                {"id": "v:r", "element_id": "r", "quantity": "voltage", "unit": "V"},
                {"id": "i:r", "element_id": "r", "quantity": "current", "unit": "A"},
            ],
        })
        client.command("step", {"dt_s": 5e-6, "steps": 1000})
        epoch = client.command("acquire", {"cursor": 0})["epoch"]
        for cmd, args, count in [
            ("snapshot", {}, 500),
            ("step", {"dt_s": 5e-6, "steps": 1}, 200),
            ("acquire", {"cursor": 0, "epoch": epoch, "limit": 128}, 200),
        ]:
            result = measure(client, cmd, args, count)
            print(
                f"{cmd}: n={count} mean={result['mean_ms']:.3f} ms "
                f"p50={result['p50_ms']:.3f} ms p95={result['p95_ms']:.3f} ms "
                f"request={result['request_bytes']:.0f}B response={result['response_bytes']:.0f}B"
            )
    finally:
        client.stop()


if __name__ == "__main__":
    main()
