// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { spawn } from 'node:child_process';
import { stat } from 'node:fs/promises';
import { resolve } from 'node:path';
import process from 'node:process';

import { relayIdentity, relayStatusRecorder } from './activity-relay.mjs';

async function start() {
  const task = process.env.P4KX_PACKAGE_TASK;
  if (!task || process.env.RUNNER_ENVIRONMENT !== 'github-hosted' || !process.env.RUNNER_TRACKING_ID) {
    throw new Error('The Finish relay requires the original hosted runner task.');
  }

  const recordStatus = relayStatusRecorder(task, relayIdentity(process.env));
  await recordStatus('launcher-entered');
  try {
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
  } catch (error) {
    await recordStatus('launcher-failed');
    throw error;
  }
}

try {
  await start();
} catch {
  console.error('Could not start the optional native MSI diagnostic relay.');
  process.exitCode = 1;
}
