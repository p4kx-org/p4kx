// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { mkdir, readdir, rename } from 'node:fs/promises';
import { join } from 'node:path';

import { productTransitions } from '../msi-finish-relay/lifecycle-activity.mjs';

const POLL_MS = 150;

/** A fresh directory scopes acknowledgements to this invocation. */
export async function prepareSignals(task, warn) {
  const directory = join(task, 'finish-relay', 'product-signals');
  try {
    await mkdir(directory);
    return directory;
  } catch {
    warn('::warning::Product progress signals unavailable. Continuing periodic sampling.');
    return undefined;
  }
}

/** Wake the serial observer once per increasing worker journal number. */
export function watchSignals(directory, target, warn, request) {
  const limit = productTransitions(target).size;
  if (!directory || !limit) return () => {};
  let highest = 0;
  let requests = 0;
  let reading = false;
  let stopped = false;
  const timer = setInterval(async () => {
    if (reading || stopped) return;
    reading = true;
    try {
      const names = await readdir(directory);
      if (stopped) return;
      let latest = highest;
      for (const name of names) {
        if (/^[1-9][0-9]{0,3}\.wait$/u.test(name)) latest = Math.max(latest, Number.parseInt(name, 10));
      }
      if (latest > highest) {
        highest = latest;
        if (++requests === limit) clearInterval(timer);
        request(latest);
      }
    } catch {
      clearInterval(timer);
      warn('::warning::Product progress signals interrupted. Continuing periodic sampling.');
    } finally {
      reading = false;
    }
  }, POLL_MS);
  timer.unref();
  return () => {
    stopped = true;
    clearInterval(timer);
  };
}

/** Only release the waiter for the exact journal event included in an acknowledged upload. */
export function confirmSignal(directory, event, sample, warn) {
  void rename(join(directory, `${event}.wait`), join(directory, `${event}.sent-${sample}`)).catch(error => {
    if (error.code !== 'ENOENT') warn('::warning::Could not acknowledge a Product progress signal.');
  });
}
