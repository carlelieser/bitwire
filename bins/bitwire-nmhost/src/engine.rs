//! The engine connection: `rpc.capture.token` and no other token, the
//! `capture` scope, and `capture.connect` once per connection. The token is
//! read again before each new connection, as a restarted engine has a new
//! one, and the connection is kept while the port is open.

use std::future::Future;
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use bw_core::api::{ClientInfo, Scope};
use bw_rpc_client::location;
use bw_rpc_client::{Client, ClientError, read_capture_token};
use serde_json::Value;

use crate::caller::Caller;

/// Answers a connection to the engine; tests answer over in-memory pipes.
pub trait Engine: Send + Sync {
    fn connect<'a>(
        &self,
        data_dir: &'a Path,
    ) -> Pin<Box<dyn Future<Output = io::Result<Client>> + Send + 'a>>;
}

/// The engine of this user's data folder, wherever it listens.
pub struct AtLocation;

impl Engine for AtLocation {
    fn connect<'a>(
        &self,
        data_dir: &'a Path,
    ) -> Pin<Box<dyn Future<Output = io::Result<Client>> + Send + 'a>> {
        Box::pin(async move { location::connect(data_dir).await })
    }
}

pub struct Link {
    engine: Arc<dyn Engine>,
    caller: Caller,
    client: Option<Client>,
    version: Option<String>,
}

impl Link {
    pub fn new(engine: Arc<dyn Engine>, caller: Caller) -> Self {
        Self {
            engine,
            caller,
            client: None,
            version: None,
        }
    }

    /// The engine's own version, connecting when the connection is gone.
    pub async fn engine_version(&mut self, data_dir: &Path) -> Result<&str, ClientError> {
        if self.client.is_none() {
            self.open(data_dir).await?;
        }
        Ok(self.version.as_deref().expect("an open sets the version"))
    }

    pub async fn request(
        &mut self,
        data_dir: &Path,
        method: &str,
        params: &Value,
    ) -> Result<Value, ClientError> {
        self.engine_version(data_dir).await?;
        let client = self.client.as_ref().expect("a version needs a connection");
        match client.request(method, params).await {
            Ok(result) => Ok(result),
            Err(error @ (ClientError::Io(_) | ClientError::NotSent(_))) => {
                self.drop_connection();
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    async fn open(&mut self, data_dir: &Path) -> Result<(), ClientError> {
        let mut client = self
            .engine
            .connect(data_dir)
            .await
            .map_err(ClientError::NotSent)?;
        let token = read_capture_token(data_dir).map_err(ClientError::NotSent)?;
        let hello = client.hello_scoped(&token, client_info(), Scope::Capture).await?;
        client
            .request::<_, Value>("capture.connect", &self.caller.connect_params())
            .await?;
        self.version = Some(hello.engine);
        self.client = Some(client);
        Ok(())
    }

    fn drop_connection(&mut self) {
        self.client = None;
        self.version = None;
    }
}

fn client_info() -> ClientInfo {
    ClientInfo {
        name: "bitwire-nmhost".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    }
}
