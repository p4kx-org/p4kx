// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { spawn } from 'node:child_process';
import { mkdir, rename, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import process from 'node:process';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { isMainThread, Worker } from 'node:worker_threads';

const ACTIVITY_OPTIONS = { retentionDays: 30, skipArchive: true };
const MAX_ARTIFACT_BYTES = 16 * 1024;
const MAX_ACTIVITY_BYTES = 12 * 1024;
const MAX_ARTIFACTS = 224;
const POLL_MILLISECONDS = 5_000;
const CHANGE_MILLISECONDS = 15_000;
const HEARTBEAT_MILLISECONDS = 60_000;
const UPLOAD_MILLISECONDS = 20_000;
const READ_MILLISECONDS = 2_500;
const MAX_RELAY_STATUS_BYTES = 2 * 1024;
const WINDOWS_TARGETS = ['x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc'];
const DECIMAL_ID = /^[1-9][0-9]*$/u;

export function relayIdentity(env) {
  const identity = {
    revision: env.GITHUB_SHA,
    run: env.GITHUB_RUN_ID,
    attempt: env.GITHUB_RUN_ATTEMPT,
    target: env.P4KX_TARGET,
  };
  if (!/^[0-9a-f]{40}$/u.test(identity.revision) || !DECIMAL_ID.test(identity.run) ||
      !DECIMAL_ID.test(identity.attempt) || !WINDOWS_TARGETS.includes(identity.target)) {
    throw new Error('The relay identity is missing or invalid.');
  }
  return identity;
}

export function relayStatusRecorder(task, identity) {
  const path = join(task, 'finish-relay', 'relay-status.json');
  const temporary = path + '.' + process.pid + '.tmp';
  let pending = null;
  let next = null;

  function writeNext() {
    const wire = next;
    next = null;
    pending = writeFile(temporary, wire).then(() => rename(temporary, path))
      .catch(() => { console.warn('Native MSI relay status could not be retained.'); })
      .finally(() => {
        pending = null;
        if (next !== null) return writeNext();
      });
    return pending;
  }

  return (phase, {
    publishAttempt = 0, lastResult = 'not-attempted', failedUploads = 0, requestStatus = 'pending',
  } = {}) => {
    const wire = JSON.stringify({
      schema: 1,
      role: 'native-msi-relay-status',
      revision: identity.revision,
      run: identity.run,
      attempt: identity.attempt,
      target: identity.target,
      phase,
      publish_attempt: publishAttempt,
      last_result: lastResult,
      failed_uploads: failedUploads,
      request_status: requestStatus,
      observed_utc: new Date().toISOString(),
      diagnostic_only: true,
      native_completion_unproven: true,
      mutation_authority: false,
    }) + '\n';
    if (Buffer.byteLength(wire) > MAX_RELAY_STATUS_BYTES) return Promise.resolve();
    next = wire;
    if (pending === null) writeNext();
    return pending;
  };
}

async function readInputs(readRequest, readActivity, request, observeRequest) {
  let requestStatus = request ? 'bound' : 'pending';
  if (!request) {
    try {
      request = await readRequest();
      if (request) requestStatus = 'bound';
    } catch {
      requestStatus = 'unreadable';
    }
  }
  observeRequest(request, requestStatus);
  let activity = null;
  let activityStatus = 'absent';
  try {
    activity = await readActivity(request);
    if (activity) activityStatus = 'observed';
  } catch {
    activityStatus = 'unreadable';
  }
  return { activity, activityStatus };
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
  if (Buffer.byteLength(wire) > MAX_ARTIFACT_BYTES) return 'oversized';
  try {
    await upload(name, wire, output, signal);
    return 'uploaded';
  } catch {
    return 'failed';
  }
}

async function withinDeadline(milliseconds, run) {
  const controller = new AbortController();
  let deadline;
  const timeout = new Promise((resolve) => {
    deadline = setTimeout(() => {
      resolve('timed-out');
      controller.abort();
    }, milliseconds);
  });
  try {
    return await Promise.race([run(controller.signal), timeout]);
  } finally {
    clearTimeout(deadline);
  }
}

function sampleFinishLaunch(readFinishLaunch, timeoutMilliseconds) {
  let request = null;
  let reading = null;
  let last = { status: 'pending' };
  return {
    bind: (bound) => { request ??= bound; },
    sample: (now) => {
      if (!request) return last;
      if (reading?.result) {
        last = reading.result;
        reading = null;
      }
      if (last.status === 'observed' && last.last.stage === 'finishLaunchReceipt' && last.last.status === 'end') {
        return last;
      }
      if (!reading) {
        const pending = { started: now, result: null };
        reading = pending;
        void Promise.resolve().then(() => readFinishLaunch(request)).then(
          (result) => { pending.result = result; },
          () => { pending.result = { status: 'unreadable' }; },
        );
      }
      return now - reading.started >= timeoutMilliseconds ? { status: 'timed-out' } : last;
    },
  };
}

export async function relayLifecycleActivity({
  task, identity, end, readRequest, readActivity, readFinishLaunch, getFinishState, upload,
  pollMilliseconds = POLL_MILLISECONDS, changeMilliseconds = CHANGE_MILLISECONDS,
  heartbeatMilliseconds = HEARTBEAT_MILLISECONDS, uploadMilliseconds = UPLOAD_MILLISECONDS,
  readMilliseconds = READ_MILLISECONDS, maxArtifacts = MAX_ARTIFACTS, recordStatus = () => {},
}) {
  const output = join(task, 'finish-relay', 'activity');
  const launch = readFinishLaunch ? sampleFinishLaunch(readFinishLaunch, readMilliseconds) : null;
  const latest = { request: null, requestStatus: 'pending', activity: null, activityStatus: 'pending' };
  let inputRead = null;
  let lastAttempt = -Infinity;
  let lastDelivered = null;
  let retry = false;
  let attempts = 0;
  let failedUploads = 0;
  let lastResult = 'not-attempted';
  while (Date.now() < end && attempts < Math.min(maxArtifacts, MAX_ARTIFACTS)) {
    if (inputRead?.result) {
      Object.assign(latest, inputRead.result);
      inputRead = null;
    }
    const now = Date.now();
    if (!inputRead) {
      const reading = { started: now, result: null };
      inputRead = reading;
      void readInputs(readRequest, readActivity, latest.request, (request, requestStatus) => {
        latest.request = request;
        latest.requestStatus = requestStatus;
        launch?.bind(request);
      }).then((result) => { reading.result = result; });
    }
    const activityStatus = now - inputRead.started >= readMilliseconds ? 'timed-out' : latest.activityStatus;
    const snapshot = snapshotState(latest, activityStatus, getFinishState());
    if (launch) snapshot.finish_launch_activity = launch.sample(now);
    const fingerprint = JSON.stringify(snapshot);
    const changed = fingerprint !== lastDelivered;
    const remaining = end - now;
    if (remaining <= 0) break;
    if (now - lastAttempt >= (changed || retry ? changeMilliseconds : heartbeatMilliseconds)) {
      lastAttempt = now;
      attempts++;
      const reason = attempts === 1 ? 'start' : changed ? 'change' : 'heartbeat';
      const evidence = () => ({
        publishAttempt: attempts, lastResult, failedUploads, requestStatus: snapshot.request_status,
      });
      recordStatus('publish-entered', evidence());
      lastResult = await withinDeadline(Math.min(uploadMilliseconds, remaining), (signal) => (
        publish(snapshot, identity, attempts, reason, failedUploads, output, upload, signal)
      ));
      retry = lastResult !== 'uploaded';
      if (retry) failedUploads++;
      recordStatus('publish-returned', evidence());
      if (!retry) {
        lastDelivered = fingerprint;
        if (snapshot.terminal_observed && !['pending', 'active'].includes(snapshot.finish_relay_status)) {
          return { attempts, failedUploads, terminal: true };
        }
      }
    }
    const wait = end - Date.now();
    if (wait > 0) await delay(Math.min(wait, pollMilliseconds));
  }
  return { attempts, failedUploads, terminal: false };
}

/** Publishes observations only after the final acknowledgement has released the worker. */
export async function relaySynchronousActivity({
  task, identity, binding, deadline, read, upload = uploadActivityInProcess, now = Date.now, sleep = delay,
}) {
  const cutoff = Date.parse(deadline);
  const output = join(task, 'finish-relay', 'activity');
  let previous = null;
  let attempted = -Infinity;
  let failures = 0;
  let retry = false;
  let sequence = 0;
  let pending = null;
  while (now() < cutoff && sequence < MAX_ARTIFACTS) {
    pending ??= Promise.resolve().then(() => read(task, identity, binding, deadline))
      .catch(() => ({ inputs: 'unreadable' }));
    const sample = await withinDeadline(Math.min(READ_MILLISECONDS, cutoff - now()), () => pending);
    if (sample !== 'timed-out') pending = null;
    const activity = sample === 'timed-out' ? { inputs: 'timed-out' } : sample;
    const observed = now();
    if (observed >= cutoff) return;
    const state = JSON.stringify(activity);
    const terminal = activity.result?.status === 'observed';
    const changed = state !== previous;
    const interval = changed || retry ? CHANGE_MILLISECONDS : HEARTBEAT_MILLISECONDS;
    if (observed - attempted >= interval || (terminal && changed)) {
      attempted = observed;
      previous = state;
      sequence++;
      const name = ['msi-sync-activity', identity.run, identity.attempt, identity.target,
        String(sequence).padStart(3, '0')].join('-') + '.json';
      const wire = JSON.stringify({
        schema: 1, role: 'native-msi-sync-activity', ...identity, leg: 'synchronous', binding, sequence,
        observed_utc: new Date(observed).toISOString(), failed_uploads: failures, activity,
        diagnostic_only: true, native_completion_unproven: true, mutation_authority: false,
      });
      try {
        await upload(name, wire, output, AbortSignal.timeout(Math.min(UPLOAD_MILLISECONDS, cutoff - observed)));
        if (terminal) return;
        retry = false;
      } catch {
        failures++;
        retry = true;
      }
    }
    const remaining = cutoff - now();
    if (remaining > 0) await sleep(Math.min(POLL_MILLISECONDS, remaining));
  }
}

export function startFinishWorker(entry) {
  const state = { status: 'pending', collectReturned: false };
  let worker;
  try {
    worker = new Worker(entry, { workerData: { role: 'finish-stamps', entry: entry.href } });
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
const UPLOAD_MODE = '--upload-activity';
const ACTIVITY_NAME = /^(?:windows-msi|msi-sync)-activity-\d+-\d+-(?:x86_64|aarch64)-pc-windows-msvc-\d{3}\.json$/u;

export async function uploadActivityInProcess(name, wire, output, signal) {
  signal.throwIfAborted();
  if (!ACTIVITY_NAME.test(name) || !wire.length || Buffer.byteLength(wire) > MAX_ARTIFACT_BYTES) {
    throw new Error('Invalid activity upload input.');
  }
  if (uploaderActive) throw new Error('An activity upload is already in progress.');
  uploaderActive = true;
  let abort;
  try {
    const child = spawn(process.execPath, [fileURLToPath(import.meta.url), UPLOAD_MODE, name, output], {
      stdio: ['pipe', 'ignore', 'ignore'], windowsHide: true,
    });
    await new Promise((resolve, reject) => {
      child.once('error', () => reject(new Error('The activity upload process could not run.')));
      child.once('exit', (code) => {
        if (code === 0) resolve();
        else reject(new Error('The activity upload process did not report success.'));
      });
      abort = () => {
        try {
          child.kill('SIGKILL');
          reject(new Error('The activity upload expired.'));
        } catch {
          reject(new Error('The expired activity upload process could not be stopped.'));
        } finally {
          child.stdin.destroy();
          child.unref();
        }
      };
      signal.addEventListener('abort', abort, { once: true });
      // The child's exit or the upload deadline owns both transfer and upload failure.
      child.stdin.once('error', () => child.stdin.destroy());
      if (signal.aborted) abort();
      else child.stdin.end(wire);
    });
  } finally {
    if (abort) signal.removeEventListener('abort', abort);
    uploaderActive = false;
  }
}

async function stageActivity(name, output) {
  if (!ACTIVITY_NAME.test(name)) throw new Error('Invalid activity artifact name.');
  let length = 0;
  const chunks = [];
  for await (const chunk of process.stdin) {
    length += chunk.length;
    if (length > MAX_ARTIFACT_BYTES) throw new Error('Activity upload exceeds its byte bound.');
    chunks.push(chunk);
  }
  if (length === 0) throw new Error('Activity upload has no payload.');
  await mkdir(output, { recursive: true });
  const path = join(output, name);
  await writeFile(path, Buffer.concat(chunks, length), { flag: 'wx' });
  return path;
}

export async function createArtifactClient() {
  const { DefaultArtifactClient } = await import('@actions/artifact');
  return new DefaultArtifactClient();
}

if (isMainThread && process.argv[2] === UPLOAD_MODE) {
  try {
    const [, , , name, output] = process.argv;
    const path = await stageActivity(name, output);
    const client = await createArtifactClient();
    await client.uploadArtifact(name, [path], output, ACTIVITY_OPTIONS);
    process.exit(0);
  } catch {
    process.exit(1);
  }
}
