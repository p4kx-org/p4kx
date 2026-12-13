// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { spawn } from 'node:child_process';
import { appendFile, lstat, readFile } from 'node:fs/promises';
import { isAbsolute, join, relative } from 'node:path';
import process from 'node:process';

import { relayIdentity } from '../msi-finish-relay/activity-relay.mjs';
import { prepareSignals } from './boundaries.mjs';
import { openConsole } from './console.mjs';
import { observe } from './observe.mjs';
import { openTransfers } from './request.mjs';

const OUTPUT_DRAIN_MS = 1000;

async function prepare(env) {
  const identity = relayIdentity(env);
  const task = env.P4KX_PACKAGE_TASK;
  const scenario = env.P4KX_MSI_SCENARIO;
  const deadline = env.P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC;
  if (env.RUNNER_ENVIRONMENT !== 'github-hosted' || !isAbsolute(task) || !env.GITHUB_OUTPUT ||
      !['Product', 'Path'].includes(scenario) || !(Date.parse(deadline) > Date.now())) {
    throw new Error('Invalid foreground invocation.');
  }
  const invocation = join(task, 'msi-invocation.json');
  const parameters = JSON.parse(await readFile(invocation, 'utf8'));
  if (parameters.Scenario !== scenario || parameters.Target !== identity.target ||
      relative(join(task, 'installer-check'), parameters.OutputDirectory) !== '') {
    throw new Error('Mismatched foreground invocation.');
  }
  try {
    await lstat(join(task, 'installer-check', 'diagnostics'));
    throw new Error('Reused foreground diagnostics.');
  } catch (error) {
    if (error.code !== 'ENOENT') throw error;
  }
  return { identity, task, scenario, deadline, invocation };
}

/** Forward both shell streams without giving descendants the runner's output handles. */
function forwardOutput(child, output) {
  const { promise, resolve } = Promise.withResolvers();
  child.once('close', resolve);
  const streams = ['stdout', 'stderr'].filter(name => child[name]);
  for (const name of streams) {
    child[name].on('error', () => output.warn(`\n::warning::Could not read MSI shell ${name}.`));
    child[name].on('data', bytes => output.write(name, bytes));
  }
  return () => {
    // Exit can precede EOF indefinitely when a descendant keeps a shell handle.
    const timer = setTimeout(() => {
      const open = streams.filter(name => !child[name].destroyed);
      if (open.length) {
        output.warn(`\n::warning::MSI shell output still open after ${OUTPUT_DRAIN_MS} ms (${open.join(', ')}). ` +
          'Closing streams. Later output may be lost.');
        for (const name of open) child[name].destroy();
      }
      resolve();
    }, OUTPUT_DRAIN_MS);
    return promise.finally(() => clearTimeout(timer));
  };
}

async function run(env, output) {
  const options = await prepare(env);
  const transfers = await openTransfers(options.task, output.warn);
  try {
    return await verify(env, output, options, transfers);
  } finally {
    transfers.close();
  }
}

async function verify(env, output, { identity, task, scenario, deadline, invocation }, transfers) {
  // A JavaScript action receives extra service variables that a normal shell step does not need.
  const shellEnv = Object.fromEntries(Object.keys(env).filter((key) => !/^(?:ACTIONS_|P4KX_MSI_BOUNDARIES$)/iu.test(key)).map((key) => [key, env[key]]));
  const signals = scenario === 'Product' ? await prepareSignals(task, output.warn) : undefined;
  if (scenario === 'Product') shellEnv.P4KX_MSI_BOUNDARIES = signals ? '1' : '0';
  const began = Date.now();
  const child = spawn('pwsh', [
    '-NoProfile', '-NonInteractive', '-File', '.github/scripts/msi-foreground.ps1',
    '-Invocation', invocation,
  ], { env: shellEnv, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: true });
  const exited = new Promise((resolve, reject) => {
    child.once('error', reject);
    child.once('exit', (code, signal) => resolve({ code, signal }));
  });
  const drainOutput = forwardOutput(child, output);
  const data = { identity, task, scenario, owner: { pid: child.pid, began, deadline } };
  const stop = observe(data, output, transfers.progress, signals);
  let result;
  let outcome;
  try {
    result = await exited;
  } finally {
    outcome = stop();
    if (!result) await drainOutput();
  }
  output.log(`\n[P4KX-MSI] foreground shell exited with code=${result.code} signal=${result.signal}`);
  const [report] = await Promise.all([
    transfers.report.send({ operation: 'return', ...data, ...result, timing: outcome.timing }),
    drainOutput(),
  ]);
  if (report.status !== 'reported') output.warn('::warning::No acknowledged MSI shell return diagnostic.');
  if (!outcome.observed) output.warn('::warning::No acknowledged MSI journal snapshot. Inspect the final evidence separately.');
  if (outcome.failures) output.warn(`::warning::${outcome.failures} MSI progress samples failed validation or delivery.`);
  await appendFile(env.GITHUB_OUTPUT, `progress_observed=${outcome.observed}\n`);
  return result.code ?? 1;
}

const output = openConsole();
try {
  process.exitCode = await run(process.env, output);
} catch {
  output.warn('::error::Could not prepare or complete the foreground MSI action. Check the staged client, fresh task, shell and step output.');
  process.exitCode = 1;
} finally {
  const { lost } = await output.close();
  if (lost && process.env.GITHUB_STEP_SUMMARY) {
    try {
      await appendFile(process.env.GITHUB_STEP_SUMMARY,
        'MSI console output was interrupted or truncated. Inspect the return diagnostic and required evidence separately.\n');
    } catch {
      await appendFile(process.env.GITHUB_OUTPUT, 'console_summary_unavailable=true\n');
    }
  }
}
