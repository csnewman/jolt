// Copyright 2000-2026 JetBrains s.r.o. and contributors. Use of this source code is governed by the Apache 2.0 license.
// Modified by the Jolt authors: ported to Rust from these files in intellij-community:
// - plugins/git4idea/backend/src/actions/GitFetch.java
// - plugins/git4idea/backend/src/fetch/GitFetchSupportImpl.kt
// - plugins/git4idea/backend/src/fetch/GitAutoFetchNotificationsService.kt
// - platform/dvcs-impl/src/com/intellij/dvcs/MultiMessage.kt
// - platform/vcs-api/src/com/intellij/vcsUtil/VcsUtil.java (joinWithAnd)

//! The Git operations behind the Git menu and the Git tool window's toolbars, with the
//! notifications they report through (`VcsNotifier`).

use std::path::Path;

use jolt_git::FetchResult;
use jolt_ui::notification_balloon::{Notification, NotificationAction, NotificationType};

/// `VcsNotifier.standardNotification`'s group.
pub(crate) const VCS_NOTIFICATIONS: &str = "Vcs Notifications";
/// `GitNotificationIdsHolder`.
const FETCH_RESULT: &str = "git.fetch.result";
const FETCH_RESULT_ERROR: &str = "git.fetch.result.error";
const AUTOFETCH_ENABLED: &str = "git.autofetch.enabled";
/// `GitAutoFetchNotificationsService`: the project property counting the suggestions shown, and
/// how many it shows.
const SUGGESTION_SHOWN_COUNTER: &str = "git.auto.fetch.suggestion.counter";
const MAX_SUGGESTION_SHOW_COUNT: i64 = 3;

/// `VcsUtil.joinWithAnd`: "a", "a and b", "a, b and c", or the first `limit - 1` and "and N
/// others".
fn join_with_and(strings: &[String], limit: usize) -> String {
    let size = strings.len();
    match size {
        0 => return String::new(),
        1 => return strings[0].clone(),
        2 => return format!("{} and {}", strings[0], strings[1]),
        _ => {}
    }
    let limited = limit >= 2 && limit < size;
    let count = if limited { limit } else { size } - 1;
    let mut text = strings[..count].join(", ");
    if limited {
        text.push_str(&format!(" and {} others", size - limit + 1));
    } else {
        text.push_str(&format!(" and {}", strings[size - 1]));
    }
    text
}

/// `MultiMessage.asString` over remotes: the message alone when there is one remote or every
/// remote has the same; else a line for each distinct message naming its remotes, before it
/// (`remote_in_prefix`: "origin: …") or after it ("… in origin").
fn multi_message(remotes: &[String], messages: &[(String, String)], remote_in_prefix: bool) -> String {
    if messages.is_empty() {
        return String::new();
    }
    if remotes.len() == 1 {
        return messages[0].1.clone();
    }
    // Grouped by the trimmed message, in order of first appearance.
    let mut grouped: Vec<(String, Vec<String>)> = Vec::new();
    for (remote, message) in messages {
        let key = message.trim().to_owned();
        match grouped.iter_mut().find(|(text, _)| *text == key) {
            Some((_, names)) => names.push(remote.clone()),
            None => grouped.push((key, vec![remote.clone()])),
        }
    }
    if grouped.len() == 1 && remotes.len() == messages.len() {
        return messages[0].1.clone();
    }
    grouped
        .iter()
        .map(|(message, names)| {
            let names = join_with_and(names, 5);
            if remote_in_prefix { format!("{names}: {message}") } else { format!("{message} in {names}") }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The fetch result's message (`FetchResultImpl.buildMessage`), for the one repository: its
/// errors by remote, then the branches it pruned. HTML's `<br/>` are line breaks here, and the
/// newlines between one remote's pruned branches are spaces, as the HTML shows them.
fn fetch_message(remotes: &[String], results: &[FetchResult]) -> String {
    let errors: Vec<(String, String)> =
        results.iter().filter_map(|result| result.error.clone().map(|error| (result.remote.clone(), error))).collect();
    let pruned: Vec<(String, String)> =
        results.iter().filter(|result| !result.pruned.is_empty()).map(|result| (result.remote.clone(), result.pruned.join(" "))).collect();
    [multi_message(remotes, &errors, true), multi_message(remotes, &pruned, false)]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// `GitAutoFetchNotificationsService.shouldShow`: while fetching isn't automatic, the first three
/// fetches suggest it.
fn should_suggest_auto_fetch(root: &Path, auto_fetch: bool) -> bool {
    !auto_fetch && jolt_settings::ProjectProperties::get_int(root, SUGGESTION_SHOWN_COUNTER, 0) < MAX_SUGGESTION_SHOW_COUNT
}

/// The notification a fetch shows (`FetchResultImpl.doShowNotification`): "Fetch failed" with the
/// errors, or "Fetch successful" with the pruned branches, or with the suggestion to fetch
/// automatically and its actions (`GitAutoFetchNotificationsService.createActions`, which count
/// it as shown).
pub(crate) fn fetch_notification(root: &Path, remotes: &[String], results: &[FetchResult], auto_fetch: bool) -> Notification {
    let failed = results.iter().any(|result| result.error.is_some());
    if failed {
        let mut notification =
            Notification::new(VCS_NOTIFICATIONS, "Fetch failed", fetch_message(remotes, results), NotificationType::Error);
        notification.display_id = Some(FETCH_RESULT_ERROR.into());
        return notification;
    }
    let suggest = should_suggest_auto_fetch(root, auto_fetch);
    let message = if suggest { "Tip: Enable automatic fetch to stay up to date with remote changes".to_owned() } else { fetch_message(remotes, results) };
    let mut notification = Notification::new(VCS_NOTIFICATIONS, "Fetch successful", message, NotificationType::Information);
    notification.display_id = Some(FETCH_RESULT.into());
    if suggest {
        let counter = jolt_settings::ProjectProperties::get_int(root, SUGGESTION_SHOWN_COUNTER, 0);
        jolt_settings::ProjectProperties::set(root, SUGGESTION_SHOWN_COUNTER, (counter + 1).into());
        let enable = NotificationAction::expiring("Enable automatic fetch", move |window, cx| {
            // `GitVcsSettings.setAutoFetch(true)`: the FETCH strategy.
            let mut options = cx.try_global::<jolt_settings::GitOptions>().cloned().unwrap_or_default();
            options.auto_fetch = true;
            cx.set_global(options);
            jolt_settings::save(cx);
            let mut enabled = Notification::new(
                VCS_NOTIFICATIONS,
                "Automatic fetch enabled",
                "Configure it in Settings | Version control | Git",
                NotificationType::Information,
            );
            enabled.display_id = Some(AUTOFETCH_ENABLED.into());
            crate::workbench::notify(window, enabled, cx);
        });
        let ask_root = root.to_path_buf();
        let do_not_ask = NotificationAction::expiring("Don't ask again", move |_, _| {
            jolt_settings::ProjectProperties::set(&ask_root, SUGGESTION_SHOWN_COUNTER, MAX_SUGGESTION_SHOW_COUNT.into());
        });
        notification.actions = vec![enable, do_not_ask];
        notification.suggestion = true;
    }
    notification
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(remote: &str, error: Option<&str>, pruned: &[&str]) -> FetchResult {
        FetchResult { remote: remote.into(), error: error.map(Into::into), pruned: pruned.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn joins_with_and() {
        let names = |n: usize| (1..=n).map(|i| format!("r{i}")).collect::<Vec<_>>();
        assert_eq!(join_with_and(&names(2), 5), "r1 and r2");
        assert_eq!(join_with_and(&names(3), 5), "r1, r2 and r3");
        assert_eq!(join_with_and(&names(7), 5), "r1, r2, r3, r4 and 3 others");
    }

    #[test]
    fn messages_name_their_remotes_when_they_differ() {
        let remotes = vec!["origin".to_owned(), "fork".to_owned()];
        let same = [result("origin", Some("denied"), &[]), result("fork", Some("denied"), &[])];
        assert_eq!(fetch_message(&remotes, &same), "denied");
        let differ = [result("origin", Some("denied"), &[]), result("fork", None, &["fork/old", "fork/gone"])];
        assert_eq!(fetch_message(&remotes, &differ), "origin: denied\nfork/old fork/gone in fork");
    }
}
