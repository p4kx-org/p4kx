// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import process from 'node:process';
import { fileURLToPath } from 'node:url';

import { configuration } from './identity.mjs';
import { launchSender, runStatusSender } from './supervisor.mjs';

try {
  const identity = configuration(process.env, process, Date.now());
  if (process.argv[2] === '--send-status') {
    await runStatusSender(identity, process.env.P4KX_MSI_STATUS_TOKEN);
  } else if (process.argv[2] === undefined) {
    const id = await launchSender(fileURLToPath(import.meta.url), identity);
    console.log('::notice title=Native MSI off-host diagnostic admission::GitHub status ' + id);
  } else {
    throw new Error('Unknown off-host MSI diagnostic command.');
  }
} catch {
  if (process.argv[2] !== '--send-status') console.error('Could not admit the original MSI off-host status diagnostic.');
  process.exitCode = 1;
}
