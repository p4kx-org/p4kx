// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { Worker } from 'node:worker_threads';

const INITIAL_INTERVAL_MS = 3000;
const STEADY_INTERVAL_MS = 15000;
const INITIAL_WINDOW_MS = 60000;
const UPLOAD_LIMIT_MS = 10000;
const MAX_SAMPLES = 64;

/** Only one optional transfer can run. No network wait is on the installer return path. */
export function observe(data, report) {
  let sequence = 0;
  let observed = false;
  let failures = 0;
  let pending;
  let timer;
  let stopped = false;

  function finish(result) {
    if (!pending) return;
    clearTimeout(timer);
    const worker = pending;
    pending = undefined;
    void worker.terminate().catch(() => report('::warning::MSI diagnostic transfer did not stop cleanly.'));
    worker.unref();
    if (stopped) return;
    record(result);
  }

  function record({ status, events }) {
    if (status === 'observed') observed = true;
    else if (!['missing', 'waiting'].includes(status)) failures++;
    report(`[P4KX-MSI] snapshot=${sequence} journal=${status} events=${events}`);
    if (sequence >= MAX_SAMPLES) return;
    const interval = Date.now() - data.owner.began < INITIAL_WINDOW_MS ? INITIAL_INTERVAL_MS : STEADY_INTERVAL_MS;
    timer = setTimeout(sample, interval);
  }

  function sample() {
    const failed = { status: 'failed', events: 0 };
    sequence++;
    let worker;
    try {
      worker = new Worker(new URL('./publish.mjs', import.meta.url), {
        workerData: { ...data, sequence }, stdout: true, stderr: true,
      });
    } catch {
      record(failed);
      return;
    }
    pending = worker;
    // The SDK can print service responses. Only the fixed diagnostic projection crosses this boundary.
    worker.stdout.resume();
    worker.stderr.resume();
    const settle = (result) => { if (pending === worker) finish(result); };
    worker.once('message', settle);
    worker.once('error', () => settle(failed));
    worker.once('exit', () => settle(failed));
    timer = setTimeout(() => settle({ status: 'timeout', events: 0 }), UPLOAD_LIMIT_MS);
  }

  sample();
  return () => {
    stopped = true;
    clearTimeout(timer);
    finish();
    return { observed, failures };
  };
}
