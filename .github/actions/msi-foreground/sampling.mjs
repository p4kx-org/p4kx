// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { freemem } from 'node:os';

export const MAX_SAMPLES = 64;
const JOB_LIMIT_MS = 30 * 60 * 1000;

function availableMiB(readBytes) {
  try {
    const bytes = readBytes();
    if (!Number.isSafeInteger(bytes) || bytes < 0) return undefined;
    const mib = Math.floor(bytes / (1024 * 1024));
    return mib <= 0xffff_ffff ? mib : undefined;
  } catch {
    // Memory availability is optional even if the OS cannot supply it.
    return undefined;
  }
}

function bounded(value, max) {
  return Number.isInteger(value) && value >= 0 && value <= max;
}

/** Keep only bounded measurements from the observer and the current transfer process. */
export function sampleContext(timing, current, readBytes = freemem) {
  if (!bounded(timing?.elapsed_ms, JOB_LIMIT_MS)) return undefined;
  const context = { elapsed_ms: timing.elapsed_ms, available_mib: availableMiB(readBytes) };
  if (timing.previous === undefined) return context;
  const { sequence, status, duration_ms, unconfirmed } = timing.previous ?? {};
  if (!bounded(sequence, MAX_SAMPLES) || !sequence || (current !== undefined && sequence !== current - 1) ||
      !bounded(duration_ms, timing.elapsed_ms) || !bounded(unconfirmed, sequence) ||
      !['acknowledged', 'failed', 'timeout'].includes(status)) return undefined;
  if (status === 'acknowledged' ? unconfirmed === sequence : unconfirmed === 0) return undefined;
  context.previous = { sequence, status, duration_ms, unconfirmed };
  return context;
}
