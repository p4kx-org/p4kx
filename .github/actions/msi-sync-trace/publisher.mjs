// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdir, open, rename, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import process from 'node:process';
import { setTimeout as delay } from 'node:timers/promises';
import { pathToFileURL } from 'node:url';

const TARGETS = ['x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc'];
const HASH = /^[a-f0-9]{64}$/u;
const DECIMAL = /^[1-9][0-9]{0,17}$/u;
const UPLOAD_MILLISECONDS = 12_000;
const STAGES = [
  'initial-install', 'installed-state', 'installed-runtime', 'installed-registry', 'feature-noop',
  'feature-noop-reserved', 'feature-noop-log', 'rollback-disabled', 'rollback-disabled-proof',
  'repair', 'repair-proof', 'rollback-prepare', 'rollback', 'rollback-proof', 'upgrade',
];
const ORDER = [...STAGES.flatMap((phase) => {
  const events = [[phase, 'begin']];
  if (phase === 'feature-noop' || phase === 'upgrade') {
    events.push([phase+'-client','begin'], [phase+'-wait','begin'], [phase+'-wait','end'], [phase+'-client','end']);
  }
  return [...events, [phase, 'end']];
})];

const hash = (bytes) => createHash('sha256').update(bytes).digest('hex');

async function smallFile(path, maximum) {
  const file = await open(path, 'r');
  try {
    const stat = await file.stat();
    if (!stat.isFile() || stat.size < 1 || stat.size > maximum) throw new Error('Invalid checkpoint input size.');
    const bytes = Buffer.alloc(stat.size + 1);
    const result = await file.read(bytes, 0, bytes.length, 0);
    if (result.bytesRead !== stat.size) throw new Error('Checkpoint input changed while reading.');
    return bytes.subarray(0, stat.size);
  } finally { await file.close(); }
}

export async function readBinding(task, inputs, workspace, identity, producerRun) {
  const admissionBytes = await smallFile(join(task, 'comparison-inputs.json'), 8192);
  const admission = JSON.parse(admissionBytes);
  if (!TARGETS.includes(identity.target) || !/^[a-f0-9]{40}$/u.test(identity.revision) ||
    !DECIMAL.test(identity.run) || !DECIMAL.test(identity.attempt) || admission.leg !== 'synchronous' ||
    (producerRun !== undefined && admission.producer_run !== producerRun) ||
    Object.entries(identity).some(([key, value]) => admission[key] !== value)) {
    throw new Error('Synchronous marker admission differs from the native job.');
  }
  const bytes = await smallFile(join(inputs, 'windows-build-' + identity.target, 'msi-comparison-inputs.json'), 65536);
  const inventory = JSON.parse(bytes);
  if (hash(bytes) !== admission.manifests[identity.target] || inventory.target !== identity.target ||
    inventory.revision !== identity.revision || inventory.producer_run !== admission.producer_run) {
    throw new Error('Synchronous marker package inventory differs from admission.');
  }
  const msis = Object.keys(inventory.files).filter((path) => /^package\/[^/]+\.msi$/u.test(path));
  if (msis.length !== 1) throw new Error('Synchronous trace requires one admitted native MSI.');
  const binding = {
    admission_sha256: hash(admissionBytes), inventory_sha256: hash(bytes),
    worker_sha256: hash(await smallFile(join(workspace, '.github/scripts/check-msi.ps1'), 131072)),
    msi_sha256: inventory.files[msis[0]], registry_fixture_sha256: inventory.files['comparison/p4kx-msi-registry-fixture.exe'],
  };
  if (Object.values(binding).some((value) => typeof value !== 'string' || !HASH.test(value))) throw new Error('Missing checkpoint identity.');
  return binding;
}

function exactKeys(object, keys) {
  return object && typeof object === 'object' && !Array.isArray(object) &&
    Object.keys(object).length === keys.length && keys.every((key) => Object.hasOwn(object, key));
}

export async function boundedPublication(operation, milliseconds = UPLOAD_MILLISECONDS) {
  let timer;
  try {
    return await Promise.race([operation(), new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error('MSI checkpoint publication timed out.')), milliseconds);
    })]);
  } finally { clearTimeout(timer); }
}

async function remoteAck(name, bytes, directory, upload, deadline) {
  // With skipArchive the artifact service names the upload after the local file.
  const path = join(directory, name);
  await writeFile(path, bytes, {flag:'wx'});
  const budget = deadline === undefined ? UPLOAD_MILLISECONDS : Math.min(UPLOAD_MILLISECONDS, deadline - Date.now());
  if (budget <= 0) throw new Error('MSI receipt observation expired before upload.');
  const remote = await boundedPublication(() => upload(name, path, directory), budget);
  const digest = hash(bytes);
  if (!remote || !Number.isSafeInteger(remote.id) || remote.id <= 0 || remote.digest !== digest) {
    throw new Error('Provider did not confirm the requested marker digest and artifact ID.');
  }
  return {request_sha256:digest, artifact_digest:remote.digest, artifact_id:String(remote.id)};
}

export function matchesSource(request, identity, binding) {
  return Object.keys(identity).every((key) => request[key] === identity[key]) &&
    exactKeys(request.binding, Object.keys(binding)) &&
    Object.keys(binding).every((key) => request.binding[key] === binding[key]);
}

export function markerName(request, identity, binding, sequence) {
  const expected = ORDER[sequence - 1];
  const identities = Object.keys(identity);
  const client = typeof request.phase === 'string' && request.phase.endsWith('-wait') ? ['client_pid'] : [];
  if (!exactKeys(request, ['schema','role','leg',...identities,'sequence','phase','status','utc_ms',...client,'binding','native_completion_unproven','mutation_authority']) ||
    request.schema !== 1 || request.role !== 'native-msi-sync-marker' || request.leg !== 'synchronous' ||
    request.sequence !== sequence || !Number.isSafeInteger(request.utc_ms) || request.utc_ms <= 0 ||
    (client.length && (!Number.isSafeInteger(request.client_pid) || request.client_pid <= 0)) ||
    request.native_completion_unproven !== true || request.mutation_authority !== false ||
    !matchesSource(request, identity, binding) || !expected ||
    (request.status === 'error'
      ? !(expected[1] === 'end' && request.phase === expected[0] ||
          ['feature-noop','upgrade'].includes(request.phase) && [request.phase+'-client', request.phase+'-wait'].includes(expected[0]))
      : request.phase !== expected[0] || request.status !== expected[1])) {
    throw new Error('Invalid source, phase, sequence or authority in synchronous marker.');
  }
  return ['msi-sync', identity.run, identity.attempt, identity.target, String(sequence).padStart(2, '0'), request.phase, request.status].join('-') + '.json';
}

export async function publishRequest(path, directory, identity, binding, sequence, upload) {
  const bytes = await smallFile(path, 4096);
  const request = JSON.parse(bytes);
  const name = markerName(request, identity, binding, sequence);
  const receipt = await remoteAck(name, bytes, directory, upload);
  return {terminal:request.status === 'error' || sequence === ORDER.length, ack:{role:'native-msi-sync-ack', sequence, ...receipt}};
}

export async function confirmedUpload(client, name, path, root) {
  const size = (await smallFile(path, 4096)).length;
  const uploaded = await client.uploadArtifact(name, [path], root, {retentionDays:30, skipArchive:true});
  const cutoff = Date.now() + UPLOAD_MILLISECONDS;
  while (true) {
    let found;
    try {
      ({artifact:found} = await client.getArtifact(name));
    } catch (error) {
      if (error.name !== 'ArtifactNotFoundError' || Date.now() >= cutoff) throw error;
      await delay(150);
      continue;
    }
    const digest = found?.digest?.replace(/^sha256:/u, '');
    if (found?.name !== name || found.id !== uploaded.id || found.size !== size || digest !== uploaded.digest) {
      throw new Error('Artifact service metadata differs from the finalized checkpoint.');
    }
    return {id:found.id, digest};
  }
}

async function uploader() {
  const { DefaultArtifactClient } = await import('@actions/artifact');
  const client = new DefaultArtifactClient();
  return (name, path, root) => confirmedUpload(client, name, path, root);
}

export async function armPublisher(directory, identity, binding) {
  const name = ['msi-sync', identity.run, identity.attempt, identity.target, 'armed.json'].join('-');
  const bytes = Buffer.from(JSON.stringify({schema:1, role:'native-msi-sync-armed', ...identity, leg:'synchronous', binding,
    native_completion_unproven:true, mutation_authority:false}));
  await remoteAck(name, bytes, directory, await uploader());
}

export async function publishNoopAckDelivery(directory, identity, binding, ack, upload, deadline, waitMilliseconds = 15_000) {
  const cutoff = Math.min(deadline, Date.now() + waitMilliseconds);
  const stem = String(ack.sequence).padStart(2, '0');
  const file = join(directory, stem + '.consumed.json');
  const expected = Buffer.from(JSON.stringify(ack));
  async function report(state) {
    const name = ['msi-sync', identity.run, identity.attempt, identity.target, stem, 'ack', state].join('-') + '.json';
    const bytes = Buffer.from(JSON.stringify({schema:1, role:'native-msi-sync-ack-delivery', ...identity, leg:'synchronous',
      phase:'feature-noop', status:'end', state, utc_ms:Date.now(), binding, ack,
      native_completion_unproven:true, mutation_authority:false}));
    await remoteAck(name, bytes, directory, upload, deadline);
  }
  await report('written');
  while (true) {
    let observed;
    try { observed = await smallFile(file, 2048); }
    catch (error) {
      if (error.code !== 'ENOENT') throw error;
      if (Date.now() >= cutoff) { await report('unobserved'); return; }
      await delay(50);
      continue;
    }
    await report(observed.equals(expected) ? 'consumed' : 'mismatch');
    return;
  }
}

async function serve(task, directory, identity) {
  const binding = await readBinding(task, process.env.P4KX_WINDOWS_INPUTS, process.env.GITHUB_WORKSPACE, identity);
  const upload = await uploader();
  const cutoff = Date.parse(process.env.P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC);
  if (!Number.isFinite(cutoff) || cutoff <= Date.now() || cutoff - Date.now() > 35 * 60_000) throw new Error('Invalid trace deadline.');
  for (let sequence = 1; sequence <= ORDER.length; sequence += 1) {
    const stem = join(directory, String(sequence).padStart(2, '0'));
    const request = stem + '.request.json';
    while (true) {
      if (Date.now() >= cutoff) throw new Error('The synchronous trace expired.');
      try {
        const { ack, terminal } = await publishRequest(request, directory, identity, binding, sequence, upload);
        await writeFile(stem + '.ack.tmp', JSON.stringify(ack), {flag:'wx'});
        await rename(stem + '.ack.tmp', stem + '.ack.json');
        if (!terminal && ORDER[sequence-1][0] === 'feature-noop' && ORDER[sequence-1][1] === 'end') {
          // Receipt observation runs alongside the next native phase and grants no execution authority.
          void publishNoopAckDelivery(directory, identity, binding, ack, upload, cutoff)
            .catch((error) => console.error('MSI receipt observation failed:', error.message));
        }
        if (terminal) return binding;
        break;
      } catch (error) {
        if (error.code !== 'ENOENT') { await writeFile(stem + '.failed', 'publication-refused', {flag:'wx'}); throw error; }
        await delay(50);
      }
    }
  }
}

async function main() {
  const env = process.env;
  if (env.GITHUB_EVENT_NAME !== 'workflow_dispatch' || env.GITHUB_REF_TYPE !== 'branch' ||
    env.MSI_COMPARISON_LEG !== 'synchronous' || env.RUNNER_ENVIRONMENT !== 'github-hosted' || !env.RUNNER_TRACKING_ID) {
    throw new Error('The synchronous trace requires a manual native comparison.');
  }
  const identity = {revision:env.GITHUB_SHA, run:env.GITHUB_RUN_ID, attempt:env.GITHUB_RUN_ATTEMPT, target:env.P4KX_TARGET};
  const task = env.P4KX_PACKAGE_TASK;
  const directory = join(task, 'sync-markers');
  if (process.argv[2] === '--serve') {
    const binding = await serve(task, directory, identity);
    const { readSynchronousActivity: read } = await import('./lifecycle-activity.mjs');
    const { relaySynchronousActivity } = await import('./activity-relay.mjs');
    const deadline = env.P4KX_MSI_DIAGNOSTIC_DEADLINE_UTC;
    await relaySynchronousActivity({task, identity, binding, deadline, read});
    // A stalled diagnostic read must not keep this detached publisher alive after its deadline.
    process.exit(0);
  }
  const binding = await readBinding(task, env.P4KX_WINDOWS_INPUTS, env.GITHUB_WORKSPACE, identity);
  await mkdir(directory);
  const staged = join(task, 'finish-relay', 'publisher.mjs');
  const publisher = await import(pathToFileURL(staged).href);
  await publisher.armPublisher(directory, identity, binding);
  const child = spawn(process.execPath, [staged, '--serve'], {detached:true, stdio:'ignore', windowsHide:true});
  await new Promise((resolve, reject) => { child.once('error', reject); child.once('spawn', resolve); });
  child.unref();
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((error) => { console.error(error.message); process.exit(1); });
}
