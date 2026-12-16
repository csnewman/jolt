// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - plugins/git4idea/backend/src/status/GitChangesCollector.java
// - plugins/git4idea/backend/src/index/GitIndexStatusUtil.kt
// - plugins/git4idea/backend/src/repo/GitRepositoryReader.kt
// - plugins/git4idea/backend/src/checkin/GitRepositoryCommitter.kt
// - plugins/git4idea/backend/src/checkin/GitCheckinEnvironment.kt

//! Git support, as git4idea gives it: a repository's state read from its `.git` directory, and
//! the rest from the `git` executable (`git status --porcelain -z`, `git commit -F`).

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A Git repository: its working tree root and its `.git` directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    root: PathBuf,
    git_dir: PathBuf,
}

/// A file's status in a change (`FileStatus`), from the status codes git reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FileStatus {
    Modified,
    Added,
    Deleted,
    /// Merged with conflicts.
    Conflict,
}

/// A change of a file against `HEAD` (`Change`): its path relative to the root, its status and,
/// for a rename, the path it had.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    pub status: FileStatus,
    pub old_path: Option<PathBuf>,
}

/// The working tree's state: the changes against `HEAD` and the files git does not track.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub changes: Vec<Change>,
    pub unversioned: Vec<PathBuf>,
}

/// A commit as the log shows it (`VcsCommitMetadata`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub author_email: String,
    /// Seconds since the epoch.
    pub author_time: i64,
    pub subject: String,
}

/// The kind of a reference (`GitRefManager`'s types).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RefKind {
    LocalBranch,
    RemoteBranch,
    Tag,
}

/// A branch or tag and the commit it points to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub name: String,
    pub kind: RefKind,
    pub target: String,
}

/// A failed git command, with what it printed.
#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

impl Repository {
    /// The repository `path` is in: the nearest ancestor with a `.git` directory, or a `.git`
    /// file pointing to one (a worktree or submodule).
    pub fn discover(path: &Path) -> Option<Self> {
        let mut dir = Some(path);
        while let Some(current) = dir {
            let dot_git = current.join(".git");
            if dot_git.is_dir() {
                return Some(Self { root: current.to_path_buf(), git_dir: dot_git });
            }
            if dot_git.is_file()
                && let Ok(text) = std::fs::read_to_string(&dot_git)
                && let Some(target) = text.trim().strip_prefix("gitdir:")
            {
                let target = Path::new(target.trim());
                let git_dir = if target.is_absolute() { target.to_path_buf() } else { current.join(target) };
                return Some(Self { root: current.to_path_buf(), git_dir });
            }
            dir = current.parent();
        }
        None
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    /// The current branch (`GitRepositoryReader.readHead`): the name `HEAD` refers to, or `None`
    /// when `HEAD` is detached.
    pub fn current_branch(&self) -> Option<String> {
        let head = std::fs::read_to_string(self.git_dir.join("HEAD")).ok()?;
        head.trim().strip_prefix("ref: refs/heads/").map(str::to_owned)
    }

    /// A `git` command run in the root, as `GitHandler` sets it up: paths printed as they are,
    /// no signatures in logs, and no optional locks so it does not contend with other git
    /// processes.
    fn git(&self) -> Command {
        let mut command = Command::new("git");
        command
            .current_dir(&self.root)
            .args(["-c", "core.quotepath=false", "-c", "log.showSignature=false"])
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0");
        command
    }

    fn run(&self, command: &mut Command) -> Result<Output> {
        let output = command.output().map_err(|error| Error(format!("cannot run git: {error}")))?;
        if output.status.success() {
            Ok(output)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let text = if stderr.trim().is_empty() { stdout } else { stderr };
            Err(Error(text.trim().to_owned()))
        }
    }

    /// The working tree's changes and unversioned files (`GitChangesCollector`, from
    /// `git status --porcelain -z --untracked-files=all`).
    pub fn status(&self) -> Result<Status> {
        let output = self.run(self.git().args(["status", "--porcelain", "-z", "--untracked-files=all", "--ignored=no"]))?;
        let records = parse_status(&String::from_utf8_lossy(&output.stdout))?;
        let mut status = Status::default();
        let mut both_modified = Vec::new();
        for record in records {
            if record.x == '?' {
                status.unversioned.push(record.path);
                continue;
            }
            if record.x == 'M' && record.y == 'M' {
                both_modified.push(record.path);
                continue;
            }
            if let Some(change) = change_of(&record)? {
                status.changes.push(change);
            }
        }
        // Both staged and unstaged: a change only if the work tree differs from HEAD, as a
        // staged change may have been reverted in the work tree.
        if !both_modified.is_empty() {
            let mut command = self.git();
            command.args(["diff", "HEAD", "--name-only", "-z", "--"]).args(&both_modified);
            let output = self.run(&mut command)?;
            for path in String::from_utf8_lossy(&output.stdout).split('\0').filter(|path| !path.is_empty()) {
                status.changes.push(Change { path: PathBuf::from(path), status: FileStatus::Modified, old_path: None });
            }
        }
        Ok(status)
    }

    /// Adds files to the index (`GitFileUtils.addFiles`), as included unversioned files are before
    /// a commit.
    pub fn add(&self, paths: &[PathBuf]) -> Result<()> {
        if paths.is_empty() {
            return Ok(());
        }
        let mut command = self.git();
        command.args(["add", "--ignore-errors", "--"]).args(paths);
        self.run(&mut command).map(|_| ())
    }

    /// Commits the working tree's state of `paths` with `message` (`GitRepositoryCommitter`):
    /// the message goes through a file (`-F`), and only the given paths are committed, whatever
    /// else is staged. `amend` replaces the last commit.
    pub fn commit(&self, message: &str, paths: &[PathBuf], amend: bool) -> Result<()> {
        let file = std::env::temp_dir().join(format!("jolt-commit-message-{}.txt", std::process::id()));
        std::fs::write(&file, message).map_err(|error| Error(format!("cannot write the commit message: {error}")))?;
        let mut command = self.git();
        command.args(["commit", "-F"]).arg(&file);
        if amend {
            command.arg("--amend");
        }
        command.arg("--only").arg("--").args(paths);
        let result = self.run(&mut command).map(|_| ());
        std::fs::remove_file(&file).ok();
        result
    }

    /// The commits reachable from the branches, tags and `HEAD`, newest first, a commit always
    /// before its parents (`GitLogUtil.readFullDetails` order, `--date-order`).
    pub fn log(&self, limit: usize) -> Result<Vec<Commit>> {
        let mut command = self.git();
        command.args(["log", "--branches", "--remotes", "--tags", "HEAD", "--date-order", "-z"]);
        command.arg(format!("--max-count={limit}"));
        command.arg("--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s");
        let output = match self.run(&mut command) {
            Ok(output) => output,
            // A repository without commits has no log.
            Err(error) if error.0.contains("does not have any commits") || error.0.contains("unknown revision") => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let text = String::from_utf8_lossy(&output.stdout);
        let commits = text
            .split('\0')
            .filter(|record| !record.trim().is_empty())
            .filter_map(|record| {
                let fields: Vec<&str> = record.trim_start_matches('\n').split('\x1f').collect();
                let [hash, parents, author, email, time, subject] = fields[..] else { return None };
                Some(Commit {
                    hash: hash.to_owned(),
                    parents: parents.split_whitespace().map(str::to_owned).collect(),
                    author: author.to_owned(),
                    author_email: email.to_owned(),
                    author_time: time.parse().unwrap_or(0),
                    subject: subject.to_owned(),
                })
            })
            .collect();
        Ok(commits)
    }

    /// The branches and tags, with the commits they point to (a tag's own commit, not the tag
    /// object).
    pub fn refs(&self) -> Result<Vec<Ref>> {
        let output = self.run(self.git().args([
            "for-each-ref",
            "--format=%(refname)%1f%(objectname)%1f%(*objectname)",
            "refs/heads",
            "refs/remotes",
            "refs/tags",
        ]))?;
        let text = String::from_utf8_lossy(&output.stdout);
        let refs = text
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\x1f');
                let (name, object, peeled) = (fields.next()?, fields.next()?, fields.next().unwrap_or(""));
                let target = if peeled.is_empty() { object } else { peeled }.to_owned();
                let (kind, short) = if let Some(short) = name.strip_prefix("refs/heads/") {
                    (RefKind::LocalBranch, short)
                } else if let Some(short) = name.strip_prefix("refs/remotes/") {
                    if short.ends_with("/HEAD") {
                        return None;
                    }
                    (RefKind::RemoteBranch, short)
                } else {
                    (RefKind::Tag, name.strip_prefix("refs/tags/")?)
                };
                Some(Ref { name: short.to_owned(), kind, target })
            })
            .collect();
        Ok(refs)
    }

    /// The files a commit changed against its first parent (`GitCommittedChangeList`), from
    /// `git show --name-status`.
    pub fn commit_changes(&self, hash: &str) -> Result<Vec<Change>> {
        let output = self.run(self.git().args(["show", "--format=", "--name-status", "-z", "-M", "--first-parent", "-m", hash]))?;
        let text = String::from_utf8_lossy(&output.stdout);
        let mut parts = text.split('\0').filter(|part| !part.is_empty());
        let mut changes = Vec::new();
        while let Some(code) = parts.next() {
            let code = code.trim_start_matches('\n');
            let status = match code.chars().next() {
                Some('A') => FileStatus::Added,
                Some('D') => FileStatus::Deleted,
                Some('U') => FileStatus::Conflict,
                Some(_) => FileStatus::Modified,
                None => continue,
            };
            let renamed = code.starts_with('R') || code.starts_with('C');
            let first = parts.next().unwrap_or_default();
            let (path, old_path) = if renamed {
                (parts.next().unwrap_or_default().to_owned(), Some(PathBuf::from(first)))
            } else {
                (first.to_owned(), None)
            };
            changes.push(Change { path: PathBuf::from(path), status, old_path });
        }
        Ok(changes)
    }

    /// `git config user.name`: who "me" is, whose commits the log shows in bold.
    pub fn user_name(&self) -> Option<String> {
        let output = self.run(self.git().args(["config", "user.name"])).ok()?;
        let name = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!name.is_empty()).then_some(name)
    }

    /// The commit `HEAD` points to.
    pub fn head(&self) -> Option<String> {
        let output = self.run(self.git().args(["rev-parse", "--verify", "-q", "HEAD"])).ok()?;
        let hash = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        (!hash.is_empty()).then_some(hash)
    }

    /// The message of the last commit, for amending (`GitCheckinEnvironment.getLastCommitMessage`).
    pub fn last_commit_message(&self) -> Result<String> {
        let output = self.run(self.git().args(["log", "-1", "--pretty=format:%B"]))?;
        Ok(String::from_utf8_lossy(&output.stdout).trim_end().to_owned())
    }
}

/// A line of `git status --porcelain -z`: the index and work tree codes, the path and, for a
/// rename or copy, the original path.
#[derive(Debug)]
struct StatusRecord {
    x: char,
    y: char,
    path: PathBuf,
    orig_path: Option<PathBuf>,
}

/// `parseGitStatusOutput`: NUL-separated `XY path` records, a rename's record followed by the
/// original path.
fn parse_status(output: &str) -> Result<Vec<StatusRecord>> {
    let known = |code: char| matches!(code, ' ' | 'M' | 'A' | 'D' | 'C' | 'R' | 'U' | 'T' | '!' | '?');
    let mut records = Vec::new();
    let mut parts = output.split('\0');
    while let Some(line) = parts.next() {
        if line.trim().is_empty() || line.starts_with("starting fsmonitor-daemon in ") {
            continue;
        }
        let mut chars = line.chars();
        let (Some(x), Some(y), Some(' ')) = (chars.next(), chars.next(), chars.next()) else {
            return Err(Error(format!("unexpected git status line: {line}")));
        };
        if !known(x) || !known(y) {
            return Err(Error(format!("unexpected git status {x}{y}: {line}")));
        }
        let path = PathBuf::from(chars.as_str());
        let orig_path = if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            Some(PathBuf::from(parts.next().ok_or_else(|| Error(format!("no original path for {line}")))?))
        } else {
            None
        };
        records.push(StatusRecord { x, y, path, orig_path });
    }
    Ok(records)
}

/// `GitChangesCollector.collectChanges`: the change a status record stands for, if any.
fn change_of(record: &StatusRecord) -> Result<Option<Change>> {
    use FileStatus::*;
    let change = |status| Ok(Some(Change { path: record.path.clone(), status, old_path: None }));
    let rename = || Ok(Some(Change { path: record.path.clone(), status: Modified, old_path: record.orig_path.clone() }));
    let unexpected = || Err(Error(format!("unexpected git status {}{}", record.x, record.y)));
    match (record.x, record.y) {
        (' ', 'M' | 'T') => change(Modified),
        (' ', 'D') => change(Deleted),
        (' ', 'A' | 'C') => change(Added),
        (' ', 'U') => change(Conflict),
        (' ', 'R') => rename(),
        ('M', ' ' | 'T') => change(Modified),
        ('M', 'D') => change(Deleted),
        ('A' | 'C', 'M' | ' ' | 'T') => change(Added),
        // Added, then deleted: no change.
        ('A' | 'C', 'D') => Ok(None),
        ('A' | 'C', 'U' | 'A') => change(Conflict),
        ('D', 'M' | ' ' | 'T') => change(Deleted),
        ('D', 'U' | 'D') => change(Conflict),
        ('D', 'C' | 'A') => change(Modified),
        ('D', 'R') => rename(),
        ('U', 'U' | 'T' | 'A' | 'D') => change(Conflict),
        ('R', 'D') => Ok(Some(Change {
            path: record.orig_path.clone().unwrap_or_else(|| record.path.clone()),
            status: Deleted,
            old_path: None,
        })),
        ('R', ' ' | 'M' | 'T') => rename(),
        ('T', ' ' | 'M') => change(Modified),
        ('T', 'D') => change(Deleted),
        ('T', 'T') => change(Conflict),
        _ => unexpected(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_records() {
        let output = " M README.md\0D  gone.txt\0A  src/new.rs\0R  new.rs\0old.rs\0?? todo.txt\0";
        let records = parse_status(output).unwrap();
        assert_eq!(records.len(), 5);
        assert_eq!(records[3].orig_path.as_deref(), Some(Path::new("old.rs")));
        let changes: Vec<FileStatus> = records.iter().filter(|r| r.x != '?').filter_map(|r| change_of(r).unwrap()).map(|c| c.status).collect();
        assert_eq!(changes, [FileStatus::Modified, FileStatus::Deleted, FileStatus::Added, FileStatus::Modified]);
    }

    #[test]
    fn reads_a_repository() {
        let dir = std::env::temp_dir().join(format!("jolt-git-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            let status = Command::new("git")
                .current_dir(&dir)
                .args(["-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap();
            assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
        };
        git(&["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        std::fs::write(dir.join("b.txt"), "b\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "first"]);
        std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
        std::fs::remove_file(dir.join("b.txt")).unwrap();
        std::fs::write(dir.join("c.txt"), "c\n").unwrap();

        let repository = Repository::discover(&dir.join("a.txt")).unwrap();
        assert_eq!(repository.current_branch().as_deref(), Some("main"));
        let status = repository.status().unwrap();
        let mut changes: Vec<(String, FileStatus)> =
            status.changes.iter().map(|c| (c.path.display().to_string(), c.status)).collect();
        changes.sort();
        assert_eq!(changes, [("a.txt".into(), FileStatus::Modified), ("b.txt".into(), FileStatus::Deleted)]);
        assert_eq!(status.unversioned, [PathBuf::from("c.txt")]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
