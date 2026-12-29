use std::collections::HashMap;
use std::sync::Arc;

use crate::domain::{DriverError, EngineKind};

use super::Connector;

/// The only place that knows which engines exist. Adding an engine means registering its connector here
/// at startup; nothing else changes.
#[derive(Default)]
pub struct DriverRegistry {
    connectors: HashMap<EngineKind, Arc<dyn Connector>>,
}

impl DriverRegistry {
    pub fn register(&mut self, connector: Arc<dyn Connector>) {
        self.connectors.insert(connector.engine(), connector);
    }

    pub fn connector(&self, engine: EngineKind) -> Result<Arc<dyn Connector>, DriverError> {
        self.connectors
            .get(&engine)
            .cloned()
            .ok_or(DriverError::UnsupportedEngine { engine })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::DriverRegistry;
    use crate::domain::{DriverError, EngineKind};
    use crate::drivers::fake::FakeConnector;

    #[test]
    fn returns_the_registered_connector() {
        let mut registry = DriverRegistry::default();
        registry.register(Arc::new(FakeConnector::new(EngineKind::Postgres)));

        let connector = registry
            .connector(EngineKind::Postgres)
            .expect("Postgres was registered");

        assert_eq!(connector.engine(), EngineKind::Postgres);
    }

    #[test]
    fn reports_an_unregistered_engine_as_unsupported() {
        let registry = DriverRegistry::default();

        let error = registry.connector(EngineKind::MySql).err();

        assert_eq!(
            error,
            Some(DriverError::UnsupportedEngine {
                engine: EngineKind::MySql
            })
        );
    }
}
