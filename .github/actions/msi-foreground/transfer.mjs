// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import process from 'node:process';

import { artifactClient, publish, publishReturn } from './publish.mjs';

process.once('disconnect', () => process.exit(0));
process.once('message', async data => {
  let result;
  try {
    if (data.operation === 'prepare') {
      const client = await artifactClient(data.task);
      result = { status: typeof client.uploadArtifact === 'function' ? 'ready' : 'failed' };
    } else if (data.operation === 'publish') {
      result = await publish(data);
    } else if (data.operation === 'return') {
      result = await publishReturn(data);
    } else {
      result = { status: 'failed', events: 0 };
    }
  } catch {
    result = { status: 'failed', events: 0 };
  }
  if (process.connected) process.send(result);
});
