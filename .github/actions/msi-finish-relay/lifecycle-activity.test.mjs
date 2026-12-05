// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdir, mkdtemp, rm, rmdir, symlink, writeFile } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import process from 'node:process';
import test from 'node:test';

import { readFinishLaunchActivity, readLifecycleActivity } from './lifecycle-activity.mjs';
import { createNativeClientSampler } from './msi-native-client-activity.mjs';

const IDENTITY = {
  revision: 'a'.repeat(40), run: '46449576582', attempt: '2', target: 'x86_64-pc-windows-msvc',
};
const EPOCH_TICKS = 621355968000000000n;
const COMPLETION_UNPROVEN = { completed_success: false, native_completion_unproven: true };

function iso(time) {
  return new Date(time).toISOString();
}

function ticks(time) {
  return (EPOCH_TICKS + BigInt(time) * 10_000n + 19n).toString();
}

function digest(bytes) {
  return createHash('sha256').update(bytes).digest('hex');
}

async function fixture(context) {
  const { P4KX_MSI_RELAY_TEST_ROOT: base } = process.env;
  assert.ok(base, 'set P4KX_MSI_RELAY_TEST_ROOT to an existing scratch directory');
  const root = resolve(base);
  const task = await mkdtemp(join(root, 'activity-'));
  assert.equal(dirname(task), root, 'cleanup is confined to the requested scratch directory');
  context.after(() => rm(task, { recursive: true }));
  const installer = join(task, 'installer-check');
  const prepared = Date.now() - 10_000;
  const start = prepared + 100;
  const request = {
    digest: 'c'.repeat(64), prepared, parsed: {
      deadline_utc: iso(prepared + 120_000),
      observer_deadline_utc: iso(prepared + 60_000),
      script: 'check-msi.ps1',
      script_sha256: 'e'.repeat(64),
      tracking_sha256: 'f'.repeat(64),
      output_directory: 'outside-the-fixed-installer-directory',
    },
  };
  const baseReceipt = { schema: 1, mutation_authority: false };
  const boundReceipt = { ...baseReceipt, request_sha256: request.digest };
  const deadline_utc = request.parsed.deadline_utc;
  const parent = {
    ...boundReceipt, ...COMPLETION_UNPROVEN, mode: 'Lifecycle', pid: 4321, started_utc_ticks: ticks(start),
    tracking_sha256: request.parsed.tracking_sha256,
  };
  const diagnostic = {
    ...baseReceipt, ...IDENTITY, deadline_utc, worker_deadline_utc: iso(start + 60_000), budget_ms: 60_000,
  };
  const diagnosticStart = {
    ...diagnostic, ...COMPLETION_UNPROVEN, role: 'native-msi-diagnostic-start', process_arch: 'X64',
    parent_pid: parent.pid, worker_sha256: request.parsed.script_sha256, worker_script: request.parsed.script,
  };
  const handle = {
    schema: 1, role: 'native-msi-observer-handle', request_sha256: request.digest, pid: parent.pid,
    started_utc_ticks: parent.started_utc_ticks, executable: 'private-path',
  };
  const launch = {
    ...boundReceipt, role: 'native-msi-finish-supervisor-launch', supervisor_pid: 1234,
    supervisor_started_utc_ticks: ticks(start + 2000), cutoff_utc: iso(prepared + 115_000),
    collection_cutoff_utc: iso(prepared + 118_000),
  };

  async function raw(relative, data) {
    const path = join(installer, ...relative.split('/'));
    await mkdir(dirname(path), { recursive: true });
    await writeFile(path, data);
  }

  async function receipt(relative, value) {
    const bytes = JSON.stringify(value).replace(/("_?\w+_utc_ticks":)"([0-9]+)"/gu, '$1$2') + '\n';
    await raw(relative, bytes);
    return digest(bytes);
  }

  async function startReceipts(overrides = {}) {
    await receipt('observer/handle.json', handle);
    await receipt('observer/parent-start.json', { ...parent, role: 'native-msi-observer-parent-start' });
    await receipt('diagnostics/diagnostic-start.json', { ...diagnosticStart, ...overrides });
  }

  function event(sequence, id, parent, phase, status, extra = {}) {
    return {
      schema: 1, sequence, id, parent, phase, status, utc_ms: start + sequence, elapsed_ms: sequence,
      target: IDENTITY.target, process_arch: 'X64', ...extra,
    };
  }

  async function journal(events, suffix = Buffer.alloc(0)) {
    const bytes = Buffer.from(events.map((value) => JSON.stringify(value) + '\n').join(''));
    await raw('diagnostics/phase-journal.jsonl', Buffer.concat([bytes, suffix]));
  }

  return {
    task, installer, raw, receipt, startReceipts, event, journal, request, launch, parent, diagnostic,
    deadline_utc, start, baseReceipt, boundReceipt,
  };
}

test('recognizes the StartFinish prefix without a supervisor launch receipt', async (context) => {
  const fx = await fixture(context);
  const path = 'observer/same-step/launch-stdout.log';
  const base = {
    ...IDENTITY, schema: 1, role: 'native-msi-observer-progress', binding_unproven: true,
    ...COMPLETION_UNPROVEN, mutation_authority: false,
  };
  const phases = ['finishLaunchBinding', 'finishLaunchProcess', 'finishLaunchReceipt']
    .flatMap((stage) => ['begin', 'end'].map((status) => ({ stage, status })));
  const markers = phases.map((phase, index) => ({
    ...base, ...phase, observed_utc: iso(fx.start + index), request_sha256: index ? fx.request.digest : null,
  }));
  const lines = (values) => values.map((value) => '[P4KX-MSI-OBSERVER]' + JSON.stringify(value) + '\r\n').join('');
  assert.deepEqual(await readFinishLaunchActivity(fx.task, IDENTITY, fx.request), { status: 'missing' });
  await fx.raw(path, 'private runner path\r\n' + lines(markers.slice(0, 3)) + '[P4KX-MSI-OBSERVER]{');
  const launch = await readFinishLaunchActivity(fx.task, IDENTITY, fx.request);
  assert.deepEqual(launch, {
    status: 'observed', request_sha256: fx.request.digest, phases: 3, trailing_incomplete: true,
    last: { ...phases[2], observed_utc: markers[2].observed_utc },
  });
  assert.equal(await readLifecycleActivity(fx.task, IDENTITY, fx.request), null,
    'launcher progress supplies no original lifecycle or supervisor receipt');
  assert.doesNotMatch(JSON.stringify(launch), /private|tracking_sha256/u);
  await fx.raw(path, lines(markers));
  assert.equal((await readFinishLaunchActivity(fx.task, IDENTITY, fx.request)).phases, 6);
  for (const [invalid, expected] of [
    [{ target: 'aarch64-pc-windows-msvc' }, 'unbound'],
    [{ request_sha256: '1'.repeat(64) }, 'unbound'],
    [{ stage: 'finishSupervisorBinding' }, 'invalid'],
    [{ completed_success: true }, 'invalid'],
  ]) {
    await fx.raw(path, lines([markers[0], { ...markers[1], ...invalid }]));
    assert.deepEqual(await readFinishLaunchActivity(fx.task, IDENTITY, fx.request), { status: expected });
  }
  await fx.raw(path, 'x'.repeat(8193));
  assert.deepEqual(await readFinishLaunchActivity(fx.task, IDENTITY, fx.request), { status: 'bounded' });
});

test('reports the original nested active phase while ignoring an incomplete UTF-8 suffix', async (context) => {
  const fx = await fixture(context);
  await fx.startReceipts();
  const events = [
    fx.event(1, 1, 0, 'worker', 'begin'),
    fx.event(2, 2, 1, 'lifecycle/install', 'begin'),
    fx.event(3, 3, 2, 'msiexec/wait', 'begin'),
  ];
  await fx.journal(events, Buffer.from([0x7b, 0xe2, 0x82]));
  await fx.raw('install.log', 'Action start 10:11:25: InstallFinalize.\n');
  const activity = await readLifecycleActivity(fx.task, IDENTITY, fx.request);
  assert.deepEqual(activity.journal, {
    status: 'observed', process_arch: 'X64', events: 3, last_event: {
      sequence: 3, id: 3, parent: 2, phase: 'msiexec/wait', status: 'begin',
      utc_ms: fx.start + 3, elapsed_ms: 3,
    }, active: ['worker', 'lifecycle/install', 'msiexec/wait'],
    recent: events.map(({ schema, target, process_arch, ...event }) => event),
    terminal: null, trailing_incomplete: true,
  });
  assert.equal(activity.receipts.finish_result.status, 'missing', 'the journal does not imply a Finish receipt');
  assert.equal(activity.receipts.wait_result.status, 'missing', 'the journal does not imply a Wait return');
  assert.deepEqual(activity.engine.events, [{ event: 'action_start', clock: '10:11:25', action: 'InstallFinalize' }],
    'the bound active lifecycle phase selects the matching engine tail');
  assert.doesNotMatch(JSON.stringify(activity), /private-path|outside-the-fixed/u, 'raw receipt paths are private');
});

test('keeps repaired runtime checks observable in the bound journal', async (context) => {
  const fx = await fixture(context);
  await fx.startReceipts();
  await fx.journal([
    fx.event(1, 1, 0, 'worker', 'begin'),
    fx.event(2, 2, 1, 'lifecycle/repair', 'begin'),
    fx.event(3, 2, 1, 'lifecycle/repair', 'end'),
    fx.event(4, 3, 1, 'runtime/repaired', 'begin'),
    fx.event(5, 4, 3, 'runtime/repaired/inventory', 'begin'),
    fx.event(6, 4, 3, 'runtime/repaired/inventory', 'end'),
    fx.event(7, 5, 3, 'runtime/repaired/gui', 'begin'),
    fx.event(8, 6, 5, 'runtime/repaired/gui/launched', 'begin'),
    fx.event(9, 6, 5, 'runtime/repaired/gui/launched', 'end'),
  ]);
  const activity = await readLifecycleActivity(fx.task, IDENTITY, fx.request);
  assert.equal(activity.journal.status, 'observed');
  assert.deepEqual(activity.journal.active, ['worker', 'runtime/repaired', 'runtime/repaired/gui']);
  assert.equal(activity.journal.last_event.phase, 'runtime/repaired/gui/launched');
  assert.equal(activity.journal.last_event.parent, 5);
  assert.equal(activity.receipts.finish_result.status, 'missing');
});

test('relays only fixed rollback preparations without replacing the repair engine tail', async (context) => {
  const fx = await fixture(context);
  await fx.startReceipts();
  await fx.raw('repair.log', 'Action start 10:11:25: InstallValidate.\n');
  const repaired = [
    fx.event(1, 1, 0, 'worker', 'begin'),
    fx.event(2, 2, 1, 'lifecycle/repair', 'begin'),
    fx.event(3, 2, 1, 'lifecycle/repair', 'end'),
    fx.event(4, 3, 1, 'runtime/repaired', 'begin'),
    fx.event(5, 3, 1, 'runtime/repaired', 'end'),
  ];
  const hashes = fx.event(6, 4, 1, 'rollback-prepare/payload-hashes', 'begin');
  const probe = fx.event(8, 5, 1, 'rollback-prepare/probe-database', 'begin');
  const read = () => readLifecycleActivity(fx.task, IDENTITY, fx.request);

  await fx.journal([...repaired, hashes]);
  const pending = await read();
  assert.equal(pending.journal.status, 'observed');
  assert.deepEqual(pending.journal.active, ['worker', hashes.phase]);
  assert.equal(pending.journal.last_event.phase, hashes.phase);
  assert.equal(pending.journal.last_event.status, 'begin');

  const hashed = [...repaired, hashes, fx.event(7, 4, 1, hashes.phase, 'end')];
  await fx.journal([...hashed, probe, fx.event(9, 5, 1, probe.phase, 'error')]);
  const failure = await read();
  assert.equal(failure.journal.status, 'observed');
  assert.deepEqual(failure.journal.active, ['worker']);
  assert.equal(failure.journal.last_event.phase, probe.phase);
  assert.equal(failure.journal.last_event.status, 'error');
  assert.deepEqual(failure.engine.events, [{ event: 'action_start', clock: '10:11:25', action: 'InstallValidate' }]);

  await fx.journal([...hashed, { ...probe, phase: 'rollback-prepare/private-path' }]);
  assert.equal((await read()).journal.status, 'invalid');
});

test('relays only fixed runtime inventory checks under their own scope', async (context) => {
  const scopes = ['historical-upgrade', 'installed', 'repaired', 'rollback-restored', 'upgraded', 'native-replacement'];
  for (const scope of scopes) {
    await context.test(scope, async (nested) => {
      const fx = await fixture(nested);
      await fx.startReceipts();
      const worker = fx.event(1, 1, 0, 'worker', 'begin');
      const runtime = fx.event(2, 2, 1, `runtime/${scope}`, 'begin');
      const inventory = fx.event(3, 3, 2, `runtime/${scope}/inventory`, 'begin');
      const read = () => readLifecycleActivity(fx.task, IDENTITY, fx.request);
      for (const check of ['setup', 'runtime-dlls', 'distribution', 'binaries']) {
        const child = fx.event(4, 4, 3, `${inventory.phase}/${check}`, 'begin');
        await fx.journal([worker, runtime, inventory, child]);
        const opened = await read();
        assert.equal(opened.journal.status, 'observed');
        assert.equal(opened.journal.last_event.phase, child.phase);
        for (const status of ['end', 'error']) {
          await fx.journal([worker, runtime, inventory, child, fx.event(5, 4, 3, child.phase, status)]);
          const activity = await read();
          assert.equal(activity.journal.status, 'observed');
          assert.equal(activity.journal.last_event.parent, inventory.id);
          assert.equal(activity.journal.last_event.status, status);
        }
        await fx.journal([worker, runtime, { ...child, sequence: 3, parent: runtime.id }]);
        assert.equal((await read()).journal.status, 'invalid');
        const other = scope === 'installed' ? 'native-replacement' : 'installed';
        await fx.journal([worker, runtime, { ...inventory, phase: `runtime/${other}/inventory` }, child]);
        assert.equal((await read()).journal.status, 'invalid');
        await fx.journal([worker, runtime, inventory, { ...child, phase: `${inventory.phase}/private-path` }]);
        assert.equal((await read()).journal.status, 'invalid');
      }
    });
  }
});

test('relays fixed application details only under the matching runtime owners', async (context) => {
  const fx = await fixture(context);
  await fx.startReceipts();
  const worker = fx.event(1, 1, 0, 'worker', 'begin');
  const read = () => readLifecycleActivity(fx.task, IDENTITY, fx.request);
  for (const [scope, group, check, hasLaunch] of [
    ['rollback-restored', 'gui', 'process-wait', false],
    ['rollback-restored', 'gui', 'output-eof', false],
    ['repaired', 'cli', 'version', true],
    ['repaired', 'cli', 'help', true],
    ['repaired', 'cli', 'list', true],
    ['repaired', 'cli', 'extract', true],
    ['repaired', 'cli', 'convert', true],
    ['rollback-restored', 'mcp', 'help', true],
    ['rollback-restored', 'mcp', 'start', true],
    ...['initialize', 'initialized', 'list-tools', 'read-entry', 'write-receipt', 'close-input', 'shutdown']
      .map((phase) => ['rollback-restored', 'mcp', phase, false]),
  ]) {
    const runtime = fx.event(2, 2, 1, `runtime/${scope}`, 'begin');
    const owner = fx.event(3, 3, 2, `${runtime.phase}/${group}`, 'begin');
    const detail = fx.event(4, 4, 3, `${owner.phase}/${check}`, 'begin');
    const launch = fx.event(5, 5, 4, `${detail.phase}/launched`, 'begin');
    await fx.journal([worker, runtime, owner, detail, fx.event(5, 4, 3, detail.phase, 'error')]);
    assert.equal((await read()).journal.last_event.phase, detail.phase);
    assert.equal((await read()).journal.last_event.status, 'error');
    await fx.journal([worker, runtime, { ...detail, sequence: 3, id: 3, parent: runtime.id }]);
    assert.equal((await read()).journal.status, 'invalid');
    await fx.journal([worker, runtime, owner, detail, launch]);
    assert.equal((await read()).journal.status, hasLaunch ? 'observed' : 'invalid');
    await fx.journal([worker, runtime, owner, { ...detail, phase: `${runtime.phase}/inventory/${check}` }]);
    assert.equal((await read()).journal.status, 'invalid');
    if (hasLaunch) {
      await fx.journal([worker, runtime, owner, { ...launch, sequence: 4, parent: owner.id }]);
      assert.equal((await read()).journal.status, 'invalid');
    }
  }
});

test('distinguishes malformed, out-of-bound, inaccessible, and unbound journal inputs', async (context) => {
  const fx = await fixture(context);
  assert.equal(await readLifecycleActivity(fx.task, IDENTITY, fx.request), null, 'no original files means no activity');
  await fx.journal([fx.event(1, 1, 0, 'worker', 'begin')]);
  const read = () => readLifecycleActivity(fx.task, IDENTITY, fx.request);
  assert.equal((await read()).journal.status, 'unbound', 'without an original start, phase names are unbound');
  await fx.startReceipts({ parent_pid: 9999 });
  assert.equal((await read()).journal.status, 'unbound', 'a foreign parent cannot authenticate the original journal');
  await fx.startReceipts();
  assert.equal((await readLifecycleActivity(fx.task, IDENTITY, null)).journal.status, 'unbound', 'without the admitted request there are no bound names');
  assert.equal((await readLifecycleActivity(fx.task, IDENTITY, { ...fx.request, parsed: undefined })).journal.status,
    'unbound', 'a digest alone cannot bind diagnostic source and deadline');

  for (const bad of [
    fx.event(3, 2, 1, 'lifecycle/install', 'begin'),
    fx.event(2, 2, 0, 'lifecycle/install', 'begin'),
    fx.event(2, 1, 1, 'worker', 'begin'),
    fx.event(2, 2, 1, 'private/command-line', 'begin'),
    fx.event(2, 2, 1, 'lifecycle/install', 'begin', { process_arch: 'Arm64' }),
    fx.event(2, 2, 1, 'lifecycle/install', 'begin', { target: 'aarch64-pc-windows-msvc' }),
    fx.event(2, 2, 1, 'lifecycle/install', 'begin', { utc_ms: fx.start }),
    fx.event(2, 2, 1, 'lifecycle/install', 'begin', { elapsed_ms: 0 }),
    fx.event(2, 2, 1, 'lifecycle/install', 'begin', { utc_ms: Date.now() + 100_000 }),
    fx.event(2, 1, 1, 'worker', 'end'),
  ]) {
    await fx.journal([fx.event(1, 1, 0, 'worker', 'begin'), bad]);
    const { journal } = await read();
    assert.equal(journal.status, 'invalid', 'a bad complete event invalidates the combined observation');
    assert.deepEqual(journal.active, [], 'invalid records do not disclose names or partial progress');
  }

  await fx.journal([fx.event(1, 1, 0, 'worker', 'begin')], Buffer.from('\u0000\n'));
  assert.equal((await read()).journal.status, 'invalid', 'only an incomplete last line may be ignored');
  await fx.raw('diagnostics/phase-journal.jsonl', Buffer.alloc(1024 * 1024 + 1));
  assert.equal((await read()).journal.status, 'bounded', 'the file size is bounded before decoding');
  await fx.raw('diagnostics/phase-journal.jsonl', Buffer.alloc(1024, 0x20));
  assert.equal((await read()).journal.status, 'bounded', 'the incomplete event is bounded too');

  const inspectParent = join(fx.installer, 'diagnostics');
  await rm(join(inspectParent, 'phase-journal.jsonl'));
  await mkdir(join(inspectParent, 'phase-journal.jsonl'));
  assert.equal((await read()).journal.status, 'invalid', 'a directory is not an original journal');
  await rmdir(join(inspectParent, 'phase-journal.jsonl'));
  await rm(join(inspectParent, 'diagnostic-start.json'));
  await rmdir(inspectParent);
  await symlink(inspectParent, inspectParent, 'junction');
  assert.equal((await read()).journal.status, 'unreadable', 'an unresolvable cycle is distinguishable from a missing file');
});

test('retains the original worker error even when it leaves active descendants', async (context) => {
  const fx = await fixture(context);
  await fx.startReceipts();
  await fx.journal([
    fx.event(1, 1, 0, 'worker', 'begin'),
    fx.event(2, 2, 1, 'final-cleanup', 'begin'),
    fx.event(3, 3, 2, 'restore/baseline', 'begin'),
    fx.event(4, 2, 1, 'final-cleanup', 'error'),
    fx.event(5, 1, 0, 'worker', 'error'),
  ]);
  const { journal } = await readLifecycleActivity(fx.task, IDENTITY, fx.request);
  assert.equal(journal.terminal, 'error', 'the original outer error is terminal for the worker');
  assert.deepEqual(journal.active, ['restore/baseline'], 'an unclosed original cleanup scope remains visible');
});

test('validates older events but publishes only the last 32 projected events', async (context) => {
  const fx = await fixture(context);
  await fx.startReceipts();
  const events = [fx.event(1, 1, 0, 'worker', 'begin')];
  for (let id = 2; id <= 28; id++) {
    events.push(fx.event(events.length + 1, id, 1, 'restore/baseline', 'begin'));
    events.push(fx.event(events.length + 1, id, 1, 'restore/baseline', 'end'));
  }
  await fx.journal(events);
  const result = await readLifecycleActivity(fx.task, IDENTITY, fx.request);
  assert.equal(result.journal.events, 55, 'all complete records are counted and validated');
  assert.equal(result.journal.recent.length, 32, 'the wire includes at most 32 recent markers');
  assert.equal(result.journal.recent[0].sequence, 24, 'recent markers are ordered');
  assert.deepEqual(result.journal.recent.at(-1), result.journal.last_event, 'last event is a member of retained history');
  assert.ok(Buffer.byteLength(JSON.stringify(result)) < 16 * 1024, 'the bounded history fits a relay artifact');
});

test('distinguishes the native diagnostic return, supervisor receipt and the later Wait digest', async (context) => {
  const fx = await fixture(context);
  await fx.startReceipts();
  const launchDigest = await fx.receipt('observer/finish-supervision/launch.json', fx.launch);
  const worker = {
    started: true, exited: true, timed_out: false, pid: 2345, exit_code: 3, signal_contract: 'direct-process-only',
    arguments: ['private-argument'],
  };
  await fx.receipt('diagnostics/diagnostic-result.json', {
    ...fx.diagnostic, ...COMPLETION_UNPROVEN, role: 'native-msi-diagnostic-result', elapsed_ms: 3444, worker,
    journal_invalid: false, worker_result_returned: true,
  });
  const result = {
    ...fx.boundReceipt, role: 'native-msi-finish-supervisor-result',
    supervisor_pid: fx.launch.supervisor_pid, supervisor_started_utc_ticks: fx.launch.supervisor_started_utc_ticks,
    caller_result_sha256: null, caller_pid: 3456, caller_exited: true,
    caller_exit_code: 1, timed_out: false, observed_exit_utc: iso(fx.start + 4000), stderr: 'private-stderr',
  };
  const finishDigest = await fx.receipt('observer/finish-supervision/result.json', result);
  const read = () => readLifecycleActivity(fx.task, IDENTITY, fx.request);
  const pending = await read();
  assert.equal(pending.receipts.finish_result.status, 'observed', 'the producer can write independently of Wait');
  assert.equal(pending.receipts.wait_result.status, 'missing', 'the producer receipt alone provides no Wait evidence');
  assert.equal(pending.receipts.finish_result.caller_exit_code, 1, 'failed caller outcome is retained as a scalar');
  assert.equal(pending.receipts.diagnostic_result.worker.pid, worker.pid, 'owned worker PID is read from the original return');
  assert.equal(pending.receipts.diagnostic_result.reported_success, false, 'failure does not invent success');
  assert.doesNotMatch(JSON.stringify(pending), /private-argument|private-stderr/u, 'raw command data is private');

  const wait = {
    ...fx.boundReceipt, role: 'native-msi-finish-receipt-wait',
    supervisor_pid: fx.launch.supervisor_pid, supervisor_started_utc_ticks: fx.launch.supervisor_started_utc_ticks,
    launch_sha256: launchDigest, result_sha256: finishDigest,
    deadline_utc: fx.launch.collection_cutoff_utc, observed_utc: iso(fx.start + 5000),
  };
  await fx.receipt('observer/finish-supervision/wait-result.json', wait);
  assert.equal((await read()).receipts.wait_result.result_digest_matches, true, 'Wait saw the exact producer receipt digest');

  await fx.receipt('observer/finish-supervision/wait-result.json', { ...wait, result_sha256: null });
  assert.equal((await read()).receipts.wait_result.result_seen, false, 'a persisted Wait miss is explicit');

  const reusedTicks = (BigInt(result.supervisor_started_utc_ticks) + 1n).toString();
  await fx.receipt('observer/finish-supervision/result.json', { ...result, supervisor_started_utc_ticks: reusedTicks });
  assert.equal((await read()).receipts.finish_result.status, 'unbound', 'one .NET tick of mismatch is detected losslessly');
  await fx.receipt('observer/finish-supervision/launch.json', { ...fx.launch, cutoff_utc: 'not-a-date' });
  assert.equal((await read()).receipts.finish_launch.status, 'invalid', 'malformed cutoff is a status, never an exception');
  await fx.raw('observer/finish-supervision/launch.json', '{"extra":' + '['.repeat(7000) + '0' + ']'.repeat(7000) + '}');
  assert.equal((await read()).receipts.finish_launch.status, 'invalid', 'deeply nested receipt bytes cannot interrupt the relay');
});

test('rejects redirected fixed paths and foreign result identity', async (context) => {
  const fx = await fixture(context);
  await fx.receipt('observer/observer-result.json', {
    ...fx.boundReceipt, ...IDENTITY, ...COMPLETION_UNPROVEN, attempt: '3', mode: 'Lifecycle',
    role: 'native-msi-observer-result', control_passed: false,
  });
  const outside = join(fx.task, 'different-diagnostics');
  await mkdir(outside);
  await writeFile(join(outside, 'phase-journal.jsonl'), 'private-external-data');
  await symlink(outside, join(fx.installer, 'diagnostics'), 'junction');
  const activity = await readLifecycleActivity(fx.task, IDENTITY, fx.request);
  assert.equal(activity.receipts.observer_result.status, 'unbound', 'another attempt has no authority for this run');
  assert.equal(activity.journal.status, 'invalid', 'a redirected original path is rejected before reading bytes');
  assert.doesNotMatch(JSON.stringify(activity), /private-external-data/u, 'the projection contains no raw journal bytes');
});

test('keeps the original MSI client identity and distinguishes its timeout cleanup from an exit', async (context) => {
  const fx = await fixture(context);
  const client = { pid: 4268, started_utc_ms: fx.start, exit_code: null };
  await fx.startReceipts();
  const prior = [
    fx.event(1, 1, 0, 'worker', 'begin'),
    fx.event(2, 2, 1, 'lifecycle/install', 'begin'),
    fx.event(3, 3, 2, 'msiexec/wait', 'begin', { native_client: client }),
  ];
  await fx.journal(prior);
  assert.deepEqual((await readLifecycleActivity(fx.task, IDENTITY, fx.request)).journal.last_event.native_client, client);
  await fx.journal([...prior,
    fx.event(4, 4, 3, 'msiexec/terminate', 'begin'),
    fx.event(5, 4, 3, 'msiexec/terminate', 'end'),
    fx.event(6, 3, 2, 'msiexec/wait', 'error', { native_client: client }),
  ]);
  const timeout = (await readLifecycleActivity(fx.task, IDENTITY, fx.request)).journal;
  assert.equal(timeout.status, 'observed');
  assert.equal(timeout.recent.at(-2).phase, 'msiexec/terminate');
  assert.equal(timeout.last_event.native_client.exit_code, null);
  const exited = { ...client, exit_code: 1603 };
  await fx.journal([...prior, fx.event(4, 3, 2, 'msiexec/wait', 'end', { native_client: exited })]);
  assert.deepEqual((await readLifecycleActivity(fx.task, IDENTITY, fx.request)).journal.last_event.native_client, exited);
  for (const foreign of [
    { ...exited, pid: client.pid + 1 },
    { ...exited, started_utc_ms: client.started_utc_ms + 1 },
    { ...exited, exit_code: 0x80000000 },
    { ...client, extra: 'private' },
  ]) {
    await fx.journal([...prior, fx.event(4, 3, 2, 'msiexec/wait', 'end', { native_client: foreign })]);
    assert.equal((await readLifecycleActivity(fx.task, IDENTITY, fx.request)).journal.status, 'invalid');
  }
  await fx.journal([...prior, fx.event(4, 3, 2, 'msiexec/wait', 'error', { native_client: exited })]);
  assert.equal((await readLifecycleActivity(fx.task, IDENTITY, fx.request)).journal.status, 'invalid');
});

async function assertCommandObservation(context, path, image) {
  const fx = await fixture(context);
  const scope = 'runtime/historical-upgrade';
  const command = `${scope}/${path}`;
  const wait = `${command}/process-wait`;
  const client = { pid: 43210, started_utc_ms: fx.start, exit_code: null };
  const phases = ['worker', scope, `${scope}/${path.split('/')[0]}`, command].map((phase, i) => fx.event(i + 1, i + 1, i, phase, 'begin'));
  const launch = fx.event(5, 5, 4, `${command}/launched`, 'begin');
  phases.push(launch, { ...launch, sequence: 6, status: 'end' });
  await fx.startReceipts();
  let sampled = null;
  const read = async (tail) => {
    await fx.journal([...phases, ...tail]);
    sampled = null;
    return readLifecycleActivity(fx.task, IDENTITY, fx.request, (active, image) => { sampled = { active, image }; return null; });
  };
  const begin = fx.event(7, 6, 4, wait, 'begin', { native_client: client });
  const end = fx.event(8, 6, 4, wait, 'end', { native_client: { ...client, exit_code: 0 } });
  assert.equal((await read([begin])).journal.status, 'observed');
  assert.deepEqual(sampled, { active: client, image });
  const stages = ['output-eof'];
  if (path === 'cli/convert') stages.push('xml-validate');
  else assert.equal((await read([fx.event(7, 6, 4, `${command}/xml-validate`, 'begin')])).journal.status, 'invalid');
  for (const stage of stages) {
    assert.equal((await read([begin, end, fx.event(9, 7, 4, `${command}/${stage}`, 'begin')])).journal.status, 'observed');
    assert.equal(sampled, null);
  }
  assert.equal((await read([begin, { ...end, status: 'error', native_client: client }])).journal.status, 'observed');
  for (const invalid of [
    [fx.event(7, 6, 4, wait, 'begin')], [{ ...begin, native_client: { ...client, started_utc_ms: null } }],
    [{ ...begin, phase: `${command}/output-eof` }], [{ ...begin, phase: `${scope}/mcp/start/process-wait` }],
    [begin, { ...end, native_client: client }], [begin, { ...end, native_client: { ...end.native_client, pid: client.pid + 1 } }],
  ]) {
    assert.equal((await read(invalid)).journal.status, 'invalid');
    assert.equal(sampled, null);
  }
}

for (const path of ['cli/version', 'cli/help', 'cli/list', 'cli/extract', 'cli/convert', 'mcp/help']) {
  test(`samples the installed ${path} child only while its exact process wait is open`, async (context) => {
    await assertCommandObservation(context, path, path === 'mcp/help' ? 'p4kx-mcp.exe' : 'p4kx.exe');
  });
}

test('samples only a bound, still active native client with a verified start time', async (context) => {
  const fx = await fixture(context);
  const client = { pid: 43210, started_utc_ms: fx.start, exit_code: null };
  const phases = [
    fx.event(1, 1, 0, 'worker', 'begin'),
    fx.event(2, 2, 1, 'lifecycle/rollback', 'begin'),
  ];
  const waiting = (native_client) => fx.event(3, 3, 2, 'msiexec/wait', 'begin', { native_client });
  const calls = [];
  let time = 0;
  const sample = createNativeClientSampler((input) => {
    calls.push(input);
    return new Promise(() => {});
  }, () => time);
  const read = () => readLifecycleActivity(fx.task, IDENTITY, fx.request, sample);

  await fx.journal([...phases, waiting(client)]);
  assert.equal((await read()).native_client_sample, null);
  await fx.startReceipts();
  await fx.journal([...phases, waiting({ ...client, started_utc_ms: null })]);
  assert.equal((await read()).native_client_sample, null);
  assert.deepEqual(calls, [], 'an unbound journal or unknown process start must not open a process');

  await fx.journal([...phases, waiting(client)]);
  const active = await read();
  assert.equal(active.native_client_sample, null, 'the first pending query must not delay the phase evidence');
  assert.equal(active.journal.last_event.phase, 'msiexec/wait');
  const bound = { pid: client.pid, started_utc_ms: client.started_utc_ms };
  assert.deepEqual(calls, [bound], 'the process observation uses the original exact pair');

  time = 2_500;
  const timedOut = await read();
  assert.deepEqual(timedOut.native_client_sample, { ...bound, state: 'timed-out', cpu_ms: null });
  assert.equal(timedOut.journal.last_event.phase, 'msiexec/wait', 'a stuck probe cannot discard bound journal data');

  await fx.journal([...phases, waiting(client),
    fx.event(4, 3, 2, 'msiexec/wait', 'end', { native_client: { ...client, exit_code: 1603 } }),
  ]);
  assert.equal((await read()).native_client_sample, null, 'an inactive process cannot inherit a cached liveness sample');
  assert.deepEqual(calls, [bound]);
});
