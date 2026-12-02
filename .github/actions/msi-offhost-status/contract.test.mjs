// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { win32 } from 'node:path';
import test from 'node:test';
import { setImmediate } from 'node:timers/promises';

import { configuration, utcMilliseconds } from './identity.mjs';
import { createFileSampler, createSampleResponder, projectJournal } from './sample.mjs';
import {
  ADMISSION_DESCRIPTION, createPulseSequence, createStatusTransport, journalSummary,
  pulseDescription, PULSE_LIMIT, PULSE_MILLISECONDS,
} from './status.mjs';
import { awaitAdmission, createSampleState, runPulseSchedule } from './supervisor.mjs';

const NOW = Date.parse('2026-12-02T09:00:00Z');
const ENVIRONMENT = {
  GITHUB_ACTIONS: 'true', RUNNER_ENVIRONMENT: 'github-hosted',
  GITHUB_REPOSITORY: 'p4kx-org/p4kx', GITHUB_EVENT_NAME: 'workflow_dispatch',
  GITHUB_REF_TYPE: 'branch', GITHUB_REF: 'refs/heads/codex/msi-offhost-diagnostic',
  GITHUB_SHA: 'a'.repeat(40), GITHUB_RUN_ID: '47000000000', GITHUB_RUN_ATTEMPT: '1',
  P4KX_TARGET: 'x86_64-pc-windows-msvc', RUNNER_TRACKING_ID: 'github_4567',
  P4KX_PACKAGE_TASK: 'D:\\runner\\temp\\native-task',
  RUNNER_TEMP: 'D:\\runner\\temp',
  P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC: '2026-12-02T09:10:00.0000000+00:00',
  P4KX_MSI_STATUS_TOKEN: 'unit_test_only_fake_token_1234',
};
const RUNTIME = { platform: 'win32', arch: 'x64' };
const IDENTITY = configuration(ENVIRONMENT, RUNTIME, NOW);

function createStatusResponse(expected, id) {
  return new Response(JSON.stringify({ id, ...expected }), { status: 201 });
}

function utf8(records) {
  return Buffer.from(records.map((record) => JSON.stringify(record) + '\n').join(''));
}

function event(sequence, id, parent, phase, status) {
  return {
    schema: 1, sequence, id, parent, phase, status, utc_ms: NOW - 200 + sequence, elapsed_ms: sequence,
    target: IDENTITY.target, process_arch: IDENTITY.journalArch,
  };
}

function fixtureFiles(journal) {
  const installer = win32.join(IDENTITY.task, 'installer-check');
  const observer = win32.join(installer, 'observer');
  const diagnostics = win32.join(installer, 'diagnostics');
  const invocation = win32.join(IDENTITY.task, 'msi-invocation.json');
  const common = {
    schema: 1, revision: IDENTITY.revision, run: IDENTITY.run, attempt: IDENTITY.attempt, target: IDENTITY.target,
    deadline_utc: IDENTITY.deadline, native_completion_unproven: true, mutation_authority: false,
    completed_success: false,
  };
  const request = {
    ...common, role: 'native-msi-observer-request', mode: 'Lifecycle', directory: observer,
    output_directory: installer, invocation, tracking_sha256: IDENTITY.trackingDigest,
    script: 'check-msi.ps1', script_sha256: 'b'.repeat(64), prepared_at_utc: '2026-12-02T08:59:40.000Z',
  };
  const start = {
    ...common, role: 'native-msi-diagnostic-start', process_arch: IDENTITY.journalArch,
    worker_script: request.script, worker_sha256: request.script_sha256,
    worker_deadline_utc: '2026-12-02T09:09:10Z', budget_ms: 560_000,
  };
  const files = new Map([
    [invocation, Buffer.from('{}')],
    [win32.join(observer, 'request.json'), Buffer.from(JSON.stringify(request))],
    [win32.join(diagnostics, 'diagnostic-start.json'), Buffer.from(JSON.stringify(start))],
    [win32.join(diagnostics, 'phase-journal.jsonl'), journal],
  ]);
  const opener = async (path, mode) => {
    assert.equal(mode, 'r');
    const data = files.get(path);
    if (!data) throw Object.assign(new Error('Missing fixture.'), { code: 'ENOENT' });
    return {
      stat: async () => ({ isFile: () => true, size: data.length }),
      read: async (bytes, offset, length, position) => ({
        bytesRead: data.copy(bytes, offset, position, Math.min(data.length, position + length)),
      }),
      close: async () => {},
    };
  };
  return { files, opener };
}

async function observeTwoPulses(control, journal) {
  let now = 0;
  const posts = [];
  const samples = createSampleState((message) => responder(message.sequence));
  const responder = createSampleResponder({ control, journal }, (reply) => samples.accept(reply, now));
  await runPulseSchedule({
    samples, post: async (description) => posts.push(description),
    remaining: () => 70_000 - now, monotonicNow: () => now,
    pause: async (delay) => {
      await setImmediate();
      now += delay;
    },
  });
  return posts;
}

test('admits only the original manual p4kx diagnostic branch, native targets and bounded deadline', () => {
  assert.equal(IDENTITY.context, 'p4kx-msi-diagnostic/47000000000/1/x86_64-pc-windows-msvc');
  const arm = { ...ENVIRONMENT, P4KX_TARGET: 'aarch64-pc-windows-msvc' };
  assert.equal(configuration(arm, { platform: 'win32', arch: 'arm64' }, NOW).journalArch, 'Arm64');
  assert.throws(() => configuration(arm, RUNTIME, NOW));
  for (const [key, value] of [
    ['GITHUB_SHA', 'A'.repeat(40)], ['GITHUB_RUN_ID', '047000000000'], ['GITHUB_RUN_ATTEMPT', '01'],
    ['GITHUB_REPOSITORY', 'P4KX-org/p4kx'], ['GITHUB_REF', 'refs/heads/main'],
    ['GITHUB_EVENT_NAME', 'pull_request'], ['GITHUB_REF_TYPE', 'tag'], ['RUNNER_ENVIRONMENT', 'self-hosted'],
    ['P4KX_PACKAGE_TASK', 'D:\\runner\\temp\\..\\outside'], ['P4KX_PACKAGE_TASK', 'D:\\runner\\temp\\file:stream'],
    ['P4KX_PACKAGE_TASK', 'C:\\runner\\outside'],
    ['P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC', '2026-12-02T10:00:00Z'],
    ['P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC', '2026-12-02T09:00:01Z'],
  ]) {
    assert.throws(() => configuration({ ...ENVIRONMENT, [key]: value }, RUNTIME, NOW), undefined, key);
  }
  assert.ok(Number.isNaN(utcMilliseconds('2026-02-31T09:00:00Z')));
});

test('sends an allowlisted GitHub REST status and accepts only exact 201 evidence', async () => {
  let request;
  const transport = createStatusTransport(IDENTITY, ENVIRONMENT.P4KX_MSI_STATUS_TOKEN, async (url, options) => {
    request = { url, options };
    return createStatusResponse(JSON.parse(options.body), 29);
  });
  assert.equal(await transport(ADMISSION_DESCRIPTION), 29);
  assert.equal(request.url, 'https://api.github.com/repos/p4kx-org/p4kx/statuses/' + IDENTITY.revision);
  assert.equal(request.options.method, 'POST');
  assert.equal(request.options.redirect, 'error');
  assert.deepEqual(JSON.parse(request.options.body), {
    state: 'pending', context: IDENTITY.context, description: ADMISSION_DESCRIPTION, target_url: IDENTITY.targetUrl,
  });
  for (const overrides of [
    { context: IDENTITY.context.toUpperCase() }, { description: 'v1 seq=0 ADMITTED' },
    { target_url: 'https://example.invalid' }, { state: 'success' }, { id: '29' },
  ]) {
    const foreign = createStatusTransport(IDENTITY, ENVIRONMENT.P4KX_MSI_STATUS_TOKEN, async (_url, options) =>
      createStatusResponse({ ...JSON.parse(options.body), ...overrides }, 29));
    assert.equal(await foreign(ADMISSION_DESCRIPTION), null);
  }
});

test('bounds oversized or stalled responses without retrying an ambiguous status', async (context) => {
  context.mock.timers.enable({ apis: ['setTimeout'] });
  const oversized = createStatusTransport(IDENTITY, ENVIRONMENT.P4KX_MSI_STATUS_TOKEN, async () =>
    new Response(' '.repeat(8193), { status: 201 }));
  assert.equal(await oversized(ADMISSION_DESCRIPTION), null);
  let attempts = 0;
  let signal;
  const stalled = createStatusTransport(IDENTITY, ENVIRONMENT.P4KX_MSI_STATUS_TOKEN, (_url, options) => {
    attempts++;
    signal = options.signal;
    return new Promise(() => {});
  });
  const status = stalled(ADMISSION_DESCRIPTION, 2);
  context.mock.timers.tick(2);
  assert.equal(await status, null);
  assert.ok(signal.aborted);
  assert.equal(attempts, 1);
});

test('does not reattempt a sequence after delivery becomes uncertain', async () => {
  const attempts = [];
  const next = createPulseSequence(async (description) => {
    attempts.push(description);
    return attempts.length === 1 ? null : attempts.length;
  });
  for (let seq = 1; seq <= PULSE_LIMIT; seq++) {
    await next('u', journalSummary('u'), 1);
  }
  assert.equal(next('u', journalSummary('u'), 1), null);
  assert.equal(attempts.length, PULSE_LIMIT);
  assert.equal(new Set(attempts).size, PULSE_LIMIT);
  assert.equal(attempts[0], 'v1 seq=1 c=u j=u n=0 e=u w=u');
  assert.equal(attempts.at(-1), 'v1 seq=70 c=u j=u n=0 e=u w=u');
  assert.throws(() => pulseDescription(1, 'R', journalSummary('u')));
  assert.throws(() => pulseDescription(1, 'r', { state: 't', count: 2, edge: 'b', worker: 'e' }));
});

test('binds the journal to the original MSI request, native worker and fresh task', async () => {
  const events = [event(1, 1, 0, 'worker', 'begin'), event(2, 2, 1, 'input-binding', 'begin')];
  const { files, opener } = fixtureFiles(utf8(events));
  const sampler = createFileSampler(IDENTITY, opener, () => NOW);
  assert.equal(await sampler.control(), 'r');
  assert.deepEqual(await sampler.journal(), { state: 'r', count: 2, edge: 'b', worker: 'b' });

  const requestPath = [...files.keys()].find((path) => path.endsWith('observer\\request.json'));
  const external = { ...JSON.parse(files.get(requestPath)), output_directory: 'D:\\outside' };
  files.set(requestPath, Buffer.from(JSON.stringify(external)));
  assert.deepEqual(await sampler.journal(), journalSummary('x'));
  files.delete(requestPath);
  assert.deepEqual(await sampler.journal(), journalSummary('a'));
  assert.equal(await sampler.control(), 'r');
});

test('projects only bounded ordered journal edges and ignores an in-progress final write', () => {
  const events = [
    event(1, 1, 0, 'worker', 'begin'), event(2, 2, 1, 'input-binding', 'begin'),
    event(3, 2, 1, 'input-binding', 'end'), event(4, 1, 0, 'worker', 'end'),
  ];
  const start = {
    worker_deadline_utc: '2026-12-02T09:00:10Z', budget_ms: 12_000, process_arch: IDENTITY.journalArch,
  };
  const sample = (bytes) => projectJournal(bytes, start, IDENTITY, NOW - 2_000, NOW);
  assert.deepEqual(sample(utf8(events)), { state: 'r', count: 4, edge: 'e', worker: 'e' });
  assert.deepEqual(sample(Buffer.concat([utf8(events.slice(0, 3)), Buffer.from('{"seq')])),
    { state: 'r', count: 3, edge: 'e', worker: 'b' });
  for (const bad of [
    utf8([{ ...events[0], process_arch: 'x64' }]),
    utf8([events[0], events[3]]),
    utf8([events[0], { ...events[1], phase: 'unsupported-fixture-phase' }]),
    utf8([events[0], { ...events[1], phase: 'runtime/installed/inventory/runtime-dlls' }]),
    utf8([...events, event(5, 3, 0, 'input-binding', 'begin')]),
    Buffer.alloc(1024, 65),
  ]) {
    assert.deepEqual(sample(bad), journalSummary('x'));
  }
});

test('continues bare REST pulse scheduling when both underlying file observations hang', async () => {
  const waiting = () => new Promise(() => {});
  const posts = await observeTwoPulses(waiting, waiting);
  assert.deepEqual(posts, ['v1 seq=1 c=t j=t n=0 e=u w=u', 'v1 seq=2 c=t j=t n=0 e=u w=u']);
});

test('reports readable storage and an unchanged live worker separately', async () => {
  const current = { state: 'r', count: 2, edge: 'b', worker: 'b' };
  const posts = await observeTwoPulses(async () => 'r', async () => current);
  assert.deepEqual(posts, ['v1 seq=1 c=r j=r n=2 e=b w=b', 'v1 seq=2 c=r j=r n=2 e=b w=b']);
});

test('keeps task-volume readings independent of a blocked journal and rejects stale replies', async () => {
  const posts = await observeTwoPulses(async () => 'r', () => new Promise(() => {}));
  assert.deepEqual(posts, ['v1 seq=1 c=r j=t n=0 e=u w=u', 'v1 seq=2 c=r j=t n=0 e=u w=u']);
  const samples = createSampleState(() => {});
  samples.observe(1, 0);
  samples.observe(2, PULSE_MILLISECONDS);
  samples.accept({ kind: 'control', sequence: 1, value: 'r' }, PULSE_MILLISECONDS + 1);
  samples.accept({ kind: 'control', sequence: 2, value: 'r' }, PULSE_MILLISECONDS + 3_001);
  assert.equal(samples.snapshot(PULSE_MILLISECONDS + 3_002).control, 't');
});

test('samples independently three seconds before publishing each pulse', async () => {
  let now = 0;
  const samplesAt = [];
  const postsAt = [];
  await runPulseSchedule({
    samples: createSampleState(() => samplesAt.push(now)),
    post: async () => postsAt.push(now),
    remaining: () => 70_000 - now, monotonicNow: () => now,
    pause: async (delay) => { now += delay; },
  });
  assert.deepEqual(samplesAt, [27_000, 57_000]);
  assert.deepEqual(postsAt, [30_000, 60_000]);
});

test('requires a valid admission from the detached child before returning', async () => {
  const proven = new EventEmitter();
  const accepted = awaitAdmission(proven, IDENTITY.context);
  proven.emit('message', { role: 'native-msi-offhost-admission', context: IDENTITY.context, id: 21 });
  assert.equal(await accepted, 21);

  const unrelated = new EventEmitter();
  const rejected = assert.rejects(awaitAdmission(unrelated, IDENTITY.context));
  unrelated.emit('message', { role: 'native-msi-offhost-admission', context: 'other', id: 21 });
  await rejected;
});
