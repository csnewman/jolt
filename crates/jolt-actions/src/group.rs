// Copyright 2000-2024 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from platform/platform-api/src/com/intellij/openapi/actionSystem/DefaultActionGroup.java.

//! The ordered children of an action group.

/// A child of a group: an action or group by id, or a separator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Child {
    Action(String),
    Separator(Option<String>),
}

impl Child {
    pub fn id(&self) -> Option<&str> {
        match self {
            Child::Action(id) => Some(id),
            Child::Separator(_) => None,
        }
    }
}

/// Where to add a child (`Constraints`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Anchor {
    First,
    Last,
    Before(String),
    After(String),
}

/// Children in display order. A child placed before or after another that is not in the group yet
/// waits as pending until that one arrives; pending children are listed last.
#[derive(Clone, Debug, Default)]
pub struct GroupChildren {
    sorted: Vec<Child>,
    pending: Vec<(Child, Anchor)>,
}

impl GroupChildren {
    /// Port of `DefaultActionGroup.addAction(action, constraint)`.
    pub fn add(&mut self, child: Child, anchor: Anchor) {
        if let Child::Action(id) = &child {
            if self.contains(id) {
                log::warn!("cannot add an action twice: {id}");
                self.remove(id);
            }
        }
        match anchor {
            Anchor::First => self.sorted.insert(0, child),
            Anchor::Last => self.sorted.push(child),
            anchor => self.pending.push((child, anchor)),
        }
        self.add_all_to_sorted_list();
    }

    pub fn contains(&self, id: &str) -> bool {
        self.sorted.iter().chain(self.pending.iter().map(|(child, _)| child)).any(|child| child.id() == Some(id))
    }

    fn remove(&mut self, id: &str) {
        self.sorted.retain(|child| child.id() != Some(id));
        self.pending.retain(|(child, _)| child.id() != Some(id));
    }

    /// Port of `addAllToSortedList`: places pending children whose anchor has arrived, repeating
    /// until none can be placed.
    fn add_all_to_sorted_list(&mut self) {
        'outer: while !self.pending.is_empty() {
            for index in 0..self.pending.len() {
                let (relative, after) = match &self.pending[index].1 {
                    Anchor::Before(id) => (id, false),
                    Anchor::After(id) => (id, true),
                    _ => continue,
                };
                if let Some(position) = self.sorted.iter().position(|child| child.id() == Some(relative)) {
                    let (child, _) = self.pending.remove(index);
                    self.sorted.insert(if after { position + 1 } else { position }, child);
                    continue 'outer;
                }
            }
            break;
        }
    }

    /// The children in order (`getChildActionsOrStubs`): placed ones, then pending ones.
    pub fn iter(&self) -> impl Iterator<Item = &Child> {
        self.sorted.iter().chain(self.pending.iter().map(|(child, _)| child))
    }

    pub fn is_empty(&self) -> bool {
        self.sorted.is_empty() && self.pending.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(children: &GroupChildren) -> Vec<&str> {
        children.iter().map(|child| child.id().unwrap_or("-")).collect()
    }

    #[test]
    fn orders_by_anchor() {
        let mut children = GroupChildren::default();
        children.add(Child::Action("b".into()), Anchor::Last);
        children.add(Child::Action("a".into()), Anchor::First);
        children.add(Child::Action("c".into()), Anchor::After("b".into()));
        children.add(Child::Separator(None), Anchor::Before("c".into()));
        assert_eq!(ids(&children), ["a", "b", "-", "c"]);
    }

    #[test]
    fn pending_children_wait_for_their_anchor() {
        let mut children = GroupChildren::default();
        children.add(Child::Action("y".into()), Anchor::After("x".into()));
        assert_eq!(ids(&children), ["y"]);
        children.add(Child::Action("x".into()), Anchor::Last);
        assert_eq!(ids(&children), ["x", "y"]);
    }
}
