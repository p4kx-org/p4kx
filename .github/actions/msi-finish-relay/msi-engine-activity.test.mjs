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
