//! Named SQL scripts saved per connection, and the folders they sit in, kept in one JSON file in the app data dir.

pub mod commands;
mod open_tabs;
mod query_folder;
mod saved_query;
mod store;

pub use open_tabs::{OpenTab, OpenTabs};
pub use query_folder::QueryFolder;
pub use saved_query::SavedQuery;
pub use store::{QueryDraft, SavedQueryError, SavedQueryStore};
