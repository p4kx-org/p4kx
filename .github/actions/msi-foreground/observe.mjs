// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { request } from './request.mjs';

const INITIAL_INTERVAL_MS = 3000;
const STEADY_INTERVAL_MS = 15000;
const INITIAL_WINDOW_MS = 60000;
const MAX_SAMPLES = 64;

/** Only one optional transfer can run. No network wait is on the installer return path. */
export function observe(data, report) {
  let sequence = 0;
  let observed = false;
  let failures = 0;
  const controller = new AbortController();
  let timer;

  async function sample() {
    sequence++;
    const { status, events } = await request({ operation: 'publish', ...data, sequence }, controller.signal);
    if (controller.signal.aborted) return;
    if (status === 'observed') observed = true;
    else if (!['missing', 'waiting'].includes(status)) failures++;
    report(`[P4KX-MSI] snapshot=${sequence} journal=${status} events=${events}`);
    if (sequence >= MAX_SAMPLES) return;
    const interval = Date.now() - data.owner.began < INITIAL_WINDOW_MS ? INITIAL_INTERVAL_MS : STEADY_INTERVAL_MS;
    timer = setTimeout(sample, interval);
  }

  void sample();
  return () => {
    clearTimeout(timer);
    controller.abort();
    return { observed, failures };
  };
}
