// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { lstat, mkdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

import { readForegroundJournal } from '../msi-finish-relay/lifecycle-activity.mjs';
import { sampleContext } from './sampling.mjs';

const MAX_SAMPLE_BYTES = 8192;

/** Load the pinned client from the prepared task, outside the checkout. */
export async function artifactClient(task) {
  const relay = await import(pathToFileURL(join(task, 'finish-relay', 'activity-relay.mjs')));
  return relay.createArtifactClient();
}

/** Preserve the full journal when optional diagnostics exceed the sample budget. */
export function encodeSample(record, timing, readBytes) {
  const sampling = sampleContext(timing, record.sequence, readBytes);
  if (sampling) {
    const enriched = JSON.stringify({ ...record, sampling });
    if (Buffer.byteLength(enriched) <= MAX_SAMPLE_BYTES) return enriched;
  }
  const data = JSON.stringify(record);
  if (Buffer.byteLength(data) > MAX_SAMPLE_BYTES) throw new Error('Diagnostic sample exceeds the size limit.');
  return data;
}

async function upload({ task, identity, scenario, timing }, kind, fields, journal, suffix = '') {
  const name = ['windows-msi', kind, identity.attempt, identity.target, scenario].join('-') + suffix;
  const data = encodeSample({
    schema: 1, role: `native-msi-foreground-${kind}`, ...identity, scenario, ...fields,
    diagnostic_only: true, native_completion_unproven: true, mutation_authority: false,
    observed_utc: new Date().toISOString(), journal,
  }, timing);
  const directory = join(task, 'finish-relay', name);
  await mkdir(directory);
  const path = join(directory, `${kind}.json`);
  await writeFile(path, data, { flag: 'wx' });
  const client = await artifactClient(task);
  const receipt = await client.uploadArtifact(name, [path], directory, { retentionDays: 7 });
  if (!Number.isSafeInteger(receipt.id) || receipt.id < 1) throw new Error('Missing artifact acknowledgement.');
}

/** Only an acknowledged immutable upload counts as an external observation. */
export async function publish(data) {
  const { task, identity, owner, sequence } = data;
  const journal = await readForegroundJournal(task, identity, owner);
  await upload(data, 'progress', { sequence }, journal, '-' + String(sequence).padStart(3, '0'));
  const result = { status: journal.status, events: journal.events ?? 0, acknowledged: true };
  const last = journal.recent?.at(-1);
  if (data.scenario === 'Product' && journal.status === 'observed' && !journal.trailing_incomplete &&
      last?.status === 'begin' && last.sequence === journal.events &&
      last.phase.startsWith('lifecycle/') && journal.active.at(-1) === last.phase) {
    result.boundary = last.sequence;
  }
  return result;
}

async function proofFile(task) {
  try {
    const info = await lstat(join(task, 'installer-check', 'foreground-proof.json'));
    return info.isFile() ? 'present' : 'unreadable';
  } catch (error) {
    return error.code === 'ENOENT' ? 'missing' : 'unreadable';
  }
}

/** Report the original shell return independently of periodic sampling and proof validation. */
export async function publishReturn(data) {
  const { task, identity, owner, code, signal } = data;
  const proof = await proofFile(task);
  const journal = await readForegroundJournal(task, identity, owner).catch(() => ({ status: 'unreadable' }));
  await upload(data, 'return', {
    shell_exit_code: code, shell_signal: signal, proof_file: proof,
  }, journal);
  return { status: 'reported' };
}
