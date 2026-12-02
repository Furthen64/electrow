export function segments(samples) {
  const result = [];
  let current = [];
  for (const [time, value, breakBefore] of samples) {
    if (breakBefore) {
      if (current.length) result.push(current);
      current = [];
    }
    if (Number.isFinite(value)) current.push({ time, value });
  }
  if (current.length) result.push(current);
  return result;
}

export function analyzeChannel(samples) {
  const valid = [];
  for (const [time, value] of samples) {
    if (Number.isFinite(value)) valid.push({ time, value });
  }
  if (valid.length < 2) {
    return { valid: valid.length, span: 0, min: null, max: null, mean: null, rms: null, p2p: null, frequency: null, dutyCycle: null };
  }
  let min = Infinity, max = -Infinity, sum = 0, sumSq = 0;
  for (const { value } of valid) {
    if (value < min) min = value;
    if (value > max) max = value;
    sum += value;
    sumSq += value * value;
  }
  const mean = sum / valid.length;
  const rms = Math.sqrt(sumSq / valid.length);
  const mid = (min + max) / 2;
  const span = valid[valid.length - 1].time - valid[0].time;

  let aboveTime = 0;
  let belowTime = 0;
  let crossings = 0;
  for (const seg of segments(samples)) {
    for (let i = 0; i < seg.length - 1; i += 1) {
      const dt = seg[i + 1].time - seg[i].time;
      if (dt > 0 && dt < 1) {
        if (seg[i].value >= mid) aboveTime += dt;
        else belowTime += dt;
      }
      const prev = seg[i].value, curr = seg[i + 1].value;
      if (prev < mid && curr >= mid) crossings += 1;
    }
  }
  const timed = aboveTime + belowTime;
  const frequency = span > 0 && crossings > 0 ? crossings / span : null;
  const dutyCycle = timed > 0 ? aboveTime / timed : null;

  return {
    valid: valid.length,
    span,
    min,
    max,
    mean,
    rms,
    p2p: max - min,
    frequency,
    dutyCycle,
    crossings,
  };
}

export function findTrigger(samples, edge = "rising", threshold = null) {
  if (edge !== "rising" && edge !== "falling") return null;
  const valid = [];
  for (const [time, value] of samples) {
    if (Number.isFinite(value)) valid.push({ time, value });
  }
  if (valid.length < 2) return null;
  let min = Infinity, max = -Infinity;
  for (const { value } of valid) {
    if (value < min) min = value;
    if (value > max) max = value;
  }
  const level = Number.isFinite(threshold) ? threshold : (min + max) / 2;
  for (const seg of segments(samples)) {
    for (let i = 0; i < seg.length - 1; i += 1) {
      const prev = seg[i], curr = seg[i + 1];
      const rising = prev.value < level && curr.value >= level;
      const falling = prev.value > level && curr.value <= level;
      if (edge === "rising" && rising) return { time: interpolateTime(prev, curr, level), value: level, level };
      if (edge === "falling" && falling) return { time: interpolateTime(prev, curr, level), value: level, level };
    }
  }
  return null;
}

function interpolateTime(prev, curr, level) {
  const dv = curr.value - prev.value;
  if (Math.abs(dv) < 1e-12) return curr.time;
  const ratio = (level - prev.value) / dv;
  return prev.time + ratio * (curr.time - prev.time);
}
