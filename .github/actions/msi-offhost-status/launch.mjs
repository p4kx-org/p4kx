// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import process from 'node:process';
import { fileURLToPath } from 'node:url';

import { configuration } from './identity.mjs';
import { admissionErrorAnnotation, launchSender, runStatusSender } from './supervisor.mjs';

const sender = process.argv[2] === '--send-status';

function fail(result) {
  if (!sender) console.error(admissionErrorAnnotation(result));
  return 1;
}

async function run() {
  let identity;
  try {
    identity = configuration(process.env, process, Date.now());
  } catch {
    return fail({ kind: 'configuration' });
  }
  if (sender) {
    const admitted = await runStatusSender(identity, process.env.P4KX_MSI_STATUS_TOKEN);
    return admitted ? 0 : 1;
  }
  if (process.argv[2] !== undefined) return fail({ kind: 'invalid-command' });
  const result = await launchSender(fileURLToPath(import.meta.url), identity);
  if (result.kind !== 'accepted') return fail(result);
  console.log('::notice title=Native MSI off-host diagnostic admission::GitHub status ' + result.id);
  return 0;
}

try {
  process.exitCode = await run();
} catch {
  process.exitCode = fail({ kind: 'internal' });
}
