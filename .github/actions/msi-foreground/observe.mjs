// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { productBoundaryLimit } from '../msi-finish-relay/lifecycle-activity.mjs';
import { MAX_SAMPLES } from './sampling.mjs';
import { confirmSignal, watchSignals } from './boundaries.mjs';

const INITIAL_INTERVAL_MS = 3000;
const STEADY_INTERVAL_MS = 15000;
const PATH_WINDOW_MS = 60_000;
const PRODUCT_WINDOW_MS = 120_000;
const WORKER_WINDOW_MS = 600_000;

/** Spread later Product observations across the worker window and leave room for pending signals. */
export function nextInterval(scenario, elapsed, sequence, reserved) {
  const remaining = MAX_SAMPLES - sequence - reserved;
  if (remaining <= 0) return null;
  if (scenario !== 'Product') return elapsed < PATH_WINDOW_MS ? INITIAL_INTERVAL_MS : STEADY_INTERVAL_MS;
  if (elapsed < PRODUCT_WINDOW_MS) return INITIAL_INTERVAL_MS;
  return Math.max(STEADY_INTERVAL_MS, Math.ceil((WORKER_WINDOW_MS - elapsed) / remaining));
}

/** Run one periodic transfer at a time and cancel the active sample on shell return. */
export function observe(data, output, progress, signals) {
  let sequence = 0;
  let observed = false;
  let failures = 0;
  let unconfirmed = 0;
  let previous;
  const began = performance.now();
  const timing = (now) => ({ elapsed_ms: Math.floor(now - began), previous });
  let stopped = false;
  let busy = false;
  let requested = 0;
  let timer;
  let reserved = signals ? productBoundaryLimit(data.identity.target) : 0;

  const closeSignals = watchSignals(signals, data.identity.target, output.warn, (event) => {
    if (stopped || sequence >= MAX_SAMPLES) return;
    reserved--;
    requested = event;
    if (!busy) {
      clearTimeout(timer);
      void sample();
    }
  });

  async function sample() {
    busy = true;
    requested = 0;
    sequence++;
    const started = performance.now();
    const { status, events, acknowledged, boundary } = await progress.send({
      operation: 'publish', ...data, sequence, timing: timing(started),
    });
    if (stopped) return;
    if (signals && acknowledged && status === 'observed' && boundary === events && events > 0) {
      confirmSignal(signals, boundary, sequence, output.warn);
      if (requested === boundary) requested = 0;
    }
    // A delivered snapshot can legitimately report a missing or invalid journal.
    if (!acknowledged) unconfirmed++;
    previous = {
      sequence, status: acknowledged ? 'acknowledged' : status === 'timeout' ? 'timeout' : 'failed',
      duration_ms: Math.floor(performance.now() - started), unconfirmed,
    };
    if (status === 'observed') observed = true;
    else if (!['missing', 'waiting'].includes(status)) failures++;
    output.log(`[P4KX-MSI] snapshot=${sequence} journal=${status} events=${events}`);
    busy = false;
    if (sequence >= MAX_SAMPLES) return;
    if (requested) {
      void sample();
      return;
    }
    const interval = nextInterval(data.scenario, performance.now() - began, sequence, reserved);
    if (interval !== null) timer = setTimeout(sample, interval);
  }

  void sample();
  return () => {
    clearTimeout(timer);
    stopped = true;
    closeSignals();
    progress.close();
    return { observed, failures, timing: timing(performance.now()) };
  };
}
