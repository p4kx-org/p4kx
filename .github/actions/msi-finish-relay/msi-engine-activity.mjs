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
const ACTIONS = new Set([
  'INSTALL', 'FindRelatedProducts', 'LaunchConditions', 'CostInitialize', 'FileCost', 'CostFinalize',
  'InstallValidate', 'InstallInitialize', 'InstallExecute', 'InstallExecuteAgain', 'InstallFinalize',
  'ProcessComponents', 'InstallFiles', 'RemoveFiles', 'RemoveExistingProducts', 'PublishProduct',
  'RegisterProduct', 'UnpublishFeatures', 'WriteRegistryValues', 'RemoveRegistryValues',
  'CreateShortcuts', 'RemoveShortcuts', 'ScheduleReboot', 'Rollback', 'P4kxRequireRollback',
  'P4kxPathCancelNoop', 'P4kxPathSealEnsure', 'P4kxPathSealRemove', 'P4kxPathPrepare', 'P4kxRollbackProbe',
]);
const ACTION_START = /^Action start ([0-9]{1,2}:[0-9]{2}:[0-9]{2}): ([A-Za-z_][A-Za-z0-9_.]{0,71})\.$/u;
const ACTION_END = /^Action ended ([0-9]{1,2}:[0-9]{2}:[0-9]{2}): ([A-Za-z_][A-Za-z0-9_.]{0,71})\. Return value ([0-8])\.$/u;
const ENGINE_EXIT = /^MSI \(([cs])\) \([0-9A-Fa-f ]{1,8}:[0-9A-Fa-f ]{1,8}\) \[([0-9]{1,2}:[0-9]{2}:[0-9]{2}):[0-9]{1,3}\]: MainEngineThread is returning ([0-9]{1,10})$/u;
const TAIL_BYTES = 64 * 1024;
const RECENT_EVENTS = 16;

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
  const exit = ENGINE_EXIT.exec(line);
  if (!exit || Number(exit[3]) > 0xffffffff) return null;
  return { event: 'engine_exit', clock: exit[2], engine: exit[1] === 'c' ? 'client' : 'service', exit_code: Number(exit[3]) };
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
  const operation = lifecyclePhase.slice(LIFECYCLE_PREFIX.length);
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
