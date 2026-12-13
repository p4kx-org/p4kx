// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { createHash } from 'node:crypto';
import { open, realpath } from 'node:fs/promises';
import { join } from 'node:path';
import process from 'node:process';

import {
  MSI_LIFECYCLE_PHASES, MSI_PATH_CLIENT_PHASES, MSI_RAW_PHASES, readForegroundEngine, readMsiEngineActivity,
} from './msi-engine-activity.mjs';

const MAX_JOURNAL_BYTES = 1024 * 1024;
const MAX_EVENT_BYTES = 1024;
const MAX_EVENTS = 2048;
const MAX_RECENT_EVENTS = 32;
const MAX_RECEIPT_BYTES = 16 * 1024;
const MAX_LAUNCH_LOG_BYTES = 8 * 1024;
const LAUNCH_LOG_PREFIX = Buffer.from('[P4KX-MSI-OBSERVER]');
const LAUNCH_LOG_PHASES = ['finishLaunchBinding', 'finishLaunchProcess', 'finishLaunchReceipt']
  .flatMap((stage) => ['begin', 'end'].map((status) => ({ stage, status })));
const IDENTITY_FIELDS = ['revision', 'run', 'attempt', 'target'];
const EVENT_FIELDS = ['schema', 'sequence', 'id', 'parent', 'phase', 'status', 'utc_ms', 'elapsed_ms', 'target', 'process_arch'];
const TARGET_ARCH = new Map([
  ['x86_64-pc-windows-msvc', 'X64'], ['aarch64-pc-windows-msvc', 'Arm64'],
]);
const RUNTIME_SCOPES = ['historical-upgrade', 'installed', 'repaired', 'rollback-restored', 'upgraded', 'native-replacement'];
const STATE_ONLY_SCOPES = ['feature-noop', 'rollback-disabled', 'downgrade-blocked',
  'amd64-compatibility-install', 'same-version-amd64-replacement'];
const STATE_HOSTS = new Map([
  ['historical-upgrade', 'X64'], ['native-replacement', 'Arm64'],
  ['amd64-compatibility-install', 'Arm64'], ['same-version-amd64-replacement', 'Arm64'],
]);
const STATE_PHASES = new Map([...RUNTIME_SCOPES, ...STATE_ONLY_SCOPES].flatMap((scope) => {
  const checks = RUNTIME_SCOPES.includes(scope) ? ['check', 'after-runtime'] : ['check'];
  return checks.map((check) => [`state/${scope}/${check}`, STATE_HOSTS.get(scope)]);
}));
const RUNTIME_CHECKS = ['inventory', 'cli', 'mcp', 'gui', 'gui/launched', 'receipt', 'profile'];
const RUNTIME_DETAILS = {
  gui: ['process-wait', 'output-eof'],
  inventory: ['setup', 'runtime-dlls', 'distribution', 'binaries'],
  cli: ['version', 'help', 'list', 'extract', 'convert'],
  mcp: ['help', 'start', 'initialize', 'initialized', 'list-tools', 'read-entry', 'write-receipt', 'close-input', 'shutdown'],
};
const COMMAND_IMAGES = new Map();
const RUNTIME_DETAIL_PARENTS = new Map(RUNTIME_SCOPES.flatMap((scope) =>
  Object.entries(RUNTIME_DETAILS).flatMap(([group, checks]) => checks.flatMap((check) => {
    const parent = `runtime/${scope}/${group}`;
    const phase = `${parent}/${check}`;
    const relations = [[phase, parent]];
    if (group === 'cli' || (group === 'mcp' && ['help', 'start'].includes(check))) {
      relations.push([`${phase}/launched`, phase]);
    }
    if (group === 'cli' || (group === 'mcp' && check === 'help')) {
      const wait = `${phase}/process-wait`;
      COMMAND_IMAGES.set(wait, group === 'cli' ? 'p4kx.exe' : 'p4kx-mcp.exe');
      relations.push([wait, phase], [`${phase}/output-eof`, phase]);
    }
    if (group === 'cli' && check === 'convert') relations.push([`${phase}/xml-validate`, phase]);
    return relations;
  })),
));
const PHASES = new Set([
  ...MSI_RAW_PHASES, ...MSI_PATH_CLIENT_PHASES,
  'worker', 'source-binding', 'input-binding', 'raw-path-cases', 'foreign-edit-probe', 'final-cleanup',
  'preamble/imports', 'preamble/guards', 'preamble/resolve-inputs', 'preamble/current-metadata',
  'preamble/next-metadata', 'preamble/opposite-metadata', 'preamble/transport', 'preamble/helper-binding',
  'preamble/current-embedded-helper', 'preamble/next-embedded-helper', 'preamble/fixture-create',
  'preamble/original-path', 'preamble/original-raw', 'preamble/preconditions', 'preamble/historical-metadata',
  ...RUNTIME_SCOPES.flatMap((scope) => [
    `runtime/${scope}`, ...RUNTIME_CHECKS.map((check) => `runtime/${scope}/${check}`),
  ]),
  ...RUNTIME_DETAIL_PARENTS.keys(), ...STATE_PHASES.keys(),
  'rollback-prepare/payload-hashes', 'rollback-prepare/probe-database',
  ...MSI_LIFECYCLE_PHASES, 'restore/baseline',
  'msiexec/pre-capture', 'msiexec/start', 'msiexec/wait', 'msiexec/terminate', 'msiexec/post-capture',
]);
const FILES = {
  observer_handle: ['observer/handle.json', 'native-msi-observer-handle'],
  parent_start: ['observer/parent-start.json', 'native-msi-observer-parent-start'],
  parent_result: ['observer/parent-result.json', 'native-msi-observer-parent-result'],
  diagnostic_start: ['diagnostics/diagnostic-start.json', 'native-msi-diagnostic-start'],
  diagnostic_result: ['diagnostics/diagnostic-result.json', 'native-msi-diagnostic-result'],
  finish_launch: ['observer/finish-supervision/launch.json', 'native-msi-finish-supervisor-launch'],
  finish_result: ['observer/finish-supervision/result.json', 'native-msi-finish-supervisor-result'],
  wait_result: ['observer/finish-supervision/wait-result.json', 'native-msi-finish-receipt-wait'],
  caller_start: ['observer/snapshots/09/caller-start.json', 'native-msi-finish-caller'],
  caller_result: ['observer/snapshots/09/caller-result.json', 'native-msi-finish-return'],
  observer_result: ['observer/observer-result.json', 'native-msi-observer-result'],
};
const SHA256 = /^[0-9a-f]{64}$/u;
const UTC = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,7})?(?:Z|\+00:00)$/u;
const UNIX_EPOCH_TICKS = 621355968000000000n;
const TICKS_PER_MILLISECOND = 10_000n;
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });

function utc(value) {
  if (typeof value !== 'string' || !UTC.test(value)) return NaN;
  const parsed = Date.parse(value);
  return Number.isFinite(parsed) && new Date(parsed).toISOString().slice(0, 19) === value.slice(0, 19)
    ? parsed : NaN;
}

function integer(value, minimum, maximum = Number.MAX_SAFE_INTEGER) {
  return Number.isSafeInteger(value) && value >= minimum && value <= maximum;
}

function pid(value) {
  return integer(value, 1, 0xffffffff);
}

function isObject(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function isBoolean(value) {
  return typeof value === 'boolean';
}

function isDigest(value) {
  return typeof value === 'string' && SHA256.test(value);
}

function failureStatus(error) {
  return error.code === 'ENOENT' ? 'missing' : 'unreadable';
}

function samePath(actual, expected) {
  return process.platform === 'win32' ? actual.toLowerCase() === expected.toLowerCase() : actual === expected;
}

async function boundedFile(path, maximum, journal = false) {
  let file;
  try {
    if (!samePath(await realpath(path), path)) return { status: 'invalid' };
    file = await open(path, 'r');
    const info = await file.stat();
    if (!info.isFile()) return { status: 'invalid' };
    if (info.size > maximum) return { status: 'bounded' };
    const bytes = Buffer.alloc(info.size);
    for (let offset = 0; offset < bytes.length;) {
      const { bytesRead } = await file.read(bytes, offset, bytes.length - offset, offset);
      if (bytesRead === 0) return { status: 'unreadable' };
      offset += bytesRead;
    }
    const end = (await file.stat()).size;
    if (end > maximum) return { status: 'bounded' };
    if (end < info.size || (!journal && end !== info.size)) return { status: 'unreadable' };
    return { status: 'read', bytes };
  } catch (error) {
    return { status: failureStatus(error) };
  } finally {
    await file?.close().catch(() => {});
  }
}

function parseJson(bytes, reviver) {
  try {
    const value = JSON.parse(decoder.decode(bytes), reviver);
    return isObject(value) ? value : null;
  } catch (error) {
    if (error instanceof SyntaxError || error instanceof RangeError ||
        error.code === 'ERR_ENCODING_INVALID_ENCODED_DATA') return null;
    throw error;
  }
}

function readTicks(key, value, context) {
  if (key.endsWith('_utc_ticks') && typeof value === 'number' && /^[1-9]\d{0,18}$/u.test(context.source)) {
    return BigInt(context.source);
  }
  return value;
}

async function readReceipt(base, [relative, role]) {
  const { status, bytes } = await boundedFile(join(base, ...relative.split('/')), MAX_RECEIPT_BYTES);
  if (status !== 'read') return { status };
  const value = parseJson(bytes, readTicks);
  if (value?.schema !== 1 || value.role !== role ||
      (role !== FILES.observer_handle[1] && value.mutation_authority !== false)) return { status: 'invalid' };
  return { status: 'read', value, digest: createHash('sha256').update(bytes).digest('hex') };
}

function assess(receipt, validate, project = () => ({})) {
  if (receipt.status !== 'read') return receipt;
  const status = validate(receipt.value);
  return status === 'observed' ? { status, ...project(receipt.value) } : { status };
}

function binding(valid, bound) {
  return valid ? (bound ? 'observed' : 'unbound') : 'invalid';
}

function matchesIdentity(value, identity) {
  return IDENTITY_FIELDS.every((field) => value[field] === identity[field]);
}

function observedTime(value, since, now) {
  const time = utc(value);
  return time >= since && time <= now;
}

function startedInWindow(ticks, request, now) {
  return !!request && typeof ticks === 'bigint' &&
    ticks >= UNIX_EPOCH_TICKS + BigInt(request.prepared) * TICKS_PER_MILLISECOND &&
    ticks < UNIX_EPOCH_TICKS + BigInt(now + 1) * TICKS_PER_MILLISECOND;
}

function sameProcess(value, launch, prefix = '') {
  return launch && value[prefix + 'pid'] === launch[prefix + 'pid'] &&
    value[prefix + 'started_utc_ticks'] === launch[prefix + 'started_utc_ticks'];
}

function workerObservation(worker) {
  if (!isObject(worker) || worker.signal_contract !== 'direct-process-only' ||
      !isBoolean(worker.started) || !isBoolean(worker.timed_out)) return null;
  const { started, timed_out } = worker;
  if (!started) return { started, timed_out };
  if (!pid(worker.pid) || !isBoolean(worker.exited) ||
      (worker.exited && !integer(worker.exit_code, -0x80000000, 0xffffffff))) return null;
  return {
    started, timed_out, pid: worker.pid, exited: worker.exited,
    exit_code: worker.exited ? worker.exit_code : null,
  };
}

function summarizeJournal(original, start, identity, prepared, now, { preserveStack = false, visit } = {}) {
  const empty = {
    events: 0, active: [], recent: [], last_event: null, terminal: null, trailing_incomplete: false, process_arch: null,
  };
  if (original.status !== 'read') return { status: original.status, ...empty };
  if (!start) return { status: 'unbound', ...empty };
  const { bytes } = original;
  const active = [];
  const recent = [];
  let latestId = 0;
  let last = null;
  let latestLifecyclePhase = null;
  let terminal = null;
  let events = 0;
  let offset = 0;
  const earliest = Math.max(prepared, utc(start.worker_deadline_utc) - start.budget_ms);

  for (let end = bytes.indexOf(10, offset); end !== -1; end = bytes.indexOf(10, offset)) {
    if (events === MAX_EVENTS || end - offset + 1 > MAX_EVENT_BYTES) return { status: 'bounded', ...empty };
    const event = parseJson(bytes.subarray(offset, end));
    if (!validEvent(event, events, last, earliest, now, identity.target, start.process_arch) || terminal) {
      return { status: 'invalid', ...empty };
    }
    const { id, parent, phase, status } = event;
    if (status === 'begin') {
      const owner = active.at(-1);
      const stateHost = STATE_PHASES.get(phase);
      if (id <= latestId || parent !== (owner?.id ?? 0) ||
          (STATE_PHASES.has(phase) && owner?.phase !== 'worker') ||
          (stateHost && stateHost !== event.process_arch) ||
          (MSI_RAW_PHASES.has(phase) && owner?.phase !== 'raw-path-cases') ||
          (MSI_PATH_CLIENT_PHASES.has(phase) && !MSI_RAW_PHASES.has(owner?.phase)) ||
          (RUNTIME_DETAIL_PARENTS.has(phase) && owner?.phase !== RUNTIME_DETAIL_PARENTS.get(phase)) ||
          (events === 0 ? phase !== 'worker' : phase === 'worker')) return { status: 'invalid', ...empty };
      latestId = id;
      active.push(event);
      if (phase.startsWith('lifecycle/')) latestLifecyclePhase = phase;
    } else {
      const index = active.findIndex((entry) => entry.id === id);
      if (index === -1 || active[index].phase !== phase || active[index].parent !== parent ||
          active[index].native_client?.pid !== event.native_client?.pid ||
          active[index].native_client?.started_utc_ms !== event.native_client?.started_utc_ms ||
          (status === 'end' && index !== active.length - 1)) return { status: 'invalid', ...empty };
      active.splice(index, 1);
      if (phase === 'worker') terminal = status;
    }
    events++;
    last = event;
    recent.push(projectEvent(event));
    if (recent.length > MAX_RECENT_EVENTS) recent.shift();
    visit?.(event, active, recent);
    offset = end + 1;
  }

  if (bytes.length - offset >= MAX_EVENT_BYTES || (events === MAX_EVENTS && offset < bytes.length)) {
    return { status: 'bounded', ...empty };
  }
  const phases = active.map((entry) => entry.phase);
  return {
    status: 'observed', events, active: preserveStack ? phases : [...new Set(phases)],
    recent, last_event: recent.at(-1) ?? null,
    terminal, trailing_incomplete: offset < bytes.length, process_arch: start.process_arch,
    currentLifecyclePhase: active.findLast((event) => event.phase.startsWith('lifecycle/'))?.phase ?? latestLifecyclePhase,
    activeClientEvent: active.findLast((event) => event.native_client),
  };
}

function projectEvent({ sequence, id, parent, phase, status, utc_ms, elapsed_ms, native_client }) {
  const event = { sequence, id, parent, phase, status, utc_ms, elapsed_ms };
  if (native_client) event.native_client = native_client;
  return event;
}

function validNativeClient(value) {
  const { native_client: client, phase, status, utc_ms } = value;
  const commandWait = COMMAND_IMAGES.has(phase);
  return (phase === 'msiexec/wait' || commandWait) && isObject(client) && Object.keys(client).length === 3 &&
    (!commandWait || (client.started_utc_ms !== null && (status !== 'end' || client.exit_code !== null))) &&
    integer(client.pid, 1, 0x7fffffff) &&
    (client.started_utc_ms === null || integer(client.started_utc_ms, 1, utc_ms)) &&
    (client.exit_code === null || (status === 'end' && integer(client.exit_code, -0x80000000, 0x7fffffff)));
}

export function isJournalTransition(phase, status) {
  return PHASES.has(phase) && ['begin', 'end', 'error'].includes(status);
}

function validEvent(value, events, last, earliest, now, target, arch) {
  if (!value) return false;
  const hasClient = Object.hasOwn(value, 'native_client');
  return (hasClient ? validNativeClient(value) : !COMMAND_IMAGES.has(value.phase)) &&
    Object.keys(value).length === EVENT_FIELDS.length + Number(hasClient) &&
    EVENT_FIELDS.every((key) => Object.hasOwn(value, key)) &&
    value.schema === 1 && value.sequence === events + 1 &&
    integer(value.id, 1, MAX_EVENTS) && integer(value.parent, 0, MAX_EVENTS) &&
    isJournalTransition(value.phase, value.status) &&
    integer(value.utc_ms, Math.max(earliest, last?.utc_ms ?? 0), now) &&
    integer(value.elapsed_ms, last?.elapsed_ms ?? 0) &&
    value.target === target && value.process_arch === arch;
}

function parentReceipts(original, request, now) {
  const handle = assess(original.observer_handle, (value) => binding(
    pid(value.pid) && typeof value.started_utc_ticks === 'bigint' && isDigest(value.request_sha256),
    value.request_sha256 === request?.digest && startedInWindow(value.started_utc_ticks, request, now),
  ), (value) => ({ pid: value.pid }));
  const owned = handle.status === 'observed' ? original.observer_handle.value : null;
  const validateParent = (value) => binding(
    pid(value.pid) && typeof value.started_utc_ticks === 'bigint' &&
      isDigest(value.request_sha256) && isDigest(value.tracking_sha256) &&
      value.mode === 'Lifecycle' && value.completed_success === false && value.native_completion_unproven === true,
    sameProcess(value, owned) && value.request_sha256 === request?.digest &&
      value.tracking_sha256 === request?.parsed?.tracking_sha256,
  );
  const start = assess(original.parent_start, validateParent, (value) => ({ pid: value.pid }));
  const returned = assess(original.parent_result, (value) => {
    if (!isBoolean(value.invocation_succeeded) || !Number.isFinite(utc(value.returned_utc))) return 'invalid';
    const status = validateParent(value);
    if (status !== 'observed') return status;
    return binding(true, observedTime(value.returned_utc, request.prepared, now));
  }, (value) => ({ invocation_succeeded: value.invocation_succeeded, returned_utc: value.returned_utc }));
  return { observer_handle: handle, parent_start: start, parent_result: returned };
}

function validWorkerStart(value, identity) {
  return pid(value.parent_pid) && value.worker_script === 'check-msi.ps1' && isDigest(value.worker_sha256) &&
    value.completed_success === false && value.native_completion_unproven === true &&
    TARGET_ARCH.get(identity.target) === value.process_arch && integer(value.budget_ms, 1, 600_000) &&
    utc(value.worker_deadline_utc) <= utc(value.deadline_utc);
}

function diagnosticReceipts(original, parent, identity, request, now) {
  const start = assess(original.diagnostic_start, (value) => {
    const workerDeadline = utc(value.worker_deadline_utc);
    return binding(
      validWorkerStart(value, identity),
      parent.parent_start.status === 'observed' && value.parent_pid === parent.parent_start.pid &&
        matchesIdentity(value, identity) && value.deadline_utc === request?.parsed?.deadline_utc &&
        value.worker_script === request?.parsed?.script && value.worker_sha256 === request?.parsed?.script_sha256 &&
        workerDeadline - value.budget_ms >= request.prepared && workerDeadline - value.budget_ms <= now,
    );
  }, (value) => ({
    process_arch: value.process_arch, parent_pid: value.parent_pid, worker_deadline_utc: value.worker_deadline_utc,
  }));
  const owned = start.status === 'observed' ? original.diagnostic_start.value : null;
  return { diagnostic_start: start, diagnostic_result: diagnosticResult(original.diagnostic_result, owned, identity) };
}

function diagnosticResult(receipt, owned, identity) {
  return assess(receipt, (value) => binding(
    integer(value.elapsed_ms, 0) && isBoolean(value.completed_success) &&
      value.native_completion_unproven === !value.completed_success &&
      isBoolean(value.worker_result_returned) && isBoolean(value.journal_invalid),
    !!owned && matchesIdentity(value, identity) && value.deadline_utc === owned.deadline_utc &&
      value.worker_deadline_utc === owned.worker_deadline_utc && value.budget_ms === owned.budget_ms,
  ), (value) => ({
    reported_success: value.completed_success, worker_returned: value.worker_result_returned,
    journal_invalid: value.journal_invalid, elapsed_ms: value.elapsed_ms, worker: workerObservation(value.worker),
  }));
}

async function directInputs(base, identity, expected) {
  const file = await boundedFile(join(base, 'diagnostics', 'diagnostic-inputs.json'), MAX_RECEIPT_BYTES);
  if (file.status !== 'read') return file.status;
  const value = parseJson(file.bytes);
  if (value?.schema !== 1 || value.role !== 'native-msi-diagnostic-inputs' || !Array.isArray(value.inputs)) return 'invalid';
  const matches = (role, hash) => {
    const entries = value.inputs.filter((input) => input?.role === role);
    return entries.length === 1 && isDigest(hash) && entries[0].sha256 === hash;
  };
  return matchesIdentity(value, identity) && matches('Msi', expected.msi_sha256) &&
    matches('RegistryFixture', expected.registry_fixture_sha256) ? 'observed' : 'unbound';
}

function recentPhases(recent) {
  return recent.slice(-4).map(({ sequence, phase, status, elapsed_ms }) => ({ sequence, phase, status, elapsed_ms }));
}

const COMMON_BOUNDARIES = ['lifecycle/install', 'lifecycle/rollback', 'lifecycle/upgrade', 'lifecycle/downgrade-blocked'];
const PRODUCT_TRANSITIONS = new Map([
  ['X64', ['lifecycle/historical-uninstall', ...COMMON_BOUNDARIES]],
  ['Arm64', [...COMMON_BOUNDARIES, 'lifecycle/same-version-native-replacement',
    'lifecycle/same-version-amd64-replacement']],
]);

/** Return the operations that can request an early upload on this Product host. */
export function productTransitions(target) {
  return new Set(PRODUCT_TRANSITIONS.get(TARGET_ARCH.get(target)));
}

/** Reserve one signal per launch and one for successful upgrade client exit. */
export function productBoundaryLimit(target) {
  const operations = productTransitions(target);
  return operations.size + Number(operations.has('lifecycle/upgrade'));
}

function upgradeExit(previous, event, active, recent) {
  if (active.length !== 2 || active[1].phase !== 'lifecycle/upgrade' ||
      previous?.owner !== active[1].id || previous.state.active.length !== 3 ||
      event.phase !== 'msiexec/wait' || event.status !== 'end' || event.native_client?.exit_code !== 0) return false;
  const [start, launched, waiting] = recent.slice(-4);
  return start.sequence === previous.state.sequence && launched.phase === start.phase && launched.status === 'end' &&
    waiting.phase === event.phase && waiting.status === 'begin' && waiting.parent === active[1].id;
}

/** Preserve the validated journal prefix even when the transfer channel is busy. */
function captureBoundary(remaining, history, event, active, recent) {
  const previous = history.at(-1);
  if (previous && previous.until === undefined) previous.until = event.utc_ms;
  const exited = upgradeExit(previous, event, active, recent);
  if (!exited) {
    if (event.phase !== 'msiexec/start' || event.status !== 'begin' ||
        active.length !== 3 || !remaining.has(active[1].phase) ||
        recent.at(-2)?.phase !== 'msiexec/pre-capture' || recent.at(-2).status !== 'end' ||
        recent.at(-2).parent !== event.parent) return;
    remaining.delete(active[1].phase);
  }
  history.push({ owner: active[1].id, state: {
    ...(exited ? { client_exit_code: 0 } : {}),
    sequence: event.sequence, utc_ms: event.utc_ms, active: active.map(item => item.phase), recent: recentPhases(recent),
  } });
}

async function workerDecision(base, { state, until }, now, beforeSample) {
  const path = join(base, 'diagnostics', `product-boundary-${state.sequence}.json`);
  const file = await boundedFile(path, 256);
  if (file.status !== 'read') return null;
  const value = parseJson(file.bytes);
  if (!value || Object.keys(value).length !== 4 || value.sequence !== state.sequence ||
      !integer(value.utc_ms, state.utc_ms, until ?? now)) return null;
  const { status, utc_ms, sample } = value;
  if (status === 'confirmed') {
    if (!integer(sample, 1, beforeSample - 1)) return null;
  } else if (!['skipped-budget', 'expired', 'unavailable'].includes(status) || sample !== null) return null;
  return { status, utc_ms, sample };
}

/** Returns only allowlisted observations from the journal of this foreground process. */
export async function readForegroundJournal(task, identity, { pid, began, deadline }, beforeSample = 1) {
  const base = join(await realpath(task), 'installer-check');
  const start = await readReceipt(base, FILES.diagnostic_start);
  if (start.status !== 'read') return { status: start.status };
  const value = start.value;
  if (!validWorkerStart(value, identity) || !matchesIdentity(value, identity) ||
      value.parent_pid !== pid || value.deadline_utc !== deadline ||
      utc(value.worker_deadline_utc) - value.budget_ms < began) return { status: 'unbound' };

  const bytes = await boundedFile(join(base, 'diagnostics', 'phase-journal.jsonl'), MAX_JOURNAL_BYTES, true);
  const now = Date.now();
  const history = [];
  const remaining = productTransitions(identity.target);
  const { status, events, active, last_event, recent, trailing_incomplete } =
    summarizeJournal(bytes, value, identity, began, now, {
      preserveStack: true, visit: (event, stack, tail) => captureBoundary(remaining, history, event, stack, tail),
    });
  if (status !== 'observed' || !last_event) return { status: status === 'observed' ? 'waiting' : status };
  if (active.length > 16) return { status: 'bounded' };
  const engine = await readForegroundEngine(task, active);
  const boundaries = await Promise.all(history.map(async item => ({
    ...item.state, worker: await workerDecision(base, item, now, beforeSample),
  })));
  return {
    status, events, active, trailing_incomplete, last_progress_age_ms: now - last_event.utc_ms,
    recent: recentPhases(recent),
    ...(boundaries.length ? { boundaries } : {}),
    engine: engine && {
      operation: engine.operation, status: engine.status, log_bytes: engine.log_bytes ?? null,
      recent: engine.events.slice(-3),
    },
  };
}

/** Binds a direct worker to its admitted inputs without an asynchronous observer request. */
export async function readSynchronousActivity(task, identity, expected, deadline) {
  const base = join(await realpath(task), 'installer-check');
  const inputs = await directInputs(base, identity, expected);
  const start = await readReceipt(base, FILES.diagnostic_start);
  const worker = assess(start, (value) => binding(validWorkerStart(value, identity),
    inputs === 'observed' && matchesIdentity(value, identity) && value.deadline_utc === deadline &&
    value.worker_sha256 === expected.worker_sha256 && utc(value.worker_deadline_utc) - value.budget_ms <= Date.now()));
  if (worker.status !== 'observed') return { inputs, worker };
  // Read the result first so a terminal sample includes the final journal writes.
  const result = diagnosticResult(await readReceipt(base, FILES.diagnostic_result), start.value, identity);
  const bytes = await boundedFile(join(base, 'diagnostics', 'phase-journal.jsonl'), MAX_JOURNAL_BYTES, true);
  const { status, events, active, last_event, terminal, trailing_incomplete, recent } =
    summarizeJournal(bytes, start.value, identity, 0, Date.now());
  return {
    inputs, worker, result,
    journal: { status, events, active: active.slice(-16), last_event, terminal, trailing_incomplete, recent: recent.slice(-12) },
  };
}

function finishReceipts(original, identity, request, now) {
  const launch = assess(original.finish_launch, (value) => {
    const cutoff = utc(value.cutoff_utc);
    const collectionCutoff = utc(value.collection_cutoff_utc);
    return binding(
      pid(value.supervisor_pid) && typeof value.supervisor_started_utc_ticks === 'bigint' &&
        isDigest(value.request_sha256) && collectionCutoff - cutoff === 3000,
      value.request_sha256 === request?.digest && startedInWindow(value.supervisor_started_utc_ticks, request, now) &&
        Number.isFinite(cutoff) &&
        value.supervisor_started_utc_ticks < UNIX_EPOCH_TICKS + BigInt(cutoff) * TICKS_PER_MILLISECOND &&
        cutoff === utc(request.parsed?.observer_deadline_utc) + 55_000,
    );
  }, (value) => ({
    supervisor_pid: value.supervisor_pid, cutoff_utc: value.cutoff_utc, collection_cutoff_utc: value.collection_cutoff_utc,
  }));
  const owned = launch.status === 'observed' ? original.finish_launch.value : null;
  const supervisor = (value) => value.request_sha256 === request?.digest && sameProcess(value, owned, 'supervisor_');
  const result = assess(original.finish_result, (value) => binding(
    (value.caller_pid === null || pid(value.caller_pid)) && isBoolean(value.caller_exited) &&
      (value.caller_exited ? integer(value.caller_exit_code, -0x80000000, 0xffffffff) : value.caller_exit_code === null) &&
      (value.observed_exit_utc === null || Number.isFinite(utc(value.observed_exit_utc))) &&
      (value.caller_result_sha256 === null || isDigest(value.caller_result_sha256)) && isBoolean(value.timed_out),
    supervisor(value) && (value.observed_exit_utc === null || observedTime(value.observed_exit_utc, request.prepared, now)),
  ), (value) => ({
    caller_pid: value.caller_pid, caller_exited: value.caller_exited, caller_exit_code: value.caller_exit_code,
    observed_exit_utc: value.observed_exit_utc, timed_out: value.timed_out,
  }));
  const wait = assess(original.wait_result, (value) => binding(
    (value.result_sha256 === null || isDigest(value.result_sha256)) && isDigest(value.launch_sha256) &&
      Number.isFinite(utc(value.observed_utc)),
    supervisor(value) && value.launch_sha256 === original.finish_launch.digest &&
      value.deadline_utc === owned.collection_cutoff_utc && observedTime(value.observed_utc, request.prepared, now) &&
      (value.result_sha256 === null || utc(value.observed_utc) <= utc(value.deadline_utc)),
  ), (value) => ({
    observed_utc: value.observed_utc, within_deadline: utc(value.observed_utc) <= utc(value.deadline_utc),
    result_seen: value.result_sha256 !== null,
    result_digest_matches: value.result_sha256 && result.status === 'observed'
      ? value.result_sha256 === original.finish_result.digest : null,
  }));

  const validateCaller = (value) => binding(
    value.sequence === 9 && Number.isFinite(utc(value.started_utc)) &&
      value.binding_unproven === true && value.completed_success === false && value.native_completion_unproven === true,
    !!request && matchesIdentity(value, identity) && value.deadline_utc === request.parsed?.deadline_utc &&
      observedTime(value.started_utc, request.prepared, now) &&
      (owned === null || utc(value.started_utc) <= utc(owned.cutoff_utc)),
  );
  const callerStart = assess(original.caller_start, validateCaller, (value) => ({ started_utc: value.started_utc }));
  const caller = assess(original.caller_result, (value) => {
    if (!integer(value.elapsed_ms, 0) || !isBoolean(value.finish_returned)) return 'invalid';
    const status = validateCaller(value);
    if (status !== 'observed') return status;
    const supervisorDigest = result.status === 'observed' ? original.finish_result.value.caller_result_sha256 : null;
    return binding(true, callerStart.status === 'observed' && value.started_utc === callerStart.started_utc &&
      (supervisorDigest === null || supervisorDigest === original.caller_result.digest));
  }, (value) => ({
    finish_returned: value.finish_returned, elapsed_ms: value.elapsed_ms, worker: workerObservation(value.worker),
  }));
  const observer = assess(original.observer_result, (value) => binding(
    value.mode === 'Lifecycle' && isBoolean(value.completed_success) && value.control_passed === false &&
      value.native_completion_unproven === !value.completed_success && isDigest(value.request_sha256),
    matchesIdentity(value, identity) && value.request_sha256 === request?.digest,
  ), (value) => ({ reported_success: value.completed_success }));
  return {
    finish_launch: launch, finish_result: result, wait_result: wait,
    caller_start: callerStart, caller_result: caller, observer_result: observer,
  };
}

/** Projects the original StartFinish caller's fixed progress markers. */
export async function readFinishLaunchActivity(task, identity, request) {
  if (!request) return { status: 'unbound' };
  let path;
  try {
    path = join(await realpath(task), 'installer-check', 'observer', 'same-step', 'launch-stdout.log');
  } catch (error) {
    return { status: failureStatus(error) };
  }
  const original = await boundedFile(path, MAX_LAUNCH_LOG_BYTES, true);
  if (original.status !== 'read') return { status: original.status };

  const { bytes } = original;
  const now = Date.now();
  let offset = 0;
  let phases = 0;
  let latest = null;
  for (let end = bytes.indexOf(10, offset); end !== -1; end = bytes.indexOf(10, offset)) {
    const line = bytes.subarray(offset, end);
    offset = end + 1;
    if (!line.subarray(0, LAUNCH_LOG_PREFIX.length).equals(LAUNCH_LOG_PREFIX)) continue;
    if (line.length > MAX_EVENT_BYTES) return { status: 'bounded' };
    const marker = parseJson(line.subarray(LAUNCH_LOG_PREFIX.length));
    const expected = LAUNCH_LOG_PHASES[phases];
    if (!marker || !expected || marker.schema !== 1 || marker.role !== 'native-msi-observer-progress' ||
        marker.stage !== expected.stage || marker.status !== expected.status ||
        marker.binding_unproven !== true || marker.completed_success !== false ||
        marker.native_completion_unproven !== true || marker.mutation_authority !== false ||
        !observedTime(marker.observed_utc, latest ? utc(latest.observed_utc) : request.prepared, now)) {
      return { status: 'invalid' };
    }
    const requestMatches = phases === 0
      ? marker.request_sha256 === null || marker.request_sha256 === ''
      : marker.request_sha256 === request.digest;
    if (!matchesIdentity(marker, identity) || !requestMatches) return { status: 'unbound' };
    latest = { stage: marker.stage, status: marker.status, observed_utc: marker.observed_utc };
    phases++;
  }
  return {
    status: latest ? 'observed' : 'empty', request_sha256: latest ? request.digest : null,
    phases, last: latest, trailing_incomplete: offset < bytes.length,
  };
}

/** Reads bounded progress evidence from the original installer lifecycle. */
export async function readLifecycleActivity(task, identity, request, sampleClient) {
  let base;
  try {
    base = join(await realpath(task), 'installer-check');
  } catch (error) {
    const status = failureStatus(error);
    if (status === 'missing') return null;
    return {
      journal: summarizeJournal({ status }),
      receipts: Object.fromEntries(Object.keys(FILES).map((name) => [name, { status }])),
      engine: null,
      native_client_sample: null,
    };
  }
  const [original, journal] = await Promise.all([
    Promise.all(Object.entries(FILES).map(async ([name, file]) => [name, await readReceipt(base, file)])),
    boundedFile(join(base, 'diagnostics', 'phase-journal.jsonl'), MAX_JOURNAL_BYTES, true),
  ]);
  if (journal.status === 'missing' && original.every(([, receipt]) => receipt.status === 'missing')) return null;
  const originals = Object.fromEntries(original);
  const now = Date.now();
  const parent = parentReceipts(originals, request, now);
  const diagnostic = diagnosticReceipts(originals, parent, identity, request, now);
  const finish = finishReceipts(originals, identity, request, now);
  const start = diagnostic.diagnostic_start.status === 'observed' ? originals.diagnostic_start.value : null;
  const { currentLifecyclePhase, activeClientEvent, ...summary } = summarizeJournal(journal, start, identity, request?.prepared, now);
  const nativeClient = activeClientEvent?.native_client.started_utc_ms
    ? sampleClient?.(activeClientEvent.native_client, COMMAND_IMAGES.get(activeClientEvent.phase) ?? 'msiexec.exe')
    : null;
  return {
    journal: summary,
    receipts: { ...parent, ...diagnostic, ...finish },
    engine: currentLifecyclePhase ? await readMsiEngineActivity(task, currentLifecyclePhase) : null,
    native_client_sample: nativeClient ?? null,
  };
}
