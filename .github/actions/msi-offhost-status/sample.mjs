// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { open } from 'node:fs/promises';
import { win32 } from 'node:path';

import { utcMilliseconds } from './identity.mjs';
import { summarizeJournal } from '../msi-finish-relay/lifecycle-activity.mjs';
import { journalSummary } from './status.mjs';

const MAX_RECEIPT_BYTES = 64 * 1024;
const MAX_JOURNAL_BYTES = 1024 * 1024;
const EDGE = new Map([['begin', 'b'], ['end', 'e'], ['error', 'x']]);

async function readBounded(path, maximum, opener = open) {
  const file = await opener(path, 'r');
  try {
    const stat = await file.stat();
    if (!stat.isFile() || stat.size > maximum) throw new Error('Unusable bounded MSI observation source.');
    const bytes = Buffer.alloc(stat.size);
    let offset = 0;
    while (offset < stat.size) {
      const result = await file.read(bytes, offset, stat.size - offset, offset);
      if (result.bytesRead === 0) break;
      offset += result.bytesRead;
    }
    return bytes.subarray(0, offset);
  } finally {
    await file.close();
  }
}

function readJson(bytes) {
  return JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
}

function matchingIdentity(value, identity) {
  return value?.schema === 1 && value.revision === identity.revision && value.run === identity.run &&
    value.attempt === identity.attempt && value.target === identity.target && value.deadline_utc === identity.deadline &&
    value.completed_success === false && value.native_completion_unproven === true && value.mutation_authority === false;
}

function sourceWindow(identity, paths, request, start, now) {
  const prepared = utcMilliseconds(request?.prepared_at_utc);
  const workerEnd = utcMilliseconds(start?.worker_deadline_utc);
  const first = workerEnd - start?.budget_ms;
  if (!matchingIdentity(request, identity) || !matchingIdentity(start, identity) ||
      request.role !== 'native-msi-observer-request' || request.mode !== 'Lifecycle' ||
      request.directory !== paths.observer || request.output_directory !== paths.installer ||
      request.invocation !== paths.invocation || request.tracking_sha256 !== identity.trackingDigest ||
      start.role !== 'native-msi-diagnostic-start' || start.process_arch !== identity.journalArch ||
      request.script !== 'check-msi.ps1' || start.worker_script !== request.script ||
      !/^[0-9a-f]{64}$/u.test(request.script_sha256) || start.worker_sha256 !== request.script_sha256 ||
      !Number.isInteger(start.budget_ms) || start.budget_ms <= 0 ||
      !Number.isFinite(prepared) || prepared > now || !Number.isFinite(first) || first < prepared || first > now ||
      workerEnd > utcMilliseconds(identity.deadline)) {
    throw new Error('Foreign or invalid original MSI observation source.');
  }
  return prepared;
}

export function projectJournal(bytes, start, identity, prepared, now) {
  const journal = summarizeJournal({ status: 'read', bytes }, start, identity, { prepared }, now);
  if (journal.status !== 'observed') return journalSummary('x');
  if (journal.events === 0) return journalSummary('r');
  return {
    state: 'r', count: journal.events,
    edge: EDGE.get(journal.last_event.status), worker: EDGE.get(journal.terminal ?? 'begin'),
  };
}

function failureCode(error) {
  return error?.code === 'ENOENT' ? 'a' : 'x';
}

export function createFileSampler(identity, opener = open, now = Date.now) {
  const installer = win32.join(identity.task, 'installer-check');
  const paths = {
    installer, observer: win32.join(installer, 'observer'),
    invocation: win32.join(identity.task, 'msi-invocation.json'),
  };
  const diagnostics = win32.join(installer, 'diagnostics');
  return {
    control: async () => {
      try {
        const file = await opener(paths.invocation, 'r');
        try {
          const result = await file.read(Buffer.alloc(1), 0, 1, 0);
          return result.bytesRead === 1 ? 'r' : 'x';
        } finally {
          await file.close();
        }
      } catch (error) {
        return failureCode(error);
      }
    },
    journal: async () => {
      try {
        const read = (file, maximum) => readBounded(file, maximum, opener);
        const [request, start] = (await Promise.all([
          read(win32.join(paths.observer, 'request.json'), MAX_RECEIPT_BYTES),
          read(win32.join(diagnostics, 'diagnostic-start.json'), MAX_RECEIPT_BYTES),
        ])).map(readJson);
        const prepared = sourceWindow(identity, paths, request, start, now());
        const bytes = await read(win32.join(diagnostics, 'phase-journal.jsonl'), MAX_JOURNAL_BYTES);
        return projectJournal(bytes, start, identity, prepared, now());
      } catch (error) {
        return journalSummary(failureCode(error));
      }
    },
  };
}

export function createSampleResponder(files, send) {
  const active = new Set();
  return (sequence) => {
    for (const kind of ['control', 'journal']) {
      if (active.has(kind)) continue;
      active.add(kind);
      const failure = kind === 'control' ? 'x' : journalSummary('x');
      void Promise.resolve().then(() => files[kind]()).then((value) => value, () => failure)
        .then((value) => send({ sequence, kind, value }))
        .catch(() => {})
        .finally(() => active.delete(kind));
    }
  };
}
