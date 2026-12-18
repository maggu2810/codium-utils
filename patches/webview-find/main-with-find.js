// Start file installed by apply.sh: adds the webview find API, then starts VSCodium unchanged.
try {
	const { install } = await import('./find-in-frame.js');
	install();
} catch (err) {
	console.error('[find-in-frame] not installed, webview find stays disabled:', err);
}
await import('./main.js');
