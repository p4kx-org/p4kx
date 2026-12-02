// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { spawn } from 'node:child_process';
import process from 'node:process';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

import { utcMilliseconds } from './identity.mjs';
import {
  ADMISSION_DESCRIPTION, createPulseSequence, createStatusTransport, isStatusResult, journalSummary,
  NETWORK_MILLISECONDS, PULSE_LIMIT, PULSE_MILLISECONDS, validJournalSummary,
} from './status.mjs';

export const ADMISSION_MILLISECONDS = 8_000;
const SAMPLE_MILLISECONDS = 3_000;
const IPC_STDIO = ['ignore', 'ignore', 'ignore', 'ipc'];
const ADMISSION_ROLE = 'native-msi-offhost-admission';

export function createSampleState(sendProbe) {
  let slot;
  return {
    observe(sequence, now) {
      slot = { sequence, cutoff: now + SAMPLE_MILLISECONDS };
      sendProbe({ kind: 'observe', sequence });
    },
    accept(message, now) {
      if (!slot || now > slot.cutoff || message?.sequence !== slot.sequence) return;
      if (message.kind === 'control' && !slot.control && ['r', 'a', 'x'].includes(message.value)) {
        slot.control = message.value;
      }
      if (message.kind === 'journal' && !slot.journal && validJournalSummary(message.value) &&
          ['r', 'a', 'x'].includes(message.value.state)) slot.journal = message.value;
    },
    snapshot(now) {
      const unavailable = slot && now >= slot.cutoff ? 't' : 'u';
      return { control: slot?.control ?? unavailable, journal: slot?.journal ?? journalSummary(unavailable) };
    },
  };
}

function send(processWithIpc, value) {
  if (processWithIpc.connected) processWithIpc.send(value, () => {});
}

function release(child, terminate) {
  if (child.connected) child.disconnect();
  if (terminate && child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
  child.unref();
}

const LOCAL_ADMISSION_FAILURES = new Set([
  'configuration', 'invalid-command', 'sender-spawn', 'sender-exit', 'ipc-timeout', 'invalid-ipc',
]);

export function admissionErrorAnnotation(result) {
  const local = LOCAL_ADMISSION_FAILURES.has(result?.kind);
  const remote = isStatusResult(result) && result.kind !== 'accepted';
  const reason = local || remote ? result.kind : 'internal';
  const status = remote && reason === 'status-http' ? ' http=' + result.status : '';
  return '::error title=MSI status admission::reason=' + reason + status;
}

export function awaitAdmission(child, context, timeout = ADMISSION_MILLISECONDS) {
  return new Promise((resolve) => {
    const finish = (result) => {
      clearTimeout(timer);
      resolve(result);
    };
    const timer = setTimeout(() => finish({ kind: 'ipc-timeout' }), timeout);
    child.once('error', () => finish({ kind: 'sender-spawn' }));
    // The IPC channel can deliver a final reply after process exit.
    child.once('close', () => finish({ kind: 'sender-exit' }));
    child.once('message', (message) => {
      const bound = message?.role === ADMISSION_ROLE && message.context === context &&
        Object.keys(message).length === 3 && isStatusResult(message.result);
      finish(bound ? message.result : { kind: 'invalid-ipc' });
    });
  });
}

export async function launchSender(script, identity) {
  let child;
  try {
    child = spawn(process.execPath, [script, '--send-status'], {
      windowsHide: true, detached: true, stdio: IPC_STDIO,
    });
  } catch {
    return { kind: 'sender-spawn' };
  }
  let admitted = false;
  try {
    const result = await awaitAdmission(child, identity.context);
    admitted = result.kind === 'accepted';
    return result;
  } finally {
    release(child, !admitted);
  }
}

function startSampler(identity) {
  const samples = createSampleState((message) => {
    if (child) send(child, message);
  });
  let child;
  try {
    child = spawn(process.execPath, [fileURLToPath(new URL('./sampler.mjs', import.meta.url))], {
      stdio: IPC_STDIO, windowsHide: true,
      env: { SystemRoot: process.env.SystemRoot, RUNNER_TRACKING_ID: process.env.RUNNER_TRACKING_ID },
    });
    child.on('error', () => {});
    child.on('message', (message) => samples.accept(message, performance.now()));
    send(child, { kind: 'bind', identity });
  } catch {
    child = undefined;
  }
  return { samples, finish: () => { if (child) release(child, true); } };
}

function publishAdmission(context, result) {
  return new Promise((resolve, reject) => {
    if (!process.connected) {
      reject(new Error('The original MSI diagnostic parent has exited.'));
      return;
    }
    process.send({ role: ADMISSION_ROLE, context, result }, (error) => {
      if (error) reject(error);
      else resolve();
    });
  });
}

export async function runPulseSchedule({ samples, post, remaining, monotonicNow, pause }) {
  const tick = createPulseSequence(post);
  let due = monotonicNow() + PULSE_MILLISECONDS;
  for (let slot = 1; slot <= PULSE_LIMIT; slot++) {
    const wait = Math.max(0, due - monotonicNow() - SAMPLE_MILLISECONDS);
    if (wait + SAMPLE_MILLISECONDS >= remaining()) return;
    await pause(wait);
    if (SAMPLE_MILLISECONDS >= remaining()) return;
    samples.observe(slot, monotonicNow());
    await pause(SAMPLE_MILLISECONDS);
    const budget = Math.floor(Math.min(remaining(), NETWORK_MILLISECONDS));
    if (budget <= 0) return;
    const started = monotonicNow();
    const { control, journal } = samples.snapshot(started);
    await tick(control, journal, budget);
    due = started + PULSE_MILLISECONDS;
  }
}

export async function runStatusSender(identity, token) {
  const end = performance.now() + identity.remaining;
  const wallDeadline = utcMilliseconds(identity.deadline);
  const remaining = () => Math.min(end - performance.now(), wallDeadline - Date.now());
  const post = createStatusTransport(identity, token);
  const { samples, finish } = startSampler(identity);
  try {
    const result = await post(ADMISSION_DESCRIPTION, Math.max(1, Math.floor(remaining())));
    await publishAdmission(identity.context, result);
    if (result.kind !== 'accepted') return false;
    await runPulseSchedule({ samples, post, remaining, monotonicNow: () => performance.now(), pause: sleep });
    return true;
  } finally {
    finish();
  }
}
