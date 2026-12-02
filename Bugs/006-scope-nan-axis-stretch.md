# 006. Scope x-axis stretches over NaN gaps

**Status:** open
**Area:** web/js/scope.js

## Symptom
`draw()` computes the x window from `Math.max(latest, time)` over all samples, including points with NaN/undefined values, so a long gap in a signal stretches the x-axis even when no data is present.

## Evidence
`web/js/scope.js` (`draw`, ~lines 233-240): `latest` advances over NaN-valued samples.

## Suggested fix
Skip NaN/undefined samples when computing the x window (or `Infinity`/`NaN` guards).

## Acceptance
A signal with a gap does not extend the scope x-axis past the last valid sample.
