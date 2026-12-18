# Markdown in VSCodium: findings and setup

As of 2026-12-18, VSCodium 1.143.17232 (Electron 43.7.7).

Goal: read (and ideally edit) rendered Markdown in VSCodium with a dynamic
table of contents (TOC) and a working search.

## Overview

| | Markdown Preview | Markdown Preview Enhanced | Markdown Editor |
|---|---|---|---|
| Comes from | VSCodium | Extension `shd101wyy.markdown-preview-enhanced` | VSCodium |
| Edit in place | No | No | Yes |
| Dynamic TOC | With extension `mackans95.markdown-toc-sidebar` | Built in | With VSCodium's Outline view |
| TOC follows | Scrolling | not checked | The cursor, not scrolling |
| Search in plain VSCodium | **Broken** | **Broken** | Works (own search, per its code) |
| Search with the patch | Works | Works | Not affected |

*Markdown Editor* here is the one built into VSCodium, not the extension
`zaaack.markdown-editor` from the catalog.

How to open them: `Ctrl+Shift+V` (Preview), `Ctrl+K V` (Preview to the
side), or *Reopen Editor With…*. The default for `.md` files is set by
`workbench.editorAssociations` in the user settings:
`vscode.markdown.editor` (Markdown Editor) or
`vscode.markdown.preview.editor` (Markdown Preview).

## Search

Both previews are webviews, and VSCodium's search is broken in webviews in
general. Cause, fix and limits:
[patches/webview-find](../patches/webview-find/README.md). The Markdown
Editor has its own search that doesn't use the missing function
(`findInFrame`).

## TOC

- **Markdown Preview** has no TOC, and Outline doesn't work with it: VS Code
  connects Outline only to the Markdown Editor.
  `mackans95.markdown-toc-sidebar` adds a sidebar. It works in the Preview
  only, not in the Markdown Editor.
- **Markdown Editor** works with Outline. Drag the Outline view to the
  Secondary Side Bar (`Ctrl+Alt+B`) and turn on *Follow Cursor* and sorting
  by *Position* in its `…` menu.
- VS Code [PR #339113](https://github.com/microsoft/vscode/pull/339113)
  would add a TOC to the Preview. It was open and unreviewed when checked.
  It didn't apply cleanly to 1.143.0, lacked the menu entries for its
  toggle, and seems not to restore a hidden TOC (it saves `tocVisible` but
  reads `TocVisible`). The extension makes it unnecessary.

## Ideas for later

- If VS Code gets its own TOC in the Preview, drop the TOC extension.
