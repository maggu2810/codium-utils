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
	const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'TEXTAREA', 'SELECT', 'OPTION', 'HEAD', 'TITLE']);
	const NONE = { matches: 0, active: 0 };

	const content = document.getElementById('active-frame')?.contentWindow;
	const contentDoc = content?.document;
	if (!contentDoc?.body) {
		return NONE;
	}

	// State lives on the outer window and is dropped when the content document is replaced.
	const key = Symbol.for('vscodium.findInFrame');
	if (window[key]?.doc !== contentDoc) {
		window[key]?.index?.observers.forEach(observer => observer.disconnect());
		window[key] = { doc: contentDoc, index: undefined, current: undefined, windows: new Set(), sheets: new WeakMap(), watched: new WeakSet() };
	}
	const state = window[key];

	// Highlights are registered per window: the content frame and any same-origin frames in it.
	const clearHighlights = () => {
		for (const win of state.windows) {
			try {
				win.CSS.highlights.delete(ALL);
				win.CSS.highlights.delete(CURRENT);
			} catch {
				// Frame gone.
			}
		}
		state.windows.clear();
	};

	if (args.action === 'stop') {
		clearHighlights();
		if (args.keepSelection) {
			const range = state.current;
			if (range?.startContainer.isConnected) {
				const selection = range.startContainer.ownerDocument.getSelection();
				selection?.removeAllRanges();
				selection?.addRange(range);
			}
		} else {
			state.current = undefined;
		}
		return NONE;
	}
	if (!args.text) {
		clearHighlights();
		return NONE;
	}

	// Plain text is searched as a regular expression too. A run of white space in it matches any run of white
	// space, so it also finds text in which white space is preserved, such as code blocks.
	const escape = value => value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
	const source = args.isRegex ? args.text : args.text.split(/\s+/).map(escape).join('\\s+');
	// `m`: in code blocks, ^ and $ match at each line. Without the `u` flag if the pattern needs it, e.g. for `\-`.
	const flags = 'gm' + (args.matchCase ? '' : 'i');
	let regex;
	for (const unicode of ['u', '']) {
		try {
			regex = new RegExp(source, flags + unicode);
			break;
		} catch {
			// Try without the flag, then give up.
		}
	}
	if (!regex) {
		clearHighlights();
		return NONE;
	}
	const isWordChar = ch => ch !== undefined && /[\p{L}\p{N}\p{M}_]/u.test(ch);
	const isWholeWord = (value, start, end) =>
		!(isWordChar(value[start - 1]) && isWordChar(value[start])) && !(isWordChar(value[end - 1]) && isWordChar(value[end]));

	/** Yields [start, end] of the matches in a block of text. */
	function* matchesIn(value) {
		regex.lastIndex = 0;
		for (let match; (match = regex.exec(value));) {
			const start = match.index;
			const end = start + match[0].length;
			const accepted = end > start && (!args.wholeWord || isWholeWord(value, start, end));
			if (accepted) {
				yield [start, end];
			}
			// After a rejected match, another one may start inside it. Step over whole characters (surrogate pairs).
			regex.lastIndex = accepted ? end : start + (value.codePointAt(start) > 0xffff ? 2 : 1);
		}
	}

	// The visible text, collected once and reused until the content changes, which makes typing on fast.
	state.index ??= buildIndex();
	const { blocks, positions, roots, windows } = state.index;

	/**
	 * Collects the text as it is displayed, in blocks: matches may span inline elements but not paragraphs.
	 * Follows the rendering: into shadow DOM and its slots, and into same-origin frames.
	 */
	function buildIndex() {
		const index = { blocks: [], positions: new Map(), roots: [], windows: new Set(), observers: [], invalidate: undefined };
		// The index is dropped when something changes that can change the displayed text.
		const invalidate = index.invalidate = () => {
			if (state.index === index) {
				state.index = undefined;
				index.observers.forEach(observer => observer.disconnect());
			}
		};
		const watch = root => {
			const win = (root.ownerDocument ?? root).defaultView;
			const observer = new win.MutationObserver(invalidate);
			observer.observe(root, { subtree: true, childList: true, characterData: true, attributes: true });
			index.observers.push(observer);
			if (!state.watched.has(root)) {
				state.watched.add(root);
				// Changes without a DOM mutation: frames loading, form state, the window size (media queries).
				for (const type of ['load', 'change', 'input']) {
					root.addEventListener(type, () => state.index?.invalidate(), true);
				}
				if (root.nodeType === 9 /* document */) {
					win.addEventListener('resize', () => state.index?.invalidate());
				}
			}
		};

		let text = '';
		let map = []; // For each character of `text`: [node, offset]
		let base = 0; // Position of `text` in the whole document, to order matches across frames and shadow trees
		const flush = () => {
			// White space at the end of a block isn't rendered, so `$` must match before it.
			text = text.trimEnd();
			if (text) {
				index.blocks.push({ text, map: map.slice(0, text.length), base });
				for (let i = 0; i < text.length; i++) {
					const [node, offset] = map[i];
					let list = index.positions.get(node);
					if (!list) {
						index.positions.set(node, list = []);
					}
					list.push([offset, base + i]);
				}
				base += text.length + 1;
			}
			text = '';
			map = [];
		};
		const visitDocument = doc => {
			index.roots.push(doc);
			index.windows.add(doc.defaultView);
			watch(doc);
			flush();
			visit(doc.body, false, true, doc.defaultView);
			flush();
		};
		// `shown`: whether text directly in this node is visible (CSS `visibility`, which children can override).
		const visit = (node, preserveSpace, shown, win) => {
			if (node.nodeType === 3 /* text */) {
				if (!shown) {
					return;
				}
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
			// Elements without a box of their own (`display: contents`) aren't "visible" themselves, but their children are.
			if (node.tagName !== 'BODY' && style.display !== 'contents' && !node.checkVisibility()) {
				return;
			}
			const isShown = style.visibility === 'visible';
			if (node.tagName === 'IFRAME') {
				let doc;
				try {
					doc = node.contentDocument; // null for other origins
				} catch {
					// Not accessible.
				}
				if (doc?.body && isShown) {
					visitDocument(doc);
				}
				return;
			}
			const isInline = style.display.startsWith('inline') || style.display === 'contents' || style.display.startsWith('ruby');
			if (!isInline) {
				flush();
			}
			const keep = style.whiteSpaceCollapse ? style.whiteSpaceCollapse !== 'collapse' : style.whiteSpace.startsWith('pre');
			let children = node.childNodes;
			if (node.shadowRoot) {
				index.roots.push(node.shadowRoot);
				watch(node.shadowRoot);
				children = node.shadowRoot.childNodes;
			} else if (node.tagName === 'SLOT') {
				// A slot displays the host's children assigned to it, or else its own (fallback content).
				const assigned = node.assignedNodes();
				children = assigned.length ? assigned : children;
			}
			const closedDetails = node.tagName === 'DETAILS' && !node.open;
			for (const child of children) {
				if (!closedDetails || child.tagName === 'SUMMARY') {
					visit(child, keep, isShown, win);
				}
			}
			if (!isInline) {
				flush();
			}
		};
		visitDocument(contentDoc);
		return index;
	}

	const matches = []; // [range, position], in document order
	for (const { text, map, base } of blocks) {
		for (const [start, end] of matchesIn(text)) {
			const [startNode, startOffset] = map[start];
			const [endNode, endOffset] = map[end - 1];
			const range = startNode.ownerDocument.createRange();
			range.setStart(startNode, startOffset);
			range.setEnd(endNode, endOffset + 1);
			matches.push([range, base + start]);
		}
	}

	clearHighlights();
	if (!matches.length) {
		return NONE;
	}

	/** Position of a range's start in the index, or undefined if it isn't there (any more). */
	const positionOf = range => {
		if (!range?.startContainer.isConnected) {
			return undefined;
		}
		return positions.get(range.startContainer)?.find(([offset]) => offset >= range.startOffset)?.[1];
	};
	/** A range's box in the viewport of `win`, which is the range's window or one around it. */
	const rectIn = (range, win) => {
		let { top, bottom, left, right } = range.getBoundingClientRect();
		for (let w = range.startContainer.ownerDocument.defaultView; w !== win; w = w.parent) {
			const frame = w.frameElement;
			const box = frame.getBoundingClientRect();
			const style = w.parent.getComputedStyle(frame);
			const x = box.left + frame.clientLeft + parseFloat(style.paddingLeft);
			const y = box.top + frame.clientTop + parseFloat(style.paddingTop);
			top += y;
			bottom += y;
			left += x;
			right += x;
		}
		return { top, bottom, left, right };
	};

	// Choose the active match.
	const last = positionOf(state.current);
	let active;
	if (last === undefined) {
		active = matches.findIndex(([range]) => rectIn(range, content).bottom >= 0); // From the visible position
	} else if (args.isNewSearch) {
		active = matches.findIndex(([, position]) => position >= last); // Typing on: stay where we are
	} else if (args.forward) {
		active = matches.findIndex(([, position]) => position > last);
	} else {
		active = matches.findLastIndex(([, position]) => position < last);
		active = active === -1 ? matches.length - 1 : active;
	}
	active = active === -1 ? 0 : active; // Wrap around
	const current = state.current = matches[active][0];

	// Highlight, in the colors of the theme. A constructed style sheet isn't subject to the page's CSP. It can only be
	// used in the document it was made for, so each frame gets its own.
	const rootStyle = content.getComputedStyle(contentDoc.documentElement);
	const color = (name, fallback) => rootStyle.getPropertyValue(`--vscode-${name}`).trim() || fallback;
	const rules = `
		::highlight(${ALL}) { background-color: ${color('editor-findMatchHighlightBackground', 'rgba(234, 92, 0, 0.33)')}; }
		::highlight(${CURRENT}) { background-color: ${color('editor-findMatchBackground', 'rgba(255, 150, 50, 0.8)')}; }
	`;
	for (const root of roots) {
		const doc = root.ownerDocument ?? root;
		let entry = state.sheets.get(doc);
		if (!entry) {
			state.sheets.set(doc, entry = { sheet: new doc.defaultView.CSSStyleSheet(), rules: '' });
		}
		// Only on a change (of the theme): replacing the rules makes the browser recompute the styles of the whole page.
		if (entry.rules !== rules) {
			entry.sheet.replaceSync(rules);
			entry.rules = rules;
		}
		const sheet = entry.sheet;
		if (!root.adoptedStyleSheets.includes(sheet)) {
			root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet];
		}
	}
	for (const win of windows) {
		const all = new win.Highlight();
		for (const [range] of matches) {
			if (range.startContainer.ownerDocument.defaultView === win) {
				all.add(range);
			}
		}
		win.CSS.highlights.set(ALL, all);
		state.windows.add(win);
	}
	const currentWin = current.startContainer.ownerDocument.defaultView;
	const currentHighlight = new currentWin.Highlight(current);
	currentHighlight.priority = 1;
	currentWin.CSS.highlights.set(CURRENT, currentHighlight);

	// Reveal: adjust each scroll container around the match, from the inside out, also across frames.
	const reveal = (scroller, win, box) => {
		const rect = rectIn(current, win);
		if (rect.top < box.top || rect.bottom > box.bottom) {
			scroller.scrollBy({ top: (rect.top + rect.bottom - box.top - box.bottom) / 2, behavior: 'instant' });
		}
		if (rect.left < box.left || rect.right > box.right) {
			scroller.scrollBy({ left: (rect.left + rect.right - box.left - box.right) / 2, behavior: 'instant' });
		}
	};
	for (let node = current.startContainer.parentNode; node;) {
		if (node.nodeType === 9 /* document */) {
			const win = node.defaultView;
			reveal(win, win, { top: 0, left: 0, bottom: win.innerHeight, right: win.innerWidth });
			node = win === content ? null : win.frameElement;
			continue;
		}
		const win = node.ownerDocument?.defaultView;
		if (node.nodeType === 1 && node !== node.ownerDocument.scrollingElement && node !== node.ownerDocument.body
			&& (node.scrollHeight > node.clientHeight || node.scrollWidth > node.clientWidth)
			&& /auto|scroll/.test(win.getComputedStyle(node).overflow)) {
			reveal(node, win, node.getBoundingClientRect());
		}
		node = node.parentNode ?? node.host;
	}

	return { matches: matches.length, active: active + 1 };
}
