use serde::Serialize;
use tauri::ipc::Channel;

use crate::domain::{ColumnMeta, DriverError, Row};
use crate::drivers::{BatchSink, SinkFlow};

/// One message of a running statement on its Tauri channel: the columns once, then batches of rows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum QueryEvent {
    Columns {
        columns: Vec<ColumnMeta>,
    },
    Rows {
        rows: Vec<Row>,
    },
    /// How many rows are buffered so far, while the rest of the result arrives after the first page.
    #[serde(rename_all = "camelCase")]
    Progress {
        buffered_rows: u64,
    },
}

/// A [`BatchSink`] that forwards every batch to the frontend over a Tauri channel.
pub struct ChannelSink {
    channel: Channel<QueryEvent>,
}

impl ChannelSink {
    pub fn new(channel: Channel<QueryEvent>) -> Self {
        Self { channel }
    }

    /// Tells the frontend how many rows are buffered. A closed channel is ignored here: the next batch
    /// reports it and stops the driver.
    pub fn progress(&self, buffered_rows: u64) {
        if let Err(error) = self.channel.send(QueryEvent::Progress { buffered_rows }) {
            log::debug!("result channel closed: {error}");
        }
    }

    /// A failed send means the webview (or the page that asked) is gone, so the driver must stop.
    fn send(&self, event: QueryEvent) -> Result<(), DriverError> {
        self.channel.send(event).map_err(|error| {
            log::debug!("result channel closed: {error}");
            DriverError::SinkClosed
        })
    }
}

impl BatchSink for ChannelSink {
    fn columns(&self, columns: Vec<ColumnMeta>) -> Result<(), DriverError> {
        self.send(QueryEvent::Columns { columns })
    }

    fn rows(&self, rows: Vec<Row>) -> Result<SinkFlow, DriverError> {
        self.send(QueryEvent::Rows { rows })?;
        Ok(SinkFlow::Continue)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use serde_json::json;
    use tauri::ipc::InvokeResponseBody;

    use super::*;
    use crate::domain::Cell;

    fn recording_channel() -> (Channel<QueryEvent>, Arc<Mutex<Vec<serde_json::Value>>>) {
        let messages = Arc::new(Mutex::new(Vec::new()));
        let sent = Arc::clone(&messages);
        let channel = Channel::new(move |body| {
            let InvokeResponseBody::Json(json) = body else {
                panic!("query events are sent as JSON");
            };
            sent.lock()
                .unwrap()
                .push(serde_json::from_str(&json).unwrap());
            Ok(())
        });
        (channel, messages)
    }

    #[test]
    fn sends_columns_and_rows_as_tagged_events() {
        let (channel, messages) = recording_channel();
        let sink = ChannelSink::new(channel);
        let column = ColumnMeta {
            name: "id".into(),
            type_name: "int8".into(),
            nullable: Some(false),
            is_primary_key: true,
            source: None,
        };

        sink.columns(vec![column]).unwrap();
        sink.rows(vec![vec![Cell::Int(1)]]).unwrap();

        assert_eq!(
            *messages.lock().unwrap(),
            vec![
                json!({ "kind": "columns", "columns": [
                    { "name": "id", "typeName": "int8", "nullable": false, "isPrimaryKey": true }
                ] }),
                json!({ "kind": "rows", "rows": [[{ "type": "int", "value": 1 }]] }),
            ]
        );
    }

    #[test]
    fn a_failed_send_is_sink_closed() {
        let channel = Channel::new(|_| Err(tauri::Error::WebviewNotFound));
        let sink = ChannelSink::new(channel);

        assert_eq!(sink.rows(Vec::new()), Err(DriverError::SinkClosed));
    }
}
