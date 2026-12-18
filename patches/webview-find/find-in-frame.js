// Provides WebFrameMain.findInFrame / stopFindInFrame, which VS Code's webview find widget needs but
// which only exist in Microsoft's Electron build. Implemented with the public executeJavaScript API.
import electron from 'electron';

export function install() {
	electron.app.on('web-contents-created', (_event, contents) => {
		const tryPatch = () => {
			try {
				patch(Object.getPrototypeOf(contents.mainFrame));
			} catch {
				// Frame not available (yet).
			}
		};
		tryPatch();
		contents.on('dom-ready', tryPatch);
	});
}

function patch(proto) {
	if (typeof proto.findInFrame === 'function' || typeof proto.executeJavaScript !== 'function') {
		return; // Already patched, or Electron has the real thing.
	}

	const latestRequest = new WeakMap();
	let requestCounter = 0;

	const run = (frame, args) => frame.executeJavaScript(`(${findInWebview})(${JSON.stringify(args)})`);

	proto.findInFrame = function (text, options = {}) {
		const requestId = ++requestCounter;
		latestRequest.set(this, requestId);
		const report = (matches, activeMatchOrdinal) => {
			// Only the newest request reports, so a slow older one can't set a stale button state.
			if (latestRequest.get(this) === requestId) {
				this.emit('found-in-frame', {}, { requestId, matches, activeMatchOrdinal, finalUpdate: true, frameName: this.name });
			}
		};
		run(this, {
			action: 'find',
			text: String(text),
			isNewSearch: !!options.findNext, // VS Code sends findNext: true for the *first* request
			forward: options.forward !== false,
			matchCase: !!options.matchCase,
			wholeWord: !!options.wholeWord,
			isRegex: !!options.isRegex,
		}).then(
			result => report(Number(result?.matches) || 0, Number(result?.active) || 0),
			() => report(0, 0));
	};

	proto.stopFindInFrame = function (action) {
		latestRequest.delete(this);
		run(this, { action: 'stop', keepSelection: action === 'keepSelection' }).catch(() => { });
	};
}

/**
 * Runs inside the webview's outer frame, so it must be self-contained.
 * The visible content is in the same-origin child frame `active-frame`.
 */
function findInWebview(args) {
	const ALL = 'vscodium-find-all';
	const CURRENT = 'vscodium-find-current';
	const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'TEXTAREA', 'SELECT', 'OPTION', 'IFRAME', 'HEAD', 'TITLE']);

	const win = document.getElementById('active-frame')?.contentWindow;
	const doc = win?.document;
	if (!doc?.body) {
		return { matches: 0, active: 0 };
	}

	// State lives on the outer window and is dropped when the content document is replaced.
	const key = Symbol.for('vscodium.findInFrame');
	if (window[key]?.doc !== doc) {
		window[key] = { doc, current: undefined, sheet: undefined };
	}
	const state = window[key];

	const clearHighlights = () => {
		win.CSS.highlights.delete(ALL);
		win.CSS.highlights.delete(CURRENT);
	};

	if (args.action === 'stop') {
		clearHighlights();
		const selection = doc.getSelection();
		if (args.keepSelection) {
			if (state.current?.startContainer.isConnected) {
				selection?.removeAllRanges();
				selection?.addRange(state.current);
			}
		} else {
			state.current = undefined;
		}
		return { matches: 0, active: 0 };
	}

	// Lower-case without changing the length, so that offsets stay valid.
	const fold = ch => {
		const lower = ch.toLowerCase();
		return lower.length === ch.length ? lower : ch;
	};
	const normalize = value => args.matchCase ? value : Array.from(value, fold).join('');
	const needle = normalize(args.text.replace(/\s+/g, ' '));
	let regex;
	if (args.isRegex) {
		try {
			regex = new RegExp(args.text, args.matchCase ? 'gu' : 'giu');
		} catch {
			clearHighlights();
			return { matches: 0, active: 0 };
		}
	}
	const isWordChar = ch => ch !== undefined && /[\p{L}\p{N}\p{M}_]/u.test(ch);
	const isWholeWord = (value, start, end) =>
		!(isWordChar(value[start - 1]) && isWordChar(value[start])) && !(isWordChar(value[end - 1]) && isWordChar(value[end]));

	/** Yields [start, end] of the matches in a block of text. */
	function* matchesIn(value) {
		if (regex) {
			for (const match of value.matchAll(regex)) {
				const end = match.index + match[0].length;
				if (match[0] && (!args.wholeWord || isWholeWord(value, match.index, end))) {
					yield [match.index, end];
				}
			}
			return;
		}
		value = normalize(value);
		for (let at = value.indexOf(needle); at !== -1;) {
			const end = at + needle.length;
			const accepted = !args.wholeWord || isWholeWord(value, at, end);
			if (accepted) {
				yield [at, end];
			}
			at = value.indexOf(needle, accepted ? end : at + 1);
		}
	}
	const ranges = [];
	const shadowRoots = [];

	// Text is collected per block, so matches may span inline elements but not paragraphs.
	let text = '';
	let map = []; // For each character of `text`: [node, offset]
	const flush = () => {
		// White space at the end of a block isn't rendered, so `$` must match before it.
		for (const [start, end] of matchesIn(text.trimEnd())) {
			const [startNode, startOffset] = map[start];
			const [endNode, endOffset] = map[end - 1];
			const range = doc.createRange();
			range.setStart(startNode, startOffset);
			range.setEnd(endNode, endOffset + 1);
			ranges.push(range);
		}
		text = '';
		map = [];
	};
	const visit = (node, preserveSpace) => {
		if (node.nodeType === 3 /* text */) {
			const data = node.data;
			for (let i = 0; i < data.length; i++) {
				const isSpace = /\s/.test(data[i]);
				if (isSpace && !preserveSpace && (text === '' || /\s$/.test(text))) {
					continue; // Collapsed when rendered
				}
				text += isSpace ? (preserveSpace ? data[i] : ' ') : data[i];
				map.push([node, i]);
			}
			return;
		}
		if (node.nodeType !== 1 /* element */ || SKIP.has(node.tagName)) {
			return;
		}
		const style = win.getComputedStyle(node);
		if (style.display === 'none') {
			return;
		}
		if (node.tagName === 'BR') {
			flush();
			return;
		}
		const isHidden = style.visibility !== 'visible' || (node.tagName !== 'BODY' && style.display !== 'contents' && !node.checkVisibility());
		const isInline = style.display.startsWith('inline') || style.display === 'contents' || style.display.startsWith('ruby');
		if (!isInline) {
			flush();
		}
		if (!isHidden) {
			const keep = style.whiteSpaceCollapse ? style.whiteSpaceCollapse !== 'collapse' : style.whiteSpace.startsWith('pre');
			if (node.shadowRoot) {
				shadowRoots.push(node.shadowRoot);
			}
			const closedDetails = node.tagName === 'DETAILS' && !node.open;
			for (const child of (node.shadowRoot ?? node).childNodes) {
				if (!closedDetails || child.tagName === 'SUMMARY') {
					visit(child, keep);
				}
			}
		}
		if (!isInline) {
			flush();
		}
	};
	if (needle) {
		visit(doc.body, false);
		flush();
	}

	if (!ranges.length) {
		clearHighlights();
		return { matches: 0, active: 0 };
	}

	// Choose the active match.
	const last = state.current?.startContainer.isConnected ? state.current : undefined;
	const rectOf = range => range.getBoundingClientRect();
	const compare = (a, b) => {
		try {
			return a.compareBoundaryPoints(0 /* START_TO_START */, b);
		} catch {
			return 1; // Different trees (shadow DOM)
		}
	};
	let index;
	if (!last) {
		index = ranges.findIndex(range => rectOf(range).bottom >= 0); // From the visible position
	} else if (args.isNewSearch) {
		index = ranges.findIndex(range => compare(range, last) >= 0); // Typing on: stay where we are
	} else if (args.forward) {
		index = ranges.findIndex(range => compare(range, last) > 0);
	} else {
		index = ranges.findLastIndex(range => compare(range, last) < 0);
		index = index === -1 ? ranges.length - 1 : index;
	}
	index = index === -1 ? 0 : index; // Wrap around
	const current = state.current = ranges[index];

	// Highlight, in the colors of the theme. A constructed style sheet isn't subject to the page's CSP.
	const rootStyle = win.getComputedStyle(doc.documentElement);
	const color = (name, fallback) => rootStyle.getPropertyValue(`--vscode-${name}`).trim() || fallback;
	state.sheet ??= new win.CSSStyleSheet();
	state.sheet.replaceSync(`
		::highlight(${ALL}) { background-color: ${color('editor-findMatchHighlightBackground', 'rgba(234, 92, 0, 0.33)')}; }
		::highlight(${CURRENT}) { background-color: ${color('editor-findMatchBackground', 'rgba(255, 150, 50, 0.8)')}; }
	`);
	for (const root of [doc, ...shadowRoots]) {
		if (!root.adoptedStyleSheets.includes(state.sheet)) {
			root.adoptedStyleSheets = [...root.adoptedStyleSheets, state.sheet];
		}
	}
	const currentHighlight = new win.Highlight(current);
	currentHighlight.priority = 1;
	const all = new win.Highlight();
	for (const range of ranges) {
		all.add(range);
	}
	win.CSS.highlights.set(ALL, all);
	win.CSS.highlights.set(CURRENT, currentHighlight);

	// Reveal: adjust each scroll container around the match, from the inside out.
	const reveal = (scroller, box) => {
		const rect = rectOf(current);
		if (rect.top < box.top || rect.bottom > box.bottom) {
			scroller.scrollBy({ top: (rect.top + rect.bottom - box.top - box.bottom) / 2, behavior: 'instant' });
		}
		if (rect.left < box.left || rect.right > box.right) {
			scroller.scrollBy({ left: (rect.left + rect.right - box.left - box.right) / 2, behavior: 'instant' });
		}
	};
	for (let node = current.startContainer.parentNode; node && node !== doc; node = node.parentNode ?? node.host) {
		if (node.nodeType === 1 && node !== doc.scrollingElement && node !== doc.body
			&& (node.scrollHeight > node.clientHeight || node.scrollWidth > node.clientWidth)
			&& /auto|scroll/.test(win.getComputedStyle(node).overflow)) {
			reveal(node, node.getBoundingClientRect());
		}
	}
	reveal(win, { top: 0, left: 0, bottom: win.innerHeight, right: win.innerWidth });

	return { matches: ranges.length, active: index + 1 };
}
