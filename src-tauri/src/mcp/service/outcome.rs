//! What a tool call returns to the agent, why one was refused, and what it did for the activity log.

use crate::domain::DriverError;
use crate::mcp::activity::ActivityResult;
use crate::sessions::SessionError;

/// The outcome of a tool call, as MCP returns it: text for the model, and whether it is an error the model
/// should read and correct (`isError`), not a protocol failure.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolOutcome {
    pub text: String,
    pub is_error: bool,
}

impl ToolOutcome {
    pub(super) fn ok(text: String) -> Self {
        Self {
            text,
            is_error: false,
        }
    }

    pub(super) fn error(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: true,
        }
    }
}

/// A tool call that did not run, with how it is logged.
pub(super) struct Refusal {
    pub(super) result: ActivityResult,
    pub(super) message: String,
}

impl Refusal {
    pub(super) fn blocked(message: impl Into<String>) -> Self {
        Self {
            result: ActivityResult::Blocked,
            message: message.into(),
        }
    }

    pub(super) fn error(message: impl Into<String>) -> Self {
        Self {
            result: ActivityResult::Error,
            message: message.into(),
        }
    }
}

impl From<SessionError> for Refusal {
    fn from(error: SessionError) -> Self {
        // The agent's own cancel gets no reply, so one it reads came from the user's Cancel in the status bar.
        if matches!(error, SessionError::Driver(DriverError::Cancelled)) {
            return Self::error(
                "Cancelled in Oxbow before it finished. Ask the user before you run it again.",
            );
        }
        Self::error(error.to_string())
    }
}

/// What one call did, for the log.
#[derive(Default)]
pub(super) struct CallLog {
    pub(super) connection: Option<(String, String)>,
    pub(super) sql: Option<String>,
    pub(super) rows: Option<u64>,
    /// How a call that went through is logged when not `done` (a proposal is `review`), and what it did.
    pub(super) outcome: Option<(ActivityResult, String)>,
}
