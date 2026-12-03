// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { stdin, stdout } from 'node:process';
import { text } from 'node:stream/consumers';
import { pathToFileURL } from 'node:url';

import { isJournalTransition } from '../msi-finish-relay/lifecycle-activity.mjs';
import { markerName, matchesSource, readBinding } from './publisher.mjs';

function readActivity(record, identity, binding, name, id) {
  const sequence = record.sequence;
  const suffix = String(sequence).padStart(3, '0');
  if (!Number.isInteger(sequence) || sequence < 1 || sequence > 999 ||
      name !== ['msi-sync-activity', identity.run, identity.attempt, identity.target, suffix].join('-') + '.json' ||
      record.schema !== 1 || record.role !== 'native-msi-sync-activity' || record.leg !== 'synchronous' ||
      record.diagnostic_only !== true || record.native_completion_unproven !== true || record.mutation_authority !== false ||
      !matchesSource(record, identity, binding) || new Date(record.observed_utc).toISOString() !== record.observed_utc) {
    return null;
  }
  const activity = record.activity;
  if (!['observed','missing','bounded','invalid','unreadable','unbound','timed-out'].includes(activity?.inputs)) return null;
  const sample = {id, label:'Activity ' + sequence, at:record.observed_utc};
  if (activity.inputs !== 'observed' || activity.worker?.status !== 'observed') {
    sample.label += ', worker binding unavailable';
    return sample;
  }
  const journal = activity.journal;
  const event = journal?.last_event;
  if (journal?.status === 'observed' && Number.isSafeInteger(journal.events) &&
      Number.isSafeInteger(event?.sequence) && Number.isSafeInteger(event.utc_ms) &&
      isJournalTransition(event.phase, event.status)) {
    const {sequence, phase, status, utc_ms} = event;
    sample.journal = {events:journal.events, last_event:{sequence, phase, status, utc_ms}};
  }
  const result = activity.result;
  if (result?.status === 'observed' && typeof result.reported_success === 'boolean') {
    sample.label += result.reported_success ? ', worker reported success' : ', worker reported failure';
  }
  return sample;
}

// The caller supplies newest-first, digest-checked bytes. Only fixed labels and numbers leave this reader.
export function observations(candidates, identity, binding) {
  const found = {};
  for (const {id, name, bytes} of candidates) {
    if (typeof id !== 'string' || !/^[1-9][0-9]{0,17}$/u.test(id)) continue;
    const kind = name.startsWith('msi-sync-activity-') ? 'activity' : 'marker';
    if (kind === 'marker' && found.marker) continue;
    try {
      const record = JSON.parse(new TextDecoder('utf-8', {fatal:true}).decode(Buffer.from(bytes, 'base64')));
      if (kind === 'marker') {
        if (!Number.isInteger(record.sequence) || name !== markerName(record, identity, binding, record.sequence)) continue;
        const label = 'Marker ' + record.sequence + ', ' + record.phase + '/' + record.status;
        found.marker = {id, label, at:new Date(record.utc_ms).toISOString()};
      } else {
        const sample = readActivity(record, identity, binding, name, id);
        if (sample) (found.activities ??= []).push(sample);
      }
    } catch {
      // An invalid newest receipt cannot displace the preceding verified observation.
      continue;
    }
  }
  return found;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    const {task, inputs, workspace, identity, producerRun, candidates} = JSON.parse(await text(stdin));
    const binding = await readBinding(task, inputs, workspace, identity, producerRun);
    stdout.write(JSON.stringify(observations(candidates, identity, binding)));
  } catch {
    process.exitCode = 1;
  }
}
