// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { fork } from 'node:child_process';

const REQUEST_LIMIT_MS = 10000;

/** Isolate blocking client calls and their output from the foreground action. */
export async function request(data, signal) {
  const failed = { status: 'failed', events: 0 };
  let child;
  let timer;
  const { promise, resolve } = Promise.withResolvers();
  const cancel = () => resolve(failed);
  try {
    child = fork(new URL('./transfer.mjs', import.meta.url), [], {
      execArgv: [], windowsHide: true, stdio: ['ignore', 'ignore', 'ignore', 'ipc'],
    });
    child.on('error', cancel);
    child.once('exit', cancel);
    child.once('message', resolve);
    signal?.addEventListener('abort', cancel, { once: true });
    timer = setTimeout(() => resolve({ status: 'timeout', events: 0 }), REQUEST_LIMIT_MS);
    child.send(data, error => { if (error) cancel(); });
    return await promise;
  } catch {
    return failed;
  } finally {
    clearTimeout(timer);
    signal?.removeEventListener('abort', cancel);
    if (child) {
      if (child.connected) child.disconnect();
      if (child.exitCode === null && child.signalCode === null && child.pid && !child.kill()) {
        console.warn('::warning::MSI diagnostic transfer did not stop cleanly.');
      }
      child.unref();
    }
  }
}
