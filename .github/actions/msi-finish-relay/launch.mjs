// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { spawn } from 'node:child_process';
import { mkdir, stat } from 'node:fs/promises';
import { resolve } from 'node:path';
import process from 'node:process';

async function start() {
  const task = process.env.P4KX_PACKAGE_TASK;
  if (!task || process.env.RUNNER_ENVIRONMENT !== 'github-hosted' || !process.env.RUNNER_TRACKING_ID) {
    throw new Error('The Finish relay requires the original hosted runner task.');
  }

  const entry = resolve(task, 'finish-relay', 'relay.mjs');
  if (!(await stat(entry)).isFile()) throw new Error('The staged Finish relay module is missing.');
  const relay = spawn(process.execPath, [entry, '--run-relay'], {
    detached: true,
    stdio: 'ignore',
    windowsHide: true,
  });
  await new Promise((resolve, reject) => {
    relay.once('error', reject);
    relay.once('spawn', resolve);
  });
  relay.unref();
  await mkdir(resolve(task, 'installer-check', 'observer', 'finish-stamps'));
}

try {
  await start();
} catch {
  console.error('Could not start the optional native MSI Finish evidence relay.');
  process.exitCode = 1;
}
