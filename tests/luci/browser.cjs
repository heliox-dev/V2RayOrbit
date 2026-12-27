'use strict';

// Exercise the shipped LuCI view with the real CLI fixtures and a controlled RPC clock.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { chromium } = require('playwright-core');
const read = file => fs.readFileSync(path.join(__dirname, file), 'utf8');
const files = '../../openwrt/luci-app-v2rayorbit/files/';
const reports = read('reports.jsonl').trim().split(/\r?\n/).map(JSON.parse);
const titles = {
	healthy: 'Active probe passed', confirmed: 'Spare proposed',
	manual_lock: 'Manual lock enabled', wan_down: 'WAN unavailable',
	network_changed: 'WAN changed during checks', stale: 'Observation invalidated',
	budget_exhausted: 'Request budget exhausted', route_unknown: 'Route unavailable',
	route_mismatch: 'Route mismatch', override_present: 'Xray override present',
	inconclusive: 'Inconclusive checks', shared_failure: 'Both paths failed'
};

async function test(browser) {
	const scope = 'luci-app-v2rayorbit';
	const acl = JSON.parse(read(files + 'acl.json'));
	assert.deepEqual(Object.keys(acl), [scope]);
	assert.deepEqual(Object.keys(acl[scope]).sort(), ['description', 'read']);
	assert.deepEqual(acl[scope].read, { ubus: { v2rayorbit: ['status'] } });
	const menu = JSON.parse(read(files + 'menu.json'))['admin/services/v2rayorbit'];
	assert.deepEqual(menu.depends.acl, [scope]);
	assert.deepEqual(menu.action, { type: 'view', path: 'v2rayorbit' });
	const page = await browser.newPage({ viewport: { width: 320, height: 680 } });
	const logs = [];
	page.on('console', msg => logs.push(msg.text()));
	page.on('pageerror', err => logs.push(err.message));
	await page.route('**/*', route => route.fulfill({ contentType: 'text/html', body: '<!doctype html><body></body>' }));
	await page.goto('http://orbit.test/');
	const start = reports[0].timestamp_unix * 1000;
	await page.clock.install({ time: new Date(start - 10000) });
	await page.clock.pauseAt(new Date(start));
	await page.addStyleTag({ content: read(files + 'v2rayorbit.css') });
	const contract = await page.evaluate(source => {
		window.calls = 0;
		const rpc = { declare(options) {
			window.options = options;
			return () => new Promise((resolve, reject) => {
				window.calls++;
				window.pending = { resolve, reject };
			});
		} };
		const view = Function('view', 'rpc', 'L', source)(
			{ extend: obj => obj }, rpc, { resource: () => 'data:text/css,' });
		document.body.append(view.render());
		return [window.options, view.handleSave, view.handleSaveApply, view.handleReset];
	}, read(files + 'v2rayorbit.js'));
	assert.deepEqual(contract, [{ object: 'v2rayorbit', method: 'status', reject: true, nobatch: true }, null, null, null]);
	const checkTitle = async title => assert.equal(await page.textContent('[role=status]'), title);
	const count = async n => assert.equal(await page.evaluate(() => calls), n);
	const fits = async () => assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
	const answer = async report => {
		await page.evaluate(r => {
			if (r === null) pending.reject(new Error('private-test-tag'));
			else pending.resolve(r);
			window.pending = null;
		}, report);
		assert.doesNotMatch(await page.content(), /private-test-tag/);
	};
	const refresh = async report => {
		await page.evaluate(() => document.querySelector('button').click());
		await answer(report);
	};
	const hidden = value => page.evaluate(v => {
		Object.defineProperty(document, 'hidden', { value: v, configurable: true });
		document.dispatchEvent(new Event('visibilitychange'));
	}, value);
	await answer({ reason: 'no_snapshot' });
	await checkTitle('No observation yet');
	assert.equal(await page.locator('button').count(), 1);
	await page.keyboard.press('Tab');
	assert.equal(await page.evaluate(() => document.activeElement.textContent), 'Refresh status');
	await page.keyboard.press('Enter');
	await count(2);
	await answer({ reason: 'no_snapshot' });
	assert.deepEqual(new Set(reports.map(r => r.reason)), new Set(Object.keys(titles)));
	for (const r of reports) {
		await refresh(r);
		await checkTitle(titles[r.reason]);
		assert.equal(await page.locator('tbody tr').count(), 3);
		assert.deepEqual(await page.locator('.orbit-summary dd').allTextContents(), ['0 s ago', r.manual_lock ? 'On' : 'Off']);
		assert.deepEqual(await page.locator('.orbit-meta dd').allTextContents(),
			['42', r.duration_ms + ' ms', String(r.requests_used), String(r.requests_remaining)]);
		await fits();
	}
	const good = reports.find(r => r.reason === 'confirmed');
	await refresh(good);
	await page.evaluate(() => { window.savedTable = document.querySelector('table'); });
	await refresh(good);
	assert(await page.evaluate(() => savedTable === document.querySelector('table')));
	assert.deepEqual(await page.locator('.orbit-count').allTextContents(), ['2 spare votes', '2 spare votes']);
	assert.equal(await page.textContent('tbody tr:last-child td:first-of-type'), 'Not attempted');
	await page.setViewportSize({ width: 1280, height: 900 });
	await page.evaluate(() => document.body.style.zoom = '200%');
	await fits();
	const legacy = { ...good };
	for (const key of ['schema_version', 'manual_lock', 'requests_remaining', 'duration_ms', 'hints']) delete legacy[key];
	await refresh(legacy);
	await checkTitle('Spare proposed');
	assert.deepEqual(await page.locator('.orbit-meta dd').allTextContents(), ['42', 'Unknown', '12', 'Unknown']);
	const unknown = structuredClone(good);
	unknown.rounds[0].pairs[0][0].result = 'unknown';
	for (const invalid of [false, [], 'invalid', unknown, { ...good, schema_version: 2 },
		{ ...good, reason: 'constructor' }, { ...good, manual_lock: true },
		{ ...good, requests_used: 1 }, { ...reports[0], manual_lock: true },
		{ ...good, sequence: -1 }, { ...good, proposal: '<img src=private-test-tag>' },
		{ ...good, hints: [{}] }, { ...good, valid_for_s: 11 },
		{ ...good, rounds: Array(500).fill(good.rounds[0]) },
		{ ...good, active: { ...good.active, extra: 'private-test-tag' } },
		{ ...good, extra: 'private-test-tag' }]) {
		await refresh(invalid);
		await checkTitle('Status unavailable');
		assert.equal(await page.locator('table').count(), 0);
	}
	await refresh({ ...good, timestamp_unix: good.timestamp_unix + 1 });
	await checkTitle('Time unavailable');
	await refresh(good);
	let n = await page.evaluate(() => calls);
	await page.clock.runFor(9999);
	await checkTitle('Spare proposed');
	await page.clock.runFor(1);
	await checkTitle('Proposal expired');
	await page.clock.runFor(10000);
	await count(++n); // An outstanding poll spans the expiry.
	await answer(null);
	await checkTitle('Status unavailable');
	for (const delay of [10000, 20000, 40000, 60000, 60000]) {
		await page.clock.runFor(delay - 1);
		await count(n);
		await page.clock.runFor(1);
		await count(++n);
		await answer(null);
	}
	await refresh(good);
	await checkTitle('Proposal expired');
	await page.clock.runFor(5000);
	n += 2;
	await count(n);
	await hidden(true);
	await page.clock.runFor(60000);
	await count(n);
	await hidden(false);
	await count(n);
	await answer(good);
	await checkTitle('Reading status…');
	await page.clock.runFor(1);
	await count(++n);
	await answer(reports[0]);
	await checkTitle('Active probe passed');
	await refresh(null); // Permission revoked.
	await checkTitle('Status unavailable');
	assert.equal(await page.locator('table').count(), 0);
	await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent('pagehide')));
	await page.clock.runFor(60000);
	await count(++n);
	await page.evaluate(() => window.dispatchEvent(new PageTransitionEvent('pageshow', { persisted: true })));
	await count(++n);
	const now = await page.evaluate(() => Math.floor(Date.now() / 1000));
	const fresh = { ...good, timestamp_unix: now };
	await answer(fresh);
	await checkTitle('Spare proposed');
	await page.clock.setFixedTime(new Date(now * 1000 + 500));
	await page.clock.runFor(5000);
	await answer(fresh);
	await page.clock.runFor(5000);
	await checkTitle('Proposal expired');
	await page.clock.setFixedTime(new Date(start));
	await page.clock.runFor(1000);
	await checkTitle('Time unavailable');
	assert.equal(await page.evaluate(() => localStorage.length + sessionStorage.length), 0);
	assert.deepEqual(logs, []);
	console.log(browser.version(), 'PASS: 12 CLI reasons, validation, privacy, expiry, retry, tab lifecycle, keyboard and layout');
}

(async () => {
	const browser = await chromium.launch({ channel: process.env.CHROME_CHANNEL || 'chrome' });
	try { await test(browser); } finally { await browser.close(); }
})().catch(err => { console.error(err); process.exitCode = 1; });
