// Usage: node run.mjs <VSCodium directory> <temporary directory> [preview editor id]
// Extensions placed in <temporary directory>/ext are loaded.
// Drives the Markdown Preview find widget in a headless VSCodium with a throwaway profile.
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';

const [root, tmp, editor = 'vscode.markdown.preview.editor'] = process.argv.slice(2);
rmSync(join(tmp, 'profile'), { recursive: true, force: true });
mkdirSync(join(tmp, 'profile/User'), { recursive: true });
writeFileSync(join(tmp, 'profile/User/settings.json'), JSON.stringify({
	'workbench.editorAssociations': { '*.md': editor },
	'workbench.startupEditor': 'none', 'security.workspace.trust.enabled': false, 'update.mode': 'none', 'telemetry.telemetryLevel': 'off',
}));
const port = 20000 + process.pid % 20000;
const env = { ...process.env, HOME: join(tmp, 'home') }; // VSCodium also keeps shared state in the home directory
mkdirSync(env.HOME, { recursive: true }); delete env.ELECTRON_RUN_AS_NODE;
for (const k of Object.keys(env)) if (k.startsWith('VSCODE_')) delete env[k];
const app = spawn(join(root, 'codium'), ['--ozone-platform=headless', '--disable-gpu', '--ozone-override-screen-size=1600,1000', `--remote-debugging-port=${port}`,
	`--user-data-dir=${join(tmp, 'profile')}`, `--extensions-dir=${join(tmp, 'ext')}`, '--skip-welcome', '--disable-updates',
	'--new-window', new URL('./sample.md', import.meta.url).pathname], { env, stdio: ['ignore', 'pipe', 'pipe'], detached: true });
let log = ''; app.stdout.on('data', d => log += d); app.stderr.on('data', d => log += d);
const sleep = ms => new Promise(r => setTimeout(r, ms));
const exited = new Promise(r => app.once('exit', r));
const signal = s => { try { process.kill(-app.pid, s); } catch { } };
const done = async code => {
	signal('SIGTERM');
	await Promise.race([exited, sleep(5000)]);
	signal('SIGKILL');
	if (code) console.log(log.slice(-2500));
	process.exit(code);
};
const timeout = setTimeout(() => { console.log('TIMEOUT'); done(1); }, 50000);

const targets = async () => (await fetch(`http://127.0.0.1:${port}/json/list`)).json().catch(() => []);
const waitFor = async (what, fn) => { for (let i = 0; i < 80; i++) { const v = await fn().catch(() => 0); if (v) return v; await sleep(250); } console.log('never appeared:', what, (await targets().catch(() => [])).map(t => [t.type, t.url])); await done(1); };
const connect = async t => {
	const ws = new WebSocket(t.webSocketDebuggerUrl); await new Promise(r => ws.onopen = r);
	let id = 0; const pending = new Map();
	ws.onmessage = m => { const d = JSON.parse(m.data); pending.get(d.id)?.(d); };
	const send = (method, params = {}) => new Promise(r => { pending.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
	return { send, eval: async e => { const r = (await send('Runtime.evaluate', { expression: e, returnByValue: true, awaitPromise: true })).result; return r?.exceptionDetails ? 'ERR ' + r.exceptionDetails.exception?.description : r?.result?.value; } };
};
const page = await connect(await waitFor('workbench', async () => (await targets()).find(t => t.type === 'page' && t.url.includes('workbench'))));
const findView = async () => (await targets()).find(t => t.url.startsWith('vscode-webview://'));
for (let i = 0; i < 48 && !await findView(); i++) await sleep(250);
if (!await findView() && Number(process.env.ATTEMPT ?? 1) < 4) {
	// In about a third of headless launches the preview never opens, in unpatched VSCodium too. Start again.
	console.log('(preview did not open, starting again)');
	signal('SIGTERM'); await Promise.race([exited, sleep(3000)]); signal('SIGKILL');
	clearTimeout(timeout);
	process.exit(spawnSync(process.execPath, process.argv.slice(1), { stdio: 'inherit', env: { ...process.env, ATTEMPT: Number(process.env.ATTEMPT ?? 1) + 1 } }).status);
}
const view = await connect(await waitFor('webview', findView));
const inner = `document.getElementById('active-frame').contentWindow`;
await waitFor('preview content', async () => await view.eval(`!!${inner}.document.querySelector('h1')`) === true);
await sleep(1500);

const key = async (k, code, vk, modifiers = 0, text) => { await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: k, code, windowsVirtualKeyCode: vk, modifiers, text }); await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: k, code, windowsVirtualKeyCode: vk, modifiers }); };
const state = async () => ({
	...(await view.eval(`(() => { const w = ${inner}, h = w.CSS.highlights, c = [...(h.get('vscodium-find-current') ?? [])][0]; const r = c?.getBoundingClientRect();
		return { matches: h.get('vscodium-find-all')?.size ?? 0, current: c?.toString(), para: c?.startContainer.parentElement.closest('p,pre,li,h1,h2')?.textContent.slice(0, 22),
		visible: r ? r.top >= 0 && r.bottom <= w.innerHeight && r.left >= 0 && r.right <= w.innerWidth : null, scrollY: Math.round(w.scrollY), selection: w.getSelection().toString() }; })()`)),
	...(await page.eval(`(() => { const a = document.activeElement; const f = document.querySelector('.simple-find-part.visible'); return { count: f?.querySelector('.matchesCount')?.checkVisibility() ? f.querySelector('.matchesCount').textContent : null, widget: !!f, inputFocused: !!a?.closest('.simple-find-part'), nextEnabled: f ? !f.querySelector('.codicon-find-next-match').classList.contains('disabled') : null }; })()`)),
});
const show = async label => { await sleep(450); console.log(label.padEnd(16), JSON.stringify(await state())); };

// Click into the preview, then use the real shortcuts.
const box = JSON.parse(await page.eval(`JSON.stringify(document.querySelector('iframe.webview').getBoundingClientRect())`));
const at = { x: box.x + box.width / 2, y: box.y + box.height - 30, button: 'left', clickCount: 1 };
await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', ...at }); await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...at });
await sleep(400);
await key('f', 'KeyF', 70, 2); await sleep(600);
if (!await page.eval(`!!document.querySelector('.simple-find-part.visible')`)) { console.log('(shortcut did not reach the app, focusing editor group)'); await page.eval(`document.querySelector('iframe.webview').focus()`); await view.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'f', code: 'KeyF', windowsVirtualKeyCode: 70, modifiers: 2 }); }
await show('Ctrl+F');
for (const c of 'needle') await key(c, 'Key' + c.toUpperCase(), c.toUpperCase().charCodeAt(0), 0, c);
await show('type needle');
const shot = async n => { const r = await page.send('Page.captureScreenshot', { format: 'png' }); if (r.result?.data) writeFileSync(join(tmp, n), Buffer.from(r.result.data, 'base64')); };
await shot('first.png');
for (let i = 2; i <= 7; i++) await (key('Enter', 'Enter', 13, 0, '\r').then(() => show('Enter #' + i)));
await key('Enter', 'Enter', 13, 8, '\r'); await show('Shift+Enter');
await shot('last.png');
for (const c of 'zz') await key(c, 'KeyZ', 90, 0, c);
await show('no match');
for (let i = 0; i < 2; i++) await key('Backspace', 'Backspace', 8);
await show('match again');
// Toggles: click them like a user would.
const toggle = async (icon, label) => {
	const b = JSON.parse(await page.eval(`JSON.stringify(document.querySelector('.simple-find-part.visible .codicon-${icon}')?.getBoundingClientRect() ?? null)`));
	if (!b) { console.log(label.padEnd(16), 'TOGGLE MISSING'); return; }
	const p = { x: b.x + b.width / 2, y: b.y + b.height / 2, button: 'left', clickCount: 1 };
	await page.send('Input.dispatchMouseEvent', { type: 'mousePressed', ...p }); await page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', ...p });
	await show(label);
};
const retype = async text => { await key('a', 'KeyA', 65, 2); for (const c of text) await page.send('Input.insertText', { text: c }); };
await toggle('case-sensitive', 'case on');
await shot('toggles.png');
await toggle('case-sensitive', 'case off');
await retype('need'); await show('type need');
await toggle('whole-word', 'word on');
await retype('needle'); await show('needle + word');
await toggle('whole-word', 'word off');
await toggle('regex', 'regex on');
await retype('section [0-9]$'); await show('section [0-9]$');
await toggle('regex', 'regex off');
await show('notification: ' + await page.eval(`[...document.querySelectorAll('.notification-toast')].map(n => n.textContent).join('|').slice(0, 150) || 'none'`));
await retype('needle'); await show('needle again');
console.log('corrupt warning:', await page.eval(`[...document.querySelectorAll('.notification-toast')].some(n => /corrupt/i.test(n.textContent))`));
await key('Escape', 'Escape', 27); await show('Escape');
await done(0);
