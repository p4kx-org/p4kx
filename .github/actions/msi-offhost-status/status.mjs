// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { REPOSITORY } from './identity.mjs';

export const ADMISSION_DESCRIPTION = 'v1 seq=0 admitted';
export const PULSE_MILLISECONDS = 30_000;
export const PULSE_LIMIT = 70;
export const JOURNAL_LIMIT = 2048;
export const NETWORK_MILLISECONDS = 2_500;
const MAX_RESPONSE_BYTES = 8192;
const READ_STATES = new Set(['u', 'r', 'a', 'x', 't']);
const JOURNAL_EDGES = new Set(['b', 'e', 'x']);
const TRANSPORT_FAILURES = new Set(['status-timeout', 'status-transport', 'status-receipt']);

export function journalSummary(state) {
  return { state, count: 0, edge: 'u', worker: 'u' };
}

export function validJournalSummary(summary) {
  if (!summary || !READ_STATES.has(summary.state) ||
      !Number.isInteger(summary.count) || summary.count < 0 || summary.count > JOURNAL_LIMIT) return false;
  if (summary.state !== 'r' && summary.count !== 0) return false;
  if (summary.count === 0) return summary.edge === 'u' && summary.worker === 'u';
  return JOURNAL_EDGES.has(summary.edge) && JOURNAL_EDGES.has(summary.worker);
}

export function pulseDescription(sequence, control, journal) {
  if (!Number.isInteger(sequence) || sequence < 1 || sequence > PULSE_LIMIT ||
      !READ_STATES.has(control) || !validJournalSummary(journal)) {
    throw new Error('The bounded off-host MSI status sample is invalid.');
  }
  return 'v1 seq=' + sequence + ' c=' + control + ' j=' + journal.state + ' n=' + journal.count +
    ' e=' + journal.edge + ' w=' + journal.worker;
}

export function isStatusId(id) {
  return Number.isSafeInteger(id) && id > 0;
}

function isUnexpectedHttpStatus(status) {
  return Number.isInteger(status) && status >= 100 && status <= 599 && status !== 201;
}

export function isStatusResult(value) {
  if (!value || typeof value !== 'object' || Array.isArray(value) || !Object.hasOwn(value, 'kind')) return false;
  const fields = Object.keys(value).length;
  if (value.kind === 'accepted') return fields === 2 && Object.hasOwn(value, 'id') && isStatusId(value.id);
  if (value.kind === 'status-http') {
    return fields === 2 && Object.hasOwn(value, 'status') && isUnexpectedHttpStatus(value.status);
  }
  return fields === 1 && TRANSPORT_FAILURES.has(value.kind);
}

async function readStatus(response) {
  if (!response.body) return null;
  const reader = response.body.getReader();
  const pieces = [];
  let size = 0;
  try {
    for (;;) {
      const part = await reader.read();
      if (part.done) break;
      size += part.value.byteLength;
      if (size > MAX_RESPONSE_BYTES) {
        void reader.cancel().catch(() => {});
        return null;
      }
      pieces.push(part.value);
    }
    return JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(Buffer.concat(pieces, size)));
  } finally {
    reader.releaseLock();
  }
}

export function createStatusTransport(identity, token, fetchStatus = fetch) {
  const endpoint = 'https://api.github.com/repos/' + REPOSITORY + '/statuses/' + identity.revision;
  return async (description, budget = NETWORK_MILLISECONDS) => {
    const payload = {
      state: 'pending', context: identity.context, description, target_url: identity.targetUrl,
    };
    const controller = new AbortController();
    let timeout;
    const expired = new Promise((resolve) => {
      timeout = setTimeout(() => {
        resolve({ kind: 'status-timeout' });
        controller.abort();
      }, Math.min(budget, NETWORK_MILLISECONDS));
    });
    const sending = async () => {
      const response = await fetchStatus(endpoint, {
        method: 'POST', redirect: 'error', signal: controller.signal,
        headers: {
          Accept: 'application/vnd.github+json',
          Authorization: 'Bearer ' + token,
          'Content-Type': 'application/json',
          'X-GitHub-Api-Version': '2022-11-28',
        },
        body: JSON.stringify(payload),
      });
      if (response.status !== 201) {
        void response.body?.cancel().catch(() => {});
        return isUnexpectedHttpStatus(response.status)
          ? { kind: 'status-http', status: response.status } : { kind: 'status-transport' };
      }
      let created;
      try {
        created = await readStatus(response);
      } catch {
        return { kind: 'status-receipt' };
      }
      if (!created || !isStatusId(created.id) ||
          Object.keys(payload).some((key) => payload[key] !== created[key])) return { kind: 'status-receipt' };
      return { kind: 'accepted', id: created.id };
    };
    try {
      return await Promise.race([sending(), expired]);
    } catch {
      return { kind: 'status-transport' };
    } finally {
      clearTimeout(timeout);
    }
  };
}

export function createPulseSequence(post) {
  let sequence = 0;
  return (control, journal, budget) => {
    if (sequence >= PULSE_LIMIT) return null;
    sequence++;
    return post(pulseDescription(sequence, control, journal), budget);
  };
}
