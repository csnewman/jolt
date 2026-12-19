# Features

This tracks the features of the IntelliJ Platform, its bundled plugins and notable third-party
plugins, and what Jolt does about each. It is filled in bit by bit.

Status values:

- **Ported:** Jolt has it, ported from IntelliJ.
- **Todo:** planned but not built yet.
- **Replaced:** Jolt does it differently; the notes say how and why.
- **Unsupported:** deliberately left out; the notes say why (see also [deferred features](deferred.md)).

## Platform

`intellij-community/platform`, Apache 2.0.

### Frame and UI

| Feature | What it is | Status | Notes |
|---|---|---|---|
| New UI and Islands themes | The default look: themes, icons, frame layout | Ported | Theme JSON and icons are bundled unmodified |
| Actions, menus and keymaps | Action system, main menu, context menus, shortcuts | Ported | Default and macOS keymaps |
| Main toolbar | Project, branch and run widgets | Ported | The run widget opens its popup; running isn't ported |
| Tool windows | Stripes, islands, docking, floating, drag between stripes | Ported | |
| Status bar | Widgets, breadcrumbs, encoding and line separator | Ported | |
| Notifications | Balloons for events and errors | Ported | |
| Recent projects | Opening and switching projects | Ported | |
| Compact mode | Denser toolbars, tabs and tool windows | Todo | The option is in Settings and the theme has compact values, but the setting never reaches the theme |
| UI font | Custom UI font and size | Ported | |
| Sync theme with OS | Switching between light and dark with the system | Ported | |
| Tree indent guides and smaller indents | Tree appearance options | Ported | |
| Widescreen tool window layout | Side tool windows span the full height | Todo | The option is in Settings but not applied |
| Tool window names and stripes | Showing names under stripe icons, hiding stripes | Todo | The options are in Settings but not applied |
| Project colors and full path in title | Toolbar tint per project, full path in the window title | Todo | The options are in Settings but not applied |
| Different tool window background | Separate background for tool windows | Todo | The option is in Settings but not applied |
| Zoom IDE | Scaling the whole UI | Todo | |
| Switcher | Ctrl+Tab popup of files and tool windows | Todo | |
| Zen, distraction-free and presentation modes | Alternative frame layouts | Todo | |
| Welcome screen | Project list before a project is open | Todo | |

### Editor

| Feature | What it is | Status | Notes |
|---|---|---|---|
| Text editing | Typing, selection, undo, clipboard | Ported | Plain text only until LSP lands |
| Multiple carets and column selection | Editing several places at once | Ported | |
| Find and replace | Search bar in the editor | Ported | |
| Folding and soft wraps | Collapsing regions and wrapping long lines | Ported | Manual folds; LSP folding ranges are todo |
| Indent guides, whitespace and sticky lines | Editor decorations | Ported | |
| Line operations | Move, duplicate, join, sort and change case | Ported | |
| Clipboard history | Paste from earlier copies | Ported | |
| Extend Selection | Grow and shrink the selection | Ported | Plain text rules; syntax-aware needs LSP selection ranges |
| Editor tabs and splits | Tabs, preview tabs, pinning, splits, detached windows | Ported | |
| Encodings and line separators | Detecting and preserving file encodings and separators | Ported | |
| Saving and recovery | Saving, external change detection, crash recovery | Ported | |
| Scratch files | Files outside the project | Ported | |
| Large file viewer | Read-only paged viewer above 20 MB | Todo | Editor already marks such documents |
| Live templates | Expandable code snippets | Todo | |
| Inlay hints | Inline type and parameter hints | Todo | Through LSP |
| Image viewer | Opening images in the editor | Todo | |

### Navigation and search

| Feature | What it is | Status | Notes |
|---|---|---|---|
| Search Everywhere | Go to File, actions and other contributors | Ported | Files and actions only; symbols need LSP |
| Go to Line | Jump to a line and column | Ported | |
| Find in Files | Project-wide text search and replace | Ported | |
| Recent files and locations | Navigation history, Back and Forward | Ported | |
| Bookmarks | Line and file bookmarks | Ported | |
| Project view | Project tree, nesting, compact folders, file operations | Ported | |
| File structure | Structure popup and tool window | Todo | LSP document symbols |
| Go to declaration, symbol and usages | Code navigation | Todo | Through LSP |

### Code insight

| Feature | What it is | Status | Notes |
|---|---|---|---|
| PSI and indexes | Language model behind highlighting, completion and refactorings | Replaced | Language servers through LSP instead |
| Syntax highlighting | Coloring code by language | Todo | LSP semantic tokens, mapped to color scheme keys |
| Semantic highlighting | Giving each local variable and parameter its own color (`RainbowHighlighter`) | Todo | From LSP semantic tokens |
| Completion, diagnostics and quick fixes | Code insight in the editor | Todo | Through LSP |
| Problems tool window | Diagnostics for the file and project | Todo | The empty tool window exists |
| Refactorings | Rename, extract and others | Todo | LSP code actions and rename |
| Reformat Code | Formatting a file or selection | Todo | LSP formatting |
| Structural editing | PSI-based actions such as syntax-aware Move Statement | Unsupported | Needs PSI; revisit per action when servers expose the data |
| Indexing and cache management | Index status and Invalidate Caches | Unsupported | Language servers manage their own indexes |
| Project Structure | SDK and module configuration | Unsupported | Build tools and language servers own this |

### Version control

| Feature | What it is | Status | Notes |
|---|---|---|---|
| Diff | File, folder, clipboard and selection comparison | Ported | |
| Annotate | Blame in the editor gutter | Ported | |
| Gutter change markers | Changed-line markers and rollback in the gutter | Todo | |
| Merge conflicts | Three-way merge tool | Todo | Merges and rebases stop at conflicts |
| Changelists and shelf | Grouping and setting aside changes | Todo | |
| Patches | Creating and applying patches | Todo | |
| File history | A file's commits | Todo | |
| Local History | Revision browser and rollback of local changes | Todo | Deferred; may become agent checkpoints |

### Environments and remote

| Feature | What it is | Status | Notes |
|---|---|---|---|
| Execution environments (Eel) | One API for processes and files on local, WSL, Docker and remote machines (`platform/eel*`) | Todo | A possible base for Jolt's remote development |
| Docker connection | Talking to Docker through its CLI (`platform/container-engine`) | Todo | The engine only; the Docker UI isn't open source |
| WSL | Projects inside the Windows Subsystem for Linux | Todo | Windows only |
| Remote development utilities | `platform/remoteDev*` | Todo | Only parts are open source; check before porting |

### Run and debug

| Feature | What it is | Status | Notes |
|---|---|---|---|
| Run configurations | Running programs and tasks | Todo | |
| Debugger | Breakpoints, stepping and variables | Todo | |
| Run Anything | Running a command from a popup | Todo | |

### Settings

| Feature | What it is | Status | Notes |
|---|---|---|---|
| Settings dialog | Settings tree, pages and search | Ported | Appearance, Editor, Keymap and Git pages so far |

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
| Interactive rebase | Editing the rebase plan | Todo | The rebase dialog passes `--interactive`; its editor isn't ported |
| Cherry-pick | Applying commits from another branch | Todo | |

## Other bundled plugins

All in `intellij-community/plugins`, Apache 2.0 unless noted.

### Editing and UI

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `terminal` | Integrated terminal | Todo | |
| `keymaps` | Extra keymaps (Emacs, Eclipse, VS Code and others) | Todo | |
| `color-schemes` | Extra editor color schemes | Todo | |
| `classic-ui` | The old, pre-New UI look | Unsupported | Jolt ports the New UI only (see [deferred features](deferred.md)) |
| `extended-toolwindows-ui` | Horizontal stripes and extra tool window placements | Todo | |
| `editor-tab-grouping` | Groups editor tabs by directory and keeps agent tabs apart | Todo | Relevant to agent workflows |
| `minimap` | Minimap beside the editor | Todo | |
| `editorconfig` | Applies `.editorconfig` properties (indentation, charset, line endings, final newline, trailing whitespace) to the editor, and helps edit `.editorconfig` files | Todo | Applying the properties matters most; editing help could come from LSP or TextMate |
| `env-files-support` | `.env` files: highlighting, plus completion and usages of variable names in Java, Kotlin, Python and PHP code | Todo | MIT, not Apache 2.0: bundled from adelf/idea-php-dotenv-plugin. Highlighting could come from LSP or TextMate; completion in code needs a language server |
| `copyright` | Inserts and updates copyright notices | Todo | |
| `grazie` | Spelling and grammar checks | Todo | Uses LanguageTool, which is LGPL 2.1: check before porting |
| `emojipicker` | Emoji picker for text input | Todo | |
| `commander` | Two-panel project view | Todo | |
| `macros` | Recording and replaying editor actions | Todo | |

### Code insight

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `lsp.ui` | Settings page for configuring language servers | Todo | Jolt's LSP support needs a page like it |
| `peek-definition` | Shows a definition in a popup | Todo | Through LSP |
| `IntelliLang` | Language injection, such as SQL inside strings | Unsupported | Needs PSI; some language servers handle embedded languages |
| `completion-ml-ranking`, `turboComplete` | Machine-learned completion ranking and speedups | Unsupported | Work on IntelliJ's own completion; language servers rank theirs |
| `search-everywhere-ml`, `findUsagesMl`, `ml-local-models` | Machine-learned ranking for search and usages | Unsupported | Models trained on IntelliJ's usage statistics |
| `search-everywhere-lucene` | Lucene-indexed Search Everywhere tabs | Unsupported | Experimental upstream; Jolt searches files directly and gets symbols from LSP |
| `xray` | X-Ray mode for inlay hints | Todo | With inlay hints |
| `textmate` | TextMate grammar highlighting | Todo | Possible fallback where no language server exists |
| `jsonpath`, `xpath` | Evaluating JSONPath and XPath expressions | Todo | |
| `webp` | WebP images | Todo | With an image viewer |
| `java`, `kotlin`, `groovy`, `properties`, `sh`, `restructuredtext`, `htmltools`, `lombok`, `javaFX`, `compose`, `java-i18n` | Language and framework support | Replaced | Language servers through LSP |

### Markdown

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `markdown` | Highlighting, folding, structure, and navigation and checks for links | Replaced | A Markdown language server (such as Marksman) and the TextMate grammar |
| `markdown` | Preview beside the editor, kept in sync while typing | Todo | Upstream renders it in JCEF (Chromium); Jolt needs a native renderer or a web view |
| `markdown` | Formatting actions, list and header typing help | Todo | |
| `markdown` | Table editing: formatting, row and column actions | Todo | |
| `markdown` | Table of contents generation | Todo | |
| `markdown` | Code fences highlighted in their own language | Todo | |
| `markdown` | YAML and TOML front matter | Todo | |
| `markdown` | Pasting and previewing images | Todo | |
| `markdown` | Running commands from code fences in the preview | Todo | |
| `markdown` | Export to HTML, PDF and Word | Todo | |
| `mermaid` | Mermaid diagrams in the preview | Todo | Rendered in JCEF upstream |

### Data formats

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `json` (top-level `json/`) | JSON, JSON5 and JSON Lines editing | Replaced | A JSON language server |
| `json` | JSON Schema validation and completion, the SchemaStore catalog and schema mappings | Todo | JSON and YAML language servers support schemas; Jolt needs the mappings settings page |
| `yaml` | YAML editing, key paths and schema validation | Replaced | A YAML language server (such as yaml-language-server) |
| `toml` | TOML editing | Replaced | A TOML language server (such as Taplo) |
| XML (top-level `xml/`) | XML and DTD editing | Replaced | An XML language server |

### Version control

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `github`, `gitlab` | Pull and merge request integration | Todo | |
| `git-modal-commit` | The older modal commit dialog | Todo | The non-modal Commit tool window is ported |
| `hg4idea` | Mercurial | Todo | |
| `svn4idea` | Subversion | Todo | |

### Build, run and test

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `gradle`, `maven`, `ant` | Build tool integration | Todo | Project import may come from language servers; running tasks needs run configurations |
| `junit`, `testng` | Test runners and results | Todo | Needs run configurations |
| `coverage` | Code coverage | Todo | |
| `execution-multilaunch` | Running several configurations together | Todo | |
| `java-decompiler` | Decompiles class files | Todo | |
| `ByteCodeViewer` | Shows Java bytecode | Todo | |
| `jshell` | Java REPL console | Todo | |
| `stream-debugger` | Visualizes Java stream chains while debugging | Todo | Needs a debugger |
| `compilation-charts` | Build profiling charts | Unsupported | Tied to IntelliJ's own JVM build |
| `ui-designer` | Swing GUI designer | Unsupported | Designs Swing forms for Java apps |
| `devkit` | IntelliJ plugin development | Unsupported | Jolt doesn't run IntelliJ plugins |
| `eclipse` | Eclipse project import | Unsupported | Build tools and language servers own project configuration |

### Agents, automation and remote

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `mcp-server` | Exposes IDE tools to agents through MCP | Todo | Central to agent workflows |
| `remote-control` | Opens projects, files and settings through a local REST API | Todo | |
| `configuration-script` | Configures the IDE from YAML or JSON files | Todo | Experimental upstream |
| `settings-sync` | Syncs settings between machines | Todo | Upstream syncs through a JetBrains account; Jolt would need its own |
| `tasks` | Issue tracker integration and task contexts | Todo | |

### Learning and help

| Plugin | What it is | Status | Notes |
|---|---|---|---|
| `tips-of-the-day` | Tips shown at startup | Todo | |
| `ide-features-trainer`, `git-features-trainer` | Interactive lessons | Todo | |
| `built-in-help` | Offline help | Todo | |

Libraries and test runtimes (`pty4j`, `jna`, `jcef`, `junit*_rt`, `maven-server-api`,
`repository-search` and similar) are left out: they support other plugins. So is `space`, for the
discontinued JetBrains Space.

## Closed-source features

Some JetBrains features aren't in `intellij-community`: those of the paid editions (IntelliJ IDEA
Ultimate and the other commercial IDEs), and plugins JetBrains ships without source. Jolt ports only
from `intellij-community`, and the paid products must not be studied to design Jolt's own versions
(see [CONTRIBUTING.md](../CONTRIBUTING.md#licensing)). Any equivalent has to be designed
independently or built on open-source code, and is tracked here without describing the closed
version.

| Area | Status | Notes |
|---|---|---|
| Database tools and SQL | Todo | Needs an independent design |
| Docker: containers, images, Dockerfile and Compose | Todo | Needs an independent design; the open-source Docker connection is listed under the platform. Dockerfile highlighting could come from LSP or the `textmate` bundle |
| Kubernetes | Todo | Needs an independent design. Helm template support in the `yaml` plugin is open source |
| OpenAPI specifications | Todo | Needs an independent design. Open source upstream: JSON Schema validation (`json`) and OpenAPI file detection in `yaml`, which only suggests the paid plugin. Language servers with schema support cover validation and completion |
| Web and JavaScript frameworks | Replaced | Language servers through LSP |

## Third-party plugins

| Plugin | License | What it is | Status | Notes |
|---|---|---|---|---|
| IdeaVim | MIT | Vim emulation | Todo | |
| Rainbow Brackets | Proprietary | Colors matching brackets by nesting depth | Todo | Can't be ported: its license forbids derivative works. Needs an independent design |
| .ignore | Apache 2.0 | `.gitignore` and other ignore-file support | Todo | |
| AWS Toolkit | Apache 2.0 | AWS resources, Lambda, CloudFormation and the Amazon Q assistant | Todo | Published by AWS (aws/aws-toolkit-jetbrains) |
