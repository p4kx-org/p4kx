// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import process from 'node:process';
import { isMainThread, parentPort, Worker, workerData } from 'node:worker_threads';

import { artifactClient, publish, publishReturn } from './publish.mjs';

const FAILED = { status: 'failed', events: 0 };

async function transfer(data) {
  if (data.operation === 'prepare') {
    const client = await artifactClient(data.task);
    return { status: typeof client.uploadArtifact === 'function' ? 'ready' : 'failed' };
  }
  if (data.operation === 'publish') return publish(data);
  if (data.operation === 'return') return publishReturn(data);
  return FAILED;
}

function workerEnvironment() {
  const env = { ...process.env };
  // Windows workers use case-sensitive environment copies. Preserve the runner's service keys.
  if (process.platform === 'win32') {
    for (const name of Object.keys(env)) {
      if (/^(?:ACTIONS_|GITHUB_|RUNNER_|PATH$|TEMP$|TMP$|(?:HTTPS?|NO)_PROXY$)/iu.test(name)) {
        env[name.toUpperCase()] = env[name];
      }
    }
  }
  return env;
}

function serve() {
  let active;
  // A worker in a synchronous native call can prevent a graceful Node shutdown.
  const stop = () => process.kill(process.pid, 'SIGKILL');
  process.once('disconnect', stop);
  process.on('message', data => {
    if (data.operation === 'cancel') {
      active?.terminate().catch(stop);
      return;
    }
    if (active) return stop();
    const worker = new Worker(new URL(import.meta.url), {
      workerData: data, env: workerEnvironment(), execArgv: [], stdout: true, stderr: true,
    });
    active = worker;
    worker.stdout.resume();
    worker.stderr.resume();
    let result = FAILED;
    worker.once('message', value => {
      result = value;
      worker.terminate().catch(stop);
    });
    worker.once('error', () => { result = FAILED; });
    worker.once('exit', () => {
      active = undefined;
      if (process.connected) process.send(result, error => { if (error) stop(); });
    });
  });
}

if (isMainThread) {
  serve();
} else {
  parentPort.postMessage(await transfer(workerData).catch(() => FAILED));
}
