# Deferred features

These features are outside the current milestones. Each entry records why we deferred it and
what might prompt another look. For behaviour Jolt already reproduces for compatibility, see
[fork candidates](fork-candidates.md).

## Local History

Defer the full revision browser and rollback workflow. Git covers committed changes and Jolt
recovers unsaved edits after a crash. Neither protects every uncommitted edit or untracked file
that an agent might overwrite or delete.

When we add agent workflows, consider a workspace checkpoint before each operation. Users
could then review the diff and selectively restore files, including untracked ones.

## IntelliJ indexing and cache management

Language servers manage their own indexes. Defer IntelliJ's indexing controls and cache
invalidation UI. If stale results become a recurring problem, identify which component owns
the data and offer a targeted recovery action.

## PSI-dependent structural editing

Jolt uses language servers for language intelligence. Defer editing actions that require
IntelliJ's Program Structure Interface (PSI). Revisit individual actions when a language
server exposes the necessary information, such as selection ranges for expanding a selection.

## IntelliJ project SDK and module configuration

Defer the Project Structure screens for SDKs and modules. When a build tool or language
server needs a toolchain or workspace setting, start with the configuration that tool reads.

## Legacy UI compatibility modes

Jolt targets the New UI with Islands themes. Supporting the classic UI would add another
set of layouts and interactions to maintain and verify. Revisit if users identify a workflow
they cannot accomplish in the New UI.
