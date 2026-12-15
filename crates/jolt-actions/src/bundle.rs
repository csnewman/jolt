//! Message bundles: the texts of actions and groups, by bundle name (`messages.ActionsBundle`).

use std::collections::HashMap;

#[derive(Default)]
pub struct Bundles {
    bundles: HashMap<String, HashMap<String, String>>,
}

impl Bundles {
    /// Adds the `.properties` text of the bundle called `name`.
    pub fn insert(&mut self, name: impl Into<String>, properties: &str) {
        self.bundles.entry(name.into()).or_default().extend(crate::properties::parse(properties));
    }

    pub fn get(&self, bundle: &str, key: &str) -> Option<&str> {
        self.bundles.get(bundle)?.get(key).map(String::as_str)
    }
}
