// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import process from 'node:process';
import { setImmediate } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import test from 'node:test';

import { createNativeClientSampler } from './msi-native-client-activity.mjs';

const first = { pid: 111, started_utc_ms: 1000 };
const replacement = { pid: first.pid, started_utc_ms: 2000 };
const probePhases = ['started', 'live-identity-verified', 'fixture-created', 'fixture-stopped', 'exited-identity-verified'];

test('an expired probe is cancelled before sampling a replacement process', async () => {
  const calls = [];
  const signals = [];
  let time = 0;
  let finish;
  const sample = createNativeClientSampler((client, _image, signal) => {
    calls.push(client);
    signals.push(signal);
    return new Promise((resolve) => { finish = resolve; });
  }, () => time);
  assert.equal(sample(first), null);
  await setImmediate();

  time = 2_501;
  assert.deepEqual(sample(first), { ...first, state: 'timed-out', cpu_ms: null });
  assert.equal(signals[0]?.aborted, true);
  assert.equal(sample(replacement), null);
  await setImmediate();
  assert.deepEqual(calls, [first], 'a cancellation request alone does not permit another probe');
  finish({ state: 'running', cpu_ms: 10 });
  await setImmediate();

  assert.equal(sample(replacement), null, 'the same PID with a different creation time cannot use the old sample');
  await setImmediate();
  assert.deepEqual(calls, [first, replacement]);
  finish({ state: 'running', cpu_ms: 20 });
  await setImmediate();
  assert.deepEqual(sample(replacement), { ...replacement, state: 'running', cpu_ms: 20 });

  time += 29_999;
  assert.deepEqual(sample(replacement), { ...replacement, state: 'running', cpu_ms: 20 });
  await setImmediate();
  assert.deepEqual(calls, [first, replacement], 'polls between refreshes reuse the sampled CPU time');
  time++;
  sample(replacement);
  await setImmediate();
  assert.deepEqual(calls, [first, replacement, replacement]);
  finish({ state: 'missing', cpu_ms: null });
  await setImmediate();
  assert.deepEqual(sample(replacement), { ...replacement, state: 'missing', cpu_ms: null });
  assert.equal(sample({...replacement, started_utc_ms: null}), null);
});

test('binds the sampled executable to the operation, including when a PID and timestamp match', async () => {
  const images = [];
  const sample = createNativeClientSampler((_client, image) => {
    images.push(image);
    return { state: 'running', cpu_ms: 10 };
  });
  assert.equal(sample(first, 'foreign.exe'), null);
  sample(first);
  await setImmediate();
  assert.deepEqual(sample(first), { ...first, state: 'running', cpu_ms: 10 });
  for (const image of ['p4kx.exe', 'p4kx-mcp.exe']) {
    assert.equal(sample(first, image), null);
    await setImmediate();
    assert.deepEqual(sample(first, image), { ...first, state: 'running', cpu_ms: 10 });
  }
  assert.deepEqual(images, ['msiexec.exe', 'p4kx.exe', 'p4kx-mcp.exe']);
});

test('unexpected probe replies expose no fields or diagnostic payload', async () => {
  const sample = createNativeClientSampler(() => ({ state: 'running', cpu_ms: 42, image: 'private' }));
  assert.equal(sample(first), null);
  await setImmediate();
  assert.deepEqual(sample(first), { ...first, state: 'unavailable', cpu_ms: null });
});

test('native read-only client probe binds executable, creation timestamp and lifetime', {
  skip: process.platform !== 'win32',
}, async () => {
  const probe = fileURLToPath(new URL('./test-msi-native-client-probe.ps1', import.meta.url));
  const result = await promisify(execFile)('pwsh.exe', ['-NoLogo', '-NoProfile', '-NonInteractive', '-File', probe], {
    windowsHide: true, maxBuffer: 8 * 1024, timeout: 30_000,
  }).catch((error) => {
    const phase = phaseLines(error.stdout).findLast((line) => probePhases.includes(line)) ?? 'before-script-entry';
    const reason = error.killed ? `stopped by ${error.signal}` : `exit status ${error.code}`;
    throw new Error(`Native client probe ${reason}. Last phase: ${phase}.`);
  });
  assert.deepEqual(phaseLines(result.stdout), probePhases);
  assert.equal(result.stderr, '');
});

function phaseLines(output) {
  return (output ?? '').trim().split(/\r?\n/u);
}
