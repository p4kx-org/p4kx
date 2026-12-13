// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readdir, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import process from 'node:process';
import test from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';

import { prepareSignals, watchSignals } from './boundaries.mjs';
import { nextInterval, observe } from './observe.mjs';
import { MAX_SAMPLES } from './sampling.mjs';

async function signals(t) {
  const root = process.env.P4KX_MSI_RELAY_TEST_ROOT;
  assert.ok(root, 'Provide a private test directory');
  const task = await mkdtemp(join(root, 'signals-'));
  t.after(() => rm(task, { recursive: true, force: true, maxRetries: 5 }));
  await mkdir(join(task, 'finish-relay'));
  const directory = await prepareSignals(task, assert.fail);
  assert.equal(await prepareSignals(task, () => {}), undefined);
  return directory;
}

async function until(check) {
  const limit = Date.now() + 4000;
  while (!await check()) {
    assert.ok(Date.now() < limit, 'missing observer transition');
    await delay(25);
  }
}

function serialObserver(t, directory) {
  const requests = [];
  let active;
  const identity = { target: 'x86_64-pc-windows-msvc' };
  const stop = observe({ identity, owner: { began: Date.now() } }, { log() {}, warn: assert.fail }, {
    send(data) {
      assert.equal(active, undefined, 'only one upload may be active');
      return new Promise(resolve => {
        active = resolve;
        requests.push({ sequence: data.sequence, reply(result) { active = undefined; resolve(result); } });
      });
    },
    close() {},
  }, directory);
  t.after(stop);
  return { requests, stop };
}

test('Product keeps three-second gaps across upgrade and reserves late signals under the shared cap', () => {
  assert.equal(nextInterval('Path', 59_999, 10, 0), 3000);
  assert.equal(nextInterval('Path', 60_000, 10, 0), 15000);
  for (const signals of [0, 6, 7]) {
    let elapsed = 0;
    let samples = 1;
    while (samples <= MAX_SAMPLES) {
      const interval = nextInterval('Product', elapsed, samples, signals);
      if (interval === null) break;
      if (elapsed < 120_000) assert.equal(interval, 3000);
      else assert.ok(interval >= 15000);
      elapsed += interval;
      samples++;
    }
    assert.equal(samples + signals, MAX_SAMPLES);
    assert.ok(elapsed >= 600_000 && elapsed < 601_000);
  }
  assert.equal(nextInterval('Product', 600_000, 63, 1), null);
  assert.equal(nextInterval('Product', 600_000, 63, 0), 15000);
});

test('the watcher wakes for every native operation and stops at the host limit', async t => {
  for (const [target, count] of [['x86_64-pc-windows-msvc', 6], ['aarch64-pc-windows-msvc', 7]]) {
    const directory = await signals(t);
    const requests = [];
    t.after(watchSignals(directory, target, assert.fail, event => requests.push(event)));
    for (let event = 1; event <= count; event++) {
      await writeFile(join(directory, `${event}.wait`), '');
      await until(() => requests.length === event);
    }
    await writeFile(join(directory, `${count + 1}.wait`), '');
    await delay(500);
    assert.deepEqual(requests, Array.from({ length: count }, (_, i) => i + 1));
  }
});

test('a queued boundary wakes a fresh serial sample, never accepting an earlier or timed-out upload', async t => {
  const directory = await signals(t);
  const { requests } = serialObserver(t, directory);
  await writeFile(join(directory, '2.wait'), '');
  await delay(500);
  assert.equal(requests.length, 1);
  requests[0].reply({ status: 'timeout', events: 2, boundary: 2 });
  await until(() => requests.length === 2);
  await writeFile(join(directory, '4.wait'), '');
  requests[1].reply({ status: 'observed', acknowledged: true, events: 2, boundary: 2 });
  await until(() => requests.length === 3);
  await until(async () => (await readdir(directory)).includes('2.sent-2'));
  assert.deepEqual((await readdir(directory)).sort(), ['2.sent-2', '4.wait']);
  requests[2].reply({ status: 'observed', acknowledged: true, events: 4, boundary: 4 });
  await until(async () => (await readdir(directory)).includes('4.sent-3'));
  assert.deepEqual(requests.map(request => request.sequence), [1, 2, 3]);
});

test('stopping during an upload prevents a late reply from creating a local acknowledgement', async t => {
  const directory = await signals(t);
  const { requests, stop } = serialObserver(t, directory);
  await writeFile(join(directory, '2.wait'), '');
  stop();
  requests[0].reply({ status: 'observed', acknowledged: true, events: 2, boundary: 2 });
  await delay(250);
  assert.deepEqual(await readdir(directory), ['2.wait']);
  assert.equal(requests.length, 1);
});
