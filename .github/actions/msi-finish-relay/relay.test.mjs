// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { access, mkdir, mkdtemp, open, readFile, rm, rmdir, unlink, writeFile } from 'node:fs/promises';
import { basename, dirname, join, resolve } from 'node:path';
import process from 'node:process';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

import { relayFinishStamps } from './relay.mjs';

const identity = {
  revision: 'a'.repeat(40),
  run: '46449576582',
  attempt: '2',
  target: 'x86_64-pc-windows-msvc',
};
const execFileAsync = promisify(execFile);
const stages = [
  ['launch', 'enter'], ['launch', 'return'], ['binding', 'return'], ['sample', 'enter'],
  ['sample', 'error'], ['wait', 'enter'], ['wait', 'return'], ['collect', 'enter'],
  ['collect', 'return'],
];

async function fixture(context, milliseconds = 5_000) {
  const { P4KX_MSI_RELAY_TEST_ROOT: base } = process.env;
  assert.ok(base, 'set P4KX_MSI_RELAY_TEST_ROOT to an existing scratch directory');
  const root = resolve(base);
  const task = await mkdtemp(join(root, 'relay-'));
  assert.equal(dirname(task), root, 'cleanup is confined to the requested scratch directory');
  context.after(() => rm(task, { recursive: true }));
  const observer = join(task, 'installer-check', 'observer');
  const inbox = join(observer, 'finish-stamps');
  const launchDirectory = join(observer, 'finish-supervision');
  await mkdir(inbox, { recursive: true });
  await mkdir(launchDirectory);
  await mkdir(join(task, 'finish-relay'));

  const preparedAt = new Date();
  const deadline = new Date(preparedAt.getTime() + milliseconds).toISOString();
  const request = {
    ...identity,
    schema: 1,
    role: 'native-msi-observer-request',
    mode: 'Lifecycle',
    deadline_utc: deadline,
    prepared_at_utc: preparedAt.toISOString(),
    mutation_authority: false,
  };
  const requestBytes = JSON.stringify(request);
  const requestDigest = createHash('sha256').update(requestBytes).digest('hex');
  await writeFile(join(observer, 'request.json'), requestBytes);
  const launch = {
    schema: 1,
    role: 'native-msi-finish-supervisor-launch',
    request_sha256: requestDigest,
    collection_cutoff_utc: deadline,
    mutation_authority: false,
  };
  const launchBytes = JSON.stringify(launch);
  const launchPath = join(launchDirectory, 'launch.json');
  const launchDigest = createHash('sha256').update(launchBytes).digest('hex');
  await writeFile(launchPath, launchBytes);

  function stamp(sequence, overrides = {}) {
    const [stage, status] = stages[sequence - 1];
    return {
      schema: 1,
      role: 'native-msi-finish-stamp',
      ...identity,
      request_sha256: requestDigest,
      sequence,
      stage,
      status,
      at_utc: new Date().toISOString(),
      launch_sha256: sequence < 3 ? null : launchDigest,
      collection_cutoff_utc: sequence < 3 ? null : deadline,
      ...overrides,
    };
  }

  function writeStamp(sequence, overrides) {
    const filename = `${String(sequence).padStart(2, '0')}.json`;
    return writeFile(join(inbox, filename), JSON.stringify(stamp(sequence, overrides)));
  }

  return { task, identity, deadline, launchPath, preparedAt, requestDigest, writeStamp, pollMilliseconds: 5 };
}

test('publishes each original phase as a small immutable artifact', async (context) => {
  const source = await fixture(context);
  for (const [index] of stages.entries()) await source.writeStamp(index + 1);
  const uploaded = new Map();
  const results = await relayFinishStamps({
    ...source,
    upload: async (name, paths, root, options) => {
      assert.equal(paths.length, 1);
      assert.equal(dirname(paths[0]), root);
      assert.equal(basename(paths[0]), name);
      assert.deepEqual(options, { retentionDays: 30, skipArchive: true });
      assert.ok(!uploaded.has(name));
      uploaded.set(name, JSON.parse(await readFile(paths[0], 'utf8')));
    },
  });
  assert.equal(uploaded.size, 9);
  assert.ok(results.every((result) => result.uploaded));
  assert.equal(uploaded.get('windows-msi-finish-relay-46449576582-2-x86_64-pc-windows-msvc-05.json').status, 'error');
});

test('publishes the stalled launch boundary without relying on the activity publisher', async (context) => {
  const source = await fixture(context, 500);
  await unlink(source.launchPath);
  await source.writeStamp(1);
  await source.writeStamp(2, { attempt: '1' });
  const uploaded = new Map();
  const launch = Promise.withResolvers();
  let launchReadStarted = false;
  let launchReadReleased = false;
  let observationDuringRead = false;
  const guard = setTimeout(() => {
    launchReadReleased = true;
    launch.resolve(null);
  }, 300);
  context.after(() => clearTimeout(guard));
  const results = await relayFinishStamps({
    ...source,
    readLaunch: () => {
      launchReadStarted = true;
      return launch.promise;
    },
    launchObservationMilliseconds: 60,
    upload: async (name, paths) => {
      uploaded.set(name, JSON.parse(await readFile(paths[0], 'utf8')));
      if (name.endsWith('-launch-observation.json')) {
        observationDuringRead = launchReadStarted && !launchReadReleased;
        launchReadReleased = true;
        clearTimeout(guard);
        launch.resolve(null);
      }
    },
  });
  assert.ok(observationDuringRead, 'a pending launch receipt read must not defer the observation');
  const pending = uploaded.get('windows-msi-finish-relay-46449576582-2-x86_64-pc-windows-msvc-launch-observation.json');
  assert.ok(pending, 'the original Finish worker must report a missing return without any further stamp');
  assert.equal(pending.role, 'native-msi-finish-launch-observation');
  assert.equal(pending.request_sha256, source.requestDigest);
  assert.equal(pending.launch_return_observed, false);
  assert.equal(pending.native_completion_unproven, true);
  assert.equal(pending.mutation_authority, false);
  assert.ok(Date.parse(pending.observed_utc) - Date.parse(pending.launch_enter_utc) >= 60);
  assert.deepEqual(results, [{ sequence: 1, uploaded: true }, { observation: 'launch', uploaded: true }]);
});

test('the exact launch return suppresses the delayed observation', async (context) => {
  const source = await fixture(context);
  for (const [index] of stages.entries()) await source.writeStamp(index + 1);
  const results = await relayFinishStamps({
    ...source,
    launchObservationMilliseconds: 50,
    upload: async () => {},
  });
  assert.deepEqual(results, stages.map((_, index) => ({ sequence: index + 1, uploaded: true })));
});
test('retains the local return observation when its own artifact upload fails', async (context) => {
  const source = await fixture(context, 500);
  await source.writeStamp(1);
  await source.writeStamp(2);
  let observation;
  const results = await relayFinishStamps({
    ...source,
    launchObservationMilliseconds: 60,
    upload: async (name, paths) => {
      if (name.endsWith('-02.json')) throw new Error('injected return upload failure');
      if (name.endsWith('-launch-observation.json')) observation = JSON.parse(await readFile(paths[0], 'utf8'));
    },
  });
  assert.equal(observation.launch_return_observed, true);
  assert.equal(observation.native_completion_unproven, true);
  assert.deepEqual(results, [
    { sequence: 1, uploaded: true }, { observation: 'launch', uploaded: true }, { sequence: 2, uploaded: false },
  ]);
});
test('validates both original bindings and carries later evidence past missing and invalid stamps', async (context) => {
  const source = await fixture(context);
  await source.writeStamp(1);
  await source.writeStamp(2, { attempt: '1' });
  await source.writeStamp(3, { unexpected: 'fixture private value' });
  await source.writeStamp(4, { launch_sha256: 'b'.repeat(64) });
  await source.writeStamp(5);
  await source.writeStamp(6, { status: 'unwind' });
  await source.writeStamp(7, { request_sha256: 'b'.repeat(64) });
  await source.writeStamp(8, { at_utc: '2026-01-01T00:00:00.000Z' });
  await source.writeStamp(9, { stage: 'collect' });

  const results = await relayFinishStamps({ ...source, upload: async () => {} });
  assert.deepEqual(results, [1, 5, 9].map((sequence) => ({ sequence, uploaded: true })));
});

test('rejects a foreign original launch for bound stamps while retaining the earlier phases', async (context) => {
  const source = await fixture(context, 300);
  const launch = JSON.parse(await readFile(source.launchPath, 'utf8'));
  launch.request_sha256 = 'b'.repeat(64);
  const changed = JSON.stringify(launch);
  await writeFile(source.launchPath, changed);
  await source.writeStamp(1);
  await source.writeStamp(3, { launch_sha256: createHash('sha256').update(changed).digest('hex') });
  await source.writeStamp(9);
  const results = await relayFinishStamps({ ...source, upload: async () => {} });
  assert.deepEqual(results, [{ sequence: 1, uploaded: true }]);
});

test('one upload rejection does not affect another phase', async (context) => {
  const source = await fixture(context);
  await source.writeStamp(1);
  await source.writeStamp(9);
  const results = await relayFinishStamps({
    ...source,
    upload: async (name) => {
      if (name.endsWith('-01.json')) throw new Error('fixture failure');
    },
  });
  assert.deepEqual(results, [{ sequence: 1, uploaded: false }, { sequence: 9, uploaded: true }]);
});

test('retains a phase after a transient artifact upload failure', async (context) => {
  const source = await fixture(context);
  await source.writeStamp(1);
  await source.writeStamp(9);
  const attempts = [];
  const results = await relayFinishStamps({
    ...source,
    upload: async (name, paths) => {
      if (!name.endsWith('-01.json')) return;
      attempts.push({ name, wire: await readFile(paths[0], 'utf8') });
      if (attempts.length === 1) throw new Error('injected transient upload failure');
    },
  });
  assert.equal(attempts.length, 2);
  assert.deepEqual(attempts[1], attempts[0], 'the retry transfers the same immutable bytes and name');
  assert.deepEqual(results, [{ sequence: 1, uploaded: true }, { sequence: 9, uploaded: true }]);
});
test('recovers transient reads of the original request, launch and stamp independently', async (context) => {
  const source = await fixture(context);
  for (const [index] of stages.entries()) await source.writeStamp(index + 1);
  const transient = new Map([['request.json', 'EACCES'], ['launch.json', 'EPERM'], ['01.json', 'EBUSY']]);
  const recovered = [];
  const result = await relayFinishStamps({
    ...source,
    openFile: (path, flags) => {
      const name = basename(path);
      if (transient.has(name)) {
        const code = transient.get(name);
        transient.delete(name);
        throw Object.assign(new Error('injected transient read failure'), { code });
      }
      recovered.push(name);
      return open(path, flags);
    },
    upload: async () => {},
  });
  assert.equal(transient.size, 0);
  assert.ok(recovered.indexOf('02.json') < recovered.indexOf('01.json'),
    'an independent stamp continued while the first was unreadable');
  assert.deepEqual(result.sort((first, second) => first.sequence - second.sequence),
    stages.map((_, index) => ({ sequence: index + 1, uploaded: true })));
});

test('does not retry a definitive failure reading the original request', async (context) => {
  const source = await fixture(context);
  const failure = Object.assign(new Error('injected definitive read failure'), { code: 'EIO' });
  let calls = 0;
  await assert.rejects(relayFinishStamps({
    ...source,
    openFile: () => { calls++; throw failure; },
    upload: async () => assert.fail('an unreadable original request cannot admit a stamp'),
  }), failure);
  assert.equal(calls, 1);
});

test('deadline stops the owned relay even with an unfinished upload', async (context) => {
  const source = await fixture(context, 1_500);
  await source.writeStamp(1);
  await source.writeStamp(9);
  const program = `
    import { relayFinishStamps, runWithinDeadline } from ${JSON.stringify(import.meta.resolve('./relay.mjs'))};
    const source = JSON.parse(process.argv[1]);
    await runWithinDeadline(source.deadline, (shortenDeadline) => relayFinishStamps({
      ...source,
      shortenDeadline,
      upload: async () => {
        console.log('upload-entered');
        await new Promise(() => setInterval(() => {}, 1_000));
      },
    }));
    process.exitCode = 12;
  `;
  await assert.rejects(
    execFileAsync(
      process.execPath,
      ['--input-type=module', '-e', program, JSON.stringify(source)],
      { timeout: 5_000, windowsHide: true },
    ),
    (error) => error.code === 124 && /upload-entered/u.test(error.stdout),
  );
});

test('accepts phase stamps written by the PowerShell workflow helper', async (context) => {
  const source = await fixture(context, 10_000);
  const script = join(source.task, 'write-fixture-stamps.ps1');
  const writer = fileURLToPath(new URL('../../scripts/msi-observer-finish-stamps.ps1', import.meta.url));
  await writeFile(script, [
    'param($Writer,$Observer)',
    '$ErrorActionPreference = "Stop"',
    '. $Writer',
    '$stamps = Open-P4kxMsiFinishStamps $Observer',
    'if ($null -eq $stamps) { throw "No original stamp context" }',
    'Write-P4kxMsiFinishStamp $stamps 1 launch enter',
    '$launch = Join-Path $Observer "finish-supervision/launch.json"',
    '$stamps.launch_sha256 = Get-P4kxDetachedReceiptDigest $launch',
    '$stamps.collection_cutoff_utc = (Read-P4kxDetachedReceipt $launch).collection_cutoff_utc',
    'Write-P4kxMsiFinishStamp $stamps 9 collect return',
  ].join('\n'));
  await execFileAsync('pwsh', [
    '-NoProfile', '-NonInteractive', '-File', script, writer,
    join(source.task, 'installer-check', 'observer'),
  ], {
    timeout: 5_000,
    windowsHide: true,
    env: {
      ...process.env,
      GITHUB_SHA: source.identity.revision,
      GITHUB_RUN_ID: source.identity.run,
      GITHUB_RUN_ATTEMPT: source.identity.attempt,
      P4KX_TARGET: source.identity.target,
    },
  });
  const results = await relayFinishStamps({ ...source, upload: async () => {} });
  assert.deepEqual(results, [1, 9].map((sequence) => ({ sequence, uploaded: true })));
});

test('publishes only original bound progress from the owned Wait worker', async (context) => {
  const source = await fixture(context, 10_000);
  await delay(10);
  await source.writeStamp(6);
  const script = join(source.task, 'write-fixture-worker-progress.ps1');
  const writer = fileURLToPath(new URL('../../scripts/msi-observer-progress.ps1', import.meta.url));
  const detached = fileURLToPath(new URL('../../scripts/msi-detached-control.ps1', import.meta.url));
  await writeFile(script, [
    'param($Writer,$Detached,$Launch)',
    '$ErrorActionPreference = "Stop"',
    '. $Detached',
    '. $Writer',
    '$requestDigest = (Read-P4kxDetachedReceipt $Launch).request_sha256',
    '$launchDigest = Get-P4kxDetachedReceiptDigest $Launch',
    '$binding = @{Directory=(Split-Path -Parent $Launch);RequestDigest=$requestDigest;FileOnly=$true}',
    'Write-P4kxMsiObserverProgress finishWaitBinding begin @binding -LaunchDigest $launchDigest',
    'Write-P4kxMsiObserverProgress finishWaitPoll end @binding -LaunchDigest ("b"*64)',
    'Write-P4kxMsiObserverProgress finishWaitDigest begin @binding',
    'Write-P4kxMsiObserverProgress finishWaitReceipt end @binding -LaunchDigest $launchDigest',
    'Write-P4kxMsiObserverProgress finishWaitPoll begin @binding -LaunchDigest $launchDigest',
  ].join('\n'));
  await execFileAsync('pwsh', [
    '-NoProfile', '-NonInteractive', '-File', script, writer, detached, source.launchPath,
  ], {
    timeout: 5_000,
    windowsHide: true,
    env: {
      ...process.env,
      GITHUB_SHA: source.identity.revision,
      GITHUB_RUN_ID: source.identity.run,
      GITHUB_RUN_ATTEMPT: source.identity.attempt,
      P4KX_TARGET: source.identity.target,
    },
  });
  const directory = dirname(source.launchPath);
  const forgedPath = join(directory, 'finishWaitReceipt-end.json');
  const forged = JSON.parse(await readFile(forgedPath, 'utf8'));
  await writeFile(forgedPath, JSON.stringify({ ...forged, completed_success: true }));
  const stalePath = join(directory, 'finishWaitPoll-begin.json');
  const stale = JSON.parse(await readFile(stalePath, 'utf8'));
  const staleTime = new Date(Date.parse(source.deadline) - 10_000).toISOString();
  await writeFile(stalePath, JSON.stringify({ ...stale, observed_utc: staleTime }));
  await source.writeStamp(7);
  await delay(10);
  await writeFile(join(directory, 'finishWaitDigest-end.json'), JSON.stringify({
    ...forged, stage: 'finishWaitDigest', observed_utc: new Date().toISOString(),
  }));
  await source.writeStamp(9);
  const worker = new Map();
  const results = await relayFinishStamps({
    ...source,
    upload: async (name, paths) => {
      if (name.includes('-worker-')) worker.set(name, JSON.parse(await readFile(paths[0], 'utf8')));
    },
  });
  assert.deepEqual(results, [
    { sequence: 6, uploaded: true },
    { sequence: 7, uploaded: true },
    { sequence: 9, uploaded: true },
    { stage: 'finishWaitBinding', status: 'begin', uploaded: true },
  ]);
  const name = 'windows-msi-finish-relay-46449576582-2-x86_64-pc-windows-msvc-worker-finishWaitBinding-begin.json';
  assert.equal(worker.size, 1);
  const receipt = worker.get(name);
  assert.equal(receipt.native_completion_unproven, true);
  assert.equal(receipt.mutation_authority, false);
  assert.equal(receipt.launch_sha256, createHash('sha256').update(await readFile(source.launchPath)).digest('hex'));
});

test('relays the original PowerShell supervisor before the Wait caller enters', async (context) => {
  const source = await fixture(context, 10_000);
  await unlink(source.launchPath);
  const script = join(source.task, 'write-fixture-supervisor-progress.ps1');
  const writer = fileURLToPath(new URL('../../scripts/msi-observer-progress.ps1', import.meta.url));
  const detached = fileURLToPath(new URL('../../scripts/msi-detached-control.ps1', import.meta.url));
  await writeFile(script, [
    'param($Writer,$Detached,$Launch,$RequestDigest,$Cutoff)',
    '$ErrorActionPreference = "Stop"',
    '. $Detached',
    '. $Writer',
    '$self = [Diagnostics.Process]::GetCurrentProcess()',
    'try { $started = $self.StartTime.ToUniversalTime().Ticks } finally { $self.Dispose() }',
    '$binding = @{Directory=(Split-Path -Parent $Launch);RequestDigest=$RequestDigest;SupervisorStartedUtcTicks=$started;FileOnly=$true}',
    'Write-P4kxMsiObserverProgress finishSupervisorBinding begin @binding',
    'if ([IO.File]::Exists($Launch)) { throw "The binding marker did not precede the launch receipt." }',
    'Write-P4kxDetachedReceipt $Launch @{schema=1;role="native-msi-finish-supervisor-launch";request_sha256=$RequestDigest;',
    '    supervisor_pid=$PID;supervisor_started_utc_ticks=$started;collection_cutoff_utc=$Cutoff;mutation_authority=$false}',
    'Write-P4kxMsiObserverProgress finishSupervisorBinding end @binding',
    'Write-P4kxMsiObserverProgress finishSupervisorCaller begin @binding',
    'Write-P4kxMsiObserverProgress finishSupervisorCaller end @binding',
    'Write-P4kxMsiObserverProgress finishSupervisorReceipt begin @binding',
    'Write-P4kxMsiObserverProgress finishSupervisorReceipt end @binding',
  ].join('\n'));
  await execFileAsync('pwsh', [
    '-NoProfile', '-NonInteractive', '-File', script, writer, detached, source.launchPath,
    source.requestDigest, source.deadline,
  ], {
    timeout: 5_000,
    windowsHide: true,
    env: {
      ...process.env,
      GITHUB_SHA: source.identity.revision,
      GITHUB_RUN_ID: source.identity.run,
      GITHUB_RUN_ATTEMPT: source.identity.attempt,
      P4KX_TARGET: source.identity.target,
    },
  });
  const launchDigest = createHash('sha256').update(await readFile(source.launchPath)).digest('hex');
  await source.writeStamp(9, { launch_sha256: launchDigest });
  const progress = new Map();
  const results = await relayFinishStamps({
    ...source,
    upload: async (name, paths) => {
      if (name.includes('-supervisor-')) {
        const receipt = JSON.parse(await readFile(paths[0], 'utf8'));
        progress.set(`${receipt.stage}-${receipt.status}`, receipt);
      }
    },
  });
  assert.equal(results.length, 7);
  assert.equal(progress.size, 6);
  assert.ok(results.every((result) => result.uploaded));
  for (const [phase, receipt] of progress) {
    const original = JSON.parse(await readFile(join(dirname(source.launchPath), `${phase}.json`), 'utf8'));
    assert.equal(typeof original.supervisor_started_utc_ticks, 'string');
    assert.deepEqual(receipt, { ...original, launch_sha256: launchDigest });
    assert.equal(receipt.completed_success, false);
    assert.equal(receipt.native_completion_unproven, true);
    assert.equal(receipt.mutation_authority, false);
  }
  assert.equal(progress.get('finishSupervisorBinding-begin').request_sha256, source.requestDigest);
});

test('rejects stale and foreign supervisor phases without affecting Wait validation', async (context) => {
  const source = await fixture(context);
  const launch = JSON.parse(await readFile(source.launchPath, 'utf8'));
  const started = 621355968000000000n + BigInt(source.preparedAt.getTime()) * 10_000n + 10n;
  const launchBytes = JSON.stringify({
    ...launch,
    supervisor_pid: 123,
    supervisor_started_utc_ticks: JSON.rawJSON(started.toString()),
  });
  await writeFile(source.launchPath, launchBytes);
  const launchDigest = createHash('sha256').update(launchBytes).digest('hex');
  const observed = source.preparedAt.toISOString().replace('Z', '0010Z');
  const progress = {
    ...identity,
    schema: 1,
    role: 'native-msi-observer-progress',
    request_sha256: source.requestDigest,
    observed_utc: observed,
    binding_unproven: true,
    completed_success: false,
    native_completion_unproven: true,
    mutation_authority: false,
  };
  const phases = [
    ['finishSupervisorBinding', 'begin', {}],
    ['finishSupervisorBinding', 'end', { observed_utc: observed.replace('0010Z', '0009Z') }],
    ['finishSupervisorCaller', 'begin', { supervisor_pid: 124 }],
    ['finishSupervisorCaller', 'end', { supervisor_started_utc_ticks: (started + 1n).toString() }],
    ['finishSupervisorReceipt', 'begin', { request_sha256: 'b'.repeat(64) }],
    ['finishSupervisorReceipt', 'end', { mutation_authority: true }],
  ];
  for (const [stage, status, overrides] of phases) {
    await writeFile(join(dirname(source.launchPath), `${stage}-${status}.json`), JSON.stringify({
      ...progress, stage, status, supervisor_pid: 123, supervisor_started_utc_ticks: started.toString(),
      ...overrides,
    }));
  }
  await source.writeStamp(6, { launch_sha256: launchDigest, at_utc: observed });
  await writeFile(join(dirname(source.launchPath), 'finishWaitBinding-begin.json'), JSON.stringify({
    ...progress, stage: 'finishWaitBinding', status: 'begin', launch_sha256: launchDigest,
  }));
  await source.writeStamp(9, { launch_sha256: launchDigest });
  const results = await relayFinishStamps({ ...source, upload: async () => {} });
  assert.deepEqual(results, [
    { sequence: 6, uploaded: true },
    { sequence: 9, uploaded: true },
    { stage: 'finishSupervisorBinding', status: 'begin', uploaded: true },
    { stage: 'finishWaitBinding', status: 'begin', uploaded: true },
  ]);
});

test('supervisor progress needs a launch with an exact native process identity', async (context) => {
  const source = await fixture(context, 5_000);
  const binding = {
    ...identity,
    schema: 1,
    role: 'native-msi-observer-progress',
    request_sha256: source.requestDigest,
    supervisor_pid: 123,
    supervisor_started_utc_ticks: '639317420000000000',
    stage: 'finishSupervisorBinding',
    status: 'begin',
    observed_utc: source.preparedAt.toISOString(),
    binding_unproven: true,
    completed_success: false,
    native_completion_unproven: true,
    mutation_authority: false,
  };
  await writeFile(join(dirname(source.launchPath), 'finishSupervisorBinding-begin.json'), JSON.stringify(binding));
  await source.writeStamp(9);
  const results = await relayFinishStamps({ ...source, upload: async () => {} });
  assert.deepEqual(results, [{ sequence: 9, uploaded: true }]);
});

test('the detached relay continues after its launcher returns', async (context) => {
  const source = await fixture(context);
  const observer = join(source.task, 'installer-check', 'observer');
  await unlink(source.launchPath);
  await unlink(join(observer, 'request.json'));
  await rmdir(dirname(source.launchPath));
  await rmdir(join(observer, 'finish-stamps'));
  await rmdir(observer);
  const acknowledgment = join(source.task, 'launcher-returned');
  const childProof = join(source.task, 'child-proof');
  const module = [
    "import { access, writeFile } from 'node:fs/promises';",
    "import { setTimeout as delay } from 'node:timers/promises';",
    'for (let count = 0; count < 100; count++) {',
    `  const ready = await access(${JSON.stringify(acknowledgment)}).then(() => true, () => false);`,
    '  if (ready) {',
    `    await writeFile(${JSON.stringify(childProof)}, 'detached');`,
    '    break;',
    '  }',
    '  await delay(20);',
    '}',
  ].join('\n');
  await writeFile(join(source.task, 'finish-relay', 'relay.mjs'), module);
  const launcher = fileURLToPath(new URL('./launch.mjs', import.meta.url));
  await execFileAsync(process.execPath, [launcher], {
    timeout: 3_000,
    windowsHide: true,
    env: {
      ...process.env,
      P4KX_PACKAGE_TASK: source.task,
      RUNNER_ENVIRONMENT: 'github-hosted',
      RUNNER_TRACKING_ID: 'synthetic-finish-relay-fixture',
      GITHUB_SHA: source.identity.revision,
      GITHUB_RUN_ID: source.identity.run,
      GITHUB_RUN_ATTEMPT: source.identity.attempt,
      P4KX_TARGET: source.identity.target,
    },
  });
  await assert.rejects(access(observer), { code: 'ENOENT' });
  const retained = JSON.parse(await readFile(join(source.task, 'finish-relay', 'relay-status.json'), 'utf8'));
  assert.equal(retained.phase, 'launcher-entered');
  assert.equal(retained.revision, source.identity.revision);
  assert.equal(retained.native_completion_unproven, true);
  await writeFile(acknowledgment, 'returned');
  for (let count = 0; count < 100; count++) {
    if (await access(childProof).then(() => true, () => false)) break;
    await delay(20);
  }
  assert.equal(await readFile(childProof, 'utf8'), 'detached');
});
