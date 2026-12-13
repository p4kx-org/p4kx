// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { fork } from 'node:child_process';

const MAX_PENDING_BYTES = 512 * 1024;
const MAX_PENDING_MESSAGES = 256;
const CLOSE_LIMIT_MS = 1000;

/** Keep runner backpressure outside the shell, transfer timers and exit handler. */
export function openConsole() {
  const pending = [];
  let size = 0;
  let writing = false;
  let closing = false;
  let lost = false;
  let stopped = false;
  let child;
  const done = Promise.withResolvers();

  function stop(failed) {
    if (stopped) return;
    stopped = true;
    lost ||= failed;
    if (child?.connected) child.disconnect();
    if (child?.pid && child.exitCode === null && child.signalCode === null) child.kill();
    child?.unref();
    done.resolve();
  }

  function send() {
    if (!child?.connected || writing) return;
    const message = pending.shift();
    if (!message) {
      if (closing) child.disconnect();
      return;
    }
    size -= message.bytes.length;
    writing = true;
    try {
      child.send(message, error => { if (error) stop(true); });
    } catch {
      stop(true);
    }
  }

  try {
    child = fork(new URL('./console-writer.mjs', import.meta.url), [], {
      env: {}, execArgv: [], serialization: 'advanced', windowsHide: true,
      stdio: ['ignore', 1, 2, 'ipc'],
    });
    child.on('error', () => stop(true));
    child.once('exit', code => stop(code !== 0 || !closing || writing || pending.length > 0));
    child.on('message', () => {
      writing = false;
      send();
    });
  } catch {
    stop(true);
  }

  function write(stream, bytes) {
    if (!child?.connected || closing) {
      lost = true;
      return;
    }
    if (bytes.length > MAX_PENDING_BYTES) {
      bytes = Buffer.from(bytes.subarray(-MAX_PENDING_BYTES));
      lost = true;
    }
    while (pending.length >= MAX_PENDING_MESSAGES || size + bytes.length > MAX_PENDING_BYTES) {
      size -= pending.shift().bytes.length;
      lost = true;
    }
    pending.push({ stream, bytes });
    size += bytes.length;
    send();
  }

  return {
    write,
    log: text => write('stdout', Buffer.from(text + '\n')),
    warn: text => write('stderr', Buffer.from(text + '\n')),
    async close() {
      closing = true;
      send();
      const timer = setTimeout(() => stop(true), CLOSE_LIMIT_MS);
      await done.promise;
      clearTimeout(timer);
      return { lost };
    },
  };
}
