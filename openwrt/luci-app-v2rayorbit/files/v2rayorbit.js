'use strict';
'require view';
'require rpc';

const readStatus = rpc.declare({ object: 'v2rayorbit', method: 'status', reject: true, nobatch: true });
const reasons = {
	healthy: ['Active probe passed', 'The routine HTTPS check succeeded. It does not identify the path taken by other traffic.', 'good'],
	confirmed: ['Spare proposed', 'The spare passed where the active probe failed on at least two hosts in each round. Routing is unchanged.', 'good'],
	inconclusive: ['Inconclusive checks', 'The two rounds did not establish a consistent advantage for the spare. Wait for the next check.'],
	shared_failure: ['Both paths failed', 'Neither path passed on any host in the last round. Check the shared network, destinations and clock.', 'bad'],
	route_unknown: ['Route unavailable', 'The routing API or a required binding is unavailable. Check Xray and the inbound tags.'],
	route_mismatch: ['Route mismatch', 'The reported route differs from the configured path. Check the Xray routing rules.', 'bad'],
	wan_down: ['WAN unavailable', 'The WAN is down or its state file is missing. Check the interface before comparing paths.'],
	network_changed: ['WAN changed during checks', 'The network changed before the comparison finished. Wait for a fresh observation.'],
	stale: ['Observation invalidated', 'The cycle timed out or the configuration changed. Check the monitor and wait for a fresh report.'],
	manual_lock: ['Manual lock enabled', 'The monitor withheld the proposal because the manual lock was on.'],
	override_present: ['Xray override present', 'An existing Xray selection takes precedence. The monitor left it unchanged.'],
	budget_exhausted: ['Request budget exhausted', 'Too few requests remain for the next check or pair. Review the monitoring profile and request limit.']
};
const labels = {
	verified: 'Verified 204', unexpected_status: 'Unexpected HTTP status',
	timeout: 'Timed out', transport: 'Connection failed', unknown: 'Unknown'
};

const has = (obj, key) => Object.prototype.hasOwnProperty.call(obj, key);
const integer = (n, max = Number.MAX_SAFE_INTEGER) => Number.isSafeInteger(n) && n >= 0 && n <= max;
const index = n => integer(n, 2);
const record = (obj, keys) => obj !== null && typeof obj === 'object' && !Array.isArray(obj)
	&& Object.keys(obj).every(k => keys.includes(k));
const sample = s => record(s, ['result', 'elapsed_ms']) && typeof s.result === 'string'
	&& has(labels, s.result) && integer(s.elapsed_ms, 86400000);
const pairOK = p => p === null || (Array.isArray(p) && p.length === 2 && p.every(sample));
const vote = p => !!p && !['verified', 'unknown'].includes(p[0].result) && p[1].result === 'verified';
const votes = round => round.pairs.filter(vote).length;

function validHints(hints) {
	return hints == null || (Array.isArray(hints) && hints.length === 2 && hints.every(h => h === null ||
		(record(h, ['alive', 'delay_ms', 'last_try_unix']) && typeof h.alive === 'boolean'
			&& Number.isSafeInteger(h.delay_ms) && Number.isSafeInteger(h.last_try_unix))));
}

// Version 0 is the original monitor report. Keep missing metadata unknown.
function decode(r) {
	const keys = ['reason', 'timestamp_unix', 'sequence', 'target_index', 'spare_target_index',
		'active', 'spare', 'rounds', 'hints', 'requests_used', 'proposal', 'valid_for_s'];
	if (!r || typeof r !== 'object') return null;
	if (r.reason === 'no_snapshot' && record(r, ['reason'])) return { reason: 'no_snapshot' };
	if (!integer(r.requests_used, 100000)) return null;
	if (has(r, 'schema_version')) {
		if (r.schema_version !== 1 || typeof r.manual_lock !== 'boolean'
			|| !integer(r.duration_ms, 86400000) || !integer(r.requests_remaining, 100000)
			|| r.requests_used + r.requests_remaining > 100000) return null;
		keys.push('schema_version', 'manual_lock', 'duration_ms', 'requests_remaining');
	}
	if (!record(r, keys) || typeof r.reason !== 'string' || !has(reasons, r.reason)
		|| !integer(r.timestamp_unix, 253402300799) || r.timestamp_unix < 1577836800
		|| !integer(r.sequence) || !index(r.target_index)
		|| !(r.active === null || sample(r.active))
		|| !(r.spare === null ? r.spare_target_index === null : sample(r.spare) && index(r.spare_target_index))
		|| !validHints(r.hints) || !Array.isArray(r.rounds) || r.rounds.length > 2
		|| !r.rounds.every(round => record(round, ['pairs']) && Array.isArray(round.pairs)
			&& round.pairs.length === 3 && round.pairs.every(pairOK))) return null;

	// Cumulative counters may exceed this cycle's cost, never fall below it.
	let attempts = Number(!!r.active) + Number(!!r.spare);
	if ((!r.active && (r.spare || r.rounds.length)) ||
		(r.manual_lock && !['manual_lock','wan_down','network_changed','stale','budget_exhausted'].includes(r.reason))) return null;
	for (const [i, round] of r.rounds.entries()) {
		if (i && votes(r.rounds[i - 1]) < 2) return null;
		let gap = false, yes = 0;
		for (const p of round.pairs) {
			if (!p) { gap = true; continue; }
			if (gap || yes >= 2) return null;
			attempts += 2;
			if (vote(p)) yes++;
		}
	}
	if (r.requests_used < attempts) return null;
	if (r.reason === 'confirmed') {
		if (r.manual_lock || !r.active || ['verified', 'unknown'].includes(r.active.result)
			|| r.rounds.length !== 2 || !r.rounds.every(round => votes(round) >= 2)
			|| r.valid_for_s !== 10 || typeof r.proposal !== 'string'
			|| !/^[a-zA-Z0-9_.-]{1,64}$/.test(r.proposal)) return null;
	} else if (r.proposal !== null || r.valid_for_s !== 0) return null;
	if (r.reason === 'healthy' && (r.active?.result !== 'verified' || r.rounds.length)) return null;
	if (r.reason === 'shared_failure' && !r.rounds.at(-1)?.pairs.every(p =>
		p && p.every(s => !['verified', 'unknown'].includes(s.result)))) return null;
	if (r.reason === 'wan_down' && r.active) return null;
	if (r.reason === 'manual_lock' && (r.manual_lock === false || !r.active || r.rounds.length)) return null;

	// Keep no tag, hint or user-controlled text in the display model.
	return {
		reason: r.reason, stamp: r.timestamp_unix * 1000, sequence: r.sequence,
		lock: r.manual_lock ?? (r.reason === 'manual_lock' ? true : null),
		used: r.requests_used, remaining: r.requests_remaining, duration: r.duration_ms,
		active: r.active, spare: r.spare, first: r.target_index, second: r.spare_target_index,
		rounds: r.rounds
	};
}

function node(tag, cls, text) {
	const el = document.createElement(tag);
	if (cls) el.className = cls;
	if (text != null) el.textContent = text;
	return el;
}
function ageText(ms) {
	const s = Math.floor(ms / 1000);
	if (s < 60) return s + ' s ago';
	if (s < 3600) return Math.floor(s / 60) + ' min ago';
	if (s < 86400) return Math.floor(s / 3600) + ' h ago';
	return Math.floor(s / 86400) + (s < 172800 ? ' day ago' : ' days ago');
}
function fact(name, value) {
	const group = node('div');
	group.append(node('dt', '', name), node('dd', '', value));
	return group;
}
function reading(s) {
	return s ? labels[s.result] + ' · ' + s.elapsed_ms + ' ms' : 'Not attempted';
}

function evidence(data) {
	const section = node('section');
	section.append(node('h3', '', 'Paired checks'));
	const table = node('table', 'orbit-matrix');
	table.setAttribute('aria-label', 'Active and spare HTTPS results by host and round');
	const head = table.createTHead().insertRow();
	for (let col = 0; col < 3; col++) {
		const th = node('th', '', col ? 'Round ' + col : 'Host');
		th.scope = 'col';
		if (col) {
			const round = data.rounds[col - 1];
			th.append(node('span', 'orbit-count', round
				? votes(round) + (votes(round) === 1 ? ' spare vote' : ' spare votes') : 'Not run'));
		}
		head.append(th);
	}
	const body = table.createTBody();
	for (let i = 0; i < 3; i++) {
		const row = body.insertRow();
		const name = node('th', '', 'Host ' + (i + 1));
		name.scope = 'row';
		row.append(name);
		for (let j = 0; j < 2; j++) {
			const p = data.rounds[j]?.pairs[i];
			const cell = row.insertCell();
			if (!p) {
				cell.textContent = 'Not attempted';
				continue;
			}
			const voted = vote(p);
			cell.append(node('strong', voted ? 'orbit-good' : '', voted ? 'Spare vote' : 'No vote'),
				node('span', '', 'Active · ' + reading(p[0])), node('span', '', 'Spare · ' + reading(p[1])));
		}
	}
	section.append(table, node('p', 'orbit-note', 'A vote requires a failed active check and a verified spare response on the same host. Two votes per round are required in both rounds.'));
	return section;
}

function page(root, fetchStatus) {
	const heading = node('div', 'orbit-heading');
	const refresh = node('button', 'cbi-button cbi-button-neutral', 'Refresh status');
	refresh.type = 'button';
	refresh.title = 'Read the latest report without starting a probe';
	heading.append(node('h2', '', 'V2RayOrbit'), refresh);
	const condition = node('h3', '', 'Reading status…');
	condition.setAttribute('role', 'status');
	const detail = node('p');
	const age = fact('Last observation', 'Unavailable');
	const lock = fact('Manual lock', 'Unknown');
	const summary = node('dl', 'orbit-summary');
	summary.append(age, lock);
	const intro = node('section', 'orbit-intro');
	intro.append(condition, detail, summary);
	const content = node('div');
	const footer = node('p', 'orbit-note', 'Monitor only. Freeze and resume are unavailable. Refresh reads the saved report without sending probes.');
	root.append(heading, intro, content, footer);

	let data, lastWall = 0, elapsedClock = 0, mono = performance.now();
	let pending = false, generation = 0, retry = 0, next, ticker, expiry, stopped = false;
	function empty(title, message) {
		clearTimeout(expiry);
		data = null;
		condition.className = '';
		condition.textContent = title;
		detail.textContent = message;
		age.lastChild.textContent = 'Unavailable';
		lock.lastChild.textContent = 'Unknown';
		content.replaceChildren();
	}
	function clock() {
		const now = Date.now();
		const current = performance.now();
		if (!Number.isFinite(now) || !Number.isFinite(current) || current < mono
			|| now < lastWall || now < 1577836800000) {
			empty('Time unavailable', 'Check the device clock before relying on this report.');
			return false;
		}
		lastWall = now;
		// Re-reading a saved report must never reset its age, even on a stalled wall clock.
		elapsedClock = Math.max(now, elapsedClock + current - mono);
		mono = current;
		return true;
	}
	function tick() {
		if (!clock() || !data) return;
		const elapsed = elapsedClock - data.stamp;
		if (!Number.isFinite(elapsed) || lastWall < data.stamp) {
			empty('Time unavailable', 'Check the router and browser clocks.');
			return;
		}
		age.lastChild.textContent = ageText(elapsed);
		if (data.reason === 'confirmed') {
			if (elapsed >= 10000) {
				condition.className = '';
				condition.textContent = 'Proposal expired';
				detail.textContent = 'The previous comparison favored the spare. Wait for fresh confirmation. Routing is unchanged.';
			} else {
				detail.textContent = reasons.confirmed[1] + ' Expires in ' + Math.ceil((10000 - elapsed) / 1000) + ' s.';
			}
		}
	}
	function show(report) {
		const d = decode(report);
		if (!d) throw new Error('Invalid report');
		if (d.reason === 'no_snapshot') {
			empty('No observation yet', 'Check that the monitor is enabled and has completed a cycle.');
			return;
		}
		// Repeated reads of the same snapshot only need the age and expiry updated.
		if (data && d.stamp === data.stamp && d.sequence === data.sequence &&
			JSON.stringify(d) === JSON.stringify(data)) {
			tick();
			return;
		}
		data = d;
		const [title, message, tone] = reasons[d.reason];
		condition.className = tone ? 'orbit-' + tone : '';
		condition.textContent = title;
		detail.textContent = message;
		lock.lastChild.textContent = d.lock === null ? 'Unknown' : d.lock ? 'On' : 'Off';
		const routine = node('section');
		routine.append(node('h3', '', 'Routine probes'));
		const paths = node('dl', 'orbit-paths');
		for (const [label, s, host] of [['Active',d.active,d.first], ['Spare',d.spare,d.second]]) {
			const item = fact(label + (s ? ' · Host ' + (host + 1) : ''), reading(s));
			if (s) item.lastChild.className = s.result === 'verified' ? 'orbit-good' : s.result === 'unknown' ? '' : 'orbit-bad';
			paths.append(item);
		}
		routine.append(paths, node('p', 'orbit-note', 'Times include the proxy and TLS handshake up to HTTP response headers. They do not measure packet latency or identify the route of other traffic.'));
		const meta = node('dl', 'orbit-meta');
		meta.append(fact('Sequence', d.sequence), fact('Cycle duration', d.duration == null ? 'Unknown' : d.duration + ' ms'),
			fact('Requests used', d.used), fact('Requests left', d.remaining ?? 'Unknown'));
		content.replaceChildren(routine, evidence(d), meta);
		clearTimeout(expiry);
		tick();
		if (data && d.reason === 'confirmed' && d.stamp + 10000 > elapsedClock)
			expiry = setTimeout(tick, Math.ceil(d.stamp + 10000 - elapsedClock));
	}
	async function poll() {
		if (stopped || document.hidden || pending) return;
		clearTimeout(next);
		pending = true;
		refresh.disabled = true;
		const epoch = generation;
		try {
			const report = await fetchStatus();
			if (epoch !== generation || stopped || document.hidden) return;
			if (clock()) show(report);
			retry = 0;
		} catch (_) {
			if (epoch === generation && !stopped && !document.hidden) {
				empty('Status unavailable', 'Check your read permission and the monitor service. The page will retry automatically.');
				retry = Math.min(4, retry + 1);
			}
		} finally {
			pending = false;
			refresh.disabled = false;
			if (!stopped && !document.hidden)
				next = setTimeout(poll, epoch !== generation ? 0 : Math.min(60000, 5000 * 2 ** retry));
		}
	}
	function visibility() {
		generation++;
		clearTimeout(next);
		clearInterval(ticker);
		empty('Reading status…', '');
		if (!document.hidden && !stopped) {
			ticker = setInterval(tick, 1000);
			poll();
		}
	}
	refresh.addEventListener('click', poll);
	document.addEventListener('visibilitychange', visibility);
	window.addEventListener('pagehide', () => {
		stopped = true;
		visibility();
	});
	window.addEventListener('pageshow', event => {
		if (event.persisted) {
			stopped = false;
			visibility();
		}
	});
	visibility();
}

return view.extend({
	render: function() {
		const root = node('div', 'orbit');
		const css = node('link');
		css.rel = 'stylesheet';
		css.href = L.resource('view/v2rayorbit.css');
		root.append(css);
		page(root, readStatus);
		return root;
	},
	handleSaveApply: null,
	handleSave: null,
	handleReset: null
});
