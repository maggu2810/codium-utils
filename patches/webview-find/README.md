# Patch: working search in VSCodium webviews

Makes the find box (`Ctrl+F`) work in VSCodium's webviews, e.g. in the
Markdown previews. It is independent of the `codium-setup` tool
([ADR 0010](../../docs/decisions/0010-webview-find-patch.md)). What it means
for Markdown: [docs/markdown.md](../../docs/markdown.md).

## Quick reference

Run from the repository root:

```sh
patches/webview-find/apply.sh ~/bin/pkgs/vscodium            # apply; repeat after each VSCodium update
sudo patches/webview-find/apply.sh /usr/share/codium         # the same for the dnf install
patches/webview-find/apply.sh --revert ~/bin/pkgs/vscodium   # undo
node patches/webview-find/test/run.mjs ~/bin/pkgs/vscodium "$(mktemp -d)"  # test (headless, throwaway profile)
```

Restart VSCodium after applying or reverting.

## Why search is broken

As of 2026-12-18, VSCodium 1.143.17232 (Electron 43.7.7).

- Webviews are frames inside the VSCodium window. VS Code's find box for
  webviews calls `WebFrameMain.findInFrame()`, which exists **only in
  Microsoft's own Electron build**. VSCodium ships the standard Electron.
  VS Code checks for the function and silently does nothing if it is
  missing, so the box opens but never finds anything. This affects every
  webview that uses this find box, not just Markdown. The patch is tested
  with the two Markdown previews only.
- Standard Electron does have `webContents.findInPage()`, but it searches
  the **whole window**, including menus, tabs and the Explorer, so it can't
  replace `findInFrame`.
- Chromium's `window.find()` works in one frame, but only jumps from match
  to match, without count or highlighting all.

References:

- VSCodium: [#1860](https://github.com/VSCodium/vscodium/issues/1860)
  (open), [#1908](https://github.com/VSCodium/vscodium/issues/1908) (same
  problem, closed for inactivity)
- VS Code: [#222244](https://github.com/microsoft/vscode/issues/222244)
  (open)
- Electron: [PR #28274](https://github.com/electron/electron/pull/28274) to
  add `findInFrame`, closed unmerged in 2024

## How the patch works

It has two parts:

1. **Search.** `find-in-frame.js` provides the missing function using
   Electron's public `executeJavaScript`, and highlights matches with
   Chromium's CSS highlights. `main-with-find.js` loads it and then starts
   VSCodium normally. Only the start file in `resources/app/package.json`
   changes.
2. **Find box.** Switches on UI that VS Code already has but hides for
   webviews: the "1 of 6" counter and the buttons for *Match Case*, *Match
   Whole Word* and *Regular Expression*. This edits the minified
   `workbench.desktop.main.js` and `mainImpl.js` in `resources/app/out/`.
   The patched `workbench.desktop.main.js` skips its own checksum, because
   VSCodium would otherwise report a corrupt installation. All other
   checksums are still checked. Microsoft's VS Code doesn't show the
   counter and buttons in webviews either.

## Things to know

- **`product.json` must stay unmodified.** In the RPM it is a `noreplace`
  config file: if it was changed, `dnf` keeps the old one on updates and
  VSCodium runs with outdated version data. The first version of the patch
  did change it; applying the current one restores it.
- `rpm -V codium` lists the patched files as modified. That is expected,
  but `product.json` must not be in the list.
- **After each VSCodium update**, run `apply.sh` again.
- **If a new version differs too much** for part 2, `apply.sh` says so and
  applies only part 1. The edits to fix are the patterns at the top of
  `patch.mjs`.
- Applying twice is safe. `--revert` restores the original files from the
  `*.before-find-patch` backups.
- If Electron gets `findInFrame` itself, part 1 steps aside. The counter
  and buttons may then need a change, because they rely on data from
  part 1.

## Search behaviour and limits

- A space in the search text matches any run of white space, also several
  spaces or a line break in a code block. In regular expressions, `^` and
  `$` match at each line of a code block.
- Searched are also shadow DOM (including slotted content) and frames of
  the same origin inside the webview; frames of other origins are not.
- The visible text is collected once per search session and reused while
  typing; it is collected again when the page changes.
- In the Markdown Preview, entries of the TOC sidebar
  (`mackans95.markdown-toc-sidebar`) count as matches.
- Text in closed `<details>` blocks isn't found.
- Matches don't span paragraphs, and the counter is hidden if the preview
  is narrower than about 410 pixels.

## Where it is applied and tested

| Install | Path | Command |
|---|---|---|
| tar.gz | `~/bin/pkgs/vscodium` | `patches/webview-find/apply.sh ~/bin/pkgs/vscodium` |
| dnf (RPM) | `/usr/share/codium` | `sudo patches/webview-find/apply.sh /usr/share/codium` |

Versions the patch was tested with (add a line after each update):

| Date | VSCodium | Commit | Electron | Chromium | Installs | Result |
|---|---|---|---|---|---|---|
| 2026-12-18 | 1.143.17232 | `c072cf642cbb` | 43.7.7 | 150.0.7871.250 | tar.gz, dnf | All works, no changes needed |
| 2026-12-18 | 1.143.17232 | `c072cf642cbb` | 43.7.7 | 150.0.7871.250 | tar.gz | Search fixes (code blocks, regex, shadow DOM, frames, speed); both previews |

After a VSCodium update:

1. Run the command from the table above. It reports if the new version
   differs too much for the counter and buttons.
2. Run `node patches/webview-find/test/run.mjs <path> "$(mktemp -d)"`.
   Expected: `"count":"1 of 6"` after `type needle`,
   `corrupt warning: false`, and `PASS` for every case of the search
   function (exit code 0). These cases test the repository's version of
   `find-in-frame.js`, the steps before them the installed one. Append `markdown-preview-enhanced` to test
   that preview; its extension must first be copied to
   `<temporary directory>/ext`.
3. Restart VSCodium and add a line to the version table.

The test may print `(preview did not open, starting again)`. That also
happens with unpatched VSCodium when it runs headless.

## Ideas for later

- Propose the search part to VSCodium as a fix for #1860.
