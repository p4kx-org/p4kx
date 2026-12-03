// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { execFile } from 'node:child_process';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';
import { isMainThread, Worker, parentPort, workerData } from 'node:worker_threads';

const ROLE = 'msi-native-client-sample';
const SAMPLE_MILLISECONDS = 2_000;
const REFRESH_MILLISECONDS = 30_000;
const CLIENT_IMAGES = new Set(['msiexec.exe', 'p4kx.exe']);
const PROBE = fileURLToPath(new URL('./msi-native-client-probe.ps1', import.meta.url));

function validClient({ pid, started_utc_ms }) {
  return Number.isInteger(pid) && pid > 0 && pid <= 0x7fffffff &&
    Number.isSafeInteger(started_utc_ms) && started_utc_ms > 0;
}

function status(state) {
  return { state, cpu_ms: null };
}

function sanitize(result) {
  if (result === null || typeof result !== 'object' ||
      Object.keys(result).length !== 2 || !Object.hasOwn(result, 'cpu_ms')) return status('unavailable');
  const { state, cpu_ms } = result;
  if (state === 'running' || state === 'exited') {
    return Number.isSafeInteger(cpu_ms) && cpu_ms >= 0 ? { state, cpu_ms } : status('unavailable');
  }
  return cpu_ms === null && ['missing', 'identity-mismatch', 'unavailable', 'timed-out'].includes(state)
    ? { state, cpu_ms } : status('unavailable');
}

function queryWindowsClient({ pid, started_utc_ms }, image) {
  return new Promise((resolve) => {
    execFile('pwsh.exe', [
      '-NoLogo', '-NoProfile', '-NonInteractive', '-File', PROBE,
      '-ClientPid', String(pid), '-StartedUtcMs', String(started_utc_ms), '-ImageName', image,
    ], {
      windowsHide: true, maxBuffer: 1024, timeout: SAMPLE_MILLISECONDS, killSignal: 'SIGKILL',
    }, (error, stdout) => {
      if (error) {
        resolve(status(error.killed && error.code === null ? 'timed-out' : 'unavailable'));
        return;
      }
      try { resolve(sanitize(JSON.parse(stdout))); }
      catch { resolve(status('unavailable')); }
    });
  });
}

function probeWindowsClient(client, image) {
  return new Promise((resolve) => {
    const worker = new Worker(new URL(import.meta.url), { workerData: { role: ROLE, client, image } });
    worker.once('message', resolve);
    worker.once('error', () => resolve(status('unavailable')));
    worker.once('exit', () => resolve(status('unavailable')));
    worker.unref();
  });
}

/** Samples one authenticated native client at a time without delaying lifecycle evidence. */
export function createNativeClientSampler(
  probe = probeWindowsClient, now = () => performance.now(),
) {
  let current = null;
  let inFlight = null;
  return (client, image = 'msiexec.exe') => {
    if (!client || !validClient(client) || !CLIENT_IMAGES.has(image)) return null;
    const time = now();
    const { pid, started_utc_ms } = client;
    if (pid !== current?.pid || started_utc_ms !== current?.started_utc_ms || image !== current?.image) {
      current = { pid, started_utc_ms, image, next: time, result: null };
    }

    if (!inFlight && time >= current.next) {
      const observed = current;
      observed.next = time + REFRESH_MILLISECONDS;
      inFlight = { observed, until: time + SAMPLE_MILLISECONDS };
      const save = (result) => {
        observed.result = sanitize(result);
        inFlight = null;
      };
      void Promise.resolve().then(() => probe({ pid, started_utc_ms }, image)).then(save, () => save(status('unavailable')));
    }

    const result = inFlight?.observed === current && time >= inFlight.until
      ? status('timed-out') : current.result;
    return result ? { pid, started_utc_ms, ...result } : null;
  };
}

if (!isMainThread && workerData?.role === ROLE && validClient(workerData.client) && CLIENT_IMAGES.has(workerData.image)) {
  parentPort.postMessage(await queryWindowsClient(workerData.client, workerData.image));
}
