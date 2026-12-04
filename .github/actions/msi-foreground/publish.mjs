// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMainThread, parentPort, workerData } from 'node:worker_threads';

import { readForegroundJournal } from '../msi-finish-relay/lifecycle-activity.mjs';

const MAX_SAMPLE_BYTES = 8192;

/** Load the pinned client from the prepared task, outside the checkout. */
export async function artifactClient(task) {
  const relay = await import(pathToFileURL(join(task, 'finish-relay', 'activity-relay.mjs')));
  return relay.createArtifactClient();
}

/** Only an acknowledged immutable upload counts as an external observation. */
export async function publish({ task, identity, scenario, owner, sequence }) {
  const client = await artifactClient(task);
  const journal = await readForegroundJournal(task, identity, owner);
  const name = ['windows-msi-progress', identity.attempt, identity.target, scenario, String(sequence).padStart(3, '0')].join('-');
  const data = JSON.stringify({
    schema: 1, role: 'native-msi-foreground-progress', ...identity, scenario, sequence,
    diagnostic_only: true, native_completion_unproven: true, mutation_authority: false,
    observed_utc: new Date().toISOString(), journal,
  });
  if (Buffer.byteLength(data) > MAX_SAMPLE_BYTES) throw new Error('Diagnostic sample exceeds the size limit.');
  const directory = join(task, 'finish-relay', name);
  await mkdir(directory);
  const path = join(directory, 'progress.json');
  await writeFile(path, data, { flag: 'wx' });
  const receipt = await client.uploadArtifact(name, [path], directory, { retentionDays: 7 });
  if (!Number.isSafeInteger(receipt.id) || receipt.id < 1) throw new Error('Missing artifact acknowledgement.');
  return { status: journal.status, events: journal.events ?? 0 };
}

if (!isMainThread) {
  try {
    parentPort.postMessage(await publish(workerData));
  } catch {
    parentPort.postMessage({ status: 'failed', events: 0 });
  }
}
