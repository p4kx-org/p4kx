// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { access, copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';

import { relayLifecycleActivity, relayStatusRecorder, startFinishWorker } from './activity-relay.mjs';

const identity = {
  revision: 'a'.repeat(40),
  run: '46449576582',
  attempt: '2',
  target: 'x86_64-pc-windows-msvc',
};

async function fixture(context) {
  const { P4KX_MSI_RELAY_TEST_ROOT: base } = process.env;
  assert.ok(base, 'set P4KX_MSI_RELAY_TEST_ROOT to an existing scratch directory');
  const root = resolve(base);
  const task = await mkdtemp(join(root, 'activity-'));
  assert.equal(dirname(task), root, 'cleanup is confined to the requested scratch directory');
  context.after(() => rm(task, { recursive: true }));
  await mkdir(join(task, 'finish-relay'));
  const published = [];
  return {
    task, identity, published,
    pollMilliseconds: 5,
    changeMilliseconds: 15,
    heartbeatMilliseconds: 35,
    readMilliseconds: 20,
    uploadMilliseconds: 150,
    readRequest: async () => null,
    readActivity: async () => null,
    getFinishState: () => ({ status: 'pending', collectReturned: false }),
    upload: async (name, wire, output) => {
      assert.equal(output, join(task, 'finish-relay', 'activity'));
      published.push({ name, wire, snapshot: JSON.parse(wire) });
    },
  };
}

function activity(stage, resultStatus = 'missing') {
  return {
    journal: { active: stage },
    receipts: { observer_result: { status: resultStatus } },
  };
}

test('retains the pre-request heartbeat, later changes and unchanged progress past the native cutoff', async (context) => {
  const source = await fixture(context);
  context.mock.timers.enable({ apis: ['Date'], now: Date.now() });
  const oldCutoff = Date.now() + 180;
  const digest = 'b'.repeat(64);
  const result = await relayLifecycleActivity({
    ...source,
    end: oldCutoff + 340,
    readRequest: async () => Date.now() >= oldCutoff
      ? { digest, parsed: { script: 'C:/PRIVATE/path.ps1', secret: 'private-test-token' } }
      : null,
    readActivity: async (request) => {
      context.mock.timers.tick(source.pollMilliseconds);
      return request ? activity('finishWaitPoll') : null;
    },
    getFinishState: () => ({
      status: Date.now() >= oldCutoff ? 'deadline' : 'active',
      collectReturned: false,
    }),
  });
  const first = source.published[0];
  assert.equal(first.snapshot.request_status, 'pending');
  assert.equal(first.snapshot.activity, null);
  assert.ok(source.published.some(({ snapshot }) =>
    snapshot.request_status === 'pending' && snapshot.reason === 'heartbeat'));
  const progress = source.published.filter(({ snapshot }) => snapshot.activity?.journal.active === 'finishWaitPoll');
  assert.ok(progress.some(({ snapshot }) => snapshot.reason === 'change'));
  assert.ok(progress.some(({ snapshot }) => snapshot.reason === 'heartbeat'));
  for (const { name, wire, snapshot } of progress) {
    assert.ok(Date.parse(snapshot.observed_utc) >= oldCutoff);
    assert.ok(name.startsWith('windows-msi-activity-46449576582-2-x86_64-pc-windows-msvc-'));
    assert.equal(snapshot.request_sha256, digest);
    assert.equal(snapshot.finish_relay_status, 'deadline');
    assert.equal(snapshot.terminal_observed, false);
    assert.equal(snapshot.diagnostic_only, true);
    assert.equal(snapshot.native_completion_unproven, true);
    assert.equal(snapshot.mutation_authority, false);
    assert.doesNotMatch(wire, /private-test-token|PRIVATE[/]path[.]ps1/u);
  }
  assert.equal(result.terminal, false);
});

test('local relay status distinguishes rejected, timed-out and later successful uploads', async (context) => {
  const source = await fixture(context);
  const record = relayStatusRecorder(source.task, source.identity);
  const states = [];
  const writes = [];
  let attempt = 0;
  await relayLifecycleActivity({
    ...source,
    end: Date.now() + 1_000,
    maxArtifacts: 3,
    uploadMilliseconds: 60,
    upload: async () => {
      attempt++;
      if (attempt === 1) throw new Error('private-test-token; C:/PRIVATE/path.ps1');
      if (attempt === 2) await new Promise(() => {});
    },
    recordStatus: (phase, evidence) => {
      states.push([phase, evidence]);
      writes.push(record(phase, evidence));
    },
  });
  await Promise.all(writes);
  const returned = states.filter(([phase]) => phase === 'publish-returned').map(([, item]) => [
    item.publishAttempt, item.lastResult, item.failedUploads,
  ]);
  assert.deepEqual(returned, [[1, 'failed', 1], [2, 'timed-out', 2], [3, 'uploaded', 2]]);
  const wire = await readFile(join(source.task, 'finish-relay', 'relay-status.json'), 'utf8');
  assert.ok(Buffer.byteLength(wire) < 2 * 1024);
  assert.doesNotMatch(wire, /private-test-token|PRIVATE[/]path[.]ps1/u);
  const retained = JSON.parse(wire);
  assert.equal(retained.revision, source.identity.revision);
  assert.equal(retained.publish_attempt, 3);
  assert.equal(retained.last_result, 'uploaded');
  assert.equal(retained.failed_uploads, 2);
  assert.equal(retained.request_status, 'pending');
  assert.equal(retained.native_completion_unproven, true);
});

test('one stalled read emits a timeout and subsequent bounded heartbeats', async (context) => {
  const source = await fixture(context);
  const digest = 'b'.repeat(64);
  let observations = 0;
  const result = await relayLifecycleActivity({
    ...source,
    end: Date.now() + 500,
    maxArtifacts: 5,
    readRequest: async () => ({ digest }),
    readActivity: () => {
      observations++;
      return new Promise(() => {});
    },
    readFinishLaunch: async (request) => ({
      status: 'observed', request_sha256: request.digest,
      last: { stage: 'finishLaunchProcess', status: 'begin' },
    }),
  });
  assert.equal(observations, 1);
  assert.deepEqual(result, { attempts: 5, failedUploads: 0, terminal: false });
  assert.deepEqual(source.published.map(({ snapshot }) => snapshot.sequence), [1, 2, 3, 4, 5]);
  const observed = source.published.filter(({ snapshot }) => snapshot.finish_launch_activity.status === 'observed');
  assert.ok(observed.length > 0);
  assert.ok(observed.every(({ snapshot }) => snapshot.request_status === 'bound' && snapshot.request_sha256 === digest));
  assert.equal(source.published.at(-1).snapshot.activity_status, 'timed-out');
  assert.equal(source.published.at(-1).snapshot.reason, 'heartbeat');
  await assert.rejects(access(join(source.task, 'finish-relay', 'activity')), { code: 'ENOENT' });
});

test('a stalled StartFinish log read does not delay the bound outcome snapshot', async (context) => {
  const source = await fixture(context);
  let launchReads = 0;
  const terminalAt = Date.now() + 180;
  const result = await relayLifecycleActivity({
    ...source,
    end: terminalAt + 500,
    maxArtifacts: 12,
    readRequest: async () => ({ digest: 'c'.repeat(64) }),
    readActivity: async () => activity('finishWaitReceipt', Date.now() < terminalAt ? 'missing' : 'observed'),
    readFinishLaunch: () => {
      launchReads++;
      return new Promise(() => {});
    },
    getFinishState: () => ({ status: 'finished', collectReturned: Date.now() >= terminalAt }),
  });
  assert.equal(launchReads, 1, 'a timed-out log read is never duplicated');
  assert.equal(result.terminal, true, 'the bound terminal evidence is retained independently');
  const terminal = source.published.at(-1).snapshot;
  assert.equal(terminal.finish_launch_activity.status, 'timed-out');
  assert.equal(terminal.activity.receipts.observer_result.status, 'observed');
  assert.equal(terminal.native_completion_unproven, true);
});

test('an expired or rejected upload permits a later safely observed terminal diagnostic', async (context) => {
  const source = await fixture(context);
  let uploadCalls = 0;
  let hadTimeout = false;
  const result = await relayLifecycleActivity({
    ...source,
    end: Date.now() + 1_000,
    uploadMilliseconds: 45,
    readActivity: async () => activity('finishWaitReceipt', 'observed'),
    getFinishState: () => ({ status: 'failed', collectReturned: uploadCalls >= 2 }),
    upload: async (name, wire, output, signal) => {
      uploadCalls++;
      if (uploadCalls === 1) {
        signal.addEventListener('abort', () => { hadTimeout = true; }, { once: true });
        return new Promise(() => {});
      }
      if (uploadCalls === 2) throw new Error('injected upload failure');
      await source.upload(name, wire, output);
    },
  });
  assert.ok(hadTimeout);
  assert.deepEqual(result, { attempts: 3, failedUploads: 2, terminal: true });
  assert.equal(source.published[0].snapshot.sequence, 3);
  assert.equal(source.published[0].snapshot.failed_uploads, 2);
  assert.equal(source.published[0].snapshot.finish_relay_status, 'failed');
  assert.equal(source.published[0].snapshot.collect_return_observed, true);
  assert.equal(source.published[0].snapshot.terminal_observed, true);
  assert.equal(source.published[0].snapshot.native_completion_unproven, true);
});

test('oversized activity is omitted from bounded status and heartbeat artifacts', async (context) => {
  const source = await fixture(context);
  const result = await relayLifecycleActivity({
    ...source,
    end: Date.now() + 600,
    maxArtifacts: 4,
    readActivity: async () => activity('x'.repeat(16 * 1024)),
  });
  assert.deepEqual(result, { attempts: 4, failedUploads: 0, terminal: false });
  assert.equal(source.published.length, 4);
  const statuses = source.published.filter(({ snapshot }) => snapshot.activity_status === 'oversized');
  assert.ok(statuses.some(({ snapshot }) => snapshot.reason === 'heartbeat'));
  assert.ok(statuses.every(({ snapshot, wire }) => snapshot.activity === null && Buffer.byteLength(wire) < 16 * 1024));
});

test('importing the Finish relay leaves the worker entrypoint inert', async (context) => {
  const { task } = await fixture(context);
  const entry = join(task, 'import-worker.mjs');
  await writeFile(entry, [
    "import process from 'node:process';",
    'delete process.env.P4KX_PACKAGE_TASK;',
    'await import(' + JSON.stringify(import.meta.resolve('./relay.mjs')) + ');',
  ].join('\n'));
  const { state, done } = startFinishWorker(pathToFileURL(entry));
  await done;
  assert.equal(state.status, 'finished');
});

test('the direct Finish relay worker validates its startup inputs', async () => {
  const originalTask = process.env.P4KX_PACKAGE_TASK;
  let worker;
  try {
    delete process.env.P4KX_PACKAGE_TASK;
    worker = startFinishWorker(new URL('./relay.mjs', import.meta.url));
  } finally {
    if (originalTask !== undefined) process.env.P4KX_PACKAGE_TASK = originalTask;
  }
  await worker.done;
  assert.equal(worker.state.status, 'failed');
});

test('the original Finish deadline ends only its worker while activity keeps publishing', async (context) => {
  const source = await fixture(context);
  const entry = join(source.task, 'phase-worker.mjs');
  const ready = join(source.task, 'phase-worker-ready');
  await writeFile(entry, [
    "import { rename, writeFile } from 'node:fs/promises';",
    'import { runWithinDeadline } from ' + JSON.stringify(import.meta.resolve('./relay.mjs')) + ';',
    'const ready = ' + JSON.stringify(ready) + ';',
    'const cutoff = Date.now() + 450;',
    'await runWithinDeadline(new Date(cutoff).toISOString(), async () => {',
    '  await writeFile(ready + ".pending", String(cutoff));',
    '  await rename(ready + ".pending", ready);',
    '  await new Promise(() => setInterval(() => {}, 1_000));',
    '});',
  ].join('\n'));
  const { state, done } = startFinishWorker(pathToFileURL(entry));
  await waitForEntry(ready);
  const oldCutoff = Number(await readFile(ready, 'utf8'));
  assert.ok(Number.isSafeInteger(oldCutoff) && oldCutoff > 0);
  await Promise.all([
    done,
    relayLifecycleActivity({
      ...source,
      end: Math.max(Date.now(), oldCutoff) + 280,
      getFinishState: () => state,
    }),
  ]);
  assert.equal(state.status, 'deadline');
  assert.ok(source.published.some(({ snapshot }) =>
    snapshot.finish_relay_status === 'deadline' && Date.parse(snapshot.observed_utc) >= oldCutoff));
});

async function waitForEntry(path) {
  for (let count = 0; count < 100; count++) {
    if (await access(path).then(() => true, () => false)) return;
    await delay(20);
  }
  assert.fail('the expected worker checkpoint was not created');
}

test('the isolated process can be stopped mid-upload and a fresh process can finish', async (context) => {
  const { task } = await fixture(context);
  const stage = join(task, 'finish-relay');
  const entry = join(stage, 'activity-relay.mjs');
  await copyFile(new URL('./activity-relay.mjs', import.meta.url), entry);
  const packageDir = join(stage, 'node_modules', '@actions', 'artifact');
  await mkdir(packageDir, { recursive: true });
  await writeFile(join(packageDir, 'package.json'), JSON.stringify({ type: 'module', exports: './index.mjs' }));
  await writeFile(join(packageDir, 'index.mjs'), [
    "import { readFile, writeFile } from 'node:fs/promises';",
    "import { join } from 'node:path';",
    'export class DefaultArtifactClient {',
    '  async uploadArtifact(name, paths, output, options) {',
    "    const wire = await readFile(paths[0], 'utf8');",
    "    await writeFile(join(output, 'mock-' + name), JSON.stringify({ pid: process.pid, paths, wire, options }));",
    "    if (name.endsWith('-001.json')) await new Promise(() => setInterval(() => {}, 1_000));",
    '  }',
    '}',
  ].join('\n'));
  const { uploadActivityInProcess } = await import(pathToFileURL(entry).href);
  const output = join(stage, 'activity');
  const name = (sequence) => `windows-msi-activity-${identity.run}-${identity.attempt}-${identity.target}-${sequence}.json`;
  const wire = JSON.stringify({ diagnostic_only: true, reason: 'heartbeat' }) + '\n';
  await assert.rejects(uploadActivityInProcess(name('001'), 'x'.repeat(16 * 1024 + 1), output,
    AbortSignal.timeout(2_000)), /Invalid activity upload input/u);
  await assert.rejects(access(output), { code: 'ENOENT' });
  const controller = new AbortController();
  const blocked = uploadActivityInProcess(name('001'), wire, output, controller.signal);
  let blockedPid;
  try {
    const receipt = join(output, 'mock-' + name('001'));
    await waitForEntry(receipt);
    blockedPid = JSON.parse(await readFile(receipt, 'utf8')).pid;
    assert.notEqual(blockedPid, process.pid, 'the uploader is outside the relay process');
    await assert.rejects(uploadActivityInProcess(name('002'), wire, output, AbortSignal.timeout(2_000)), /already in progress/u);
  } finally {
    controller.abort();
    await assert.rejects(blocked, /upload expired/u);
  }
  await uploadActivityInProcess(name('002'), wire, output, AbortSignal.timeout(2_000));
  const next = JSON.parse(await readFile(join(output, 'mock-' + name('002')), 'utf8'));
  assert.notEqual(next.pid, process.pid, 'the later upload is isolated from the relay');
  assert.notEqual(next.pid, blockedPid, 'a new process handled the later upload');
  assert.deepEqual(next.paths, [join(output, name('002'))]);
  assert.equal(next.wire, wire, 'the child stages exactly the requested bounded bytes');
  assert.deepEqual(next.options, { retentionDays: 30, skipArchive: true });
  await assert.rejects(uploadActivityInProcess(name('002'), 'replacement', output, AbortSignal.timeout(2_000)),
    /did not report success/u);
  assert.equal(await readFile(next.paths[0], 'utf8'), wire, 'an existing artifact staging file is immutable');
  const direct = name('003').replace('windows-msi-', 'msi-sync-');
  await uploadActivityInProcess(direct, wire, output, AbortSignal.timeout(2_000));
  assert.equal(await readFile(join(output, direct), 'utf8'), wire);
});
