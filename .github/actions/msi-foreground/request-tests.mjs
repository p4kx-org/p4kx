// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import test from 'node:test';

import { openTransfers } from './request.mjs';

function harness(t) {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const children = [];
  const warnings = [];
  function start() {
    const child = Object.assign(new EventEmitter(), {
      pid: children.length + 1, exitCode: null, signalCode: null, connected: true,
      sent: [], stopped: false, released: false,
      send(data) {
        this.sent.push(data);
        if (data.operation === 'prepare') queueMicrotask(() => this.emit('message', { status: 'ready' }));
        return true;
      },
      kill() { this.stopped = true; return true; },
      disconnect() { this.connected = false; this.emit('disconnect'); },
      unref() { this.released = true; },
    });
    children.push(child);
    return child;
  }
  const open = (spawn = start) => openTransfers('task', message => warnings.push(message), spawn);
  return { children, warnings, start, open };
}

const sample = sequence => ({ operation: 'publish', sequence });
const observed = { status: 'observed', events: 2, acknowledged: true };

test('late replies on a retired IPC channel cannot acknowledge a newer sample or the return', async t => {
  const { open, children, warnings } = harness(t);
  const transfers = await open();
  t.after(transfers.close);
  const [first, spare, report] = children;
  const timedOut = transfers.progress.send(sample(1));
  t.mock.timers.tick(10000);
  assert.equal((await timedOut).status, 'timeout');
  const second = transfers.progress.send(sample(2));
  assert.equal(first.stopped, true);
  assert.equal(first.released, true);
  assert.deepEqual(first.sent.slice(1), [sample(1), { operation: 'cancel' }]);
  assert.deepEqual(spare.sent.slice(1), [sample(2)]);
  first.emit('message', observed);
  first.emit('exit', 0);
  spare.emit('message', { status: 'failed', events: 0 });
  assert.equal((await second).status, 'failed');
  const third = transfers.progress.send(sample(3));
  spare.emit('message', observed);
  assert.deepEqual(await third, observed);
  transfers.progress.close();
  assert.equal(spare.stopped, true);
  assert.equal(report.stopped, false);
  const returned = transfers.report.send({ operation: 'return' });
  spare.emit('message', observed);
  report.emit('message', { status: 'reported' });
  assert.equal((await returned).status, 'reported');
  assert.equal(warnings.length, 1);
  assert.match(warnings[0], /worker exit unconfirmed after cancellation.*standby/u);
});

test('a completed cancellation frees the original channel and ordinary overlap cannot consume the standby', async t => {
  const { open, children, warnings } = harness(t);
  const transfers = await open();
  t.after(transfers.close);
  const [first, spare] = children;
  const one = transfers.progress.send(sample(1));
  assert.equal((await transfers.progress.send(sample(2))).status, 'failed');
  t.mock.timers.tick(10000);
  assert.equal((await one).status, 'timeout');
  first.emit('message', observed);
  const three = transfers.progress.send(sample(3));
  first.emit('message', { status: 'waiting' });
  assert.equal((await three).status, 'waiting');
  assert.deepEqual(first.sent.slice(1), [sample(1), { operation: 'cancel' }, sample(3)]);
  assert.equal(spare.sent.length, 1);
  assert.deepEqual(warnings, []);
});

test('dead IPC and a blocked standby exhaust progress once without consuming the return helper', async t => {
  const { open, children, warnings } = harness(t);
  const transfers = await open();
  const [first, spare, report] = children;
  const one = transfers.progress.send(sample(1));
  first.disconnect();
  assert.equal((await one).status, 'failed');
  spare.send = () => false;
  const two = transfers.progress.send(sample(2));
  t.mock.timers.tick(10000);
  assert.equal((await two).status, 'timeout');
  for (const sequence of [3, 4, 5]) {
    assert.equal((await transfers.progress.send(sample(sequence))).status, 'failed');
  }
  assert.equal(children.length, 3);
  assert.equal(warnings.length, 2);
  assert.match(warnings[0], /IPC channel closed/u);
  assert.match(warnings[1], /No MSI progress helper remains/u);
  assert.equal(report.sent.length, 1);
  assert.equal(report.stopped, false);
  const returned = transfers.report.send({ operation: 'return' });
  transfers.close();
  transfers.close();
  assert.equal((await returned).status, 'failed');
  assert.ok(children.every(child => child.stopped && child.released && !child.connected));
});

test('partial helper startup and a lost preparation reply both close every acquired channel', async t => {
  const { open, start, children } = harness(t);
  await assert.rejects(open(() => {
    if (children.length === 2) throw new Error('spawn failed');
    return start();
  }), /spawn failed/u);
  assert.ok(children.every(child => child.released));
  const opening = open();
  children.at(-2).emit('error', new Error('IPC failed'));
  await assert.rejects(opening, /Missing artifact client/u);
  assert.ok(children.every(child => child.released));
});
