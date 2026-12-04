// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { spawn } from 'node:child_process';
import { appendFile, lstat, readFile } from 'node:fs/promises';
import { isAbsolute, join, relative } from 'node:path';
import process from 'node:process';

import { relayIdentity } from '../msi-finish-relay/activity-relay.mjs';
import { observe } from './observe.mjs';
import { artifactClient } from './publish.mjs';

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
  if (typeof (await artifactClient(task)).uploadArtifact !== 'function') throw new Error('Missing artifact client.');
  return { identity, task, scenario, deadline, invocation };
}

async function run(env) {
  const { identity, task, scenario, deadline, invocation } = await prepare(env);
  // A JavaScript action receives extra service variables that a normal shell step does not need.
  const shellEnv = Object.fromEntries(Object.keys(env).filter((key) => !/^ACTIONS_/iu.test(key)).map((key) => [key, env[key]]));
  const began = Date.now();
  const child = spawn('pwsh', [
    '-NoProfile', '-NonInteractive', '-File', '.github/scripts/msi-foreground.ps1',
    '-Invocation', invocation,
  ], { env: shellEnv, stdio: 'inherit', windowsHide: true });
  const exited = new Promise((resolve, reject) => {
    child.once('error', reject);
    child.once('exit', (code) => resolve(code ?? 1));
  });
  const stop = observe({ identity, task, scenario, owner: { pid: child.pid, began, deadline } }, console.log);
  let code;
  let outcome;
  try {
    code = await exited;
  } finally {
    outcome = stop();
  }
  if (!outcome.observed) console.warn('::warning::No acknowledged MSI journal snapshot. Inspect the final evidence separately.');
  if (outcome.failures) console.warn(`::warning::${outcome.failures} MSI progress samples failed validation or delivery.`);
  await appendFile(env.GITHUB_OUTPUT, `progress_observed=${outcome.observed}\n`);
  return code;
}

try {
  process.exitCode = await run(process.env);
} catch {
  console.error('::error::Could not prepare or complete the foreground MSI action. Check the staged client, fresh task, shell and step output.');
  process.exitCode = 1;
}
