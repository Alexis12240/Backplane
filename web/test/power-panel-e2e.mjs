// The Power panel in a real browser, on the disposable temp-home hub of test/web/rig.mjs (KiCad's ecc83 demo board, stand-in agents).
//   cd native/host && ../../scripts/cargo-q test --offline --bin backplane-hub --no-run
//   BP_TMP=… bun web/test/power-panel-e2e.mjs <hub test executable> <screenshot dir>
// The browser is served the freshly built web/dist. The panel's questions are seeded in the hub's home, as `kicad_copper` keeps them.
// Covers: a row a net with its numbers, one of them through the ground plane; the map of volts and of current over the board, with the camera left
// where it was; a press lights the net's copper on the board and shows its loads; a save of the board changes the number; Compare says what changed since a commit, for the same loads, and stops;
// Remove drops the row;
// the film of how the board warms, on the 3D view;
// under the nets, the parts' estimated temperatures: a press lights the part, one with a number missing says which and sends the request for it;
// "Ask the agent" sends the hub's request.
import assert from 'node:assert/strict';
import { withBrowser, withTestTls } from '../../test/web/rig.mjs';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import fs from 'node:fs/promises';
import { createServer } from 'node:net';
import path from 'node:path';

const [binary, output] = process.argv.slice(2);
assert.ok(binary && output && process.env.BP_TMP, 'usage: bun power-panel-e2e.mjs <hub test binary> <shots dir> (BP_TMP set)');
const DIST = new URL('../dist/', import.meta.url);
const temp = await fs.mkdtemp(path.join(process.env.BP_TMP, 'web-power-'));
const home = path.join(temp, 'hub');
const agents = path.join(temp, 'agents');
const project = path.join(temp, 'project');
const fixtures = new URL('../../test/files/fixtures/', import.meta.url);
await fs.mkdir(project, { recursive: true });
await fs.mkdir(output, { recursive: true });
for (const ext of ['kicad_pcb', 'kicad_sch', 'kicad_prl']) await fs.copyFile(new URL('plot/ecc83-pp.' + ext, fixtures), path.join(project, 'ecc83-pp.' + ext));
const pro = path.join(project, 'ecc83-pp.kicad_pro'), pcb = path.join(project, 'ecc83-pp.kicad_pcb');
await fs.writeFile(pro, '{}');
const git = (...a) => execFileSync('git', ['-C', project, '-c', 'user.name=t', '-c', 'user.email=t@t', '-c', 'commit.gpgsign=false', ...a], { stdio: 'ignore' });
git('init', '-q'); git('add', '.'); git('commit', '-qm', 'First layout');
await fs.mkdir(agents);
await fs.writeFile(path.join(temp, 'registry-clock'), String(Date.now()));
await fs.writeFile(path.join(agents, 'claude'), '#!/bin/sh\nexec bun "$BP_WEB_STANDIN" "$@"\n', { mode: 0o700 });
const seed = path.join(temp, 'seed.jsonl');
const now = Math.floor(Date.now() / 1000) - 600;
await fs.writeFile(seed, [
  { $: 'ProjectCreated', id: 'p1', title: 'ecc83-pp', root: project, at: now },
  { $: 'ThreadCreated', id: 't1', project: 'p1', title: 'Power', env: 'local', branch: '', worktree: '', provider: 'claude', model: '', at: now + 1 },
  { $: 'MessagePosted', thread: 't1', msg: 'm1', role: 'user', text: 'Show the board', at: now + 2 },
].map(e => JSON.stringify(e)).join('\n') + '\n');

// ---- the questions: the heater, a signal net, and the ground, which has a plane
const HOT = 'Net-(P4-PM)', FINE = 'Net-(P2-P1)', SAME = 'Net-(P3-P1)', PLANE = 'GND';
const ask = (net, source, loads) => ({ net, source, loads: loads.map(([pad, amps]) => ({ pad, amps })), copper_c: 20, plating_um: 20 });
const asks = [ask(HOT, 'P4.2', [['U1.4', 5], ['U1.5', 5]]), ask(FINE, 'P2.1', [['R3.1', 0.05]]), ask(SAME, 'P3.1', [['C1.1', 0.1]]), ask(PLANE, 'P1.1', [['P3.2', 0.3]])];
// ---- the parts: the valve inside its limit, the connector over it, a resistor with a number missing (made-up numbers)
const heat = [{ ref: 'U1', ambient_c: 30, watts: 0.8, watts_from: 'example figure', rth_k_w: 45, rth_range: [35, 55], rth_from: 'example figure', limit_c: 125 },
  { ref: 'P4', ambient_c: 45, watts: 1.2, rth_k_w: 55, limit_c: 105 }, { ref: 'R1', ambient_c: 30, watts: 0.15, watts_from: 'example figure' }];

const probe = createServer(); probe.listen(0, '127.0.0.1'); await once(probe, 'listening');
const nativePort = probe.address().port; await new Promise(r => probe.close(r));
const step = (name, extra = {}) => console.log(JSON.stringify({ step: name, ok: true, ...extra }));

try {
  await withTestTls(path.join(home, 'browser.sock'), async tls => {
    const env = { PATH: process.env.PATH, HOME: temp, TMPDIR: temp, BP_TMP: temp, XDG_RUNTIME_DIR: temp, BACKPLANE_VAULT_KEYRING: 'file', BP_WEB_MASK_FIXTURE: 'power-panel-e2e',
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
      // the file the hub keeps the questions in is named by the project's digest, which it answers
      const { digest } = await rpc('mgmt.watch', { project: pro });
      const kept = path.join(home, 'mgmt', 'power', digest + '.json');
      await fs.mkdir(path.dirname(kept), { recursive: true });
      await fs.writeFile(kept, JSON.stringify({ project: pro, asks, heat }));
      const rowsNow = async () => { const v = (await rpc('mgmt.watch', { project: pro })).data?.power; return v?.rows ?? []; };
      const until = async (what, ok) => { for (let i = 0; i < 600; i++) { const r = await rowsNow(); if (ok(r)) return r; await Bun.sleep(150); } assert.fail(what + ': ' + JSON.stringify(await rowsNow())); };
      const rows = await until('four rows', r => r.length === 4);
      const of = net => rows.find(r => r.net === net);
      assert.equal(of(HOT).status, 'computed'); assert.equal(of(FINE).status, 'computed'); assert.equal(of(PLANE).status, 'computed');
      step('the hub worked the rows out', { rows: rows.map(r => ({ net: r.net, status: r.status, drop_mv: r.drop_mv, loss_w: r.loss_w, load: r.load, reason: r.reason })) });

      await withBrowser(tls, async (context, origin) => {
        for (const [file, type] of [['app.js', 'application/javascript'], ['mgmt.js', 'application/javascript'], ['mgmt-power.js', 'application/javascript'], ['board-maps.js', 'application/javascript'], ['viewer-pane.js', 'application/javascript'], ['solid3d.js', 'application/javascript'], ['trace3d.js', 'application/javascript'], ['mesh-worker.js', 'application/javascript'], ['style.css', 'text/css']]) {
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
          await tid('pair-name').fill('Power panel check');
          await tid('pair-request-btn').click();
          await tid('pair-code').waitFor();
          const row = (await rpc('devices.page', {})).rows.find(r => r.label === 'Power panel check' && r.buttons?.some(b => b.action === 'device-web-approve'));
          await rpc('devices.page.act', row.buttons.find(b => b.action === 'device-web-approve'));
          await tid('sidebar-list').waitFor();
          await tid('thread-row-t1').click();
          await tid('timeline').waitFor();
          // Simulate, with nothing open: the board, and the panel beside it
          await tid('rail-simulate').click();
          await tid('viewer-pane').waitFor();
          await tid('mgmt-power-rows').waitFor();
          await tid('ke-tab-layers').click(); // the editor's side panel closed: the whole board shows
          await tid('viewer-pane').getByRole('button', { name: 'Fit', exact: true }).first().click();
          await Bun.sleep(2500); // the board is drawn
          await shot('1-panel');
          const board = tid('viewer-pane').locator('canvas').first();
          const dark = await board.screenshot();
          // what there is to see: a press shows it over the board and lights its entry, another takes it off; what was never simulated is offered
          const lights = () => page.locator('[data-testid^="mgmt-start-"][aria-pressed="true"]').evaluateAll(e => e.map(x => x.dataset.testid));
          assert.equal(await tid('mgmt-power-starts').locator('button').count(), 5); assert.match(await tid('mgmt-start-fault').textContent(), /Not simulated yet/);
          assert.ok((await tid('rail-simulate').getAttribute('class')).includes('active'));
          for (const id of ['mgmt-start-voltage', 'mgmt-start-heat']) {
            await tid(id).click(); for (let i = 0; dark.equals(await board.screenshot()); i++) { assert.ok(i < 100, id + ' draws its map'); await Bun.sleep(300); }
            assert.deepEqual(await lights(), [id]); await Bun.sleep(500); await shot('1-' + id);
          }
          await tid('mgmt-start-heat').click(); await Bun.sleep(500); assert.deepEqual(await lights(), []);
          // pressed while the hub works it out (here: the page is told so until `held` ends): kept, and shown when it is ready
          await page.evaluate(() => { window.held = true; const parse = JSON.parse; const hold = v => { if (window.held && v && typeof v === 'object') { if (Array.isArray(v.starts)) v.starts = v.starts.map(s => s.id === 'voltage' ? { id: s.id, state: 'working' } : s); else Object.values(v).forEach(hold); } return v; }; JSON.parse = (...a) => hold(parse(...a)); });
          const saved = await fs.readFile(pcb, 'utf8'), fine = saved.match(/\(net (\d+) "Net-\(P2-P1\)"\)/)[1];
          const save = by => fs.writeFile(pcb, saved.replace(/\(segment[\s\S]*?\n\t\)/g, s => by !== 1 && s.includes(`(net ${fine})`) ? s.replace(/\(width ([\d.]+)\)/, (_, w) => `(width ${w * by})`) : s));
          await save(1.1); await tid('mgmt-start-voltage').filter({ hasText: 'Working it out' }).waitFor({ timeout: 120000 });
          await tid('mgmt-start-voltage').click(); assert.deepEqual(await lights(), ['mgmt-start-voltage']);
          await page.evaluate(() => { window.held = false; }); await save(1);
          await tid('mgmt-start-voltage').filter({ hasText: HOT }).waitFor({ timeout: 120000 }); await page.locator('.bp-power-detail').waitFor();
          assert.deepEqual(await lights(), ['mgmt-start-voltage']); await tid('mgmt-start-voltage').click(); await Bun.sleep(500); assert.deepEqual(await lights(), []);
          step('an entry pressed too early is shown when it is ready');
          await tid('rail-simulate').click(); await tid('mgmt-power-starts').waitFor({ state: 'detached' }); assert.ok(!(await tid('rail-simulate').getAttribute('class')).includes('active'));
          await tid('rail-simulate').click(); await tid('mgmt-power-starts').waitFor(); await Bun.sleep(1500);
          step('Simulate opens what there is to see, and shuts it');

          await tid('mgmt-power-row-' + HOT).locator('.bp-mgmt-row-line').first().click();
          await page.locator('.bp-v-info-title').filter({ hasText: 'net ' + HOT }).waitFor();
          await Bun.sleep(400);
          assert.ok(!dark.equals(await board.screenshot()), 'the board is drawn with the net lit');
          assert.equal(await page.locator('.bp-power-detail .bp-mgmt-row-line').count(), 2, 'its two loads');
          await shot('2-net-lit');
          step('a press lit the net');

          const parts = (await rpc('mgmt.watch', { project: pro })).data.power.heat.rows;
          assert.deepEqual(parts.map(r => [r.ref, r.status, r.junction_c, r.over_limit]), [['P4', 'estimated', 111, 'yes'], ['U1', 'estimated', 66, 'no'], ['R1', 'missing_data', undefined, undefined]]);
          const part = ref => tid('mgmt-heat-row-' + ref).locator('.bp-mgmt-row-line').first();
          assert.match(await part('U1').textContent(), /≈ 66 °C/);
          await part('U1').click();
          await page.locator('.bp-v-info-title').filter({ hasText: 'footprint U1' }).waitFor();
          await Bun.sleep(400);
          assert.ok(!dark.equals(await board.screenshot()), 'the board is drawn with the part lit');
          await shot('4-part-estimated');
          await part('R1').click(); await Bun.sleep(400);
          assert.equal(await page.locator('.bp-power-detail .bp-tone-warn').count(), 1, 'the one number missing');
          await shot('5-part-missing-a-number');
          await tid('mgmt-heat-find').click();
          await tid('timeline').getByText("R1's temperature is not estimated yet").first().waitFor();
          await tid('mgmt-heat-forget').click();
          await tid('mgmt-heat-row-R1').waitFor({ state: 'detached', timeout: 120000 });
          await tid('mgmt-power-row-' + HOT).locator('.bp-mgmt-row-line').first().click(); await Bun.sleep(400);
          step('the parts have their estimates, and a missing number is asked for');
          // the maps: each draws, and with it off the board is the picture it was, fitted and also zoomed and moved
          const mapped = async (kind, name) => {
            const before = await board.screenshot();
            await tid('mgmt-power-map-' + kind).click(); await tid('viewer-net-map').waitFor({ timeout: 30000 });
            await Bun.sleep(500); if (name) await shot(name);
            assert.ok(!before.equals(await board.screenshot()), kind + ' is drawn');
            await tid('mgmt-power-map-' + kind).click(); await tid('viewer-net-map').waitFor({ state: 'detached' });
            await page.mouse.move(5, 5); await Bun.sleep(500);
            assert.ok(before.equals(await board.screenshot()), kind + ' map off: the same picture, so the same camera');
          };
          const press = net => tid('mgmt-power-row-' + net).locator('.bp-mgmt-row-line').first().click();
          await mapped('voltage', '3-heater-voltage'); await mapped('current', '4-heater-current');
          await press(PLANE); await Bun.sleep(800);
          await mapped('voltage', '5-ground-voltage'); await mapped('current', '6-ground-current');
          // the whole board's temperature: every watt that goes in comes out, and its map is laid the same way
          const hot = (await rpc('mgmt.watch', { project: pro })).data.power.thermal;
          assert.equal(hot.status, 'estimated'); assert.ok(hot.balance_pct < 1 && hot.range_c[0] < hot.hottest_c && hot.hottest_c < hot.range_c[1], JSON.stringify(hot));
          assert.match(await tid('mgmt-thermal').textContent(), new RegExp('≈ ' + Math.round(hot.hottest_c) + ' °C'));
          assert.match(await tid('mgmt-heat-alone').textContent(), /go by the map/, 'why a part can read cooler than the map');
          await tid('mgmt-thermal').scrollIntoViewIfNeeded();
          await mapped('temperature', '8-board-temperature');
          step('the board has its temperature', hot);
          const box = await board.boundingBox();
          await page.mouse.move(box.x + box.width * 0.4, box.y + box.height * 0.5); await page.mouse.wheel(0, -500); await Bun.sleep(300); await page.mouse.wheel(0, -300);
          await page.mouse.move(5, 5); await Bun.sleep(800);
          await mapped('current', '7-ground-current-near');
          // near, a net out of the picture is brought into it; pressed again when it is in view, the camera stays, and so with its maps
          const lit = async net => { await press(net); await page.mouse.move(5, 5); await Bun.sleep(900); return board.screenshot(); };
          await lit(HOT); await shot('8-net-brought-into-view'); await mapped('voltage');
          const there = await lit(FINE); await shot('9-another-net');
          await press(FINE); assert.ok(there.equals(await lit(FINE)), 'in view already: the camera stays');
          await tid('viewer-pane').getByRole('button', { name: 'Fit', exact: true }).first().click();
          const whole = await lit(HOT); await lit(FINE); assert.ok(whole.equals(await lit(HOT)), 'the whole board in view: no press moves it');
          await lit(FINE); // (the row pressed next opens)
          await tid('viewer-pane').getByRole('button', { name: 'Fit', exact: true }).first().click();
          await press(HOT); await Bun.sleep(800);
          step('the maps draw, and leave the camera where it was');

          // how the board warms, played on the 3D view: the picture changes with the time, and closing it leaves the board as it is
          await tid('mgmt-start-film').click(); await tid('viewer-heat-film').waitFor({ timeout: 300000 }); // (a test build of the hub is slow at it)
          await tid('heat-film-play').click(); await Bun.sleep(4000);
          if (await tid('solid-rays').evaluate(e => e.classList.contains('is-active'))) await tid('solid-rays').click(); // (the traced picture keeps changing while it settles)
          const stage = await tid('viewer-pane').locator('canvas').first().boundingBox();
          const solid = { screenshot: () => page.screenshot({ clip: { ...stage, height: stage.height * 0.7 } }) }; // (above the film's bar)
          const at = async way => { await tid('heat-film-time').evaluate((e, w) => { e.value = String(w); e.dispatchEvent(new Event('input')); }, way); await Bun.sleep(400); return solid.screenshot(); };
          const cold = await at(0); assert.equal(await tid('heat-film-clock').textContent(), '0 s');
          const soon = await at(250); await shot('9-warming'); const end = await at(1000); await shot('10-warm');
          assert.ok(!cold.equals(soon) && !soon.equals(end), 'the 3D board warms'); assert.match(await tid('heat-film-said').textContent(), /./);
          await tid('heat-film-close').click(); await tid('viewer-heat-film').waitFor({ state: 'detached' }); await Bun.sleep(400);
          assert.ok(cold.equals(await solid.screenshot()), 'closed: the board as it is');
          await tid('rail-board').click(); await tid('ke-tab-layers').waitFor(); await Bun.sleep(2500);
          await press(HOT); await Bun.sleep(300); // (the film closed the open row)
          step('the film plays on the 3D board');

          // the heater's tracks made half as wide and saved: about twice the volts
          const was = of(HOT).drop_mv, text = await fs.readFile(pcb, 'utf8');
          const id = text.match(/\(net (\d+) "Net-\(P4-PM\)"\)/)[1];
          const thin = text.replace(/\(segment[\s\S]*?\n\t\)/g, s => s.includes(`(net ${id})`) ? s.replace(/\(width ([\d.]+)\)/, (_, w) => `(width ${w / 2})`) : s);
          assert.ok(thin !== text, 'narrower tracks'); await fs.writeFile(pcb, thin);
          const after = (await until('the save', r => r.find(x => x.net === HOT)?.drop_mv > was * 1.3)).find(x => x.net === HOT).drop_mv;
          await Bun.sleep(1500); await shot('10-after-a-save');
          // the same net stays lit on the new frame: a fresh press draws the same picture
          const kept = await board.screenshot();
          const line = tid('mgmt-power-row-' + HOT).locator('.bp-mgmt-row-line').first();
          await line.click(); await Bun.sleep(300); await line.click(); await Bun.sleep(1000);
          assert.ok(kept.equals(await board.screenshot()), 'after a save the net itself is lit, not other copper');
          step('a save changed the number', { was, after });

          // against the first commit, with the same loads: the heater worse, a net made wider better, one untouched and the plane the same
          const idFine = text.match(/\(net (\d+) "Net-\(P2-P1\)"\)/)[1];
          await fs.writeFile(pcb, thin.replace(/\(segment[\s\S]*?\n\t\)/g, s => s.includes(`(net ${idFine})`) ? s.replace(/\(width ([\d.]+)\)/, (_, w) => `(width ${w * 2})`) : s));
          git('commit', '-qam', 'Thinner heater, wider input');
          await tid('mgmt-power-compare').click();
          const versions = tid('mgmt-power-versions').locator('.bp-mgmt-row');
          await versions.filter({ hasText: 'Thinner heater' }).waitFor(); // a commit made since the panel opened
          assert.equal(await versions.count(), 2);
          await shot('4-versions');
          await versions.filter({ hasText: 'First layout' }).click();
          await tid('mgmt-power-against').waitFor();
          const diff = await until('the comparison', r => r.find(x => x.net === FINE)?.change?.drop_mv < 0);
          const by = net => diff.find(r => r.net === net);
          assert.deepEqual([HOT, FINE, SAME].map(n => by(n).change.tone), ['warn', 'ok', '']);
          assert.equal(by(HOT).was.drop_mv, was, 'the first version gives the number it gave before the change');
          assert.deepEqual(by(HOT).loads.map(l => [l.pad, l.amps]).sort(), [['U1.4', 5], ['U1.5', 5]], 'the same loads');
          assert.ok(Math.abs(by(HOT).drop_mv - by(HOT).was.drop_mv - by(HOT).change.drop_mv) < 1e-3);
          assert.equal(by(SAME).change.drop_mv, 0); assert.equal(by(PLANE).change.drop_mv, 0);
          const changed = net => tid('mgmt-power-row-' + net).locator('.bp-mgmt-row-sub');
          await changed(HOT).filter({ hasText: '+' }).waitFor(); await changed(FINE).filter({ hasText: '−' }).waitFor();
          await tid('viewer-pane').getByRole('button', { name: 'Fit', exact: true }).first().click().catch(() => {});
          await Bun.sleep(1500); await shot('5-compared');
          step('two versions compared', { rows: diff.map(r => ({ net: r.net, was: r.was.drop_mv, now: r.drop_mv, change: r.change })) });
          await tid('mgmt-power-compare').click(); await versions.first().click();
          await tid('mgmt-power-against').waitFor({ state: 'detached' });
          assert.equal(await page.locator('.bp-power-detail').count(), 1); assert.equal(await changed(HOT).count(), 0);

          await tid('mgmt-power-forget').click();
          await tid('mgmt-power-row-' + HOT).waitFor({ state: 'detached', timeout: 120000 });
          assert.equal((await rowsNow()).length, 3);
          await tid('mgmt-power-ask').click();
          await tid('timeline').getByText("Fill in this board's Power panel").first().waitFor();
          step('Remove dropped the row, and Ask sent the request');
          assert.deepEqual(errors, []);
        } catch (e) { await shot('failed').catch(() => {}); throw e; }
      });
      ws.close();
    } finally { try { process.kill(-child.pid, 'SIGTERM'); } catch { /* gone */ } await Promise.race([exited, Bun.sleep(5000)]); }
  });
} finally { await fs.rm(temp, { recursive: true, force: true }); }
