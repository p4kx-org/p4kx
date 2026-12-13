// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { fork } from 'node:child_process';

const REQUEST_LIMIT_MS = 10000;
const FAILED = { status: 'failed', events: 0 };

/** Keep at most one request outstanding, even if a native call outlives cancellation. */
function openChannel(warn, start) {
  const child = start(new URL('./transfer.mjs', import.meta.url), [], {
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
      pending.timedOut = true;
      resolve({ status: 'timeout', events: 0 });
      sendMessage({ operation: 'cancel' });
    }, REQUEST_LIMIT_MS);
    pending = { resolve, timer, timedOut: false };
    sendMessage(data);
    return promise;
  }

  return {
    send, close,
    get failure() {
      if (closed) return 'IPC channel closed';
      if (pending?.timedOut) return 'worker exit unconfirmed after cancellation';
      return undefined;
    },
  };
}

function progressChannel(primary, standby, warn) {
  const channels = [primary, standby];
  return {
    send(data) {
      // The observer sends a fresh sequence only after the preceding request settles.
      while (channels[0]?.failure) {
        const reason = channels[0].failure;
        channels.shift().close();
        const next = channels.length
          ? 'Checking the prepared standby for this sample.'
          : 'No MSI progress helper remains. Shell return reporting is independent.';
        warn(`::warning::Retiring MSI progress helper (${reason}). ${next}`);
      }
      return channels[0]?.send(data) ?? Promise.resolve(FAILED);
    },
    close() {
      for (const channel of channels.splice(0)) channel.close();
    },
  };
}

/** Prepare two progress helpers and a dedicated shell return helper before installation. */
export async function openTransfers(task, warn, start = fork) {
  const channels = [];
  function close() {
    for (const channel of channels) channel.close();
  }
  function prepareChannel() {
    const channel = openChannel(warn, start);
    channels.push(channel);
    return channel;
  }
  try {
    const primary = prepareChannel();
    const standby = prepareChannel();
    const report = prepareChannel();
    const results = await Promise.all(channels.map(channel => channel.send({ operation: 'prepare', task })));
    if (results.some(result => result.status === 'timeout')) {
      warn('::error::MSI artifact client preparation timed out.');
    }
    if (results.some(result => result.status !== 'ready') || channels.some(channel => channel.failure)) {
      throw new Error('Missing artifact client.');
    }
    return { progress: progressChannel(primary, standby, warn), report, close };
  } catch (error) {
    close();
    throw error;
  }
}
