// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { execFile } from 'node:child_process';
import { performance } from 'node:perf_hooks';
import { fileURLToPath } from 'node:url';
import { isMainThread, Worker, parentPort, workerData } from 'node:worker_threads';

const ROLE = 'msi-native-client-sample';
const PROBE_COMMAND_MILLISECONDS = 2_000;
const SAMPLE_MILLISECONDS = 2_500;
const REFRESH_MILLISECONDS = 30_000;
const CLIENT_IMAGES = new Set(['msiexec.exe', 'p4kx.exe', 'p4kx-mcp.exe']);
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
      windowsHide: true, maxBuffer: 1024, timeout: PROBE_COMMAND_MILLISECONDS, killSignal: 'SIGKILL',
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

function probeWindowsClient(client, image, signal) {
  const termination = AbortSignal.any([signal, AbortSignal.timeout(SAMPLE_MILLISECONDS)]);
  if (termination.aborted) return status('timed-out');
  return new Promise((resolve) => {
    const worker = new Worker(new URL(import.meta.url), { workerData: { role: ROLE, client, image } });
    let result = status('unavailable');
    const stop = () => {
      void worker.terminate().catch(() => {
        console.warn('Native MSI client probe could not be terminated.');
      });
    };
    worker.once('message', (message) => { result = message; });
    worker.once('error', () => { result = status('unavailable'); });
    worker.once('exit', () => {
      termination.removeEventListener('abort', stop);
      resolve(termination.aborted ? status('timed-out') : result);
    });
    termination.addEventListener('abort', stop, { once: true });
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

    if (inFlight && time >= inFlight.until && !inFlight.controller.signal.aborted) {
      inFlight.observed.result = status('timed-out');
      inFlight.controller.abort();
    }

    if (!inFlight && time >= current.next) {
      const observed = current;
      observed.next = time + REFRESH_MILLISECONDS;
      const controller = new AbortController();
      inFlight = { observed, controller, until: time + SAMPLE_MILLISECONDS };
      const save = (result) => {
        if (!controller.signal.aborted) observed.result = sanitize(result);
        inFlight = null;
      };
      void Promise.resolve().then(() => probe({ pid, started_utc_ms }, image, controller.signal))
        .then(save, () => save(status('unavailable')));
    }

    const result = current.result;
    return result ? { pid, started_utc_ms, ...result } : null;
  };
}

if (!isMainThread && workerData?.role === ROLE && validClient(workerData.client) && CLIENT_IMAGES.has(workerData.image)) {
  parentPort.postMessage(await queryWindowsClient(workerData.client, workerData.image));
}
