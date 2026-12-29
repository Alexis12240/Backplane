// The 3D models panel in a real browser, on the disposable temp-home hub of test/web/rig.mjs with a real KiCad (KiCad's ecc83 demo board,
// stand-in agents). The board is really changed, by KiCad, in a temp copy.
//   cd native/host && ../../scripts/cargo-q test --offline --bin backplane-hub --no-run
//   BP_TMP=… BACKPLANE_KICAD_CLI=<runtime>/bin/kicad-cli bun web/test/models-panel-e2e.mjs <hub test executable> <screenshot dir>
// Covers: the graded rows; a press lights the parts; KiCad's own put on every part that lacks one, the 3D view drawing it; a file from the
// person's machine copied into the project, seated and turned; Put back gives the board its earlier models.
import assert from 'node:assert/strict';
import { withBrowser, withTestTls } from '../../test/web/rig.mjs';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import fs from 'node:fs/promises';
import { createServer } from 'node:net';
import path from 'node:path';

const [binary, output] = process.argv.slice(2);
assert.ok(binary && output && process.env.BP_TMP, 'usage: bun models-panel-e2e.mjs <hub test binary> <shots dir> (BP_TMP set)');
const DIST = new URL('../dist/', import.meta.url);
const temp = await fs.mkdtemp(path.join(process.env.BP_TMP, 'web-models-'));
const home = path.join(temp, 'hub');
const agents = path.join(temp, 'agents');
const project = path.join(temp, 'project');
const fixtures = new URL('../../test/files/fixtures/', import.meta.url);
await fs.mkdir(project, { recursive: true });
await fs.mkdir(output, { recursive: true });
for (const ext of ['kicad_pcb', 'kicad_sch', 'kicad_prl']) await fs.copyFile(new URL('plot/ecc83-pp.' + ext, fixtures), path.join(project, 'ecc83-pp.' + ext));
const pro = path.join(project, 'ecc83-pp.kicad_pro'), pcb = path.join(project, 'ecc83-pp.kicad_pcb');
await fs.writeFile(pro, '{}');
await fs.mkdir(agents);
await fs.writeFile(path.join(temp, 'registry-clock'), String(Date.now()));
await fs.writeFile(path.join(agents, 'claude'), '#!/bin/sh\nexec bun "$BP_WEB_STANDIN" "$@"\n', { mode: 0o700 });
const seed = path.join(temp, 'seed.jsonl');
const now = Math.floor(Date.now() / 1000) - 600;
await fs.writeFile(seed, [
  { $: 'ProjectCreated', id: 'p1', title: 'ecc83-pp', root: project, at: now },
  { $: 'ThreadCreated', id: 't1', project: 'p1', title: 'Models', env: 'local', branch: '', worktree: '', provider: 'claude', model: '', at: now + 1 },
  { $: 'MessagePosted', thread: 't1', msg: 'm1', role: 'user', text: 'Show the board', at: now + 2 },
].map(e => JSON.stringify(e)).join('\n') + '\n');

const probe = createServer(); probe.listen(0, '127.0.0.1'); await once(probe, 'listening');
const nativePort = probe.address().port; await new Promise(r => probe.close(r));
const step = (name, extra = {}) => console.log(JSON.stringify({ step: name, ok: true, ...extra }));

try {
  await withTestTls(path.join(home, 'browser.sock'), async tls => {
    const env = { PATH: process.env.PATH, HOME: temp, TMPDIR: temp, BP_TMP: temp, XDG_RUNTIME_DIR: temp, BACKPLANE_VAULT_KEYRING: 'file', BP_WEB_MASK_FIXTURE: 'models-panel-e2e',
      BP_WEB_STANDIN: new URL('../../test/tools/claude_standin.ts', import.meta.url).pathname, BP_WEB_FIXTURE: temp, BACKPLANE_AGENTS: agents, BP_WEB_SEED_EVENTS: seed,
      BP_WEB_NATIVE_PORT: String(nativePort), BP_WEB_TLS_PORT: String(tls.port), BACKPLANE_NO_UPDATE: '1', BACKPLANE_ORDER_SERVER: 'http://127.0.0.1:9',
      ...(process.env.KICAD6_3DMODEL_DIR ? { KICAD6_3DMODEL_DIR: process.env.KICAD6_3DMODEL_DIR } : {}) }; // (KiCad's own models, for the pictures; boxes without)
    env.BACKPLANE_KICAD_CLI = process.env.BACKPLANE_KICAD_CLI;
    const child = spawn(binary, ['--ignored', '--nocapture', '--exact', 'net::listener::webingress::isolated_browser_hub'], { env, stdio: ['ignore', 'pipe', 'pipe'], detached: true });
    const logs = []; child.stdout.on('data', c => logs.push(c)); child.stderr.on('data', c => logs.push(c));
    const exited = once(child, 'exit');
    try {
      for (let i = 0; !(await fs.stat(path.join(home, 'browser.sock')).then(s => s.isSocket(), () => false)); ++i) {
        assert.ok(child.exitCode === null && i < 600, 'fixture hub failed to start: ' + Buffer.concat(logs).toString().slice(-2000));
        await Bun.sleep(50);
      }
      const credential = (await fs.readFile(path.join(home, 'token'), 'utf8')).trim();
      const ws = new WebSocket('ws://127.0.0.1:' + nativePort + '/ws?data=1&enc=json', { headers: { Authorization: 'Bearer ' + credential } });
      const replies = new Map(); let next = 0;
      ws.onmessage = e => { if (typeof e.data === 'string') { const f = JSON.parse(e.data); if (f.t === 'reply') replies.get(f.id)?.(f); } };
      await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(Error('native connection failed')); });
      await Bun.sleep(1000);
      const rpc = async (m, p) => {
        const id = ++next;
        const f = await new Promise((res, rej) => { const tm = setTimeout(() => rej(Error(m + ' timed out')), 15000); replies.set(id, f => { clearTimeout(tm); res(f); }); ws.send(JSON.stringify({ id, m, p })); });
        replies.delete(id);
        assert.equal(f.ok, true, m + ' failed: ' + JSON.stringify(f));
        return f.result;
      };
      const info = async () => (await rpc('mgmt.watch', { project: pro })).data?.models;
      const until = async (what, ok) => { for (let i = 0; i < 400; i++) { const v = await info(); if (v?.rows && ok(v)) return v; await Bun.sleep(150); } assert.fail(what + ': ' + JSON.stringify(await info())); };
      const of = (v, r) => v.rows.find(x => x.refs.includes(r));
      const first = await until('the rows', v => v.rows.length > 0);
      assert.equal(of(first, 'U1').grade, 'missing');
      step('the hub graded the models', { counts: first.counts, fills: first.fills, rows: first.rows.map(r => [r.refs.join(' '), r.grade, r.faces, r.offer?.path]) });

      await withBrowser(tls, async (context, origin) => {
        for (const [file, type] of [['app.js', 'application/javascript'], ['viewer-pane.js', 'application/javascript'], ['solid3d.js', 'application/javascript'], ['style.css', 'text/css']]) {
          const body = await fs.readFile(new URL('assets/' + file, DIST));
          await context.route(u => new URL(u).pathname === '/assets/' + file, r => r.fulfill({ status: 200, contentType: type, body }));
        }
        await rpc('devices.page.act', { action: 'device-web-access', value: '1' });
        const page = await context.newPage();
        const errors = []; page.on('pageerror', e => errors.push(e.message));
        await page.setViewportSize({ width: 2000, height: 1050 });
        await page.goto(origin);
        const tid = id => page.getByTestId(id);
        const shot = name => page.screenshot({ path: path.join(output, name + '.png') });
        try {
          await tid('pair-card').waitFor();
          await tid('pair-name').fill('Models panel check');
          await tid('pair-request-btn').click();
          await tid('pair-code').waitFor();
          const row = (await rpc('devices.page', {})).rows.find(r => r.label === 'Models panel check' && r.buttons?.some(b => b.action === 'device-web-approve'));
          await rpc('devices.page.act', row.buttons.find(b => b.action === 'device-web-approve'));
          await tid('sidebar-list').waitFor();
          await tid('thread-row-t1').click();
          await tid('timeline').waitFor();
          await tid('rail-board').click();
          await tid('viewer-pane').waitFor();
          await tid('rail-3d').click();
          await tid('mgmt-tab-models').click();
          await tid('mgmt-models-rows').waitFor();
          const press = r => tid('mgmt-models-row-' + r).locator('.bp-mgmt-row-line').first().click();
          const settled = async () => { await page.locator('[data-testid=mgmt-models-note].bp-tone-dim, [data-testid=mgmt-models-note].bp-tone-bad').filter({ hasNotText: /…$/ }).waitFor({ timeout: 90000 }); return tid('mgmt-models-note').textContent(); };
          await Bun.sleep(4000); await shot('1-panel');
          await press('U1'); await tid('mgmt-models-detail').waitFor(); await Bun.sleep(800); await shot('2-no-model');

          // a file of the person's: the valve KiCad ships with this demo board
          const made = path.join(temp, 'my valve.wrl'); await fs.copyFile(path.join(process.env.BACKPLANE_KICAD_CLI, '../../share/kicad/demos/ecc83/3d_shapes/ecc83.wrl'), made);
          const [chooser] = await Promise.all([page.waitForEvent('filechooser'), tid('mgmt-models-file').click()]);
          await chooser.setFiles(made);
          assert.match(await settled(), /saved/);
          const on = of(await until('the file is on', v => of(v, 'U1').grade === 'own'), 'U1');
          assert.match(on.model, /^\$\{KIPRJMOD\}\/3dmodels\/my_valve\.wrl$/); assert.ok(on.fit && on.back);
          await Bun.sleep(5000); await shot('3-own-file');
          step('a file was put on', { model: on.model, fit: on.fit });
          await tid('mgmt-models-turn').click(); await until('turned', () => true); await Bun.sleep(300); assert.match(await settled(), /saved/);
          await Bun.sleep(5000); await shot('4-turned');
          await tid('mgmt-models-back').click(); await until('put back', v => of(v, 'U1').grade === 'missing' && !of(v, 'U1').back);
          assert.match(await fs.readFile(pcb, 'utf8'), /3d_shapes\/ecc83\.wrl/);
          step('turned, and put back');
          assert.deepEqual(errors, []);
        } catch (e) { await shot('failed').catch(() => {}); throw e; }
      });
      ws.close();
    } finally { try { process.kill(-child.pid, 'SIGTERM'); } catch { /* gone */ } await Promise.race([exited, Bun.sleep(5000)]); }
  });
} finally { await fs.rm(temp, { recursive: true, force: true }); }
