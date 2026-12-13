// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { createHash } from 'node:crypto';
import { mkdir, open, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import process from 'node:process';
import { setTimeout as delay } from 'node:timers/promises';
import { isMainThread, parentPort, workerData } from 'node:worker_threads';

import {
  relayIdentity, relayLifecycleActivity, relayStatusRecorder, startFinishWorker, uploadActivityInProcess,
} from './activity-relay.mjs';
import { createNativeClientSampler } from './msi-native-client-activity.mjs';

const IDENTITY_FIELDS = ['revision', 'run', 'attempt', 'target'];
const STAMP_FIELDS = [
  'schema', 'role', ...IDENTITY_FIELDS, 'request_sha256', 'sequence', 'stage',
  'status', 'at_utc', 'launch_sha256', 'collection_cutoff_utc',
];
const STEPS = [
  ['launch', ['enter']],
  ['launch', ['return']],
  ['binding', ['return']],
  ['sample', ['enter']],
  ['sample', ['return', 'error']],
  ['wait', ['enter']],
  ['wait', ['return', 'error']],
  ['collect', ['enter']],
  ['collect', ['return']],
];
const PROGRESS_IDENTITY_FIELDS = ['schema', 'role', ...IDENTITY_FIELDS, 'request_sha256'];
const PROGRESS_PHASE_FIELDS = [
  'stage', 'status', 'observed_utc', 'binding_unproven', 'completed_success',
  'native_completion_unproven', 'mutation_authority',
];
const WAIT_PROGRESS = {
  prefix: 'worker',
  fields: [...PROGRESS_IDENTITY_FIELDS, 'launch_sha256', ...PROGRESS_PHASE_FIELDS],
  phases: progressPhases(['finishWaitBinding', 'finishWaitPoll', 'finishWaitFirstProbe', 'finishWaitDigest', 'finishWaitReceipt']),
};
const SUPERVISOR_FIELDS = [
  ...PROGRESS_IDENTITY_FIELDS, 'supervisor_pid', 'supervisor_started_utc_ticks', ...PROGRESS_PHASE_FIELDS,
];
const SUPERVISOR_PROGRESS = {
  prefix: 'supervisor',
  fields: [...SUPERVISOR_FIELDS, 'launch_sha256'],
  phases: progressPhases(['finishSupervisorBinding', 'finishSupervisorCaller', 'finishSupervisorReceipt']),
};
const LAUNCH_ENTER_SEQUENCE = 1;
const LAUNCH_RETURN_SEQUENCE = 2;
const WAIT_ENTER_SEQUENCE = 6;
const WAIT_EXIT_SEQUENCE = 7;
const RETRYABLE_READ_ERRORS = new Set(['EACCES', 'EPERM', 'EBUSY']);
const MAX_STAMP_BYTES = 1024;
const MAX_RECEIPT_BYTES = 16 * 1024;
const MAX_RELAY_MILLISECONDS = 35 * 60_000;
const ACTIVITY_AFTER_NATIVE_MILLISECONDS = 20 * 60_000;
const COLLECTION_MILLISECONDS = 60_000;
const POLL_MILLISECONDS = 250;
const UPLOAD_RETRY_MILLISECONDS = 200;
const LAUNCH_OBSERVATION_MILLISECONDS = 20_000;
const ARTIFACT_OPTIONS = { retentionDays: 30, skipArchive: true };
const SHA256 = /^[0-9a-f]{64}$/u;
const UTC = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.(\d{1,7}))?(?:Z|\+00:00)$/u;
const UNIX_EPOCH_TICKS = 621355968000000000n;
const TICKS_PER_MILLISECOND = 10_000n;

function progressPhases(stages) {
  return stages.flatMap((stage) => ['begin', 'end'].map((status) => ({ stage, status })));
}

function utcMilliseconds(text) {
  if (typeof text !== 'string' || !UTC.test(text)) return NaN;
  const milliseconds = Date.parse(text);
  if (!Number.isFinite(milliseconds)) return NaN;
  return new Date(milliseconds).toISOString().slice(0, 19) === text.slice(0, 19)
    ? milliseconds
    : NaN;
}

function hasIdentity(value, identity) {
  return IDENTITY_FIELDS.every((field) => value[field] === identity[field]);
}

function environmentOptions() {
  const env = process.env;
  if (!env.P4KX_PACKAGE_TASK) throw new Error('The relay task is missing.');
  return {
    task: env.P4KX_PACKAGE_TASK,
    identity: relayIdentity(env),
    deadline: env.P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC,
  };
}

async function receipt(path, maximum, reviver, openFile = open) {
  let file;
  try {
    file = await openFile(path, 'r');
    const info = await file.stat();
    if (!info.isFile()) return null;
    const { size } = info;
    if (size === 0 || size > maximum) return null;
    const buffer = Buffer.alloc(size + 1);
    const { bytesRead } = await file.read(buffer, 0, buffer.length, 0);
    if (bytesRead !== size) return null;
    const bytes = buffer.subarray(0, bytesRead);
    const parsed = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes), reviver);
    if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) return null;
    return { parsed, digest: createHash('sha256').update(bytes).digest('hex') };
  } catch (error) {
    if (error.code === 'ENOENT' || error.code === 'ERR_ENCODING_INVALID_ENCODED_DATA' ||
        error instanceof SyntaxError) return null;
    throw error;
  } finally {
    await file?.close();
  }
}

async function originalRequest(observer, identity, deadline, readReceipt = receipt) {
  const original = await readReceipt(join(observer, 'request.json'), MAX_RECEIPT_BYTES);
  if (!original) return null;
  const { parsed, digest } = original;
  if (parsed.schema !== 1 || parsed.role !== 'native-msi-observer-request' ||
      parsed.mode !== 'Lifecycle' || !hasIdentity(parsed, identity) ||
      parsed.deadline_utc !== deadline || parsed.mutation_authority !== false) return null;
  const prepared = utcMilliseconds(parsed.prepared_at_utc);
  if (!Number.isFinite(prepared) || prepared > Date.now()) return null;
  return { digest, prepared, parsed };
}

async function originalLaunch(observer, request, end, readReceipt = receipt) {
  const original = await readReceipt(
    join(observer, 'finish-supervision', 'launch.json'),
    MAX_RECEIPT_BYTES,
    readSupervisorTicks,
  );
  if (!original) return null;
  const { parsed, digest } = original;
  const cutoff = utcMilliseconds(parsed.collection_cutoff_utc);
  if (parsed.schema !== 1 || parsed.role !== 'native-msi-finish-supervisor-launch' ||
      parsed.request_sha256 !== request.digest || parsed.mutation_authority !== false ||
      !Number.isFinite(cutoff) || cutoff > end) return null;
  return { cutoff, digest, text: parsed.collection_cutoff_utc, supervisor: supervisorIdentity(parsed, request, cutoff) };
}

function readSupervisorTicks(key, value, context) {
  if (key === 'supervisor_started_utc_ticks' && typeof value === 'number' &&
      /^[1-9]\d{0,18}$/u.test(context.source)) return BigInt(context.source);
  return value;
}

function ticksAtMilliseconds(milliseconds) {
  return UNIX_EPOCH_TICKS + BigInt(milliseconds) * TICKS_PER_MILLISECOND;
}

function supervisorIdentity(launch, request, cutoff) {
  const { supervisor_pid: pid, supervisor_started_utc_ticks: started } = launch;
  if (!Number.isInteger(pid) || pid <= 0 || pid > 0xffffffff ||
      typeof started !== 'bigint' || started < ticksAtMilliseconds(request.prepared) ||
      started >= ticksAtMilliseconds(cutoff) || started >= ticksAtMilliseconds(Date.now() + 1)) return null;
  return { pid, started };
}

function isStamp(value, sequence, identity, request, launch, end) {
  const [stage, statuses] = STEPS[sequence - 1];
  const time = utcMilliseconds(value.at_utc);
  if (Object.keys(value).length !== STAMP_FIELDS.length ||
      !STAMP_FIELDS.every((field) => Object.hasOwn(value, field)) ||
      value.schema !== 1 || value.role !== 'native-msi-finish-stamp' ||
      !hasIdentity(value, identity) || value.sequence !== sequence || value.stage !== stage ||
      !statuses.includes(value.status) || value.request_sha256 !== request.digest ||
      !Number.isFinite(time) || time < request.prepared || time > end || time > Date.now()) return false;
  if (sequence <= LAUNCH_RETURN_SEQUENCE) return value.launch_sha256 === null && value.collection_cutoff_utc === null;
  return !!launch && SHA256.test(value.launch_sha256) && value.launch_sha256 === launch.digest &&
    value.collection_cutoff_utc === launch.text;
}

async function publish(stamp, fields, directory, filename, upload, deadline) {
  const { run, attempt, target } = stamp;
  const name = `windows-msi-finish-relay-${run}-${attempt}-${target}-${filename}`;
  const path = join(directory, name);
  const admitted = Object.fromEntries(fields.map((field) => [field, stamp[field]]));
  await writeFile(path, JSON.stringify(admitted) + '\n', { flag: 'wx' });
  try {
    await upload(name, [path], directory, ARTIFACT_OPTIONS);
  } catch (error) {
    if (Date.now() + UPLOAD_RETRY_MILLISECONDS >= deadline) throw error;
    await delay(UPLOAD_RETRY_MILLISECONDS);
    if (Date.now() >= deadline) throw error;
    await upload(name, [path], directory, ARTIFACT_OPTIONS);
  }
}

function uploadOutcome(pending, identity) {
  return pending.then(
    () => ({ ...identity, uploaded: true }),
    () => ({ ...identity, uploaded: false }),
  );
}

async function observeLaunch(stamp, { output, upload, end, milliseconds, signal, sent }) {
  if (end - Date.now() <= milliseconds) return null;
  try {
    await delay(milliseconds, null, { signal });
  } catch (error) {
    if (!signal.aborted) throw error;
    return null;
  }
  if (signal.aborted || Date.now() >= end) return null;
  const observation = {
    ...stamp,
    role: 'native-msi-finish-launch-observation',
    launch_enter_utc: stamp.at_utc,
    observed_utc: new Date().toISOString(),
    launch_return_observed: sent.has(LAUNCH_RETURN_SEQUENCE),
    native_completion_unproven: true,
    mutation_authority: false,
  };
  return uploadOutcome(publish(observation, [
    'schema', 'role', ...IDENTITY_FIELDS, 'request_sha256', 'launch_enter_utc', 'observed_utc',
    'launch_return_observed', 'native_completion_unproven', 'mutation_authority',
  ], output, 'launch-observation.json', upload, end), { observation: 'launch' });
}

function isProgress(value, fields, phase, identity, request) {
  return Object.keys(value).length === fields.length &&
    fields.every((field) => Object.hasOwn(value, field)) &&
    value.schema === 1 && value.role === 'native-msi-observer-progress' &&
    hasIdentity(value, identity) && value.request_sha256 === request.digest &&
    value.stage === phase.stage && value.status === phase.status &&
    value.binding_unproven === true && value.completed_success === false &&
    value.native_completion_unproven === true && value.mutation_authority === false;
}

function admitWaitProgress(value, phase, identity, request, launch, waitEntered, end) {
  const time = utcMilliseconds(value.observed_utc);
  if (!isProgress(value, WAIT_PROGRESS.fields, phase, identity, request) ||
      value.launch_sha256 !== launch.digest || !Number.isFinite(time) ||
      time < waitEntered || time > end || time > Date.now()) return null;
  return value;
}

function admitSupervisorProgress(value, phase, identity, request, launch, end) {
  const time = utcMilliseconds(value.observed_utc);
  if (!isProgress(value, SUPERVISOR_FIELDS, phase, identity, request) ||
      !Number.isFinite(time) || time > end || time > Date.now()) return null;
  const { pid, started } = launch.supervisor;
  const fraction = UTC.exec(value.observed_utc)[1] ?? '';
  const observedTicks = ticksAtMilliseconds(time) + BigInt(fraction.padEnd(7, '0').slice(3));
  if (value.supervisor_pid !== pid || value.supervisor_started_utc_ticks !== started.toString() ||
      observedTicks < started) return null;
  return { ...value, launch_sha256: launch.digest };
}

async function readFinishInput(read, failures, key, identity) {
  try {
    const incoming = await read();
    failures.delete(key);
    return incoming;
  } catch (error) {
    if (!RETRYABLE_READ_ERRORS.has(error.code)) throw error;
    failures.set(key, { ...identity, uploaded: false, readError: error.code });
    return null;
  }
}

async function queueProgressUploads(
  { observer, output, end, sent, readFailures, upload },
  { prefix, fields, phases },
  admit,
) {
  const pending = [];
  for (const phase of phases) {
    if (Date.now() >= end) break;
    const filename = phase.stage + '-' + phase.status + '.json';
    if (sent.has(filename)) continue;
    const path = join(observer, 'finish-supervision', filename);
    const incoming = await readFinishInput(() => receipt(path, MAX_STAMP_BYTES), readFailures, filename, phase);
    if (Date.now() >= end || !incoming) continue;
    const progress = admit(incoming.parsed, phase);
    if (!progress) continue;
    sent.add(filename);
    const name = prefix + '-' + filename;
    pending.push(uploadOutcome(publish(progress, fields, output, name, upload, end), phase));
  }
  return pending;
}

export async function relayFinishStamps({
  task, identity, deadline, upload, pollMilliseconds = POLL_MILLISECONDS, shortenDeadline = () => {},
  onCollectReturn = () => {}, launchObservationMilliseconds = LAUNCH_OBSERVATION_MILLISECONDS,
  readLaunch = originalLaunch, openFile = open,
}) {
  const observer = join(task, 'installer-check', 'observer');
  const output = join(task, 'finish-relay', 'stamps');
  const stopAt = utcMilliseconds(deadline);
  if (!Number.isFinite(stopAt)) throw new Error('The relay deadline is invalid.');
  await mkdir(output);
  let end = stopAt;
  let request = null;
  let launch = null;
  let waitEntered = NaN;
  let waitExited = Infinity;
  const readFailures = new Map();
  const sent = new Set();
  const uploads = [];
  const launchObservation = new AbortController();
  const readReceipt = (path, maximum, reviver) => receipt(path, maximum, reviver, openFile);

  while (Date.now() < end) {
    request ??= await readFinishInput(() => originalRequest(observer, identity, deadline, readReceipt),
      readFailures, 'request', { input: 'request' });
    if (request) {
      for (let sequence = LAUNCH_ENTER_SEQUENCE; sequence <= STEPS.length && Date.now() < end; sequence++) {
        if (sequence === LAUNCH_RETURN_SEQUENCE + 1 && !launch) {
          launch = await readFinishInput(() => readLaunch(observer, request, stopAt, readReceipt),
            readFailures, 'launch', { input: 'launch' });
          if (launch) {
            end = Math.min(stopAt, launch.cutoff + COLLECTION_MILLISECONDS);
            shortenDeadline(end);
          }
        }
        if (sent.has(sequence)) continue;
        const filename = `${String(sequence).padStart(2, '0')}.json`;
        const path = join(observer, 'finish-stamps', filename);
        const incoming = await readFinishInput(() => readReceipt(path, MAX_STAMP_BYTES), readFailures, filename, { sequence });
        if (Date.now() >= end || !incoming ||
            !isStamp(incoming.parsed, sequence, identity, request, launch, end)) continue;
        sent.add(sequence);
        if (sequence === STEPS.length) onCollectReturn();
        if (sequence === WAIT_ENTER_SEQUENCE) waitEntered = utcMilliseconds(incoming.parsed.at_utc);
        if (sequence === WAIT_EXIT_SEQUENCE) waitExited = utcMilliseconds(incoming.parsed.at_utc);
        const delivery = uploadOutcome(publish(incoming.parsed, STAMP_FIELDS, output, filename, upload, end), { sequence });
        uploads.push(delivery);
        if (sequence === LAUNCH_ENTER_SEQUENCE && !launchObservation.signal.aborted) {
          uploads.push(observeLaunch(incoming.parsed, {
            output, upload, end, milliseconds: launchObservationMilliseconds, signal: launchObservation.signal, sent,
          }));
        }
        if (sequence > LAUNCH_ENTER_SEQUENCE) {
          void delivery.then(({ uploaded }) => { if (uploaded) launchObservation.abort(); });
        }
      }
      const progressQueue = { observer, output, end, sent, readFailures, upload };
      if (launch?.supervisor) {
        uploads.push(...await queueProgressUploads(progressQueue, SUPERVISOR_PROGRESS,
          (stamp, phase) => admitSupervisorProgress(stamp, phase, identity, request, launch, end)));
      }
      if (launch && Number.isFinite(waitEntered)) {
        uploads.push(...await queueProgressUploads(progressQueue, WAIT_PROGRESS,
          (stamp, phase) => admitWaitProgress(stamp, phase, identity, request, launch,
            waitEntered, Math.min(waitExited, end))));
      }
      if (sent.has(STEPS.length) && readFailures.size === 0) break;
    }
    const remaining = end - Date.now();
    if (remaining > 0) await delay(Math.min(pollMilliseconds, remaining));
  }

  return [...(await Promise.all(uploads)).filter(Boolean), ...readFailures.values()];
}

export async function runWithinDeadline(deadline, run) {
  const remaining = utcMilliseconds(deadline) - Date.now();
  if (!Number.isFinite(remaining) || remaining > MAX_RELAY_MILLISECONDS) {
    throw new Error('The original diagnostic deadline exceeds the relay bound.');
  }
  if (remaining <= 0) return;

  const expire = () => process.exit(124);
  let monotonicEnd = performance.now() + remaining;
  let timer = setTimeout(expire, remaining);
  const shortenDeadline = (end) => {
    const available = Math.max(0, end - Date.now());
    const earlier = performance.now() + available;
    if (earlier >= monotonicEnd) return;
    clearTimeout(timer);
    monotonicEnd = earlier;
    timer = setTimeout(expire, available);
  };

  try {
    return await run(shortenDeadline);
  } finally {
    clearTimeout(timer);
  }
}

async function runFinishStampWorker() {
  const options = environmentOptions();
  await runWithinDeadline(options.deadline, async (shortenDeadline) => {
    const { DefaultArtifactClient } = await import('@actions/artifact');
    const client = new DefaultArtifactClient();
    const results = await relayFinishStamps({
      ...options,
      shortenDeadline,
      onCollectReturn: () => parentPort.postMessage('collect-return'),
      upload: (...args) => client.uploadArtifact(...args),
    });
    if (results.some((entry) => !entry.uploaded)) process.exitCode = 1;
  });
}

async function main() {
  const options = environmentOptions();
  const recordStatus = relayStatusRecorder(options.task, options.identity);
  recordStatus('relay-entered');
  try {
    await runActivity(options, recordStatus);
  } catch {
    recordStatus('relay-failed');
    process.exitCode = 1;
  }
}

async function runActivity(options, recordStatus) {
  const stampDeadline = utcMilliseconds(options.deadline);
  if (!Number.isFinite(stampDeadline) || stampDeadline - Date.now() > MAX_RELAY_MILLISECONDS) {
    throw new Error('The diagnostic deadline is invalid.');
  }
  const end = stampDeadline + ACTIVITY_AFTER_NATIVE_MILLISECONDS;
  if (end <= Date.now()) return;
  const expire = setTimeout(() => process.exit(124), end - Date.now());
  const { state, done } = startFinishWorker(new URL(import.meta.url));
  const sampleClient = createNativeClientSampler();
  const observer = join(options.task, 'installer-check', 'observer');
  try {
    const activity = relayLifecycleActivity({
      ...options,
      end,
      readRequest: () => originalRequest(observer, options.identity, options.deadline),
      readActivity: async (request) => {
        const { readLifecycleActivity } = await import('./lifecycle-activity.mjs');
        return readLifecycleActivity(options.task, options.identity, request, sampleClient);
      },
      readFinishLaunch: async (request) => {
        const { readFinishLaunchActivity } = await import('./lifecycle-activity.mjs');
        return readFinishLaunchActivity(options.task, options.identity, request);
      },
      getFinishState: () => state,
      upload: uploadActivityInProcess,
      recordStatus,
    }).catch(() => {
      recordStatus('relay-failed');
      process.exitCode = 1;
    });
    await Promise.all([done, activity]);
    if (state.status !== 'finished') process.exitCode = 1;
  } finally {
    clearTimeout(expire);
  }
}

if ((!isMainThread && workerData?.role === 'finish-stamps' && workerData.entry === import.meta.url) ||
    (isMainThread && process.argv[2] === '--run-relay')) {
  try {
    await (isMainThread ? main() : runFinishStampWorker());
  } catch {
    process.exitCode = 1;
  }
}
