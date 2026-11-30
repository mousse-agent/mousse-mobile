use super::PairingError;
use crate::app_session::{self, AppError, Hello};
use mousse_net_io::Connection;
use std::time::Duration;

pub(crate) async fn exchange(connection: &Connection, name: &str) -> Result<Hello, PairingError> {
    tokio::time::timeout(
        Duration::from_secs(15),
        app_session::hello(connection, name),
    )
    .await
    .map_err(|_| PairingError::AppProtocol)?
    .map_err(|error| match error {
        AppError::Net(error) => error.into(),
        AppError::Protocol => PairingError::AppProtocol,
        AppError::Version => PairingError::NeedsUpdate,
    })
}
