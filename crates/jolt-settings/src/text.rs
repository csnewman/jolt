//! The pages' texts, from IntelliJ's message bundles.

use gpui::{App, Global, SharedString};
use jolt_actions::Bundles;

struct Messages(Bundles);

impl Global for Messages {}

/// The text for `key` in `bundle` (`messages.IdeBundle`), without its mnemonic marker; the key
/// itself when it is missing.
pub fn message(bundle: &str, key: &str, cx: &mut App) -> SharedString {
    if cx.try_global::<Messages>().is_none() {
        cx.set_global(Messages(crate::registry::bundles()));
    }
    match cx.global::<Messages>().0.get(bundle, key) {
        Some(text) => crate::registry::without_mnemonic(text).into(),
        None => {
            log::warn!("no {key} in {bundle}");
            SharedString::from(key.to_owned())
        }
    }
}
