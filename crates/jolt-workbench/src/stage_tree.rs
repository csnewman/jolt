// Copyright 2000-2025 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - plugins/git4idea/backend/src/index/ui/GitStageTree.kt
// - platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/TreeModelBuilder.java
// - platform/vcs-impl/shared/src/com/intellij/openapi/vcs/changes/ui/DirectoryChangesGroupingPolicy.kt
// - platform/vcs-impl/src/com/intellij/openapi/vcs/changes/ui/ChangesBrowserModuleNode.java

//! The staging area's tree (`GitStageTree`): a node for each kind of change (staged, unstaged,
//! unmerged), and under it the files grouped as the default grouping does, by the project's
//! module and then by directory.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use jolt_git::{FileStatus, StatusRecord};

/// Untracked files over this many get a node of their own without the files
/// (`ChangesBrowserSpecificNode.MANY_FILES_LIMIT_DEFAULT`).
const MANY_FILES: usize = 1000;

/// `NodeKind`, in the order the tree shows them (`NodeKind.sortOrder`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Kind {
    Conflicted,
    Staged,
    Unstaged,
    Untracked,
}

impl Kind {
    /// The node's text (`stage.tree.node.*`).
    pub(crate) fn text(self) -> &'static str {
        match self {
            Kind::Conflicted => "Unmerged",
            Kind::Staged => "Staged",
            Kind::Unstaged => "Unstaged",
            Kind::Untracked => "Untracked",
        }
    }

    /// Whether a file belongs under this kind (`NodeKind.is`).
    fn matches(self, record: &StatusRecord) -> bool {
        match self {
            Kind::Staged => record.staged_status().is_some(),
            Kind::Unstaged => record.unstaged_status().is_some(),
            Kind::Conflicted => record.is_conflicted(),
            Kind::Untracked => record.is_untracked(),
        }
    }

    /// The status a file shows under this kind (`NodeKind.status`); untracked files have none
    /// (`FileStatus.UNKNOWN`).
    fn status(self, record: &StatusRecord) -> Option<FileStatus> {
        match self {
            Kind::Staged => record.staged_status(),
            Kind::Unstaged => record.unstaged_status(),
            Kind::Conflicted => Some(FileStatus::Conflict),
            Kind::Untracked => None,
        }
    }

    /// The path a renamed file came from, under this kind (`NodeKind.origPath`).
    fn orig_path(self, record: &StatusRecord) -> Option<PathBuf> {
        match self {
            Kind::Staged => record.staged_orig_path().map(Path::to_path_buf),
            Kind::Unstaged => record.unstaged_orig_path().map(Path::to_path_buf),
            _ => None,
        }
    }
}

/// A node, by what it stands for. Paths are relative to the repository root.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NodeId {
    Kind(Kind),
    /// The project, as its module (`ChangesBrowserModuleNode`).
    Module(Kind),
    Directory(Kind, PathBuf),
    /// A file under a kind (`GitFileStatusNode`), with the kind it is listed as: an untracked
    /// file is listed under "Unstaged" as untracked.
    File(Kind, Kind, PathBuf),
}

impl NodeId {
    /// The kind node the node is under.
    pub(crate) fn kind(&self) -> Kind {
        match self {
            NodeId::Kind(kind) | NodeId::Module(kind) | NodeId::Directory(kind, _) | NodeId::File(kind, ..) => *kind,
        }
    }
}

/// A file listed in the tree: the kind it is listed as, its path and status.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileEntry {
    pub kind: Kind,
    pub path: PathBuf,
    pub status: Option<FileStatus>,
    pub orig_path: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Node {
    pub id: NodeId,
    /// A directory's path from the node above it (`getRelativePath`), a file's name, the
    /// module's name.
    pub text: String,
    pub file: Option<FileEntry>,
    /// The files under the node, for its count (`getFileCount`).
    pub files: usize,
    pub children: Vec<Node>,
}

impl Node {
    pub(crate) fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }

    /// The files under the node, the node's own included (`VcsTreeModelData.allUnder`).
    pub(crate) fn all_files(&self) -> Vec<&FileEntry> {
        let mut files = Vec::new();
        self.collect_files(&mut files);
        files
    }

    fn collect_files<'a>(&'a self, files: &mut Vec<&'a FileEntry>) {
        files.extend(self.file.as_ref());
        for child in &self.children {
            child.collect_files(files);
        }
    }

    pub(crate) fn find(&self, id: &NodeId) -> Option<&Node> {
        if &self.id == id {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(id))
    }
}

/// The tree's top level (`GitStateTreeModel.buildTreeModelSync`): "Staged" and "Unstaged" when
/// anything changed, "Unmerged" for conflicts and "Untracked" for too many untracked files to
/// list. `module` is the project's path in the repository and `name` its name.
pub(crate) fn build(records: &[StatusRecord], module: &Path, name: &str) -> Vec<Node> {
    let mut files: BTreeMap<Kind, Vec<FileEntry>> = BTreeMap::new();
    if !records.is_empty() {
        files.entry(Kind::Staged).or_default();
        files.entry(Kind::Unstaged).or_default();
    }
    let mut untracked = Vec::new();
    for record in records {
        for kind in [Kind::Staged, Kind::Unstaged, Kind::Conflicted, Kind::Untracked] {
            if !kind.matches(record) {
                continue;
            }
            let entry =
                FileEntry { kind, path: record.path.clone(), status: kind.status(record), orig_path: kind.orig_path(record) };
            if kind == Kind::Untracked {
                untracked.push(entry);
            } else {
                files.entry(kind).or_default().push(entry);
            }
        }
    }
    // Untracked files are listed under "Unstaged", unless there are too many
    // (`createUntrackedNode`).
    let mut nodes = Vec::new();
    if untracked.len() > MANY_FILES {
        nodes.push(Node {
            id: NodeId::Kind(Kind::Untracked),
            text: Kind::Untracked.text().into(),
            file: None,
            files: untracked.len(),
            children: Vec::new(),
        });
    } else if !untracked.is_empty() {
        files.entry(Kind::Unstaged).or_default().extend(untracked);
    }
    for (kind, entries) in files {
        let children = group(kind, entries, module, name);
        let count = children.iter().map(|child| child.files).sum();
        nodes.push(Node { id: NodeId::Kind(kind), text: kind.text().into(), file: None, files: count, children });
    }
    nodes.sort_by_key(|node| node.id.kind());
    nodes
}

/// A folder while the tree is built: its sub-folders and its files.
#[derive(Default)]
struct Folder {
    folders: BTreeMap<String, Folder>,
    files: Vec<FileEntry>,
}

impl Folder {
    fn insert(&mut self, components: &[String], entry: FileEntry) {
        match components.split_first() {
            Some((first, rest)) => self.folders.entry(first.clone()).or_default().insert(rest, entry),
            None => self.files.push(entry),
        }
    }
}

/// The files of a kind grouped by module and directory (`ModuleChangesGroupingPolicy`,
/// `DirectoryChangesGroupingPolicy`): files in the project go under its module node, the
/// module's own folder merged into it; others under folders from the repository root.
fn group(kind: Kind, entries: Vec<FileEntry>, module: &Path, name: &str) -> Vec<Node> {
    let mut in_module = Folder::default();
    let mut outside = Folder::default();
    for entry in entries {
        let parent = entry.path.parent().unwrap_or(Path::new(""));
        match parent.strip_prefix(module) {
            Ok(relative) => in_module.insert(&components(relative), entry),
            Err(_) => outside.insert(&components(parent), entry),
        }
    }
    let mut nodes = Vec::new();
    if !in_module.files.is_empty() || !in_module.folders.is_empty() {
        let children = folder_children(kind, in_module, module);
        let files = children.iter().map(|child| child.files).sum();
        nodes.push(Node { id: NodeId::Module(kind), text: name.to_owned(), file: None, files, children });
    }
    nodes.extend(folder_children(kind, outside, Path::new("")));
    nodes
}

fn components(path: &Path) -> Vec<String> {
    path.components().map(|component| component.as_os_str().to_string_lossy().into_owned()).collect()
}

/// A folder's nodes, sorted (`ChangesBrowserNode.compareTo`: modules, then directories, then
/// files, each by name), a folder with nothing but one sub-folder merged with it
/// (`collapseDirectories`).
fn folder_children(kind: Kind, folder: Folder, path: &Path) -> Vec<Node> {
    let mut directories: Vec<Node> = folder
        .folders
        .into_iter()
        .map(|(name, mut sub)| {
            let mut text = name.clone();
            let mut sub_path = path.join(&name);
            while sub.files.is_empty() && sub.folders.len() == 1 {
                let (name, only) = sub.folders.pop_first().expect("one folder");
                text = format!("{text}/{name}");
                sub_path = sub_path.join(name);
                sub = only;
            }
            let children = folder_children(kind, sub, &sub_path);
            let files = children.iter().map(|child| child.files).sum();
            Node { id: NodeId::Directory(kind, sub_path), text, file: None, files, children }
        })
        .collect();
    directories.sort_by_key(|node| sort_key(node_path(node)));
    let mut files: Vec<Node> = folder
        .files
        .into_iter()
        .map(|entry| Node {
            id: NodeId::File(kind, entry.kind, entry.path.clone()),
            text: entry.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
            file: Some(entry),
            files: 1,
            children: Vec::new(),
        })
        .collect();
    files.sort_by_key(|node| sort_key(node_path(node)));
    directories.extend(files);
    directories
}

fn node_path(node: &Node) -> &Path {
    match &node.id {
        NodeId::Directory(_, path) | NodeId::File(_, _, path) => path,
        _ => Path::new(""),
    }
}

/// `ChangesComparator`: by name, case-insensitively, then by path.
fn sort_key(path: &Path) -> (String, String) {
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    (name, path.to_string_lossy().to_lowercase())
}

/// The visible rows, depth first: each node with its depth (the kinds at 1).
pub(crate) fn rows<'a>(nodes: &'a [Node], expanded: &impl Fn(&NodeId) -> bool) -> Vec<(&'a Node, usize)> {
    fn walk<'a>(nodes: &'a [Node], depth: usize, expanded: &impl Fn(&NodeId) -> bool, rows: &mut Vec<(&'a Node, usize)>) {
        for node in nodes {
            rows.push((node, depth));
            if !node.is_leaf() && expanded(&node.id) {
                walk(&node.children, depth + 1, expanded, rows);
            }
        }
    }
    let mut rows = Vec::new();
    walk(nodes, 1, expanded, &mut rows);
    rows
}

pub(crate) fn find<'a>(nodes: &'a [Node], id: &NodeId) -> Option<&'a Node> {
    nodes.iter().find_map(|node| node.find(id))
}

/// What a node's hover button does (`StagingAreaOperation`): stage unstaged and untracked
/// files, unstage staged ones. The first file under the node decides (`GitStageTree`'s hover
/// icon).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Operation {
    Add,
    Reset,
}

impl Operation {
    pub(crate) fn of(node: &Node) -> Option<Self> {
        let first = node.all_files().into_iter().next()?;
        match first.kind {
            Kind::Unstaged | Kind::Untracked => Some(Operation::Add),
            Kind::Staged => Some(Operation::Reset),
            Kind::Conflicted => None,
        }
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Operation::Add => "expui/general/add.svg",
            Operation::Reset => "expui/general/remove.svg",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(index: char, work_tree: char, path: &str) -> StatusRecord {
        StatusRecord { index, work_tree, path: PathBuf::from(path), orig_path: None }
    }

    #[test]
    fn groups_files_by_kind_module_and_directory() {
        let records = [
            record(' ', 'D', "NOTES.txt"),
            record('M', 'M', "README.md"),
            record('A', ' ', "src/version.rs"),
            record('?', '?', ".idea/a.xml"),
            record('?', '?', ".idea/b.xml"),
            record('?', '?', "todo.txt"),
            record(' ', 'M', "a/b/c/deep.rs"),
        ];
        let nodes = build(&records, Path::new(""), "gitdemo");
        let texts: Vec<(usize, String, usize)> =
            rows(&nodes, &|_| true).into_iter().map(|(node, depth)| (depth, node.text.clone(), node.files)).collect();
        let expected = [
            (1, "Staged", 2),
            (2, "gitdemo", 2),
            (3, "src", 1),
            (4, "version.rs", 1),
            (3, "README.md", 1),
            (1, "Unstaged", 6),
            (2, "gitdemo", 6),
            (3, ".idea", 2),
            (4, "a.xml", 1),
            (4, "b.xml", 1),
            (3, "a/b/c", 1),
            (4, "deep.rs", 1),
            (3, "NOTES.txt", 1),
            (3, "README.md", 1),
            (3, "todo.txt", 1),
        ];
        let expected: Vec<(usize, String, usize)> = expected.iter().map(|(d, t, f)| (*d, t.to_string(), *f)).collect();
        assert_eq!(texts, expected);

        let unstaged = find(&nodes, &NodeId::Kind(Kind::Unstaged)).unwrap();
        assert_eq!(Operation::of(unstaged), Some(Operation::Add));
        let staged = find(&nodes, &NodeId::Kind(Kind::Staged)).unwrap();
        assert_eq!(Operation::of(staged), Some(Operation::Reset));
        let todo = find(&nodes, &NodeId::File(Kind::Unstaged, Kind::Untracked, PathBuf::from("todo.txt"))).unwrap();
        assert_eq!(todo.file.as_ref().unwrap().status, None);
    }

    #[test]
    fn keeps_empty_kinds_and_files_outside_the_project() {
        let records = [record('M', ' ', "lib/x.rs"), record('M', ' ', "app/main.rs")];
        let nodes = build(&records, Path::new("app"), "app");
        let texts: Vec<String> = rows(&nodes, &|_| true).into_iter().map(|(node, _)| node.text.clone()).collect();
        assert_eq!(texts, ["Staged", "app", "main.rs", "lib", "x.rs", "Unstaged"]);
        assert!(build(&[], Path::new(""), "p").is_empty());
    }
}
