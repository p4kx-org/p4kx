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
import { relaySynchronousActivity } from '../msi-finish-relay/activity-relay.mjs';
import { readSynchronousActivity } from '../msi-finish-relay/lifecycle-activity.mjs';
import { observations } from './summary.mjs';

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

test('the comparison reports only source-bound markers and permitted journal fields', async (t) => {
  const {marker, binding} = await setup(t);
  const encode = (id, name, value) => ({id, name, bytes:Buffer.from(JSON.stringify(value)).toString('base64')});
  const suffix = '123-1-' + identity.target;
  const name = 'msi-sync-' + suffix + '-01-initial-install-begin.json';
  const sample = 'msi-sync-activity-' + suffix + '-001.json';
  const activity = {
    schema:1, role:'native-msi-sync-activity', ...identity, leg:'synchronous', binding, sequence:1,
    observed_utc:new Date(marker.utc_ms + 1).toISOString(), diagnostic_only:true,
    native_completion_unproven:true, mutation_authority:false,
    activity:{inputs:'observed', worker:{status:'observed'}, result:{status:'observed',reported_success:true},
      journal:{status:'observed',events:1,last_event:{sequence:1,phase:'private | detail',status:'begin'}}},
  };
  const invalid = [
    encode('1', name, {...marker,sequence:'1'}), encode('2', name, {...marker,phase:'upgrade'}),
    encode('3', name, {...marker,mutation_authority:true}), encode('4', name, {...marker,revision:'b'.repeat(40)}),
    encode('5', sample, {...activity,binding:{...binding,admission_sha256:'a'.repeat(64)}}),
    encode('6', sample, {...activity,observed_utc:'bad time'}), encode('7', sample, {...activity,diagnostic_only:false}),
    encode('8', sample, {...activity,native_completion_unproven:false}), encode('9', sample, {...activity,sequence:2}),
    encode('10', sample, {...activity,target:'x86_64-pc-windows-msvc'}), encode('11 | raw', sample, activity),
    {id:'12', name, bytes:'//8='},
  ];
  assert.deepEqual(observations(invalid, identity, binding), {});
  const valid = [encode('20', name, marker),encode('21', sample, activity)];
  assert.deepEqual(observations([...invalid,...valid], identity, binding), {
    marker:{id:'20',label:'Marker 1, initial-install/begin',at:new Date(marker.utc_ms).toISOString()},
    activities:[{id:'21',label:'Activity 1, worker reported success',at:activity.observed_utc}],
  });
  const event = {sequence:17, utc_ms:marker.utc_ms, phase:'final-cleanup', status:'end'};
  const journal = {status:'observed', events:17, last_event:{...event, detail:'private detail'}};
  const earlier = encode('22', sample, {...activity, activity:{...activity.activity, journal}});
  const latest = encode('23', sample.replace('001.json', '002.json'), {
    ...activity, sequence:2, activity:{inputs:'timed-out'},
  });
  assert.deepEqual(observations([latest, ...invalid, earlier], identity, binding).activities, [
    {id:'23', label:'Activity 2, worker binding unavailable', at:activity.observed_utc},
    {id:'22', label:'Activity 1, worker reported success', at:activity.observed_utc,
      journal:{events:17, last_event:event}},
  ]);
});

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

async function directWorker(t, target, arch) {
  const {root, binding} = await setup(t);
  const job = {...identity, target};
  const directory = join(root, 'installer-check', 'diagnostics');
  await mkdir(directory, {recursive:true});
  const write = (file, data) => put(join(directory, file + '.json'), data);
  const now = Date.now() - 1_000;
  const deadline = new Date(now + 120_000).toISOString();
  const base = {schema:1, ...job, deadline_utc:deadline, worker_deadline_utc:new Date(now+60_000).toISOString(),
    budget_ms:60_000, mutation_authority:false};
  const start = {...base, role:'native-msi-diagnostic-start', process_arch:arch, parent_pid:413,
    worker_script:'check-msi.ps1', worker_sha256:binding.worker_sha256, completed_success:false, native_completion_unproven:true};
  const result = {...base, role:'native-msi-diagnostic-result', completed_success:true, native_completion_unproven:false,
    worker_result_returned:true, journal_invalid:false, elapsed_ms:40, private_detail:'excluded'};
  const inputs = {schema:1, ...job, role:'native-msi-diagnostic-inputs', inputs:[
    {role:'Msi', sha256:binding.msi_sha256}, {role:'RegistryFixture', sha256:binding.registry_fixture_sha256},
  ]};
  await write('diagnostic-start', start);
  await write('diagnostic-inputs', inputs);
  const events = [];
  const event = (id, parent, phase, status) => events.push({schema:1, sequence:events.length+1, id, parent, phase,
    status, utc_ms:now+events.length, elapsed_ms:events.length, target, process_arch:arch});
  const journal = (suffix = '') => writeFile(join(directory, 'phase-journal.jsonl'),
    events.map((entry) => JSON.stringify(entry)+'\n').join('') + suffix);
  const read = () => readSynchronousActivity(root, job, binding, deadline);
  event(1,0,'worker','begin');
  event(2,1,'lifecycle/upgrade','begin');
  event(2,1,'lifecycle/upgrade','end');
  return {write, start, result, inputs, event, journal, read};
}

test('direct journal follows upgraded runtime and cleanup on both CPUs until a matching worker result', async (t) => {
  for (const [target, arch] of [[identity.target,'Arm64'], ['x86_64-pc-windows-msvc','X64']]) {
    const {write, result, event, journal, read} = await directWorker(t, target, arch);
    event(3,1,'runtime/upgraded','begin');
    event(4,3,'runtime/upgraded/mcp','begin');
    await journal('{"partial":');
    const running = await read();
    assert.equal(running.journal.trailing_incomplete,true);
    assert.deepEqual(running.journal.active,['worker','runtime/upgraded','runtime/upgraded/mcp']);
    assert.equal(running.result.status,'missing');
    event(4,3,'runtime/upgraded/mcp','end');
    event(3,1,'runtime/upgraded','end');
    event(5,1,'raw-path-cases','begin');
    event(5,1,'raw-path-cases','end');
    event(6,1,'final-cleanup','begin');
    await journal();
    assert.equal((await read()).journal.last_event.phase,'final-cleanup');
    event(6,1,'final-cleanup','end');
    event(1,0,'worker','end');
    await journal();
    await write('diagnostic-result',{...result,attempt:'2'});
    assert.equal((await read()).result.status,'unbound');
    await write('diagnostic-result',result);
    const complete = await read();
    assert.equal(complete.result.status,'observed');
    assert.equal(complete.journal.terminal,'end');
    assert.ok(!JSON.stringify(complete).includes('excluded'));
  }
});

test('direct samples withhold foreign inputs, mismatched starts and invalid journal fields', async (t) => {
  const {write, start, inputs, event, journal, read} = await directWorker(t, identity.target,'Arm64');
  await journal();
  for (const bad of [{...inputs,run:'999'}, {...inputs,inputs:[inputs.inputs[0]]},
    {...inputs,inputs:[...inputs.inputs,inputs.inputs[1]]}]) {
    await write('diagnostic-inputs',bad);
    assert.equal((await read()).journal,undefined);
  }
  await write('diagnostic-inputs',inputs);
  await write('diagnostic-start',{...start,worker_sha256:'d'.repeat(64)});
  assert.equal((await read()).journal,undefined);
  await write('diagnostic-start',start);
  event(3,1,'private-data','begin');
  await journal();
  const sample = await read();
  assert.equal(sample.journal.status,'invalid');
  assert.ok(!JSON.stringify(sample).includes('private-data'));
});

test('tail heartbeat survives upload failure, ends on a failed result and grants no authority', async () => {
  let clock = 0;
  const reports = [];
  const binding = {worker_sha256:'b'.repeat(64)};
  await relaySynchronousActivity({
    task:'fixture', identity, binding, deadline:new Date(110_000).toISOString(),
    now:() => clock, sleep:async (ms) => { clock += ms; },
    read:async () => clock >= 95_000 ? {result:{status:'observed',reported_success:false}} :
      {journal:{terminal:clock >= 85_000 ? 'error' : null}},
    upload:async (name, wire) => {
      reports.push({name, ...JSON.parse(wire), clock});
      if (reports.length === 1) throw new Error('unavailable');
    },
  });
  assert.deepEqual(reports.map((r) => r.clock),[0,15_000,75_000,90_000,95_000]);
  assert.equal(reports.at(-1).failed_uploads,1);
  for (const report of reports) {
    assert.match(report.name,/^msi-sync-activity-123-1-aarch64-pc-windows-msvc-\d{3}\.json$/u);
    assert.deepEqual(report.binding,binding);
    assert.equal(report.diagnostic_only,true);
    assert.equal(report.mutation_authority,false);
    assert.equal(report.native_completion_unproven,true);
  }
});

test('no activity upload starts when a journal read crosses the original deadline', async () => {
  let clock = 0;
  let attempts = 0;
  await relaySynchronousActivity({
    task:'fixture', identity, binding:{}, deadline:new Date(10).toISOString(), now:() => clock,
    read:async () => { clock = 11; return {}; }, upload:async () => { attempts++; },
  });
  assert.equal(attempts,0);
});

test('a stalled read produces a bounded diagnostic without worker authority', async () => {
  let clock = 0;
  const reports = [];
  await relaySynchronousActivity({
    task:'fixture', identity, binding:{}, deadline:new Date(10).toISOString(), now:() => clock,
    sleep:async (ms) => { clock += ms; }, read:() => new Promise(() => {}),
    upload:async (_, wire) => { reports.push(JSON.parse(wire)); },
  });
  assert.equal(reports.length,1);
  assert.equal(reports[0].activity.inputs,'timed-out');
  assert.equal(reports[0].mutation_authority,false);
});
