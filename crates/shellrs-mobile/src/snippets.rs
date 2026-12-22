//! 命令片段: the commands the user keeps for every host, in categories that
//! nest as host groups do. They are the desktop's own, in the same
//! database, and sync to and from it; the app lists them beside a terminal
//! and types one in with a tap, as the desktop's right sidebar does.
//!
//! The order in a category and the nesting are the desktop's, which
//! dragging sets there; the apps list them as they are and keep them as
//! they edit.

use std::collections::HashSet;

use shellrs_hosts::{self as hosts, HostData, SnippetCategoryId, SnippetId};

use crate::store::{HostStore, StoreError};

/// A command kept.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Snippet {
    pub id: u64,
    pub name: String,
    /// What it types into the terminal, one line or several.
    pub command: String,
    /// The category it is in; `None` at the top, after the categories.
    pub category: Option<u64>,
    /// Whether a tap on it runs it, rather than only putting it on the
    /// terminal's line.
    pub run_on_click: bool,
}

/// What the snippet form saves.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SnippetDraft {
    pub name: String,
    pub command: String,
    pub category: Option<u64>,
    pub run_on_click: bool,
}

/// A folder of snippets, at the top or in another.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SnippetCategory {
    pub id: u64,
    pub name: String,
    /// The category it is in; `None` at the top.
    pub parent: Option<u64>,
}

/// What the category form saves.
#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SnippetCategoryDraft {
    pub name: String,
    pub parent: Option<u64>,
}

impl From<&hosts::Snippet> for Snippet {
    fn from(snippet: &hosts::Snippet) -> Self {
        Self {
            id: snippet.id.0,
            name: snippet.name.to_string(),
            command: snippet.command.clone(),
            category: snippet.category.map(|category| category.0),
            run_on_click: snippet.run_on_click,
        }
    }
}

impl From<&hosts::SnippetCategory> for SnippetCategory {
    fn from(category: &hosts::SnippetCategory) -> Self {
        Self {
            id: category.id.0,
            name: category.name.to_string(),
            parent: category.parent.map(|parent| parent.0),
        }
    }
}

#[uniffi::export]
impl HostStore {
    /// Every snippet category in the order of the desktop's tree: each
    /// followed by those in it, those beside each other in the order the
    /// desktop lists them.
    pub fn snippet_categories(&self) -> Vec<SnippetCategory> {
        let data = self.shared.lock();
        let mut listed = Vec::new();
        let mut seen = HashSet::new();
        let mut stack: Vec<_> = data.snippet_categories_in(None).into_iter().rev().collect();
        while let Some(category) = stack.pop() {
            // A hand-edited database may hold a cycle: each once.
            if !seen.insert(category.id) {
                continue;
            }
            listed.push(SnippetCategory::from(category));
            stack.extend(
                data.snippet_categories_in(Some(category.id))
                    .into_iter()
                    .rev(),
            );
        }
        listed
    }

    /// Every snippet: the top's, then each category's in the order of
    /// [`snippet_categories`](Self::snippet_categories), each category's in
    /// the order the desktop lists them.
    pub fn snippets(&self) -> Vec<Snippet> {
        let categories = self.snippet_categories();
        let data = self.shared.lock();
        std::iter::once(None)
            .chain(
                categories
                    .iter()
                    .map(|category| Some(SnippetCategoryId(category.id))),
            )
            .flat_map(|category| data.snippets_of(category))
            .map(Snippet::from)
            .collect()
    }

    pub fn snippet(&self, id: u64) -> Option<Snippet> {
        self.shared.lock().snippet(SnippetId(id)).map(Snippet::from)
    }

    /// Keep a new snippet, last in its category. Its id.
    pub fn add_snippet(&self, draft: SnippetDraft) -> Result<u64, StoreError> {
        self.shared.with_data(|data| {
            let draft = checked_snippet(data, draft, hosts::SnippetScope::All)?;
            Ok(data.insert_snippet(draft).0)
        })?
    }

    /// Change a snippet: it keeps its place, or goes last in another
    /// category.
    pub fn update_snippet(&self, id: u64, draft: SnippetDraft) -> Result<(), StoreError> {
        self.shared.with_data(|data| {
            let id = SnippetId(id);
            // Where the desktop offers it, which the app's form has not.
            let scope = data.snippet(id).ok_or(StoreError::NotFound)?.scope;
            let draft = checked_snippet(data, draft, scope)?;
            match data.update_snippet(id, draft) {
                true => Ok(()),
                false => Err(StoreError::NotFound),
            }
        })?
    }

    pub fn delete_snippet(&self, id: u64) -> Result<(), StoreError> {
        self.shared
            .with_data(|data| match data.remove_snippet(SnippetId(id)) {
                true => Ok(()),
                false => Err(StoreError::NotFound),
            })?
    }

    /// Keep a new category, last among those beside it. Its id.
    pub fn add_snippet_category(&self, draft: SnippetCategoryDraft) -> Result<u64, StoreError> {
        self.shared.with_data(|data| {
            let draft = checked_category(data, None, draft)?;
            Ok(data.insert_snippet_category(draft).0)
        })?
    }

    /// Rename a category, or move it into another: it keeps its place, or
    /// goes last in the other.
    pub fn update_snippet_category(
        &self,
        id: u64,
        draft: SnippetCategoryDraft,
    ) -> Result<(), StoreError> {
        self.shared.with_data(|data| {
            let id = SnippetCategoryId(id);
            let draft = checked_category(data, Some(id), draft)?;
            match data.update_snippet_category(id, draft) {
                true => Ok(()),
                false => Err(StoreError::NotFound),
            }
        })?
    }

    /// How many snippets deleting the category takes with it, its
    /// subcategories' included: what to ask before.
    pub fn snippets_in_category(&self, id: u64) -> u32 {
        let count = self.shared.lock().snippets_in(SnippetCategoryId(id));
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// Delete a category with the categories in it and every snippet in
    /// them.
    pub fn delete_snippet_category(&self, id: u64) -> Result<(), StoreError> {
        self.shared.with_data(
            |data| match data.remove_snippet_category(SnippetCategoryId(id)) {
                true => Ok(()),
                false => Err(StoreError::NotFound),
            },
        )?
    }
}

/// The form's snippet as the desktop's form keeps it, or what is wrong.
fn checked_snippet(
    data: &HostData,
    draft: SnippetDraft,
    scope: hosts::SnippetScope,
) -> Result<hosts::SnippetDraft, StoreError> {
    let category = draft.category.map(SnippetCategoryId);
    if category.is_some_and(|category| data.snippet_category(category).is_none()) {
        return Err(StoreError::SnippetCategoryNotFound);
    }
    let mut checked = hosts::SnippetDraft::validated(&draft.name, &draft.command, category)
        .map_err(|error| match error {
            hosts::SnippetDraftError::Name => StoreError::SnippetName,
            hosts::SnippetDraftError::Command => StoreError::SnippetCommand,
        })?
        .with_run_on_click(draft.run_on_click);
    checked.scope = scope;
    Ok(checked)
}

/// The form's category as the desktop's form keeps it, or what is wrong:
/// two of a name side by side could not be told apart.
fn checked_category(
    data: &HostData,
    id: Option<SnippetCategoryId>,
    draft: SnippetCategoryDraft,
) -> Result<hosts::SnippetCategoryDraft, StoreError> {
    if id.is_some_and(|id| data.snippet_category(id).is_none()) {
        return Err(StoreError::NotFound);
    }
    let name = draft.name.trim();
    if name.is_empty() {
        return Err(StoreError::SnippetCategoryName);
    }
    let parent = draft.parent.map(SnippetCategoryId);
    if let Some(parent) = parent {
        if data.snippet_category(parent).is_none() {
            return Err(StoreError::SnippetCategoryNotFound);
        }
        if let Some(id) = id
            && (parent == id || data.descendant_snippet_categories(id).contains(&parent))
        {
            return Err(StoreError::SnippetCategoryIntoItself);
        }
    }
    let taken = data.snippet_categories().iter().any(|category| {
        category.parent == parent && category.name == name && Some(category.id) != id
    });
    if taken {
        return Err(StoreError::SnippetCategoryNameTaken);
    }
    Ok(hosts::SnippetCategoryDraft::new(name.to_owned(), parent))
}
