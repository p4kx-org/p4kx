// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { isMainThread, Worker, workerData } from 'node:worker_threads';

const ACTIVITY_OPTIONS = { retentionDays: 7, skipArchive: true };
const MAX_ARTIFACT_BYTES = 16 * 1024;
const MAX_ACTIVITY_BYTES = 12 * 1024;
const MAX_ARTIFACTS = 224;
const POLL_MILLISECONDS = 5_000;
const CHANGE_MILLISECONDS = 15_000;
const HEARTBEAT_MILLISECONDS = 60_000;
const UPLOAD_MILLISECONDS = 20_000;
const READ_MILLISECONDS = 2_500;

async function readInputs(readRequest, readActivity, request) {
  let requestStatus = request ? 'bound' : 'pending';
  if (!request) {
    try {
      request = await readRequest();
      if (request) requestStatus = 'bound';
    } catch {
      requestStatus = 'unreadable';
    }
  }
  let activity = null;
  let activityStatus = 'absent';
  try {
    activity = await readActivity(request);
    if (activity) activityStatus = 'observed';
  } catch {
    activityStatus = 'unreadable';
  }
  return { request, requestStatus, activity, activityStatus };
}

function snapshotState(latest, activityStatus, { status, collectReturned }) {
  const { request, requestStatus, activity } = latest;
  const oversized = activity !== null && Buffer.byteLength(JSON.stringify(activity)) > MAX_ACTIVITY_BYTES;
  return {
    request_sha256: request?.digest ?? null,
    request_status: requestStatus,
    activity_status: oversized ? 'oversized' : activityStatus,
    finish_relay_status: status,
    collect_return_observed: collectReturned,
    terminal_observed: collectReturned && !oversized && activityStatus === 'observed' &&
      activity?.receipts?.observer_result?.status === 'observed',
    activity: oversized ? null : activity,
  };
}

async function publish(snapshot, identity, sequence, reason, failedUploads, output, upload, signal) {
  const name = `windows-msi-activity-${identity.run}-${identity.attempt}-${identity.target}-${String(sequence).padStart(3, '0')}.json`;
  const wire = JSON.stringify({
    schema: 1,
    role: 'native-msi-lifecycle-diagnostic',
    revision: identity.revision,
    run: identity.run,
    attempt: identity.attempt,
    target: identity.target,
    sequence,
    reason,
    observed_utc: new Date().toISOString(),
    failed_uploads: failedUploads,
    diagnostic_only: true,
    native_completion_unproven: true,
    mutation_authority: false,
    ...snapshot,
  }) + '\n';
  if (Buffer.byteLength(wire) > MAX_ARTIFACT_BYTES) return false;
  const path = join(output, name);
  try {
    await writeFile(path, wire, { flag: 'wx' });
    signal.throwIfAborted();
    await upload(name, [path], output, ACTIVITY_OPTIONS, signal);
    return true;
  } catch {
    return false;
  }
}

async function withinUploadDeadline(milliseconds, send) {
  const controller = new AbortController();
  let deadline;
  const timeout = new Promise((resolve) => {
    deadline = setTimeout(() => {
      controller.abort();
      resolve(false);
    }, milliseconds);
  });
  try {
    return await Promise.race([send(controller.signal), timeout]);
  } finally {
    clearTimeout(deadline);
  }
}

export async function relayLifecycleActivity({
  task, identity, end, readRequest, readActivity, getFinishState, upload,
  pollMilliseconds = POLL_MILLISECONDS, changeMilliseconds = CHANGE_MILLISECONDS,
  heartbeatMilliseconds = HEARTBEAT_MILLISECONDS, uploadMilliseconds = UPLOAD_MILLISECONDS,
  readMilliseconds = READ_MILLISECONDS, maxArtifacts = MAX_ARTIFACTS,
}) {
  const output = join(task, 'finish-relay', 'activity');
  await mkdir(output);
  let latest = { request: null, requestStatus: 'pending', activity: null, activityStatus: 'pending' };
  let inputRead = null;
  let lastAttempt = -Infinity;
  let lastDelivered = null;
  let retry = false;
  let attempts = 0;
  let failedUploads = 0;
  while (Date.now() < end && attempts < Math.min(maxArtifacts, MAX_ARTIFACTS)) {
    if (inputRead?.result) {
      latest = inputRead.result;
      inputRead = null;
    }
    const now = Date.now();
    if (!inputRead) {
      const reading = { started: now, result: null };
      inputRead = reading;
      void readInputs(readRequest, readActivity, latest.request).then((result) => { reading.result = result; });
    }
    const activityStatus = now - inputRead.started >= readMilliseconds ? 'timed-out' : latest.activityStatus;
    const snapshot = snapshotState(latest, activityStatus, getFinishState());
    const fingerprint = JSON.stringify(snapshot);
    const changed = fingerprint !== lastDelivered;
    const remaining = end - now;
    if (remaining <= 0) break;
    if (now - lastAttempt >= (changed || retry ? changeMilliseconds : heartbeatMilliseconds)) {
      lastAttempt = now;
      attempts++;
      const reason = attempts === 1 ? 'start' : changed ? 'change' : 'heartbeat';
      const sent = await withinUploadDeadline(Math.min(uploadMilliseconds, remaining), (signal) => (
        publish(snapshot, identity, attempts, reason, failedUploads, output, upload, signal)
      ));
      retry = !sent;
      if (sent) {
        lastDelivered = fingerprint;
        if (snapshot.terminal_observed && !['pending', 'active'].includes(snapshot.finish_relay_status)) {
          return { attempts, failedUploads, terminal: true };
        }
      } else {
        failedUploads++;
      }
    }
    const wait = end - Date.now();
    if (wait > 0) await delay(Math.min(wait, pollMilliseconds));
  }
  return { attempts, failedUploads, terminal: false };
}

export function startFinishWorker(entry) {
  const state = { status: 'pending', collectReturned: false };
  let worker;
  try {
    worker = new Worker(entry, { workerData: { role: 'finish-stamps' } });
  } catch {
    state.status = 'failed';
    return { state, done: Promise.resolve() };
  }
  const done = new Promise((resolve) => {
    worker.once('online', () => { state.status = 'active'; });
    worker.on('message', (message) => { if (message === 'collect-return') state.collectReturned = true; });
    worker.once('error', () => { state.status = 'failed'; });
    worker.once('exit', (code) => {
      state.status = code === 0 ? 'finished' : code === 124 ? 'deadline' : 'failed';
      resolve();
    });
  });
  return { state, done };
}

let uploaderActive = false;

export async function uploadActivityInWorker(name, paths, output, options, signal) {
  signal.throwIfAborted();
  if (uploaderActive) throw new Error('The previous activity upload worker is still exiting.');
  uploaderActive = true;
  let worker;
  let abort;
  try {
    worker = new Worker(new URL(import.meta.url), {
      workerData: { role: 'activity-upload', args: [name, paths, output, options] },
      stdout: true,
      stderr: true,
    });
    worker.stdout.resume();
    worker.stderr.resume();
    await new Promise((resolve, reject) => {
      abort = () => reject(new Error('The activity upload expired.'));
      signal.addEventListener('abort', abort, { once: true });
      worker.once('exit', (code) => {
        if (code === 0) resolve();
        else reject(new Error('The activity upload worker did not report success.'));
      });
      worker.once('error', reject);
    });
  } finally {
    if (abort) signal.removeEventListener('abort', abort);
    try {
      await worker?.terminate();
    } finally {
      uploaderActive = false;
    }
  }
}

if (!isMainThread && workerData?.role === 'activity-upload') {
  try {
    const { DefaultArtifactClient } = await import('@actions/artifact');
    const client = new DefaultArtifactClient();
    await client.uploadArtifact(...workerData.args);
    process.exit(0);
  } catch {
    process.exit(1);
  }
}
