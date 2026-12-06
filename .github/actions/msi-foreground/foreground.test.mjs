// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { execFile, spawn } from 'node:child_process';
import { once } from 'node:events';
import { writeFileSync } from 'node:fs';
import { copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import process from 'node:process';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

import { readForegroundJournal } from '../msi-finish-relay/lifecycle-activity.mjs';
import { encodeSample, publish, publishReturn } from './publish.mjs';
import './request-tests.mjs';
import './boundary-tests.mjs';

const run = promisify(execFile);
const identity = { revision: 'a'.repeat(40), run: '42', attempt: '2', target: 'aarch64-pc-windows-msvc' };
const action = fileURLToPath(new URL('./run.mjs', import.meta.url));
const client = `
import { execFileSync } from 'node:child_process';
import { existsSync, writeFileSync } from 'node:fs';
import { readFile, writeFile } from 'node:fs/promises';
import { threadId } from 'node:worker_threads';
const trackWorkers = ['retry', 'native-timeout'].includes(process.env.TEST_UPLOAD);
export class DefaultArtifactClient {
  constructor() {
    this.started = Date.now();
    if (trackWorkers) {
      const path = process.env.P4KX_PACKAGE_TASK + '/prepared-' + process.pid;
      if (!existsSync(path) && !existsSync(process.env.P4KX_PACKAGE_TASK + '/started')) {
        writeFileSync(path, String(threadId), { flag: 'wx' });
      }
    }
    if (process.env.TEST_CLIENT === 'block') Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20000);
    if (process.env.TEST_CLIENT === 'noisy') console.error('private-constructor-output');
  }
  async uploadArtifact(name, files, directory) {
    if (files.length !== 1 || !files[0].endsWith(name.startsWith('windows-msi-return-') ? 'return.json' : 'progress.json')) throw new Error('Invalid upload');
    if (process.env.TEST_UPLOAD) console.log('private-service-output');
    await writeFile(directory + '/client-start-ms', String(this.started));
    if (trackWorkers) {
      if (process.env.ACTIONS_EXAMPLE_SERVICE_SETTING !== 'test-only') throw new Error('Missing service environment');
      await writeFile(directory + '/worker', JSON.stringify({ pid: process.pid, threadId }));
    }
    await writeFile(directory + '/ack', name);
    if (name.startsWith('windows-msi-return-')) {
      if (process.env.TEST_RETURN === 'stall') await new Promise(resolve => setTimeout(resolve, 30000));
      if (process.env.TEST_RETURN === 'fail') throw new Error('private-return-error');
      return { id: 456 };
    }
    if (process.env.TEST_UPLOAD === 'crash') process.kill(process.pid, 'SIGKILL');
    if ((process.env.TEST_UPLOAD === 'busy' && name.endsWith('-001')) ||
        (process.env.TEST_UPLOAD === 'late' && JSON.parse(await readFile(files[0], 'utf8')).journal.events === 5) ||
        (process.env.TEST_UPLOAD === 'late-exit' &&
          JSON.parse(await readFile(files[0], 'utf8')).journal.boundaries?.at(-1)?.client_exit_code === 0)) {
      while (!existsSync(process.env.P4KX_PACKAGE_TASK + '/advanced')) {
        await new Promise(resolve => setTimeout(resolve, 25));
      }
    }
    if (process.env.TEST_UPLOAD === 'retry' && name.endsWith('-001')) {
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 30000);
    }
    if (process.env.TEST_UPLOAD === 'blocking' || (process.env.TEST_UPLOAD === 'native-timeout' && name.endsWith('-001'))) {
      await writeFile(process.env.P4KX_PACKAGE_TASK + '/transfer-pid', String(process.pid));
      execFileSync(process.execPath, [process.env.P4KX_PACKAGE_TASK + '/holder.mjs'], {
        cwd: process.env.P4KX_MSI_RELAY_TEST_ROOT, stdio: 'ignore', windowsHide: true,
      });
    }
    if (process.env.TEST_UPLOAD === 'stall') await new Promise(resolve => setTimeout(resolve, 30000));
    if (process.env.TEST_UPLOAD === 'fail') throw new Error('private-service-error');
    return { id: 123 };
  }
}`;

async function fixture(t) {
  assert.ok(process.env.P4KX_MSI_RELAY_TEST_ROOT, 'Provide a private test directory');
  const root = resolve(process.env.P4KX_MSI_RELAY_TEST_ROOT);
  const task = await mkdtemp(join(root, 'foreground test '));
  t.after(() => rm(task, { recursive: true }));
  const relay = join(task, 'finish-relay');
  const module = join(relay, 'node_modules', '@actions', 'artifact');
  await mkdir(module, { recursive: true });
  await copyFile(new URL('../msi-finish-relay/activity-relay.mjs', import.meta.url), join(relay, 'activity-relay.mjs'));
  await writeFile(join(module, 'package.json'), JSON.stringify({ type: 'module', exports: { import: './client.mjs' } }));
  await writeFile(join(module, 'client.mjs'), client);
  const began = Date.now() - 2000;
  const deadline = new Date(began + 120000).toISOString();
  return { task, identity, scenario: 'Path', sequence: 1, owner: { pid: 555, began, deadline } };
}

async function journal(data, phases, suffix = '') {
  const { task, owner, identity: source = identity } = data;
  const arch = source.target === 'x86_64-pc-windows-msvc' ? 'X64' : 'Arm64';
  const folder = join(task, 'installer-check', 'diagnostics');
  await mkdir(folder, { recursive: true });
  await writeFile(join(folder, 'diagnostic-start.json'), JSON.stringify({
    schema: 1, role: 'native-msi-diagnostic-start', ...source, process_arch: arch,
    parent_pid: owner.pid, worker_script: 'check-msi.ps1', worker_sha256: 'b'.repeat(64),
    completed_success: false, native_completion_unproven: true, mutation_authority: false,
    deadline_utc: owner.deadline, worker_deadline_utc: new Date(owner.began + 60000).toISOString(), budget_ms: 60000,
  }));
  const rows = phases.map((phase, i) => JSON.stringify({
    schema: 1, sequence: i + 1, id: i + 1, parent: i, phase, status: 'begin',
    utc_ms: owner.began + i + 1, elapsed_ms: i + 1, target: source.target, process_arch: arch,
  }));
  await writeFile(join(folder, 'phase-journal.jsonl'), rows.join('\n') + '\n' + suffix);
}

test('a bound, immutable snapshot retains the active raw case and hides incomplete input', async (t) => {
  const data = await fixture(t);
  const phases = ['worker', 'raw-path-cases', 'raw/expand-leading', 'msiexec/wait'];
  await journal(data, phases, '{"private":"never-copy');
  assert.deepEqual(await publish(data), { status: 'observed', events: 4, acknowledged: true });
  const name = 'windows-msi-progress-2-aarch64-pc-windows-msvc-Path-001';
  const folder = join(data.task, 'finish-relay', name);
  assert.equal(await readFile(join(folder, 'ack'), 'utf8'), name);
  const serialized = await readFile(join(folder, 'progress.json'), 'utf8');
  assert.doesNotMatch(serialized, /private|never-copy|foreground test/u);
  const value = JSON.parse(serialized);
  assert.ok(Date.parse(value.observed_utc) <= Number(await readFile(join(folder, 'client-start-ms'), 'utf8')));
  assert.equal(value.diagnostic_only, true);
  assert.equal(value.native_completion_unproven, true);
  assert.equal(value.mutation_authority, false);
  assert.deepEqual(value.journal.active, phases);
  assert.deepEqual(value.journal.engine, { operation: null, status: 'ambiguous', log_bytes: null, recent: [] });
  assert.equal(value.journal.trailing_incomplete, true);
  assert.ok(value.journal.last_progress_age_ms >= 0);
  await assert.rejects(publish(data), { code: 'EEXIST' });
});

test('missing, foreign, stale, oversized and malformed journals never supply a phase', async (t) => {
  const { task, owner } = await fixture(t);
  const read = (overrides = {}) => readForegroundJournal(task, identity, { ...owner, ...overrides });
  assert.deepEqual(await read(), { status: 'missing' });
  const missing = await publish({ task, owner, identity, scenario: 'Path', sequence: 1 });
  assert.deepEqual(missing, { status: 'missing', events: 0, acknowledged: true });
  await journal({ task, owner }, ['worker', 'private-value']);
  assert.deepEqual(await read(), { status: 'invalid' });
  assert.deepEqual(await read({ pid: 556 }), { status: 'unbound' });
  assert.deepEqual(await read({ began: owner.began + 1000 }), { status: 'unbound' });
  assert.deepEqual(await read({ deadline: new Date().toISOString() }), { status: 'unbound' });
  await journal({ task, owner }, ['worker', 'raw/absent']);
  assert.deepEqual(await read(), { status: 'invalid' });
  await journal({ task, owner }, ['worker'], 'x'.repeat(1024 * 1024));
  assert.deepEqual(await read(), { status: 'bounded' });
});

test('both hosts retain progress through every installed state and reject unrelated observations', async (t) => {
  const script = fileURLToPath(new URL('../../scripts/test-msi-state-observations.ps1', import.meta.url));
  const { stdout } = await run('pwsh', ['-NoProfile', '-NonInteractive', '-File', script], { windowsHide: true });
  const hosts = JSON.parse(stdout);
  assert.deepEqual(hosts.map(({ target }) => target).sort(), ['aarch64-pc-windows-msvc', 'x86_64-pc-windows-msvc']);
  for (const { target, phases } of hosts) {
    const data = await fixture(t);
    data.identity = { ...identity, target };
    const read = () => readForegroundJournal(data.task, data.identity, data.owner);
    const path = join(data.task, 'installer-check', 'diagnostics', 'phase-journal.jsonl');
    await journal(data, ['worker']);
    const worker = JSON.parse(await readFile(path, 'utf8'));
    const events = [worker];
    for (const phase of phases) {
      const id = events.length + 1;
      events.push({ ...worker, sequence: id, id, parent: worker.id, phase });
      events.push({ ...events.at(-1), sequence: id + 1, status: 'end' });
    }
    events.push({ ...worker, sequence: events.length + 1, id: events.length + 1, parent: worker.id, phase: 'final-cleanup' });
    await writeFile(path, events.map((event) => JSON.stringify(event) + '\n').join(''));
    const result = await read();
    assert.equal(result.status, 'observed');
    assert.equal(result.events, events.length);
    assert.deepEqual(result.active, ['worker', 'final-cleanup']);
    const other = hosts.find((host) => host.target !== target);
    for (const phase of ['state/private/check', 'state/installed/check/private', 'state/feature-noop/after-runtime',
      ...other.phases.filter((phase) => !phases.includes(phase))]) {
      await journal(data, ['worker', phase]);
      assert.deepEqual(await read(), { status: 'invalid' });
    }
    await journal(data, ['worker', 'final-cleanup', 'state/installed/check']);
    assert.deepEqual(await read(), { status: 'invalid' });
  }
});

test('active installer exposes only known engine events', async (t) => {
  const { task, owner } = await fixture(t);
  await journal({ task, owner }, ['worker', 'lifecycle/install', 'msiexec/wait']);
  await writeFile(join(task, 'installer-check', 'install.log'),
    'private installer contents\r\nAction start 12:34:56: InstallValidate.\r\n');
  const sample = await readForegroundJournal(task, identity, owner);
  assert.equal(sample.engine.operation, 'install');
  assert.equal(sample.engine.status, 'observed');
  assert.ok(sample.engine.log_bytes > 0);
  assert.equal(sample.engine.recent.at(-1).action, 'InstallValidate');
  assert.doesNotMatch(JSON.stringify(sample), /private installer/u);
  await journal({ task, owner }, ['worker', 'lifecycle/install', 'final-cleanup', 'msiexec/wait']);
  assert.deepEqual((await readForegroundJournal(task, identity, owner)).engine, {
    operation: null, status: 'ambiguous', log_bytes: null, recent: [],
  });
});

test('the open PATH client selects its own log even when both logs and cleanup exist', async (t) => {
  const data = await fixture(t);
  const phases = ['worker', 'raw-path-cases', 'raw/expand-leading'];
  const read = async (...nested) => {
    await journal(data, [...phases, ...nested]);
    return (await readForegroundJournal(data.task, identity, data.owner)).engine;
  };
  await read();
  const folder = join(data.task, 'installer-check');
  const install = 'private property\r\nAction start 12:34:56: InstallValidate.\r\n';
  const uninstall = Buffer.from('\uFEFFAction start 12:34:57: RemoveFiles.\r\nprivate partial', 'utf16le');
  await writeFile(join(folder, 'expand_leading-uninstall.log'), uninstall);
  await writeFile(join(folder, 'expand_leading-install.log'), install);
  await writeFile(join(folder, 'raw-cleanup-0.log'), 'Action start 12:34:58: Rollback.\r\n');
  assert.deepEqual(await read('path-client/install', 'msiexec/wait'), {
    operation: 'expand_leading-install', status: 'observed', log_bytes: Buffer.byteLength(install),
    recent: [{ event: 'action_start', clock: '12:34:56', action: 'InstallValidate' }],
  });
  assert.deepEqual(await read('path-client/uninstall', 'msiexec/wait', 'msiexec/terminate'), {
    operation: 'expand_leading-uninstall', status: 'observed', log_bytes: uninstall.length,
    recent: [{ event: 'action_start', clock: '12:34:57', action: 'RemoveFiles' }],
  });
  const ambiguous = { operation: null, status: 'ambiguous', log_bytes: null, recent: [] };
  assert.deepEqual(await read('msiexec/wait'), ambiguous);
  assert.deepEqual(await read('path-client/install', 'msiexec/wait', 'msiexec/wait'), ambiguous);
  assert.deepEqual(await read('path-client/install', 'lifecycle/install', 'msiexec/wait'), ambiguous);
  assert.deepEqual(await read('raw-path-cases', 'raw/expand-leading', 'path-client/install'), ambiguous);
  assert.equal(await read(), null);
});

test('missing PATH log, empty log and invalid scope stay distinct', async (t) => {
  const data = await fixture(t);
  const phases = ['worker', 'raw-path-cases', 'raw/absent', 'path-client/install', 'msiexec/wait'];
  await journal(data, phases);
  const read = () => readForegroundJournal(data.task, identity, data.owner);
  const folder = join(data.task, 'installer-check');
  await writeFile(join(folder, 'absent-uninstall.log'), 'Action start 12:34:58: RemoveFiles.\r\n');
  assert.deepEqual((await read()).engine, {
    operation: 'absent-install', status: 'missing', log_bytes: null, recent: [],
  });
  await writeFile(join(folder, 'absent-install.log'), '');
  assert.deepEqual((await read()).engine, {
    operation: 'absent-install', status: 'observed', log_bytes: 0, recent: [],
  });
  await journal(data, ['worker', 'path-client/install', 'msiexec/wait']);
  assert.deepEqual(await read(), { status: 'invalid' });
  await journal(data, [...phases.slice(0, 3), 'path-client/private']);
  assert.deepEqual(await read(), { status: 'invalid' });
});

const holder = `
import { existsSync, renameSync, writeFileSync, writeSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';

const file = name => join(process.env.P4KX_PACKAGE_TASK, name);
writeFileSync(file('holding'), '');
const deadline = Date.now() + (process.env.TEST_UPLOAD === 'native-timeout' ? 30000 : 8000);
while (!existsSync(file('release')) && Date.now() < deadline) {
  if (!existsSync(file('holding'))) process.exit(0);
  await delay(25);
}
const released = existsSync(file('release'));
const writes = [1, 2].map(fd => {
  try {
    writeSync(fd, 'late descendant output\\n');
    return 'sent';
  } catch (error) {
    return error.code;
  }
});
writeFileSync(file('pending'), JSON.stringify({ released, writes }));
renameSync(file('pending'), file('finished'));
`;

const holderShell = `
$ErrorActionPreference='Stop'
$start=[Diagnostics.ProcessStartInfo]::new($env:TEST_NODE)
$start.UseShellExecute=$false
$start.CreateNoWindow=$true
$start.WorkingDirectory=Split-Path $env:P4KX_PACKAGE_TASK
$start.ArgumentList.Add((Join-Path $env:P4KX_PACKAGE_TASK 'holder.mjs'))
[Diagnostics.Process]::Start($start).Dispose()
[Console]::Out.Write('final shell stdout')
[Console]::Error.Write('final shell stderr')
if ($env:TEST_EXIT -ne '0') { exit ([int]$env:TEST_EXIT) }
'proof_sha256=from-original-process' >> $env:GITHUB_OUTPUT
`;

const shellHeader = `param([string]$Invocation)
$ErrorActionPreference='Stop'
if ($env:ACTIONS_EXAMPLE_SERVICE_SETTING -or $env:GITHUB_ACTIONS -ne 'true') { throw 'Wrong shell environment' }
if ($Invocation -ne (Join-Path $env:P4KX_PACKAGE_TASK 'msi-invocation.json')) { throw 'Wrong invocation' }
New-Item -ItemType File -Path 'started' -ErrorAction Stop | Out-Null
$dir=New-Item -ItemType Directory -Path 'installer-check/diagnostics' -Force
$now=[DateTimeOffset]::UtcNow
@{schema=1;role='native-msi-diagnostic-start';revision=$env:GITHUB_SHA;run=$env:GITHUB_RUN_ID;
  attempt=$env:GITHUB_RUN_ATTEMPT;target=$env:P4KX_TARGET;process_arch=$(if ($env:P4KX_TARGET.StartsWith('x86')) {'X64'} else {'Arm64'});parent_pid=$PID;
  worker_script='check-msi.ps1';worker_sha256=('b'*64);completed_success=$false;native_completion_unproven=$true;
  mutation_authority=$false;deadline_utc=$env:P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC;
  worker_deadline_utc=$now.AddSeconds(60).ToString('o');budget_ms=60000} |
  ConvertTo-Json -Compress | Set-Content (Join-Path $dir 'diagnostic-start.json')
`;

const shellSetup = shellHeader + `
@{schema=1;sequence=1;id=1;parent=0;phase='worker';status='begin';utc_ms=$now.ToUnixTimeMilliseconds();
  elapsed_ms=0;target=$env:P4KX_TARGET;process_arch='Arm64'} |
  ConvertTo-Json -Compress | Set-Content (Join-Path $dir 'phase-journal.jsonl')
`;

const shell = shellSetup + `
if ($env:TEST_UPLOAD -eq 'pressure') { [Console]::Error.Write(('z' * 4194304)) }
$end=$now.AddSeconds(45)
do {
  Start-Sleep -Milliseconds 100
  $ready=if ($env:TEST_UPLOAD -eq 'stall') {
    Test-Path 'finish-relay/windows-msi-progress-*/ack'
  } elseif ($env:TEST_UPLOAD -eq 'pressure') {
    Test-Path 'finish-relay/windows-msi-progress-*-003/ack'
  } elseif ($env:TEST_UPLOAD -eq 'blocking') {
    Test-Path 'holding'
  } else {
    Test-Path 'sample-returned'
  }
} while (!$ready -and [DateTimeOffset]::UtcNow -lt $end)
if (!$ready) { throw 'Expected asynchronous samples' }
if ($env:TEST_EXIT -ne '0') { exit ([int]$env:TEST_EXIT) }
'proof_sha256=from-original-process' >> $env:GITHUB_OUTPUT
`;

async function command(t, script = shell, target = identity.target) {
  const { task, owner } = await fixture(t);
  const scripts = join(task, '.github', 'scripts');
  const output = join(task, 'step-output');
  await mkdir(scripts, { recursive: true });
  await writeFile(join(scripts, 'msi-foreground.ps1'), script);
  await writeFile(join(task, 'msi-invocation.json'), JSON.stringify({
    Target: target, Scenario: 'Product', OutputDirectory: join(task, 'installer-check'),
  }));
  const env = {
    ...process.env, GITHUB_ACTIONS: 'true', RUNNER_ENVIRONMENT: 'github-hosted', GITHUB_OUTPUT: output, GITHUB_STEP_SUMMARY: join(task, 'step-summary'),
    GITHUB_SHA: identity.revision, GITHUB_RUN_ID: identity.run, GITHUB_RUN_ATTEMPT: identity.attempt,
    [process.platform === 'win32' ? 'Actions_Example_Service_Setting' : 'ACTIONS_EXAMPLE_SERVICE_SETTING']: 'test-only',
    P4KX_PACKAGE_TASK: task, P4KX_TARGET: target,
    P4KX_MSI_SCENARIO: 'Product', P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC: owner.deadline,
    TEST_EXIT: '0', TEST_UPLOAD: 'ok',
  };
  return {
    task, env, output: () => readFile(output, 'utf8'),
    invoke(overrides = {}) {
      const result = run(process.execPath, [action], {
        cwd: task, env: { ...env, ...overrides }, timeout: 60000, windowsHide: true,
      });
      const expected = ['fail', 'crash'].includes(overrides.TEST_UPLOAD)
        ? 'journal=failed' : 'journal=observed';
      let output = '';
      result.child.stdout.on('data', (chunk) => {
        output += chunk;
        if (output.includes(expected)) writeFileSync(join(task, 'sample-returned'), '');
      });
      return result;
    },
  };
}

function sampleDirectory(task, sequence, target = identity.target) {
  const kind = sequence ? 'progress' : 'return';
  const suffix = sequence ? '-' + String(sequence).padStart(3, '0') : '';
  const name = `windows-msi-${kind}-2-${target}-Product${suffix}`;
  return join(task, 'finish-relay', name);
}

async function capturedBoundary({ task, owner, identity: source }, operation) {
  await journal({ task, owner, identity: source }, ['worker', `lifecycle/${operation}`, 'msiexec/pre-capture']);
  const root = join(task, 'installer-check', 'diagnostics');
  const path = join(root, 'phase-journal.jsonl');
  const lines = (await readFile(path, 'utf8')).trim().split('\n');
  const previous = JSON.parse(lines.at(-1));
  for (const [sequence, id, phase, status] of [
    [4, 3, 'msiexec/pre-capture', 'end'], [5, 4, 'msiexec/start', 'begin'], [6, 4, 'msiexec/start', 'end'],
  ]) {
    lines.push(JSON.stringify({ ...previous, sequence, id, phase, status,
      utc_ms: owner.began + sequence, elapsed_ms: sequence }));
  }
  await writeFile(path, lines.join('\n') + '\n');
  return root;
}

const productOperations = new Map([
  ['x86_64-pc-windows-msvc', ['historical-uninstall', 'install', 'rollback', 'upgrade', 'downgrade-blocked']],
  ['aarch64-pc-windows-msvc', ['install', 'rollback', 'upgrade', 'downgrade-blocked', 'same-version-native-replacement',
    'same-version-amd64-replacement']],
]);

test('only a matching zero upgrade exit yields a second boundary on either host', async t => {
  for (const target of productOperations.keys()) {
    const data = { ...await fixture(t), identity: { ...identity, target } };
    for (const [operation, code, expected] of [
      ['upgrade', 0, 2], ['upgrade', 1603, 1], ['upgrade', null, 1], ['rollback', 0, 1],
    ]) {
      const root = await capturedBoundary(data, operation);
      const path = join(root, 'phase-journal.jsonl');
      const prefix = await readFile(path, 'utf8');
      const launch = JSON.parse(prefix.trim().split('\n').at(-1));
      const wait = ['begin', 'end'].map((status, index) => JSON.stringify({
        ...launch, id: 5, phase: 'msiexec/wait', status, sequence: 7 + index,
        utc_ms: data.owner.began + 7 + index, elapsed_ms: 7 + index,
        native_client: { pid: 42, started_utc_ms: null, exit_code: index ? code : null },
      }));
      await writeFile(path, prefix + wait.join('\n') + '\n');
      const observed = await readForegroundJournal(data.task, data.identity, data.owner);
      assert.equal(observed.status, 'observed');
      assert.equal(observed.boundaries.length, expected);
      if (expected === 2) {
        const exit = observed.boundaries.at(-1);
        assert.equal(exit.client_exit_code, 0);
        assert.equal(exit.worker, null);
        assert.equal(exit.sequence, 8);
        assert.deepEqual(exit.active, ['worker', 'lifecycle/upgrade']);
        assert.ok(!JSON.stringify(exit).includes('native_client'));
      }
    }
  }
});

test('each Product host projects its own pre-launch operations and excludes cleanup', async t => {
  const operations = new Set([...Array.from(productOperations.values()).flat(), 'uninstall']);
  for (const [target, expected] of productOperations) {
    const data = { ...await fixture(t), identity: { ...identity, target } };
    for (const operation of operations) {
      await capturedBoundary(data, operation);
      const observed = await readForegroundJournal(data.task, data.identity, data.owner);
      assert.equal(observed.status, 'observed');
      assert.deepEqual((observed.boundaries ?? []).map(item => item.active[1]),
        expected.includes(operation) ? [`lifecycle/${operation}`] : [], `${target}: ${operation}`);
    }
  }
});

test('only a bounded worker decision inside the exact pre-launch interval survives projection', async t => {
  const { task, owner } = await fixture(t);
  const root = await capturedBoundary({ task, owner, identity }, 'upgrade');
  const valid = { sequence: 5, utc_ms: owner.began + 5, status: 'confirmed', sample: 2 };
  const read = async fields => {
    await writeFile(join(root, 'product-boundary-5.json'), JSON.stringify({ ...valid, ...fields }));
    const observed = await readForegroundJournal(task, identity, owner, 3);
    assert.equal(observed.status, 'observed');
    assert.doesNotMatch(JSON.stringify(observed), /private/u);
    return observed.boundaries[0].worker;
  };
  const { sequence, ...worker } = valid;
  assert.deepEqual(await read({}), worker);
  for (const invalid of [
    { sequence: sequence + 1 }, { utc_ms: owner.began + 4 }, { utc_ms: owner.began + 7 },
    { utc_ms: 'private' }, { status: 'private' }, { status: 'expired' }, { sample: 0 }, { sample: 3 },
    { sample: null }, { private: 'private' }, { private: 'private'.repeat(100) },
  ]) assert.equal(await read(invalid), null);
});

const boundaryScript = fileURLToPath(new URL('./test-product-boundaries.ps1', import.meta.url));

async function runTransitions(t, mode = 'ok', exit = 0) {
  const { stdout } = await run('pwsh', ['-NoProfile', '-NonInteractive', '-Command',
    '[Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture.ToString()'], { windowsHide: true });
  const nativeTarget = stdout.trim() === 'Arm64' ? identity.target : 'x86_64-pc-windows-msvc';
  const { task, invoke, output } = await command(t, shellHeader + '& $env:TEST_SCRIPT $dir.FullName\nexit $LASTEXITCODE', nativeTarget);
  const result = invoke({ TEST_SCRIPT: boundaryScript, TEST_UPLOAD: mode, TEST_EXIT: String(exit) });
  if (exit) await assert.rejects(result, { code: exit });
  else {
    await result;
    assert.match(await output(), /proof_sha256=from-original-process/u);
  }
  assert.equal((await readFile(join(task, 'cleanup'), 'utf8')).trim(), 'done');
  const read = async sequence => JSON.parse(await readFile(join(sampleDirectory(task, sequence, nativeTarget),
    sequence ? 'progress.json' : 'return.json'), 'utf8'));
  const returned = await read();
  assert.equal(returned.journal.status, 'observed');
  return { read, nativeTarget, boundaries: returned.journal.boundaries };
}

test('Product confirms native launches and upgrade exit before the next check', async t => {
  const { read, nativeTarget, boundaries } = await runTransitions(t);
  assert.deepEqual(boundaries.map(item => item.active[1]),
    productOperations.get(nativeTarget).flatMap(name => name === 'upgrade' ? [name, name] : [name])
      .map(operation => `lifecycle/${operation}`));
  for (const [index, { sequence, utc_ms, active, worker }] of boundaries.entries()) {
    assert.equal(worker.status, 'confirmed');
    const sample = await read(worker.sample);
    assert.equal(sample.journal.events, sequence);
    assert.deepEqual(sample.journal.active, active);
    const exit = active.length === 2;
    assert.equal(boundaries[index].client_exit_code, exit ? 0 : undefined);
    assert.deepEqual(sample.journal.recent.slice(-2).map(e => [e.phase, e.status]), exit
      ? [['msiexec/wait', 'begin'], ['msiexec/wait', 'end']]
      : [['msiexec/pre-capture', 'end'], ['msiexec/start', 'begin']]);
    assert.ok(utc_ms <= Date.parse(sample.observed_utc) && Date.parse(sample.observed_utc) <= worker.utc_ms);
    assert.deepEqual(sample.journal.boundaries.slice(0, -1), boundaries.slice(0, index));
    assert.equal(sample.journal.boundaries.at(-1).worker, null);
  }
});

test('a busy upload preserves the original boundary after the worker advances', async t => {
  const { read, boundaries } = await runTransitions(t, 'busy');
  const sample = await read(2);
  assert.ok(sample.journal.events > boundaries[0].sequence);
  assert.deepEqual(sample.journal.boundaries, boundaries);
  assert.equal(boundaries[0].worker.status, 'expired');
  assert.ok(boundaries[0].utc_ms <= boundaries[0].worker.utc_ms);
  assert.ok(boundaries[0].worker.utc_ms <= Date.parse(sample.observed_utc));
});

test('a late upgrade exit upload cannot confirm the worker or mask a later failure', async t => {
  const { boundaries } = await runTransitions(t, 'late-exit', 17);
  assert.equal(boundaries.length, 2);
  assert.equal(boundaries[0].worker.status, 'confirmed');
  assert.equal(boundaries[1].client_exit_code, 0);
  assert.equal(boundaries[1].worker.status, 'expired');
  assert.equal(boundaries[1].worker.sample, null);
});

for (const [mode, status] of [['late', 'expired'], ['limited', 'skipped-budget'], ['offline', 'unavailable']]) {
  test(`Product records ${status} and preserves cleanup and shell failure for ${mode}`, async t => {
    const { boundaries } = await runTransitions(t, mode, 17);
    assert.equal(boundaries.length, mode === 'late' ? 1 : 2);
    for (const boundary of boundaries) {
      assert.equal(boundary.worker.status, status);
      assert.equal(boundary.worker.sample, null);
    }
  });
}

async function sampling(task, sequence) {
  const file = sequence ? 'progress.json' : 'return.json';
  return JSON.parse(await readFile(join(sampleDirectory(task, sequence), file), 'utf8')).sampling;
}

test('optional sampling preserves the journal and omits unavailable memory', () => {
  const timing = { elapsed_ms: 12 };
  const encode = (record, memory) => JSON.parse(encodeSample(record, timing, memory));
  assert.deepEqual(encode({}, () => 3 * 1024 ** 2 + 1).sampling, { ...timing, available_mib: 3 });
  assert.deepEqual(encode({}, () => { throw new Error('private OS error'); }), { sampling: timing });
  for (const invalid of [-1, Infinity, Number.MAX_SAFE_INTEGER, 'private']) {
    assert.deepEqual(encode({}, () => invalid), { sampling: timing });
  }
  const nearLimit = { journal: 'x'.repeat(8170) };
  assert.deepEqual(encode(nearLimit, () => 123), nearLimit);
  assert.throws(() => encode({ journal: 'x'.repeat(8192) }, () => 123), /size limit/u);
});

test('the sample limit preserves the newest ARM64 transitions when earlier history cannot fit', () => {
  const boundaries = productOperations.get('aarch64-pc-windows-msvc').map((name, i) => ({
    sequence: i + 1, active: ['worker', `lifecycle/${name}`, 'msiexec/start'],
  }));
  const newest = boundaries.slice(-2);
  const bytes = Buffer.byteLength(JSON.stringify({ journal: { recent: '', boundaries: newest } }));
  const recent = 'x'.repeat(8192 - bytes);
  const encoded = encodeSample({ journal: { recent, boundaries } }, { elapsed_ms: 12 });
  assert.equal(Buffer.byteLength(encoded), 8192);
  assert.deepEqual(JSON.parse(encoded), { journal: { recent, boundaries: newest } });
  assert.equal(boundaries.length, 6);
});

test('sampling admits only bounded measurements from the preceding progress request', () => {
  const previous = { sequence: 1, status: 'failed', duration_ms: 11, unconfirmed: 1 };
  const encode = (prior, elapsed_ms = 13) => JSON.parse(encodeSample(
    { sequence: 2 }, { elapsed_ms, private: 'private', previous: prior }, () => 0,
  )).sampling;
  assert.deepEqual(encode({ ...previous, private: 'private' }), { elapsed_ms: 13, available_mib: 0, previous });
  for (const invalid of [{ sequence: 2 }, { status: 'private' }, { duration_ms: 14 }, { unconfirmed: 0 }]) {
    assert.equal(encode({ ...previous, ...invalid }), undefined);
  }
  assert.equal(encode(previous, 1800001), undefined);
});

async function waitForHolder(task) {
  const deadline = Date.now() + 10000;
  while (Date.now() < deadline) {
    try {
      return JSON.parse(await readFile(join(task, 'finished'), 'utf8'));
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
    await delay(25);
  }
  throw new Error('The output holder did not report completion.');
}

for (const code of [0, 17]) {
  test(`runner output closes while a descendant holds the shell streams (exit ${code})`, async (t) => {
    const { task, invoke, output } = await command(t, holderShell);
    await writeFile(join(task, 'holder.mjs'), holder);
    const result = await invoke({
      TEST_NODE: process.execPath, TEST_EXIT: String(code),
    }).then(value => ({ ...value, code: 0 }), error => error);
    // Release only after execFile observes EOF on both runner streams.
    await writeFile(join(task, 'release'), '');
    const child = await waitForHolder(task);
    assert.equal(child.released, true, `descendant reached its own deadline: ${JSON.stringify(child)}`);
    assert.equal(result.code, code);
    assert.ok(result.stdout.includes(`foreground shell exited with code=${code}`));
    assert.match(result.stderr, /::warning::MSI shell output still open after \d+ ms \(stdout, stderr\)/u);
    assert.match(result.stdout, /final shell stdout/u);
    assert.match(result.stderr, /final shell stderr/u);
    assert.doesNotMatch(result.stdout, /final shell stderr|late descendant/u);
    assert.doesNotMatch(result.stderr, /final shell stdout|late descendant/u);
    assert.match(await output(), /progress_observed=false/u);
    assert.equal((await output()).includes('proof_sha256=from-original-process'), code === 0);
  });
}

async function assertStopped(pid) {
  const deadline = Date.now() + 2000;
  for (;;) {
    try {
      process.kill(pid, 0);
    } catch (error) {
      assert.equal(error.code, 'ESRCH');
      break;
    }
    assert.ok(Date.now() < deadline, 'A transfer helper survived the foreground action');
    await delay(25);
  }
}

test('a synchronous diagnostic transfer cannot hold the action open after the verifier exits', async (t) => {
  const { task, invoke, output } = await command(t);
  await writeFile(join(task, 'holder.mjs'), holder);
  const result = await invoke({ TEST_UPLOAD: 'blocking' });
  assert.doesNotMatch(result.stderr, /No acknowledged MSI shell return/u);
  assert.equal((await sampling(task)).previous, undefined);
  // The mock can be terminated along with its parent. Only expiry proves a wait.
  await readFile(join(task, 'holding'));
  const pid = Number(await readFile(join(task, 'transfer-pid'), 'utf8'));
  await assertStopped(pid);
  await assert.rejects(readFile(join(task, 'finished')), { code: 'ENOENT' });
  assert.match(await output(), /proof_sha256=from-original-process/u);
  assert.match(await output(), /progress_observed=false/u);
});

test('a blocked native transfer leaves a prepared helper for the next sample and a separate return', async (t) => {
  const { task, invoke, output } = await command(t);
  await writeFile(join(task, 'holder.mjs'), holder);
  const result = await invoke({ TEST_UPLOAD: 'native-timeout' });
  assert.match(result.stdout, /snapshot=1 journal=timeout/u);
  assert.match(result.stdout, /snapshot=2 journal=observed/u);
  assert.doesNotMatch(result.stderr, /No acknowledged MSI shell return|private-service/u);
  const [one, two, report] = await preparedWorkers(task);
  const pids = new Set([one.pid, two.pid, report.pid]);
  assert.equal(pids.size, 3);
  await Promise.all([...pids].map(assertStopped));
  await assert.rejects(readFile(join(task, 'finished')), { code: 'ENOENT' });
  const second = await sampling(task, 2);
  assert.equal(second.previous.sequence, 1);
  assert.equal(second.previous.status, 'timeout');
  const { previous } = await sampling(task);
  assert.equal(previous.status, 'acknowledged');
  assert.equal(previous.unconfirmed, 1);
  assert.match(await output(), /progress_observed=true/u);
});

test('a normal shell exit forwards the final output on each stream without a drain warning', async (t) => {
  const bytes = 96 * 1024;
  const { invoke } = await command(t, `
[Console]::Out.Write(('a' * ${bytes}) + ' stdout end')
[Console]::Error.Write(('b' * ${bytes}) + ' stderr end')
`);
  const { stdout, stderr } = await invoke();
  assert.ok(stdout.includes('a'.repeat(bytes) + ' stdout end'));
  assert.ok(stderr.includes('b'.repeat(bytes) + ' stderr end'));
  assert.doesNotMatch(stderr, /output still open/u);
});

test('failure to start the shell fails the action without a proof', async (t) => {
  const { task, invoke, output } = await command(t);
  await assert.rejects(invoke({ PATH: task, Path: task }), { code: 1, stderr: /Could not prepare or complete/u });
  await assert.rejects(output(), { code: 'ENOENT' });
});

test('the original foreground shell owns the proof and its return is mandatory', async (t) => {
  const { invoke, output } = await command(t);
  const result = await invoke();
  assert.doesNotMatch(result.stdout + result.stderr, /private-service/u);
  assert.match(await output(), /proof_sha256=from-original-process/u);
  assert.match(await output(), /progress_observed=true/u);
});

test('acknowledged snapshots cannot turn a failed original return into success', async (t) => {
  const { invoke, output } = await command(t);
  await assert.rejects(invoke({ TEST_EXIT: '17' }), { code: 17 });
  assert.equal((await output()).trim(), 'progress_observed=true');
});

test('a stalled upload cannot delay the original exit or count as an observation', async (t) => {
  const { task, invoke, output } = await command(t);
  const result = await invoke({ TEST_UPLOAD: 'stall' });
  assert.equal((await sampling(task)).previous, undefined);
  assert.match(result.stderr, /::warning::No acknowledged/u);
  assert.match(await output(), /progress_observed=false/u);
  assert.match(await output(), /proof_sha256=from-original-process/u);
});

test('a failed progress helper leaves the independent return channel and proof intact', async (t) => {
  const { task, invoke, output } = await command(t);
  const result = await invoke({ TEST_UPLOAD: 'crash' });
  assert.doesNotMatch(result.stderr, /No acknowledged MSI shell return|private-service/u);
  assert.equal((await sampling(task)).previous.status, 'failed');
  assert.match(await output(), /progress_observed=false/u);
  assert.match(await output(), /proof_sha256=from-original-process/u);
});

async function preparedWorkers(task) {
  return Promise.all([1, 2, undefined].map(async sequence => {
    const worker = JSON.parse(await readFile(join(sampleDirectory(task, sequence), 'worker'), 'utf8'));
    const prepared = Number(await readFile(join(task, `prepared-${worker.pid}`), 'utf8'));
    assert.ok(prepared > 0 && worker.threadId > 0);
    assert.notEqual(worker.threadId, prepared);
    return worker;
  }));
}

test('a timed-out transfer releases its slot for the next immutable sample', async (t) => {
  const { task, invoke, output } = await command(t);
  const result = await invoke({ TEST_UPLOAD: 'retry' });
  const [one, two, report] = await preparedWorkers(task);
  assert.equal(one.pid, two.pid);
  assert.notEqual(one.threadId, two.threadId);
  assert.notEqual(one.pid, report.pid);
  const first = await sampling(task, 1);
  assert.equal(first.previous, undefined);
  assert.ok(Number.isInteger(first.available_mib) && first.available_mib >= 0);
  const second = await sampling(task, 2);
  assert.ok(second.elapsed_ms > first.elapsed_ms);
  assert.equal(second.previous.status, 'timeout');
  assert.equal(second.previous.sequence, 1);
  assert.equal(second.previous.unconfirmed, 1);
  assert.ok(second.previous.duration_ms > 0 && second.previous.duration_ms <= second.elapsed_ms);
  const returned = await sampling(task);
  assert.equal(returned.previous.status, 'acknowledged');
  assert.equal(returned.previous.sequence, 2);
  assert.equal(returned.previous.unconfirmed, 1);
  assert.match(result.stdout, /snapshot=1 journal=timeout/u);
  assert.match(result.stdout, /journal=observed/u);
  assert.match(await output(), /progress_observed=true/u);
});

test('failed transfers are reported without copying service errors', async (t) => {
  const { task, invoke, output } = await command(t);
  const result = await invoke({ TEST_UPLOAD: 'fail' });
  const { previous } = await sampling(task);
  assert.equal(previous.status, 'failed');
  assert.equal(previous.unconfirmed, previous.sequence);
  assert.doesNotMatch(result.stdout + result.stderr, /private-service/u);
  assert.match(result.stderr, /failed validation or delivery/u);
  assert.match(await output(), /progress_observed=false/u);
});

test('a blocked artifact client fails preparation before starting the installer', async (t) => {
  const { task, invoke } = await command(t);
  await assert.rejects(invoke({ TEST_CLIENT: 'block' }), { code: 1, stderr: /client preparation timed out/u });
  await assert.rejects(readFile(join(task, 'started')), { code: 'ENOENT' });
});

test('artifact client initialization stays outside runner output', async (t) => {
  const { invoke } = await command(t);
  const result = await invoke({ TEST_CLIENT: 'noisy' });
  assert.doesNotMatch(result.stdout + result.stderr, /private-constructor-output/u);
});

test('invalid scenario, missing client or existing diagnostics block launch', async (t) => {
  const { task, invoke } = await command(t);
  await assert.rejects(invoke({ P4KX_MSI_SCENARIO: 'untrusted' }), { code: 1 });
  await assert.rejects(invoke({ P4KX_MSI_SCENARIO: 'Path' }), { code: 1 });
  await mkdir(join(task, 'installer-check', 'diagnostics'), { recursive: true });
  await assert.rejects(invoke(), { code: 1 });
  await rm(join(task, 'installer-check', 'diagnostics'), { recursive: true });
  await rm(join(task, 'finish-relay', 'activity-relay.mjs'));
  await assert.rejects(invoke(), { code: 1 });
  await assert.rejects(readFile(join(task, 'started')), { code: 'ENOENT' });
});

async function runWithPausedOutput(task, env, limit = 12000) {
  const child = spawn(process.execPath, [action], { cwd: task, env, windowsHide: true, timeout: 60000 });
  const exited = once(child, 'exit');
  const timeout = AbortSignal.timeout(limit);
  // Resume only on expiry so even a broken implementation can finish its own cleanup.
  const drain = () => { child.stdout.resume(); child.stderr.resume(); };
  timeout.addEventListener('abort', drain, { once: true });
  const [code] = await exited;
  timeout.removeEventListener('abort', drain);
  drain();
  assert.equal(timeout.aborted, false, 'The action needed the runner to read its console');
  return code;
}

test('undrained runner pipes cannot stall the shell, its exit or its independent report', async (t) => {
  const { task, env, output } = await command(t, `
[Console]::Out.Write(('x' * 4194304))
[Console]::Error.Write(('y' * 4194304))
exit 17
`);
  const code = await runWithPausedOutput(task, env);
  assert.equal(code, 17);
  assert.equal((await output()).trim(), 'progress_observed=false');
  const name = 'windows-msi-return-2-aarch64-pc-windows-msvc-Product';
  const folder = join(task, 'finish-relay', name);
  assert.equal(await readFile(join(folder, 'ack'), 'utf8'), name);
  const report = JSON.parse(await readFile(join(folder, 'return.json'), 'utf8'));
  assert.equal(report.shell_exit_code, 17);
  assert.equal(report.proof_file, 'missing');
  assert.equal(report.diagnostic_only, true);
  assert.equal(report.native_completion_unproven, true);
  assert.equal(report.mutation_authority, false);
  assert.doesNotMatch(JSON.stringify(report), /xxxx|yyyy|foreground test/u);
});

test('ordinary phase output can finish with both redirected .NET streams unread', async (t) => {
  const { task, env } = await command(t, `
foreach ($seq in 1..520) {
  [Console]::Out.WriteLine("[P4KX-MSI] seq=$seq phase=runtime/installed/cli/list status=end elapsed_ms=$seq")
}
exit 17
`);
  const parent = fileURLToPath(new URL('./test-redirected-console.ps1', import.meta.url));
  const { stdout } = await run('pwsh', ['-NoProfile', '-NonInteractive', '-File', parent, process.execPath, action],
    { cwd: task, env, windowsHide: true, timeout: 40000 });
  assert.equal(stdout.trim(), '17');
});

test('the return report never copies proof contents or promotes a diagnostic to release evidence', async (t) => {
  const data = await fixture(t);
  await journal(data, ['worker']);
  await writeFile(join(data.task, 'installer-check', 'foreground-proof.json'), 'private-invalid-proof');
  const result = await publishReturn({ ...data, code: 0, signal: null });
  assert.deepEqual(result, { status: 'reported' });
  const name = 'windows-msi-return-2-aarch64-pc-windows-msvc-Path';
  const text = await readFile(join(data.task, 'finish-relay', name, 'return.json'), 'utf8');
  assert.doesNotMatch(text, /private|foreground test|proof_sha256/u);
  const value = JSON.parse(text);
  assert.deepEqual(value, {
    schema: 1, role: 'native-msi-foreground-return', ...identity, scenario: 'Path',
    shell_exit_code: 0, shell_signal: null, proof_file: 'present',
    diagnostic_only: true, native_completion_unproven: true, mutation_authority: false,
    observed_utc: new Date(value.observed_utc).toISOString(), journal: value.journal,
  });
  assert.equal(value.journal.status, 'observed');
  assert.deepEqual(value.journal.active, ['worker']);
  await assert.rejects(publishReturn({ ...data, code: 1, signal: null }), { code: 'EEXIST' });
});

test('a stalled or rejected return upload leaves both exit outcomes and original proof ownership intact', async (t) => {
  const success = await command(t, "'proof_sha256=original' >> $env:GITHUB_OUTPUT");
  const result = await success.invoke({ TEST_RETURN: 'stall' });
  assert.match(result.stderr, /No acknowledged MSI shell return diagnostic/u);
  assert.match(await success.output(), /proof_sha256=original/u);
  const failure = await command(t, 'exit 19');
  await assert.rejects(failure.invoke({ TEST_RETURN: 'fail' }), error => {
    assert.equal(error.code, 19);
    assert.match(error.stderr, /No acknowledged MSI shell return diagnostic/u);
    assert.doesNotMatch(error.stdout + error.stderr, /private-return-error/u);
    return true;
  });
  assert.equal((await failure.output()).trim(), 'progress_observed=false');
});

test('a broken runner output stream leaves the original return intact and records a fixed warning', async (t) => {
  const { task, env } = await command(t, "[Console]::Out.Write(('private-output' * 50000)); exit 23");
  const child = spawn(process.execPath, [action], { cwd: task, env, windowsHide: true, timeout: 60000 });
  child.stdout.destroy();
  child.stderr.resume();
  const [code] = await once(child, 'exit');
  assert.equal(code, 23);
  const summary = await readFile(env.GITHUB_STEP_SUMMARY, 'utf8');
  assert.match(summary, /interrupted or truncated/u);
  assert.doesNotMatch(summary, /private-output/u);
});

test('an unread stderr cannot suppress later periodic journal samples', async (t) => {
  const { task, env, output } = await command(t);
  // The third transfer starts only after the second has returned to the observer.
  assert.equal(await runWithPausedOutput(task, { ...env, TEST_UPLOAD: 'pressure' }, 20000), 0);
  assert.match(await output(), /proof_sha256=from-original-process/u);
  assert.match(await output(), /progress_observed=true/u);
  assert.match(await readFile(env.GITHUB_STEP_SUMMARY, 'utf8'), /interrupted or truncated/u);
});

test('an unavailable summary cannot change the shell exit when console delivery fails', async (t) => {
  const { task, env, output } = await command(t, "[Console]::Error.Write(('x' * 4194304)); exit 29");
  assert.equal(await runWithPausedOutput(task, { ...env, GITHUB_STEP_SUMMARY: task }), 29);
  assert.match(await output(), /console_summary_unavailable=true/u);
});
