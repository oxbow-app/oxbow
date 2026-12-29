//! The tool calls running now, for the window's live indicator: one event when a call starts and one when it
//! ends, matched by the call's request key.

use std::sync::Arc;

use serde::Serialize;

/// A call that just started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallStarted {
    /// The request key, also what `cancel_mcp_call` takes.
    pub key: String,
    /// The client's name (`claude-code`), once it said it.
    pub client: Option<String>,
    pub tool: String,
    /// The connection's saved name when the `connection` argument names one, the argument as given otherwise.
    pub connection: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CallEvent {
    Started(CallStarted),
    Ended { key: String },
}

/// Hears every call start and end, to send them to the window.
pub type CallListener = Arc<dyn Fn(&CallEvent) + Send + Sync>;
