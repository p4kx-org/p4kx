// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { createHash } from 'node:crypto';
import { win32 } from 'node:path';

export const REPOSITORY = 'p4kx-org/p4kx';
const DIAGNOSTIC_REF = 'refs/heads/codex/msi-offhost-diagnostic';
const MAX_DEADLINE_MILLISECONDS = 35 * 60_000;
const MIN_ADMISSION_MILLISECONDS = 10_000;
const TARGETS = new Map([
  ['x86_64-pc-windows-msvc', { native: 'x64', journal: 'X64' }],
  ['aarch64-pc-windows-msvc', { native: 'arm64', journal: 'Arm64' }],
]);

export function utcMilliseconds(value) {
  if (typeof value !== 'string') return NaN;
  const fields = /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.(\d{1,7}))?(?:Z|\+00:00)$/u.exec(value);
  if (!fields) return NaN;
  const normalized = fields[1] + '.' + (fields[2] ?? '').padEnd(3, '0').slice(0, 3) + 'Z';
  const date = new Date(normalized);
  return Number.isFinite(date.getTime()) && date.toISOString() === normalized ? date.getTime() : NaN;
}

function absoluteWindowsPath(value) {
  return typeof value === 'string' && value.length <= 512 &&
    /^[A-Za-z]:[\\/][^<>:"|?*\x00-\x1f]*$/u.test(value);
}

function isTaskDirectory(temp, task) {
  if (!absoluteWindowsPath(temp) || !absoluteWindowsPath(task)) return false;
  const relative = win32.relative(temp, task);
  return relative !== '' && relative !== '..' && !relative.startsWith('..\\') && !win32.isAbsolute(relative);
}

export function configuration(env, runtime, now) {
  const { GITHUB_SHA: revision, GITHUB_RUN_ID: run, GITHUB_RUN_ATTEMPT: attempt,
    P4KX_TARGET: target, P4KX_PACKAGE_TASK: task, P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC: deadline,
    RUNNER_TRACKING_ID: tracking, P4KX_MSI_STATUS_TOKEN: token } = env;
  const architecture = TARGETS.get(target);
  const remaining = utcMilliseconds(deadline) - now;
  const positiveDecimal = /^[1-9][0-9]{0,19}$/u;
  if (env.GITHUB_ACTIONS !== 'true' || env.RUNNER_ENVIRONMENT !== 'github-hosted' ||
      env.GITHUB_REPOSITORY !== REPOSITORY || env.GITHUB_EVENT_NAME !== 'workflow_dispatch' ||
      env.GITHUB_REF_TYPE !== 'branch' || env.GITHUB_REF !== DIAGNOSTIC_REF ||
      runtime.platform !== 'win32' || !architecture || runtime.arch !== architecture.native ||
      !/^[0-9a-f]{40}$/u.test(revision) || !positiveDecimal.test(run) || !positiveDecimal.test(attempt) ||
      !/^[A-Za-z0-9_-]{1,128}$/u.test(tracking ?? '') || (typeof token !== 'string' || !/^[\x21-\x7e]+$/u.test(token)) ||
      !isTaskDirectory(env.RUNNER_TEMP, task) ||
      !Number.isFinite(remaining) || remaining < MIN_ADMISSION_MILLISECONDS || remaining > MAX_DEADLINE_MILLISECONDS) {
    throw new Error('The original manual native MSI diagnostic identity is unavailable.');
  }
  return {
    revision, run, attempt, target, task: win32.normalize(task), deadline, remaining,
    journalArch: architecture.journal,
    trackingDigest: createHash('sha256').update(tracking, 'utf8').digest('hex'),
    context: 'p4kx-msi-diagnostic/' + run + '/' + attempt + '/' + target,
    targetUrl: 'https://github.com/' + REPOSITORY + '/actions/runs/' + run,
  };
}
