// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { fork } from 'node:child_process';

const REQUEST_LIMIT_MS = 10000;
const FAILED = { status: 'failed', events: 0 };

/** Keep at most one request outstanding, even if a native call outlives cancellation. */
function openChannel(warn) {
  const child = fork(new URL('./transfer.mjs', import.meta.url), [], {
    execArgv: [], windowsHide: true, stdio: ['ignore', 'ignore', 'ignore', 'ipc'],
  });
  let pending;
  let closed = false;

  function settle(result) {
    if (!pending) return;
    clearTimeout(pending.timer);
    pending.resolve(result);
    pending = undefined;
  }

  function close() {
    if (closed) return;
    closed = true;
    settle(FAILED);
    if (child.pid && child.exitCode === null && child.signalCode === null && !child.kill()) {
      warn('::warning::MSI diagnostic transfer did not stop cleanly.');
    }
    if (child.connected) child.disconnect();
    child.unref();
  }

  child.on('error', close);
  child.once('exit', close);
  child.once('disconnect', close);
  child.on('message', settle);

  function sendMessage(message) {
    try {
      child.send(message, error => { if (error) close(); });
    } catch {
      close();
    }
  }

  function send(data) {
    if (closed || pending) return Promise.resolve(FAILED);
    const { promise, resolve } = Promise.withResolvers();
    const timer = setTimeout(() => {
      // Keep the slot until the helper confirms that the worker exited.
      resolve({ status: 'timeout', events: 0 });
      sendMessage({ operation: 'cancel' });
    }, REQUEST_LIMIT_MS);
    pending = { resolve, timer };
    sendMessage(data);
    return promise;
  }

  return { send, close };
}

/** Start both killable helpers before the installer so a stuck sample cannot delay its return report. */
export async function openTransfers(task, warn) {
  const progress = openChannel(warn);
  let report;
  function close() {
    progress.close();
    report?.close();
  }
  try {
    report = openChannel(warn);
    const results = await Promise.all([progress, report].map(channel => channel.send({ operation: 'prepare', task })));
    if (results.some(result => result.status === 'timeout')) {
      warn('::error::MSI artifact client preparation timed out.');
    }
    if (results.some(result => result.status !== 'ready')) throw new Error('Missing artifact client.');
    return { progress, report, close };
  } catch (error) {
    close();
    throw error;
  }
}
