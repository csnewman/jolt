# Features

This tracks the features of the IntelliJ Platform, its bundled plugins and notable third-party
plugins, and what Jolt does about each. It is filled in bit by bit: plugins not yet reviewed are
listed at the end.

Status values:

- **Ported:** Jolt has it, ported from IntelliJ.
- **Todo:** planned but not built yet.
- **Replaced:** Jolt does it differently; the notes say how and why.
- **Unsupported:** deliberately left out; the notes say why (see also [deferred features](deferred.md)).

## Platform

`intellij-community/platform`, Apache 2.0.

| Feature | What it is | Status | Notes |
|---|---|---|---|
| New UI and Islands themes | The default look: themes, icons, frame layout | Ported | Theme JSON and icons are bundled unmodified |
| Actions, menus and keymaps | Action system, main menu, context menus, shortcuts | Ported | Default and macOS keymaps |
| Tool windows | Stripes, islands, docking, floating, drag between stripes | Ported | |
| Editor tabs and splits | Tabs, preview tabs, pinning, splits, detached windows | Ported | |
| Text editor | Carets, column selection, find and replace, folding, soft wraps | Ported | Plain text only until LSP lands |
| Encodings and line separators | Detecting and preserving file encodings and separators | Ported | |
| Scratch files | Files outside the project | Ported | |
| Diff | File, folder, clipboard and selection comparison | Ported | |
| Project view | Project tree, nesting, compact folders, file operations | Ported | |
| Search Everywhere | Go to File, actions and other contributors | Ported | Files and actions only; symbols need LSP |
| Find in Files | Project-wide text search and replace | Ported | |
| Bookmarks and recent locations | Navigation history and bookmarks | Ported | |
| Settings dialog | Settings tree and pages | Ported | Appearance, Editor, Keymap and Git pages so far |
| PSI and indexes | Language model behind highlighting, completion and refactorings | Replaced | Language servers through LSP instead |
| Syntax highlighting | Coloring code by language | Todo | Will come from LSP semantic tokens, mapped to color scheme keys |
| Completion, diagnostics, navigation | Code insight | Todo | Will come from LSP |
| Refactorings | Rename, extract and others | Todo | LSP code actions and rename |
| Structural editing | PSI-based actions such as Extend Selection by syntax | Unsupported | Needs PSI; revisit per action when servers expose the data |
| Indexing and cache management | Index status and Invalidate Caches | Unsupported | Language servers manage their own indexes |
| Project Structure | SDK and module configuration | Unsupported | Build tools and language servers own this |
| Local History | Revision browser and rollback of local changes | Todo | Deferred; may become agent checkpoints |
| Large file viewer | Read-only paged viewer above 20 MB | Todo | Editor already marks such documents |
| Run configurations | Running and debugging programs | Todo | |
| Welcome screen | Project list before a project is open | Todo | |

## Git (`plugins/git4idea`)

Apache 2.0.

| Feature | What it is | Status | Notes |
|---|---|---|---|
| Commit | Commit tool window, with or without the staging area | Ported | |
| Log | Git log with graph and commit details | Ported | |
| Branches | Branches popup and branch actions | Ported | |
| Push, pull and update | Syncing with remotes | Ported | |
| Merge and rebase | Merge and rebase dialogs and processes | Ported | |
| Stash, reset, tags, remotes | Other Git operations | Ported | |
| Annotate | Blame in the editor gutter | Ported | |

## Other bundled plugins

All in `intellij-community/plugins`, Apache 2.0.

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `terminal` | Integrated terminal | Todo | |
| `keymaps` | Extra keymaps (Emacs, Eclipse, VS Code and others) | Todo | |
| `editorconfig` | `.editorconfig` support | Todo | |
| `markdown` | Markdown editing and preview | Todo | |
| `textmate` | TextMate grammar highlighting | Todo | Possible fallback where no language server exists |
| `github`, `gitlab` | Pull and merge request integration | Todo | |
| `java`, `kotlin`, `groovy`, `yaml`, `toml`, `properties`, `sh`, `restructuredtext` | Language support | Replaced | Language servers through LSP |

Not yet reviewed: `ByteCodeViewer`, `IntelliLang`, `ant`, `built-in-help`, `classic-ui`,
`color-schemes`, `compilation-charts`, `completion-ml-ranking`, `configuration-script`,
`copyright`, `coverage`, `devkit`, `eclipse`, `editor-tab-grouping`, `emojipicker`,
`env-files-support`, `execution-multilaunch`, `extended-toolwindows-ui`, `git-features-trainer`,
`git-modal-commit`, `gradle`, `grazie`, `hg4idea`, `htmltools`, `ide-features-trainer`,
`java-decompiler`, `javaFX`, `jsonpath`, `junit`, `lombok`, `lsp.ui`, `maven`, `mcp-server`,
`mermaid`, `minimap`, `peek-definition`, `remote-control`, `settings-sync`, `svn4idea`, `tasks`,
`testng`, `tips-of-the-day`, `ui-designer`, `webp`, `xpath`.

## Third-party plugins

| Plugin | License | What it is | Status | Notes |
|---|---|---|---|---|
| IdeaVim | MIT | Vim emulation | Todo | |
| .ignore | MIT | `.gitignore` and other ignore-file support | Todo | |
