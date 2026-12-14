// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, symlink, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import test from 'node:test';
import { readMsiEngineActivity } from './msi-engine-activity.mjs';

async function fixture(t, { redirect = false } = {}) {
  assert.ok(process.env.P4KX_MSI_RELAY_TEST_ROOT, 'set P4KX_MSI_RELAY_TEST_ROOT to an existing scratch directory');
  const root = resolve(process.env.P4KX_MSI_RELAY_TEST_ROOT);
  const task = await mkdtemp(join(root, 'msi-engine-'));
  assert.equal(dirname(task), root);
  t.after(() => rm(task, { recursive: true, force: true }));
  const directory = join(task, 'installer-check');
  if (redirect) {
    const target = join(task, 'redirected');
    await mkdir(target);
    await symlink(target, directory, process.platform === 'win32' ? 'junction' : 'dir');
  } else {
    await mkdir(directory);
  }
  return { task, log: join(task, 'installer-check', 'install.log') };
}

test('retains only allowlisted actions and safe numeric returns', async (t) => {
  const { task, log } = await fixture(t);
  const contents = [
    'Property: SENSITIVE=NeverPublishThis',
    'C:\\private\\installer-product.msi',
    'Action start 10:11:25: InstallFinalize.',
    'Action ended 10:11:27: InstallFinalize. Return value 3.',
    'Action start 10:11:28: PrivateCustomerIdentifier.',
    'MSI (s) (50:38) [10:11:31:247]: MainEngineThread is returning 1603',
    'MSI (c) (14:F4) [10:11:32:004]: MainEngineThread is returning 0',
    'Action start 10:11:33: InstallFiles.',
  ].join('\r\n');
  await writeFile(log, contents);
  assert.deepEqual(await readMsiEngineActivity(task, 'lifecycle/install'), {
    operation: 'install', status: 'observed', log_bytes: Buffer.byteLength(contents), events: [
      { event: 'action_start', clock: '10:11:25', action: 'InstallFinalize' },
      { event: 'action_end', clock: '10:11:27', action: 'InstallFinalize', return_value: 3 },
      { event: 'action_start', clock: '10:11:28', action: null },
      { event: 'engine_exit', clock: '10:11:31', engine: 'service', exit_code: 1603 },
      { event: 'engine_exit', clock: '10:11:32', engine: 'client', exit_code: 0 },
    ],
  });
});

test('keeps folder actions and property setters separate from similarly named entries', async (t) => {
  const { task, log } = await fixture(t);
  const actions = ['CreateFolders', 'RemoveFolders', 'SetP4kxCleanupApplication', 'SetP4kxCleanupPrograms'];
  const lines = actions.flatMap((action) => [
    `Action start 10:11:25: ${action}.`,
    `Action ended 10:11:26: ${action}. Return value 1.`,
  ]);
  lines.push('Action start 10:11:27: SetP4kxCleanupProgramsPrivate.', '');
  await writeFile(log, lines.join('\r\n'));
  const sample = await readMsiEngineActivity(task, 'lifecycle/install');
  assert.deepEqual(sample.events, [
    ...actions.flatMap((action) => [
      { event: 'action_start', action, clock: '10:11:25' },
      { event: 'action_end', action, clock: '10:11:26', return_value: 1 },
    ]),
    { event: 'action_start', action: null, clock: '10:11:27' },
  ]);
});

test('keeps PATH notification results separate from checked helper actions', async (t) => {
  const { task, log } = await fixture(t);
  const engine = 'MSI (s) (50:38) [10:11:31:247]: ';
  const native = { clock: '10:11:31', engine: 'service' };
  const suffix = ' but will be translated to success due to continue marking';
  const lines = [
    engine + 'Executing op: CustomActionSchedule(Action=P4kxPathNotifyCommit,ActionType=9794,Target=private)',
    engine + 'Executing op: CustomActionSchedule(Action=P4kxPathNotifyRollback,ActionType=9538,Target=private)',
    engine + 'Executing op: CustomActionRollback(Action=P4kxPathNotifyRollback,ActionType=9538,Target=private)',
    engine + 'CustomAction P4kxPathNotifyCommit returned actual error code 5' + suffix,
    'CustomAction P4kxPathNotifyRollback returned actual error code 1460',
    engine + 'Executing op: CustomActionSchedule(Action=P4kxPathNotifyCommit,ActionType=9730,Target=private)',
    engine + 'Executing op: CustomActionRollback(Action=P4kxPathNotifyCommit,ActionType=9794,Target=private)',
    engine + 'Executing op: CustomActionRollback(Action=P4kxPathRollback,ActionType=9538,Target=private)',
    'CustomAction P4kxPathApply returned actual error code 5' + suffix,
    'CustomAction P4kxPathNotifyCommit returned actual error code 5' + suffix + ' private',
    '',
  ];
  await writeFile(log, lines.join('\r\n'));
  const sample = await readMsiEngineActivity(task, 'lifecycle/install');
  assert.deepEqual(sample.events, [
    { event: 'script_action_registered', action: 'P4kxPathNotifyCommit', action_type: 9794, ...native },
    { event: 'script_action_registered', action: 'P4kxPathNotifyRollback', action_type: 9538, ...native },
    { event: 'rollback_action_reached', action: 'P4kxPathNotifyRollback', action_type: 9538, ...native },
    { event: 'custom_action_reported_error', action: 'P4kxPathNotifyCommit', reported_error_code: 5, ...native },
    { event: 'custom_action_reported_error', action: 'P4kxPathNotifyRollback', reported_error_code: 1460 },
  ]);
});

test('allows only original operation paths', async (t) => {
  const { task } = await fixture(t);
  assert.equal(await readMsiEngineActivity(task, 'lifecycle/../install'), null);
  assert.equal(await readMsiEngineActivity(task, 'runtime/installed'), null);
  assert.deepEqual(await readMsiEngineActivity(task, 'lifecycle/install'), {
    operation: 'install', status: 'missing', events: [],
  });
});

test('refuses a redirected installer log', async (t) => {
  const { task, log } = await fixture(t, { redirect: true });
  await writeFile(log, 'Action start 10:11:25: InstallFinalize.\n');
  assert.deepEqual(await readMsiEngineActivity(task, 'lifecycle/install'), {
    operation: 'install', status: 'redirected', events: [],
  });
});

test('reads only a bounded UTF-16LE tail and keeps the most recent sixteen events', async (t) => {
  const { task, log } = await fixture(t);
  const observed = 'Action ended 10:11:29: InstallFiles. Return value 1.\r\n';
  const lines = [
    '\uFEFFAction start 10:00:00: InstallInitialize.\r\n',
    'x'.repeat(40_000) + '\r\n',
    observed.repeat(17),
  ].join('');
  await writeFile(log, lines, 'utf16le');
  const sample = await readMsiEngineActivity(task, 'lifecycle/install');
  assert.equal(sample.status, 'observed');
  assert.equal(sample.log_bytes, Buffer.byteLength(lines, 'utf16le'));
  assert.deepEqual(sample.events, Array(16).fill({
    event: 'action_end', clock: '10:11:29', action: 'InstallFiles', return_value: 1,
  }));
});

test('distinguishes authored sequence, deferred execution, and rollback execution', async (t) => {
  const { task, log } = await fixture(t);
  const engine = 'MSI (s) (50:38) [09:36:37:321]: ';
  await writeFile(log, [
    'Action start 9:36:35: P4kxPathReserve.',
    'Action ended 9:36:35: P4kxPathReserve. Return value 1.',
    'Action start 9:36:35: P4kxPathPrepare.',
    'Action ended 9:36:35: P4kxPathPrepare. Return value 1.',
    'Action start 9:36:35: InstallFinalize.',
    engine + 'Executing op: RollbackInfo(Record=private)',
    engine + 'Executing op: ActionStart(Name=InstallFiles,Description=private,Template=private)',
    engine + 'Executing op: ActionStart(Name=PrivateAction,Description=private)',
    engine + 'Executing op: ActionStart(Name=P4kxPathRollback,Description=private)',
    engine + 'Executing op: CustomActionSchedule(Action=P4kxPathRollback,ActionType=9474,Source=BinaryData,Target=private)',
    engine + 'Executing op: CustomActionSchedule(Action=P4kxPathPrepare,ActionType=9218,Source=BinaryData,Target=private)',
    engine + 'Executing op: CustomActionSchedule(Action=P4kxPathApply,ActionType=9218,Source=BinaryData,Target=private)',
    engine + 'Executing op: CustomActionSchedule(Action=P4kxPathCommit,ActionType=9730,Source=BinaryData,Target=private)',
    'Action ended 9:36:37: InstallFinalize. Return value 3.',
    engine + 'Executing op: ActionStart(Name=P4kxPathCommit,Description=private)',
    engine + 'Executing op: CustomActionRollback(Action=P4kxPathRollback,ActionType=9474,Source=BinaryData,Target=private)',
    engine + 'Error in rollback skipped.\tReturn: 5',
    'Action start 9:36:38: P4kxPathErrorCleanup.',
    '',
  ].join('\r\n'), 'utf8');
  const sample = await readMsiEngineActivity(task, 'lifecycle/install');
  const native = { clock: '09:36:37', engine: 'service' };
  assert.deepEqual(sample.events, [
    { event: 'action_start', clock: '9:36:35', action: 'P4kxPathReserve' },
    { event: 'action_end', clock: '9:36:35', action: 'P4kxPathReserve', return_value: 1 },
    { event: 'action_start', clock: '9:36:35', action: 'P4kxPathPrepare' },
    { event: 'action_end', clock: '9:36:35', action: 'P4kxPathPrepare', return_value: 1 },
    { event: 'action_start', clock: '9:36:35', action: 'InstallFinalize' },
    { event: 'script_action_start', action: 'InstallFiles', ...native },
    { event: 'script_action_start', action: 'P4kxPathRollback', ...native },
    { event: 'script_action_registered', action: 'P4kxPathRollback', action_type: 9474, ...native },
    { event: 'deferred_action_reached', action: 'P4kxPathPrepare', action_type: 9218, ...native },
    { event: 'deferred_action_reached', action: 'P4kxPathApply', action_type: 9218, ...native },
    { event: 'script_action_registered', action: 'P4kxPathCommit', action_type: 9730, ...native },
    { event: 'action_end', clock: '9:36:37', action: 'InstallFinalize', return_value: 3 },
    { event: 'script_action_start', action: 'P4kxPathCommit', ...native },
    { event: 'rollback_action_reached', action: 'P4kxPathRollback', action_type: 9474, ...native },
    { event: 'rollback_reported_error', reported_error_code: 5, ...native },
    { event: 'action_start', clock: '9:36:38', action: 'P4kxPathErrorCleanup' },
  ], 'sequence records and native script operations carry distinct evidence');
  assert.doesNotMatch(JSON.stringify(sample.events), /BinaryData|Target|Description|private/u, 'raw log data stays local');
});

test('retains the installer error code only for exact helper records', async (t) => {
  const { task, log } = await fixture(t);
  const engine = 'MSI (s) (50:38) [09:36:37:321]: ';
  const reported = (action, code) => 'CustomAction ' + action + ' returned actual error code ' + code;
  const suffix = ' (note this may not be 100% accurate if translation happened inside sandbox)';
  await writeFile(log, [
    engine + 'Note: 1: 2203 2: P4kxPathReserve 3: private',
    engine + 'Note: 1: 1722 2: PrivateAction 3: C:\\secret\\Binary.exe',
    engine + 'Note: 1: 1722 2: P4kxPathApply 3: C:\\secret\\Binary.exe 4: private command',
    reported('P4kxPathApply', 1157) + suffix,
    engine + reported('P4kxPathCancelCleanup', 5),
    reported('PrivateAction', 1603) + suffix,
    reported('P4kxPathApply', 4294967296),
    reported('P4kxPathApply', 1603) + ' C:\\secret\\Binary.exe',
    engine + 'Executing op: CustomActionSchedule(Action=PrivateAction,ActionType=9218,Target=private)',
    engine + 'Executing op: CustomActionSchedule(Action=P4kxPathApply,ActionType=9730,Target=private)',
    engine + 'Executing op: CustomActionRollback(Action=P4kxPathApply,ActionType=9218,Target=private)',
    reported('P4kxPathReserve', 2),
  ].join('\n'), 'utf8');
  const sample = await readMsiEngineActivity(task, 'lifecycle/install');
  const native = { clock: '09:36:37', engine: 'service' };
  assert.deepEqual(sample.events, [
    { event: 'custom_action_error_note', action: 'P4kxPathApply', installer_message_code: 1722, ...native },
    { event: 'custom_action_reported_error', action: 'P4kxPathApply', reported_error_code: 1157 },
    { event: 'custom_action_reported_error', action: 'P4kxPathCancelCleanup', reported_error_code: 5, ...native },
  ], 'only complete allowlisted records are retained');
  assert.doesNotMatch(JSON.stringify(sample.events), /PrivateAction|secret|private/u, 'helper error payload is sanitized');
});
