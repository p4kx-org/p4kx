// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { mkdir, mkdtemp, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import test from 'node:test';
import { boundedPublication, confirmedUpload, publishNoopAckDelivery, publishRequest, readBinding } from './publisher.mjs';

const identity = {revision:'a'.repeat(40), run:'123', attempt:'1', target:'aarch64-pc-windows-msvc'};
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex');
const put = (path, value) => writeFile(path, JSON.stringify(value));

async function setup(t) {
  const root = await mkdtemp(join(tmpdir(), 'p4kx-msi-sync-'));
  t.after(() => rm(root, {recursive:true, force:true}));
  const bundle = join(root, 'windows-build-' + identity.target);
  const scripts = join(root, '.github/scripts');
  await mkdir(bundle);
  await mkdir(scripts, {recursive:true});
  await writeFile(join(scripts, 'check-msi.ps1'), 'fixture worker');
  const inventory = {target:identity.target, revision:identity.revision, producer_run:'122', files:{
    'package/example.msi':'b'.repeat(64), 'comparison/p4kx-msi-registry-fixture.exe':'c'.repeat(64),
  }};
  await put(join(bundle, 'msi-comparison-inputs.json'), inventory);
  const admission = {leg:'synchronous', ...identity, producer_run:'122', manifests:{[identity.target]:hash(JSON.stringify(inventory))}};
  await put(join(root, 'comparison-inputs.json'), admission);
  const binding = await readBinding(root, root, root, identity);
  const marker = {schema:1, role:'native-msi-sync-marker', leg:'synchronous', ...identity, sequence:1, phase:'initial-install', status:'begin',
    binding, utc_ms:Date.now(), native_completion_unproven:true, mutation_authority:false};
  const request = join(root, '01.request.json');
  await put(request, marker);
  return {root, binding, marker, request, admission, bundle};
}

test('the service acknowledges only the exact hash of the named raw file and returns its artifact ID', async (t) => {
  const {root, binding, marker, request} = await setup(t);
  const result = await publishRequest(request, root, identity, binding, 1, async (name, path) => {
    assert.equal(basename(path), name);
    assert.match(name, /123-1-aarch64-pc-windows-msvc-01-initial-install-begin\.json$/u);
    const bytes = await readFile(path);
    assert.deepEqual(JSON.parse(bytes), marker);
    assert.equal(marker.binding.msi_sha256, 'b'.repeat(64));
    assert.equal(marker.binding.registry_fixture_sha256, 'c'.repeat(64));
    assert.equal(marker.binding.worker_sha256, hash('fixture worker'));
    return {id:133, digest:hash(bytes)};
  });
  assert.equal(result.terminal, false);
  assert.equal(result.ack.artifact_id, '133');
  assert.equal(result.ack.request_sha256, hash(await readFile(request)));
  assert.equal(result.ack.artifact_digest, result.ack.request_sha256);
});

for (const remote of [{id:12, digest:'0'.repeat(64)}, {id:0, digest:'0'.repeat(64)}, undefined]) {
  test('refuses a provider response without both the matching digest and ID: ' + JSON.stringify(remote), async (t) => {
    const {root, binding, request} = await setup(t);
    await assert.rejects(publishRequest(request, root, identity, binding, 1, async () => remote), /Provider did not confirm/u);
  });
}

test('positive confirmation requires matching remote metadata as well as a finalized upload', async (t) => {
  const {root, request} = await setup(t);
  const bytes = await readFile(request);
  const digest = hash(bytes);
  const name = basename(request);
  const artifact = {id:854, name, size:bytes.length, digest:'sha256:'+digest};
  const client = {
    async uploadArtifact(file, paths, directory, options) {
      assert.equal(file, name); assert.deepEqual(paths, [request]); assert.equal(directory, root);
      assert.deepEqual(options, {retentionDays:30, skipArchive:true}); return {id:854, digest};
    },
    async getArtifact(file) { assert.equal(file, name); return {artifact}; },
  };
  assert.deepEqual(await confirmedUpload(client,name,request,root), {id:854,digest});
  for (const change of [{name:'wrong'}, {id:855}, {digest:'sha256:'+'5'.repeat(64)}, {size:4}]) {
    const different = {...client, getArtifact:async () => ({artifact:{...artifact,...change}})};
    await assert.rejects(confirmedUpload(different,name,request,root), /metadata differs/u);
  }
});

test('keeps provider calls bounded even when the SDK never returns', async () => {
  await assert.rejects(boundedPublication(() => new Promise(() => {}), 25), /timed out/u);
});

test('accepts ordered confirmations for both native client waits', async (t) => {
  const {root, binding, marker, request} = await setup(t);
  const phases = ['initial-install','installed-state','installed-runtime','installed-registry','feature-noop',
    'feature-noop-reserved','feature-noop-log','rollback-disabled','rollback-disabled-proof','repair','repair-proof','rollback-prepare','rollback','rollback-proof','upgrade'];
  const steps = phases.flatMap((phase) => {
    const nested = ['feature-noop','upgrade'].includes(phase) ?
      [[phase+'-client','begin'],[phase+'-wait','begin'],[phase+'-wait','end'],[phase+'-client','end']] : [];
    return [[phase,'begin'], ...nested, [phase,'end']];
  });
  for (const [index, [phase, status]] of steps.entries()) {
    await put(request, {...marker, phase, status, sequence:index+1, ...(phase.endsWith('-wait') ? {client_pid:55} : {})});
    const result = await publishRequest(request, root, identity, binding, index+1, async (_, path) => ({id:index+123, digest:hash(await readFile(path))}));
    assert.equal(result.terminal, index+1 === steps.length);
  }
});

test('real PowerShell requester and publisher agree on every operation and source digest', {timeout:20_000}, async (t) => {
  const {root, binding} = await setup(t);
  const diagnostics = join(root, 'fixture-sources');
  const markers = join(root, 'sync-markers');
  await mkdir(diagnostics);
  await mkdir(markers);
  await put(join(diagnostics, 'diagnostic-inputs.json'), {...identity, role:'native-msi-diagnostic-inputs',
    inputs:[{role:'Msi', sha256:binding.msi_sha256}, {role:'RegistryFixture', sha256:binding.registry_fixture_sha256}]});
  await put(join(diagnostics, 'diagnostic-sources.json'), {...identity, role:'native-msi-diagnostic-sources',
    sources:[{name:'check-msi.ps1', sha256:binding.worker_sha256}]});
  const script = fileURLToPath(new URL('../../scripts/test-msi-sync-trace.ps1', import.meta.url));
  const deadline = new Date(Date.now()+15_000).toISOString().replace(/\.(\d{3})Z$/u, '.$10000+00:00');
  const child = spawn('pwsh', ['-NoProfile','-NonInteractive','-File',script,'-Directory',root,'-PublisherFixture'], {windowsHide:true,
    env:{...process.env, GITHUB_SHA:identity.revision, GITHUB_RUN_ID:identity.run, GITHUB_RUN_ATTEMPT:identity.attempt,
      P4KX_TARGET:identity.target, P4KX_MSI_WORKER_DEADLINE_UTC:deadline}, stdio:['ignore','ignore','pipe']});
  let error = '';
  child.stderr.setEncoding('utf8').on('data', (text) => { error += text; });
  const result = new Promise((resolve, reject) => { child.once('error', reject); child.once('exit', resolve); });
  t.after(() => child.kill());
  for (let sequence=1; sequence<=38; sequence+=1) {
    const stem=join(markers, String(sequence).padStart(2,'0'));
    const request=stem+'.request.json';
    const end=Date.now()+5000;
    while (true) {
      try { await readFile(request); break; }
      catch (failure) {
        if (failure.code !== 'ENOENT' || child.exitCode !== null || Date.now() >= end) throw new Error('Requester failed: '+error, {cause:failure});
        await delay(15);
      }
    }
    const {ack}=await publishRequest(request,markers,identity,binding,sequence,async (_, path) => ({id:sequence, digest:hash(await readFile(path))}));
    await put(stem+'.tmpack',ack);
    await rename(stem+'.tmpack',stem+'.ack.json');
  }
  assert.equal(await result,0,error);
  const consumed = JSON.parse(await readFile(join(markers,'14.consumed.json')));
  assert.equal(consumed.sequence,14);
  assert.equal(consumed.request_sha256,hash(await readFile(join(markers,'14.request.json'))));
});

test('no-op receipt reports local delivery, exact worker consumption and missing or altered echoes distinctly', async (t) => {
  for (const observed of ['consumed','unobserved','mismatch']) {
    const {root, binding} = await setup(t);
    const ack = {role:'native-msi-sync-ack',sequence:14,request_sha256:'a'.repeat(64),artifact_digest:'a'.repeat(64),artifact_id:'941'};
    if (observed !== 'unobserved') await put(join(root,'14.consumed.json'), {...ack, artifact_id:observed === 'consumed' ? '941' : '942'});
    const reports = [];
    await publishNoopAckDelivery(root, identity, binding, ack, async (name, path) => {
      const bytes = await readFile(path);
      const event = JSON.parse(bytes);
      assert.equal(event.ack.artifact_id,'941');
      assert.deepEqual(event.binding,binding);
      assert.equal(event.native_completion_unproven,true);
      assert.equal(event.mutation_authority,false);
      assert.equal(basename(path), name);
      reports.push(event.state);
      return {id:123,digest:hash(bytes)};
    }, Date.now()+5000, 0);
    assert.deepEqual(reports,['written',observed]);
  }
});

test('no-op delivery observation cannot admit an upload past the existing deadline', async (t) => {
  const {root, binding} = await setup(t);
  await assert.rejects(publishNoopAckDelivery(root, identity, binding, {sequence:14},
    async () => assert.fail('upload after deadline'), Date.now()-1), /expired before upload/u);
});

test('refuses mismatched source, operation, caller, sequence and added raw data before upload', async (t) => {
  const {root, binding, marker, request} = await setup(t);
  const forbidden = async () => assert.fail('invalid input reached the transport');
  for (const change of [{binding:{...binding, worker_sha256:'d'.repeat(64)}}, {phase:'feature-noop-client'},
    {sequence:2}, {target:'x86_64-pc-windows-msvc'}, {status:'error'}, {commandline:'private'}]) {
    await put(request, {...marker,...change});
    await assert.rejects(publishRequest(request, root, identity, binding, 1, forbidden), /Invalid source/u);
  }
  await put(request, {...marker, sequence:15, phase:'feature-noop', status:'error'});
  await assert.rejects(publishRequest(request, root, identity, binding, 15, forbidden), /Invalid source/u);
  await put(join(root, 'windows-build-' + identity.target, 'msi-comparison-inputs.json'), {});
  await assert.rejects(readBinding(root, root, root, identity), /inventory differs/u);
});
