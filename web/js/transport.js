const PROTOCOL_VERSION = 1;

export class Transport {
  constructor() {
    this.revision = 0;
    this.sequence = -1;
    this.nextId = 1;
    this.listeners = new Set();
    this.pollTimer = null;
    this.pollInFlight = false;
    this.acquisitionCursor = 0;
    this.acquisitionEpoch = null;
    this.acquisitionListeners = new Set();
    this.requestQueue = Promise.resolve();
    this.onSessionLost = null;
    this.onStateChange = null;
  }

  onSnapshot(listener) {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  onAcquisition(listener) {
    this.acquisitionListeners.add(listener);
    return () => this.acquisitionListeners.delete(listener);
  }

  emit(snapshot) {
    for (const listener of this.listeners) listener(snapshot);
  }

  setPolling(enabled) {
    if (enabled && this.pollTimer === null) {
      this.pollTimer = setInterval(() => this.poll(), 50);
    } else if (!enabled && this.pollTimer !== null) {
      clearInterval(this.pollTimer);
      this.pollTimer = null;
    }
    if (this.onStateChange) this.onStateChange({ polling: this.pollTimer !== null });
  }

  send(cmd, args = {}, options = {}) {
    const request = this.requestQueue.then(async () => {
      const response = await this.sendNow(cmd, args, options);
      if (response.ok && cmd !== "snapshot" && cmd !== "acquire" && cmd !== "model_list") await this.refreshNow();
      return response;
    });
    this.requestQueue = request.catch(() => {});
    return request;
  }

  async poll() {
    if (this.pollInFlight) return;
    this.pollInFlight = true;
    try {
      await this.refresh();
    } finally {
      this.pollInFlight = false;
    }
  }

  async refresh() {
    const request = this.requestQueue.then(() => this.refreshNow());
    this.requestQueue = request.catch(() => {});
    return request;
  }

  async refreshNow() {
    await this.sendNow("snapshot", {}, { silent: true });
    for (let page = 0; page < 32; page += 1) {
      const response = await this.pullAcquisitionNow();
      if (!response.ok || this.acquisitionCursor >= response.result.latest_cursor) break;
    }
  }

  async pullAcquisitionNow() {
    const args = { cursor: this.acquisitionCursor, limit: 128 };
    if (this.acquisitionEpoch !== null) args.epoch = this.acquisitionEpoch;
    const response = await this.sendNow("acquire", args, { silent: true });
    if (!response.ok) return response;
    const page = response.result;
    this.acquisitionCursor = page.next_cursor;
    this.acquisitionEpoch = page.epoch;
    for (const listener of this.acquisitionListeners) listener(page);
    return response;
  }

  async sendNow(cmd, args = {}, { silent = false } = {}) {
    const request = {
      v: PROTOCOL_VERSION,
      id: `web-${this.nextId++}`,
      cmd,
      args,
    };
    let result;
    try {
      const response = await fetch("/api/command", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(request),
      });
      const data = await response.json();
      if (!response.ok || data.ok === false) {
        const error = data.error || { code: "http", message: `HTTP ${response.status}` };
        if (error.code === "session_lost") {
          this.setPolling(false);
          this.revision = 0;
          this.sequence = -1;
          this.acquisitionCursor = 0;
          this.acquisitionEpoch = null;
          if (this.onSessionLost) this.onSessionLost();
        }
        return { ok: false, error };
      }
      result = data.result;
    } catch (error) {
      return { ok: false, error: { code: "transport", message: String(error) } };
    }
    if (typeof result.revision === "number") this.revision = result.revision;
      if (cmd === "create") {
        this.sequence = -1;
        this.acquisitionCursor = 0;
        this.acquisitionEpoch = null;
      }
    if (result.type === "snapshot") {
      if (result.sequence <= this.sequence) return { ok: true, stale: true, result };
      this.sequence = result.sequence;
      this.emit(result);
    }
    return { ok: true, result };
  }

  async health() {
    try {
      const response = await fetch("/api/health");
      const data = await response.json();
      return { ok: response.ok, data };
    } catch (error) {
      return { ok: false, error: String(error) };
    }
  }

  async logs() {
    try {
      const response = await fetch("/api/logs");
      const data = await response.json();
      return { ok: response.ok, data };
    } catch (error) {
      return { ok: false, error: String(error) };
    }
  }

  async fileCommand(path, name) {
    try {
      const response = await fetch(path, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ v: PROTOCOL_VERSION, id: `web-${this.nextId++}`, name }),
      });
      const data = await response.json();
      if (!response.ok || data.ok === false) {
        return { ok: false, error: data.error || { code: "http", message: `HTTP ${response.status}` } };
      }
      return { ok: true, result: data.result };
    } catch (error) {
      return { ok: false, error: { code: "transport", message: String(error) } };
    }
  }

  async listFiles() {
    try {
      const response = await fetch("/api/circuits");
      const data = await response.json();
      return data.names || [];
    } catch (error) {
      return [];
    }
  }
}
