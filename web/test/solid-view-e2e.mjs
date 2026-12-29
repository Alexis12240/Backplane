// The 3D view in a real browser, on the disposable temp-home hub of test/web/rig.mjs (KiCad's ecc83 demo board, stand-in agents).
//   cd native/host && ../../scripts/cargo-q test --offline --bin backplane-hub --no-run
//   BP_TMP=... bun web/test/solid-view-e2e.mjs <hub test executable> <screenshot dir>
// Covers: the moving view draws the board; "Ray traced" turns it, left still, into the traced picture, which gets on by itself; a hand on it brings the
// moving view back at once; turned off it stays with the moving view.
// For pictures: UI_LANG (es), BOARD_DIR (another KiCad project), KICAD6_3DMODEL_DIR (KiCad's models), WEB_DIST (another build of the client), SCENE (a module whose
// default export takes the page in place of the checks).
import assert from 'node:assert/strict';
import { withBrowser, withTestTls } from '../../test/web/rig.mjs';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import fs from 'node:fs/promises';
import { createServer } from 'node:net';
import path from 'node:path';

const [binary, output] = process.argv.slice(2);
assert.ok(binary && output && process.env.BP_TMP, 'usage: bun solid-view-e2e.mjs <hub test binary> <shots dir> (BP_TMP set)');
const DIST = process.env.WEB_DIST ? new URL('file://' + process.env.WEB_DIST + '/') : new URL('../dist/', import.meta.url);
const temp = await fs.mkdtemp(path.join(process.env.BP_TMP, 'web-solid-'));
const home = path.join(temp, 'hub');
const agents = path.join(temp, 'agents');
const project = path.join(temp, 'project');
const fixtures = new URL('../../test/files/fixtures/', import.meta.url);
await fs.mkdir(project, { recursive: true });
await fs.mkdir(output, { recursive: true });
if (process.env.BOARD_DIR) await fs.cp(process.env.BOARD_DIR, project, { recursive: true });
else for (const ext of ['kicad_pcb', 'kicad_sch', 'kicad_prl']) await fs.copyFile(new URL('plot/ecc83-pp.' + ext, fixtures), path.join(project, 'ecc83-pp.' + ext));
if (!process.env.BOARD_DIR) await fs.writeFile(path.join(project, 'ecc83-pp.kicad_pro'), '{}');
await fs.mkdir(agents);
await fs.writeFile(path.join(temp, 'registry-clock'), String(Date.now()));
await fs.writeFile(path.join(agents, 'claude'), '#!/bin/sh\nexec bun "$BP_WEB_STANDIN" "$@"\n', { mode: 0o700 });
const seed = path.join(temp, 'seed.jsonl');
const now = Math.floor(Date.now() / 1000) - 600;
await fs.writeFile(seed, [
  { $: 'ProjectCreated', id: 'p1', title: 'ecc83-pp', root: project, at: now },
  { $: 'ThreadCreated', id: 't1', project: 'p1', title: 'Board', env: 'local', branch: '', worktree: '', provider: 'claude', model: '', at: now + 1 },
  { $: 'MessagePosted', thread: 't1', msg: 'm1', role: 'user', text: 'Show the board', at: now + 2 },
].map(e => JSON.stringify(e)).join('\n') + '\n');

const probe = createServer(); probe.listen(0, '127.0.0.1'); await once(probe, 'listening');
const nativePort = probe.address().port; await new Promise(r => probe.close(r));
const checks = async ({ page, tid, shot, step }) => {
  const canvas = page.locator('canvas.bp-viewer-canvas'), said = () => tid('solid-rays').textContent();
  await Bun.sleep(3000);
  const box = await canvas.boundingBox(), still = async () => canvas.screenshot();
  await page.mouse.move(5, 5);
  if (await tid('solid-rays').evaluate(e => e.classList.contains('is-active'))) await tid('solid-rays').click();
  await Bun.sleep(400); await shot('1-moving'); const moving = await still();
  await Bun.sleep(1500); assert.ok(moving.equals(await still()), 'off: nothing runs over a still view');
  await tid('solid-rays').click(); await page.mouse.move(5, 5);
  const until = async (what, ok) => { for (let i = 0; i < 400; i++) { if (await ok()) return; await Bun.sleep(150); } assert.fail(what); };
  await until('the traced picture comes', async () => /%/.test(await said()));
  await Bun.sleep(600); await shot('2-traced'); assert.ok(!moving.equals(await still()), 'it is another picture');
  step('left still, the view is traced');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2); await page.mouse.down(); await page.mouse.move(box.x + box.width / 2 + 60, box.y + box.height / 2, { steps: 3 });
  await until('a hand on it brings the moving view back', async () => !/%/.test(await said()));
  await page.mouse.up(); await tid('solid-rays').click(); await Bun.sleep(600); await shot('3-turned');
  step('a hand on it brings the moving view back');
};
const run = process.env.SCENE ? (await import(process.env.SCENE)).default : checks;
const step = (name, extra = {}) => console.log(JSON.stringify({ step: name, ok: true, ...extra }));

try {
  await withTestTls(path.join(home, 'browser.sock'), async tls => {
    const env = { PATH: process.env.PATH, HOME: temp, TMPDIR: temp, BP_TMP: temp, XDG_RUNTIME_DIR: temp, BACKPLANE_VAULT_KEYRING: 'file', BP_WEB_MASK_FIXTURE: 'solid-view-e2e',
      BP_WEB_STANDIN: new URL('../../test/tools/claude_standin.ts', import.meta.url).pathname, BP_WEB_FIXTURE: temp, BACKPLANE_AGENTS: agents, BP_WEB_SEED_EVENTS: seed,
      BP_WEB_NATIVE_PORT: String(nativePort), BP_WEB_TLS_PORT: String(tls.port), BACKPLANE_NO_UPDATE: '1', BACKPLANE_ORDER_SERVER: 'http://127.0.0.1:9',
      ...(process.env.KICAD6_3DMODEL_DIR ? { KICAD6_3DMODEL_DIR: process.env.KICAD6_3DMODEL_DIR } : {}) }; // (KiCad's own models, for the pictures; boxes without)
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
      await withBrowser(tls, async (context, origin) => {
        for (const [file, type] of [['app.js', 'application/javascript'], ['viewer-pane.js', 'application/javascript'], ['solid3d.js', 'application/javascript'], ['trace3d.js', 'application/javascript'], ['mesh-worker.js', 'application/javascript'], ['style.css', 'text/css']]) {
          const body = await fs.readFile(new URL('assets/' + file, DIST)).catch(() => null);
          if (!body) continue;
          await context.route(u => new URL(u).pathname === '/assets/' + file, r => r.fulfill({ status: 200, contentType: type, body }));
        }
        await rpc('devices.page.act', { action: 'device-web-access', value: '1' });
        const page = await context.newPage();
        const errors = []; page.on('pageerror', e => errors.push(e.message));
        await page.setViewportSize({ width: 2000, height: 1050 });
        await page.addInitScript(l => { if (l) localStorage['bp.locale'] = l; }, process.env.UI_LANG ?? '');
        await page.goto(origin);
        const tid = id => page.getByTestId(id);
        const shot = name => page.screenshot({ path: path.join(output, name + '.png') });
        try {
          await tid('pair-card').waitFor();
          await tid('pair-name').fill('3D view check');
          await tid('pair-request-btn').click();
          await tid('pair-code').waitFor();
          const row = (await rpc('devices.page', {})).rows.find(r => r.label === '3D view check' && r.buttons?.some(b => b.action === 'device-web-approve'));
          await rpc('devices.page.act', row.buttons.find(b => b.action === 'device-web-approve'));
          await tid('sidebar-list').waitFor();
          await tid('thread-row-t1').click();
          await tid('timeline').waitFor();
          await tid('rail-3d').click();
          await tid('viewer-pane').waitFor();
          await page.locator('canvas.bp-viewer-canvas').waitFor({ timeout: 60000 });
          await run({ page, tid, shot, step, assert });
        } catch (e) { await shot('failed').catch(() => {}); throw e; }
      });
      ws.close();
    } finally { try { process.kill(-child.pid, 'SIGTERM'); } catch { /* gone */ } await Promise.race([exited, Bun.sleep(5000)]); }
  });
} finally { await fs.rm(temp, { recursive: true, force: true }); }
