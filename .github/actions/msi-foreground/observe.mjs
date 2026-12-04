// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { MAX_SAMPLES } from './sampling.mjs';

const INITIAL_INTERVAL_MS = 3000;
const STEADY_INTERVAL_MS = 15000;
const INITIAL_WINDOW_MS = 60000;

/** Run one periodic transfer at a time and cancel the active sample on shell return. */
export function observe(data, output, progress) {
  let sequence = 0;
  let observed = false;
  let failures = 0;
  let unconfirmed = 0;
  let previous;
  const began = performance.now();
  const timing = (now) => ({ elapsed_ms: Math.floor(now - began), previous });
  let stopped = false;
  let timer;

  async function sample() {
    sequence++;
    const started = performance.now();
    const { status, events, acknowledged } = await progress.send({
      operation: 'publish', ...data, sequence, timing: timing(started),
    });
    if (stopped) return;
    // A delivered snapshot can legitimately report a missing or invalid journal.
    if (!acknowledged) unconfirmed++;
    previous = {
      sequence, status: acknowledged ? 'acknowledged' : status === 'timeout' ? 'timeout' : 'failed',
      duration_ms: Math.floor(performance.now() - started), unconfirmed,
    };
    if (status === 'observed') observed = true;
    else if (!['missing', 'waiting'].includes(status)) failures++;
    output.log(`[P4KX-MSI] snapshot=${sequence} journal=${status} events=${events}`);
    if (sequence >= MAX_SAMPLES) return;
    const interval = Date.now() - data.owner.began < INITIAL_WINDOW_MS ? INITIAL_INTERVAL_MS : STEADY_INTERVAL_MS;
    timer = setTimeout(sample, interval);
  }

  void sample();
  return () => {
    clearTimeout(timer);
    stopped = true;
    progress.close();
    return { observed, failures, timing: timing(performance.now()) };
  };
}
