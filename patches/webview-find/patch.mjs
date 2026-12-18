// Applies or reverts the patch. Called by apply.sh, which runs it with VSCodium's own runtime.
import { createHash } from 'node:crypto';
import { readFileSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const [app, action] = process.argv.slice(2);
const MARKER = '/* vscodium-find-patch */';
const BACKUP = '.before-find-patch';
const START = '"main": "./out/main.js"';
const PATCHED_START = '"main": "./out/main-with-find.js"';
const WORKBENCH = 'vs/workbench/workbench.desktop.main.js';

const file = {
	pkg: join(app, 'package.json'),
	product: join(app, 'product.json'),
	main: join(app, 'out/mainImpl.js'),
	workbench: join(app, 'out', WORKBENCH),
};
const read = path => readFileSync(path, 'utf8');
const write = (path, content) => {
	// Write and rename, so an interrupted run can't leave half a file.
	writeFileSync(path + '.tmp', content, { mode: statSync(path).mode });
	renameSync(path + '.tmp', path);
};
const checksum = content => createHash('sha256').update(content).digest('base64').replace(/=+$/, '');
/**
 * product.json must stay original: it is a `noreplace` config file in the RPM, so after a change, updates would keep
 * the old one. An earlier version of this patch did change the checksum in it, which this undoes.
 */
const restoreChecksum = original => {
	const product = read(file.product);
	const restored = product.replace(new RegExp(`("${WORKBENCH}":\\s*")[^"]*`), (_, start) => start + checksum(original));
	if (restored !== product) {
		write(file.product, restored);
	}
};
/** Creates the file anew, so that it belongs to the user running this (root for system installs). */
const create = (path, content) => {
	rmSync(path, { force: true });
	writeFileSync(path, content, { mode: 0o644 });
};

/** Each edit must match exactly once. Only variable names may differ between VSCodium versions. */
const V = '([\\w$]+)';
const workbenchEdits = [
	['show counter and toggles',
		`super\\(\\{showCommonFindToggles:!1,checkImeCompletionState:${V}\\.checkImeCompletionState,enableSash:!0\\}`,
		(_, d) => `super({showCommonFindToggles:!0,showResultCount:!0,initialWidth:419,checkImeCompletionState:${d}.checkImeCompletionState,enableSash:!0}`],
	['receive match count',
		`this\\._register\\(${V}\\.hasFindResult\\(${V}=>\\{this\\.updateButtons\\(\\2\\),this\\.focusFindBox\\(\\)\\}\\)\\),this\\._register\\(\\1\\.onDidStopFind\\(\\(\\)=>\\{this\\.updateButtons\\(!1\\)\\}\\)\\)\\}async _getResultCount\\(${V}\\)\\{\\}`,
		(_, d, r) => `this._register(${d}.hasFindResult(${r}=>{this._findResult=${r},this.layout(),this.updateResultCount(),this.focusFindBox()})),`
			+ `this._register(${d}.onDidStopFind(()=>{this._findResult=void 0,this.updateResultCount()}))}`
			+ `async _getResultCount(){return this._findResult}`
			// The webview never reports its width, without which the counter stays hidden.
			+ `layout(){super.layout(this.getDomNode().parentElement?.clientWidth||1e4)}`
			+ `_sendFindToggles(){this._delegate.findToggles={matchCase:this._getCaseSensitiveValue(),wholeWord:this._getWholeWordValue(),isRegex:this._getRegexValue()}}`],
	['send toggles with next/previous',
		`find\\(${V}\\)\\{let ${V}=this\\.inputValue;\\2&&this\\._delegate\\.find\\(\\2,\\1\\)\\}`,
		(_, p, t) => `find(${p}){let ${t}=this.inputValue;${t}&&(this._sendFindToggles(),this._delegate.find(${t},${p}))}`],
	['send toggles with input',
		`_onInputChanged\\(\\)\\{let ${V}=this\\.inputValue;return \\1\\?this\\._delegate\\.updateFind\\(\\1\\)`,
		(_, t) => `_onInputChanged(){let ${t}=this.inputValue;return this._sendFindToggles(),${t}?this._delegate.updateFind(${t})`],
	['forward match count',
		`onFoundInFrame\\(${V}=>\\{this\\._hasFindResult\\.fire\\(\\1\\.matches>0\\)\\}\\)`,
		(_, r) => `onFoundInFrame(${r}=>{${r}.frameName===this.id&&this._hasFindResult.fire({resultIndex:${r}.activeMatchOrdinal-1,resultCount:${r}.matches})})`],
	['forward toggles (next/previous)',
		`\\{forward:!${V},findNext:!1,matchCase:!1\\}`,
		(_, p) => `{forward:!${p},findNext:!1,...this.findToggles}`],
	['forward toggles (input)',
		`\\{forward:!0,findNext:!0,matchCase:!1\\}`,
		() => `{forward:!0,findNext:!0,...this.findToggles}`],
	['skip own checksum, which would be reported as a corrupt installation',
		`Object\\.keys\\(${V}\\)\\.map\\(${V}=>this\\._resolve\\(\\2,\\1\\[\\2\\]\\)\\)`,
		(_, c, f) => `Object.keys(${c}).filter(${f}=>${f}!=="${WORKBENCH}").map(${f}=>this._resolve(${f},${c}[${f}]))`],
];
const mainEdits = [
	['accept toggles',
		`\\.findInFrame\\(${V},\\{findNext:${V}\\.findNext,forward:\\2\\.forward\\}\\)`,
		(_, t, o) => `.findInFrame(${t},{...${o}})`],
];
const applyEdits = (content, edits) => {
	for (const [name, pattern, replacement] of edits) {
		const count = content.match(new RegExp(pattern, 'g'))?.length ?? 0;
		if (count !== 1) {
			throw new Error(`"${name}" matched ${count} times instead of once`);
		}
		content = content.replace(new RegExp(pattern), replacement);
	}
	return `${content}\n${MARKER}\n`;
};
const isPatched = path => read(path).includes(MARKER);

function revertUi() {
	for (const path of [file.workbench, file.main]) {
		// A VSCodium update replaces the patched file; the old backup must not be restored then.
		if (isPatched(path)) {
			renameSync(path + BACKUP, path);
			if (path === file.workbench) {
				restoreChecksum(readFileSync(path));
			}
		}
		rmSync(path + BACKUP, { force: true });
	}
}

if (action === 'revert') {
	revertUi();
	write(file.pkg, read(file.pkg).replace(PATCHED_START, START));
	rmSync(join(app, 'out/main-with-find.js'), { force: true });
	rmSync(join(app, 'out/find-in-frame.js'), { force: true });
	console.log('Reverted. Restart VSCodium.');
} else {
	const pkg = read(file.pkg);
	if (!pkg.includes(START) && !pkg.includes(PATCHED_START)) {
		throw new Error(`Unexpected start file in ${file.pkg}, nothing changed`);
	}
	revertUi(); // So that applying again always starts from the original files
	for (const name of ['find-in-frame.js', 'main-with-find.js']) {
		create(join(app, 'out', name), read(join(here, name)));
	}
	write(file.pkg, pkg.replace(START, PATCHED_START));

	// Compute both files before writing either.
	let workbench, main;
	try {
		workbench = applyEdits(read(file.workbench), workbenchEdits);
		main = applyEdits(read(file.main), mainEdits);
	} catch (err) {
		console.error(`Find works, but without counter and toggles: this VSCodium version differs (${err.message}).`);
		process.exit(2);
	}
	create(file.workbench + BACKUP, readFileSync(file.workbench));
	create(file.main + BACKUP, readFileSync(file.main));
	write(file.main, main);
	write(file.workbench, workbench);
	console.log('Patched: find, counter and toggles. Restart VSCodium.');
}
