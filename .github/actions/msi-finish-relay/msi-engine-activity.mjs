// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { open, realpath } from 'node:fs/promises';
import { join } from 'node:path';

const LIFECYCLE_PREFIX = 'lifecycle/';
export const MSI_LIFECYCLE_PHASES = new Set([
  'legacy-calibration-install', 'legacy-calibration-uninstall', 'previous-install',
  'rename-upgrade', 'historical-uninstall', 'install', 'feature-noop', 'rollback-disabled',
  'repair', 'rollback', 'upgrade', 'downgrade-blocked', 'uninstall', 'wrong-cpu-rejected',
  'amd64-compatibility-install', 'same-version-native-replacement', 'same-version-amd64-replacement',
  'replacement-uninstall',
].map((operation) => LIFECYCLE_PREFIX + operation));
export const MSI_RAW_PHASES = new Set([
  'expand-plain', 'expand-leading', 'expand-trailing', 'expand-doubled',
  'string-plain', 'string-empty', 'expand-empty', 'absent',
].map((name) => 'raw/' + name));
export const MSI_PATH_CLIENT_PHASES = new Set(['path-client/install', 'path-client/uninstall']);

const IMMEDIATE_HELPER_TYPE = 8194;
const DEFERRED_HELPER_TYPE = 9218;
const ROLLBACK_HELPER_TYPE = 9474;
const COMMIT_HELPER_TYPE = 9730;
const CONTINUE_ON_ERROR = 64;
const MAX_NATIVE_CODE = 0xffffffff;
const PATH_HELPER_TYPES = new Map([
  ['P4kxPathReserve', IMMEDIATE_HELPER_TYPE], ['P4kxPathSealEnsure', IMMEDIATE_HELPER_TYPE],
  ['P4kxPathSealRemove', IMMEDIATE_HELPER_TYPE], ['P4kxPathCancelNoop', IMMEDIATE_HELPER_TYPE],
  ['P4kxPathErrorCleanup', IMMEDIATE_HELPER_TYPE], ['P4kxPathCancelCleanup', IMMEDIATE_HELPER_TYPE],
  ['P4kxPathPrepare', DEFERRED_HELPER_TYPE], ['P4kxPathApply', DEFERRED_HELPER_TYPE],
  ['P4kxPathRollback', ROLLBACK_HELPER_TYPE], ['P4kxPathCommit', COMMIT_HELPER_TYPE],
  ['P4kxPathNotifyRollback', ROLLBACK_HELPER_TYPE | CONTINUE_ON_ERROR],
  ['P4kxPathNotifyCommit', COMMIT_HELPER_TYPE | CONTINUE_ON_ERROR],
  ['P4kxRollbackProbe', COMMIT_HELPER_TYPE],
]);
const ACTIONS = new Set([
  'INSTALL', 'FindRelatedProducts', 'AppSearch', 'LaunchConditions', 'CostInitialize', 'FileCost', 'CostFinalize',
  'InstallValidate', 'InstallInitialize', 'InstallExecute', 'InstallExecuteAgain', 'InstallFinalize',
  'CreateFolders', 'RemoveFolders', 'SetP4kxCleanupApplication', 'SetP4kxCleanupPrograms',
  'ProcessComponents', 'InstallFiles', 'RemoveFiles', 'RemoveExistingProducts', 'PublishProduct',
  'RegisterProduct', 'UnpublishFeatures', 'WriteRegistryValues', 'RemoveRegistryValues',
  'CreateShortcuts', 'RemoveShortcuts', 'ScheduleReboot', 'Rollback', 'P4kxRequireRollback',
  'P4kxPathRequireBinding', 'P4kxClearCapturedBinding', 'P4kxClearUpgradeDetected', 'P4kxClearDowngradeDetected',
  'P4kxResetBindingSearch', 'P4kxCaptureBinding', 'P4kxClearBindingSearch', ...PATH_HELPER_TYPES.keys(),
]);
const ACTION_START = /^Action start ([0-9]{1,2}:[0-9]{2}:[0-9]{2}): ([A-Za-z_][A-Za-z0-9_.]{0,71})\.$/u;
const ACTION_END = /^Action ended ([0-9]{1,2}:[0-9]{2}:[0-9]{2}): ([A-Za-z_][A-Za-z0-9_.]{0,71})\. Return value ([0-8])\.$/u;
const ENGINE_LINE = /^MSI \(([cs])\) \([0-9A-Fa-f ]{1,8}:[0-9A-Fa-f ]{1,8}\) \[([0-9]{1,2}:[0-9]{2}:[0-9]{2}):[0-9]{1,3}\]: (.*)$/u;
const ENGINE_EXIT = /^MainEngineThread is returning ([0-9]{1,10})$/u;
const SCRIPT_ACTION_START = /^Executing op: ActionStart\(Name=([A-Za-z_][A-Za-z0-9_.]{0,71})(?:,.*)?\)$/u;
const SCRIPT_ACTION = /^Executing op: (CustomActionSchedule|CustomActionRollback)\(Action=([A-Za-z_][A-Za-z0-9_.]{0,71}),ActionType=([0-9]{1,5}),.*\)$/u;
const ACTION_ERROR = /^CustomAction ([A-Za-z_][A-Za-z0-9_.]{0,71}) returned actual error code ([0-9]{1,10})(?: \(note this may not be 100% accurate if translation happened inside sandbox\))?$/u;
const CONTINUE_SUFFIX = ' but will be translated to success due to continue marking';
const ACTION_ERROR_NOTE = /^Note: 1: (1721|1722) 2: ([A-Za-z_][A-Za-z0-9_.]{0,71}) 3: /u;
const ROLLBACK_ERROR = /^Error in rollback skipped\.\s+Return: ([0-9]{1,10})$/u;
const TAIL_BYTES = 64 * 1024;
const RECENT_EVENTS = 16;

function scriptAction(body) {
  const match = SCRIPT_ACTION.exec(body);
  if (!match) return null;
  const [, operation, action, rawType] = match;
  const actionType = PATH_HELPER_TYPES.get(action);
  if (actionType === undefined || String(actionType) !== rawType) return null;

  const executionType = actionType & ~CONTINUE_ON_ERROR;
  if (operation === 'CustomActionRollback') {
    return executionType === ROLLBACK_HELPER_TYPE ? { event: 'rollback_action_reached', action, action_type: actionType } : null;
  }
  if (executionType === ROLLBACK_HELPER_TYPE || executionType === COMMIT_HELPER_TYPE) {
    // Rollback and commit entries can be registered when execution reaches the script entry.
    return { event: 'script_action_registered', action, action_type: actionType };
  }
  return actionType === DEFERRED_HELPER_TYPE ? { event: 'deferred_action_reached', action, action_type: actionType } : null;
}

function actionError(body) {
  const continued = body.endsWith(CONTINUE_SUFFIX);
  const error = ACTION_ERROR.exec(continued ? body.slice(0, -CONTINUE_SUFFIX.length) : body);
  if (!error || !PATH_HELPER_TYPES.has(error[1]) || Number(error[2]) > MAX_NATIVE_CODE) return null;
  if (continued && !(PATH_HELPER_TYPES.get(error[1]) & CONTINUE_ON_ERROR)) return null;
  return { event: 'custom_action_reported_error', action: error[1], reported_error_code: Number(error[2]) };
}

function engineEvent(body) {
  const exit = ENGINE_EXIT.exec(body);
  if (exit && Number(exit[1]) <= MAX_NATIVE_CODE) return { event: 'engine_exit', exit_code: Number(exit[1]) };
  const rollbackError = ROLLBACK_ERROR.exec(body);
  if (rollbackError && Number(rollbackError[1]) <= MAX_NATIVE_CODE) {
    return { event: 'rollback_reported_error', reported_error_code: Number(rollbackError[1]) };
  }
  const note = ACTION_ERROR_NOTE.exec(body);
  if (note && PATH_HELPER_TYPES.has(note[2])) {
    return { event: 'custom_action_error_note', action: note[2], installer_message_code: Number(note[1]) };
  }
  const scriptStart = SCRIPT_ACTION_START.exec(body);
  if (scriptStart && ACTIONS.has(scriptStart[1])) {
    return { event: 'script_action_start', action: scriptStart[1] };
  }
  return scriptAction(body) ?? actionError(body);
}

function eventFromLine(line) {
  const started = ACTION_START.exec(line);
  if (started) return { event: 'action_start', clock: started[1], action: ACTIONS.has(started[2]) ? started[2] : null };
  const ended = ACTION_END.exec(line);
  if (ended) {
    return {
      event: 'action_end', clock: ended[1], action: ACTIONS.has(ended[2]) ? ended[2] : null,
      return_value: Number(ended[3]),
    };
  }
  const engineLine = ENGINE_LINE.exec(line);
  if (!engineLine) return actionError(line);
  const event = engineEvent(engineLine[3]);
  if (!event) return null;
  return { ...event, clock: engineLine[2], engine: engineLine[1] === 'c' ? 'client' : 'service' };
}

async function readTail(path) {
  const file = await open(path, 'r');
  try {
    const stat = await file.stat();
    if (!stat.isFile()) return null;

    const header = Buffer.alloc(2);
    const headerRead = await file.read(header, 0, header.length, 0);
    const unicode = headerRead.bytesRead === 2 && header[0] === 255 && header[1] === 254;
    const size = unicode ? stat.size - stat.size % 2 : stat.size;
    const start = Math.max(0, size - TAIL_BYTES);
    const tail = Buffer.alloc(size - start);
    const { bytesRead } = await file.read(tail, 0, tail.length, start);
    const end = unicode ? bytesRead - bytesRead % 2 : bytesRead;
    const lines = tail.toString(unicode ? 'utf16le' : 'utf8', 0, end).replace(/^\uFEFF/u, '').split('\n');
    const events = lines.slice(start === 0 ? 0 : 1, -1)
      .map((line) => eventFromLine(line.trimEnd())).filter(Boolean).slice(-RECENT_EVENTS);
    return { log_bytes: stat.size, events };
  } finally {
    await file.close();
  }
}

export async function readMsiEngineActivity(task, lifecyclePhase) {
  if (!MSI_LIFECYCLE_PHASES.has(lifecyclePhase)) return null;
  return readOperation(task, lifecyclePhase.slice(LIFECYCLE_PREFIX.length));
}

function clientStack(phases) {
  return phases.length === 0 ||
    (phases.length === 1 && phases[0].startsWith('msiexec/') && phases[0] !== 'msiexec/terminate') ||
    (phases.length === 2 && phases[0] === 'msiexec/wait' && phases[1] === 'msiexec/terminate');
}

/** Selects a log only when the open journal scopes identify its operation. */
export async function readForegroundEngine(task, active) {
  const [worker, operation, fixture, client, ...nested] = active;
  if (worker === 'worker' && MSI_LIFECYCLE_PHASES.has(operation) && clientStack(active.slice(2))) {
    return readMsiEngineActivity(task, operation);
  }
  if (worker === 'worker' && operation === 'raw-path-cases' && MSI_RAW_PHASES.has(fixture) &&
      MSI_PATH_CLIENT_PHASES.has(client) && clientStack(nested)) {
    const name = fixture.slice('raw/'.length).replaceAll('-', '_');
    return readOperation(task, name + '-' + client.slice('path-client/'.length));
  }
  if (active.some((phase) => phase === 'msiexec/wait' || MSI_LIFECYCLE_PHASES.has(phase) || MSI_PATH_CLIENT_PHASES.has(phase))) {
    return { operation: null, status: 'ambiguous', events: [] };
  }
  return null;
}

async function readOperation(task, operation) {
  try {
    const base = await realpath(task);
    const path = join(base, 'installer-check', operation + '.log');
    if (await realpath(path) !== path) return { operation, status: 'redirected', events: [] };
    const sample = await readTail(path);
    if (await realpath(path) !== path) return { operation, status: 'redirected', events: [] };
    return sample ? { operation, status: 'observed', ...sample } : { operation, status: 'unreadable', events: [] };
  } catch (error) {
    return { operation, status: error.code === 'ENOENT' ? 'missing' : 'unreadable', events: [] };
  }
}
